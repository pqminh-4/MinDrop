// Pure-JS IEEE 802.3 CRC32 table so chunk integrity works on both HTTP LAN (where WebCrypto subtle
// is unavailable in mobile Safari) and HTTPS WAN Quick Tunnels.
const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let j = 0; j < 8; j++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

export function crc32Hex(data: Uint8Array): string {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc = CRC_TABLE[(crc ^ data[i]) & 0xff] ^ (crc >>> 8);
  }
  return ((crc ^ 0xffffffff) >>> 0).toString(16).padStart(8, "0");
}

export const UPLOAD_CHUNK_SIZE = 4 * 1024 * 1024; // 4 MiB per request (safe for 50GB + Cloudflare Quick Tunnel)

export class UploadHttpError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.name = "UploadHttpError";
    this.status = status;
  }
}

export interface UploadTaskState {
  localId: string;
  file: File;
  fileName: string;
  relativePath: string;
  totalSize: number;
  uploadedBytes: number;
  speedBps: number;
  status: "queued" | "uploading" | "completed" | "failed" | "cancelled";
  remoteUploadId?: string;
  resumed?: boolean;
  error?: string;
}

export async function cancelRemoteUpload(token: string, uploadId: string): Promise<void> {
  try {
    await fetch(`/api/s/${token}/upload/${uploadId}`, {
      method: "DELETE",
      credentials: "include",
    });
  } catch {
    // ignore cleanup failure on offline/expired sessions
  }
}

function isFatalHttpStatus(status: number): boolean {
  return status === 400 || status === 401 || status === 403 || status === 404 || status === 410 || status === 507;
}

export async function uploadFileChunked(
  token: string,
  file: File,
  relativePath: string,
  signal: AbortSignal,
  onProgress: (uploadedBytes: number, speedBps: number, resumed: boolean) => void,
  onRemoteId?: (uploadId: string) => void,
): Promise<void> {
  const totalChunks = file.size === 0 ? 0 : Math.ceil(file.size / UPLOAD_CHUNK_SIZE);

  const initRes = await fetch(`/api/s/${token}/upload/init`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "include",
    signal,
    body: JSON.stringify({
      fileName: file.name,
      relativePath,
      totalSize: file.size,
      chunkSize: UPLOAD_CHUNK_SIZE,
      totalChunks,
    }),
  });

  if (!initRes.ok) {
    const detail = await initRes.text().catch(() => "");
    throw new UploadHttpError(
      initRes.status,
      detail ? `${detail} (${initRes.status})` : `Init upload failed (${initRes.status})`,
    );
  }

  const initData = (await initRes.json()) as {
    uploadId: string;
    receivedChunks: number[];
  };
  onRemoteId?.(initData.uploadId);

  const receivedSet = new Set(initData.receivedChunks || []);
  const resumed = receivedSet.size > 0;
  let uploadedBytes = 0;
  for (const idx of receivedSet) {
    const start = idx * UPLOAD_CHUNK_SIZE;
    const end = Math.min(file.size, start + UPLOAD_CHUNK_SIZE);
    uploadedBytes += Math.max(0, end - start);
  }

  const startedAt = performance.now();
  let sessionSentBytes = 0;
  onProgress(uploadedBytes, 0, resumed);

  for (let idx = 0; idx < totalChunks; idx++) {
    if (signal.aborted) {
      throw new DOMException("Aborted", "AbortError");
    }
    if (receivedSet.has(idx)) {
      continue;
    }

    const start = idx * UPLOAD_CHUNK_SIZE;
    const end = Math.min(file.size, start + UPLOAD_CHUNK_SIZE);
    const slice = file.slice(start, end);
    const buffer = await slice.arrayBuffer();
    const bytes = new Uint8Array(buffer);
    const checksum = crc32Hex(bytes);

    let attempt = 0;
    const maxAttempts = 5;
    while (true) {
      try {
        const putRes = await fetch(`/api/s/${token}/upload/${initData.uploadId}/chunk/${idx}`, {
          method: "PUT",
          headers: {
            "Content-Type": "application/octet-stream",
            "X-Chunk-Crc32": checksum,
          },
          credentials: "include",
          signal,
          body: bytes,
        });
        if (!putRes.ok) {
          const detail = await putRes.text().catch(() => "");
          const err = new UploadHttpError(
            putRes.status,
            detail || `Chunk ${idx} rejected (${putRes.status})`,
          );
          if (isFatalHttpStatus(putRes.status)) {
            throw err;
          }
          throw err;
        }
        break;
      } catch (err) {
        if (signal.aborted) throw err;
        if (err instanceof UploadHttpError && isFatalHttpStatus(err.status)) {
          throw err;
        }
        attempt += 1;
        if (attempt >= maxAttempts) throw err;
        await new Promise((r) => setTimeout(r, Math.min(4000, 400 * Math.pow(2, attempt - 1))));
      }
    }

    uploadedBytes += bytes.length;
    sessionSentBytes += bytes.length;
    const elapsedSec = Math.max(0.05, (performance.now() - startedAt) / 1000);
    onProgress(uploadedBytes, Math.round(sessionSentBytes / elapsedSec), resumed);
  }

  const doneRes = await fetch(`/api/s/${token}/upload/${initData.uploadId}/complete`, {
    method: "POST",
    credentials: "include",
    signal,
  });
  if (!doneRes.ok) {
    const detail = await doneRes.text().catch(() => "");
    throw new UploadHttpError(
      doneRes.status,
      detail || `Finalize upload failed (${doneRes.status})`,
    );
  }
}

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const k = 1024;
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(k)));
  const val = bytes / Math.pow(k, i);
  return `${val >= 100 || i === 0 ? val.toFixed(0) : val.toFixed(val >= 10 ? 1 : 2)} ${units[i]}`;
}

/**
 * Percent-encodes a UTF-8 filename per RFC 5987 (`attr-char` safe set) so Unicode
 * filenames (e.g. Vietnamese diacritics) survive HTTP headers without corruption.
 */
export function encodeRfc5987Value(input: string): string {
  return encodeURIComponent(input).replace(
    /[!'()*]/g,
    (ch) => `%${ch.charCodeAt(0).toString(16).toUpperCase()}`,
  );
}

/**
 * Formats an RFC 5987 `Content-Disposition: attachment` header with an ASCII fallback
 * and UTF-8 `filename*` parameter matching `mindrop-core/src/webshare/server.rs`.
 */
export function buildRfc5987ContentDisposition(fileName: string): string {
  const clean = fileName.replace(/[\r\n]/g, "").trim() || "download";
  const asciiFallback =
    clean
      .replace(/[^\x20-\x7E]/g, "_")
      .replace(/["\\]/g, "_")
      .trim() || "download";
  return `attachment; filename="${asciiFallback}"; filename*=UTF-8''${encodeRfc5987Value(clean)}`;
}

/**
 * Extracts the filename from a `Content-Disposition` header, preferring RFC 5987
 * `filename*=UTF-8''...` over the legacy ASCII `filename="..."` parameter.
 */
export function parseContentDispositionFilename(header: string): string | null {
  if (!header) return null;
  const extMatch = header.match(/filename\*\s*=\s*(?:UTF-8|utf-8)''([^;\r\n]+)/);
  if (extMatch && extMatch[1]) {
    try {
      return decodeURIComponent(extMatch[1].trim());
    } catch {
      return extMatch[1].trim();
    }
  }
  const quotedMatch = header.match(/filename\s*=\s*"([^"]+)"/i);
  if (quotedMatch && quotedMatch[1]) {
    return quotedMatch[1];
  }
  const bareMatch = header.match(/filename\s*=\s*([^;\r\n]+)/i);
  return bareMatch && bareMatch[1] ? bareMatch[1].trim() : null;
}
