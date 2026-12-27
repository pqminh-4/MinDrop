import { afterEach, describe, expect, it, vi } from "vitest";
import {
  buildRfc5987ContentDisposition,
  cancelRemoteUpload,
  crc32Hex,
  encodeRfc5987Value,
  formatBytes,
  parseContentDispositionFilename,
  UPLOAD_CHUNK_SIZE,
  uploadFileChunked,
  UploadHttpError,
} from "./uploader";

function makeDeterministicBytes(length: number, seed = 17): Uint8Array<ArrayBuffer> {
  const buf = new ArrayBuffer(length);
  const view = new Uint8Array(buf);
  for (let i = 0; i < length; i++) {
    view[i] = (i * 31 + seed) & 0xff;
  }
  return view;
}

function makeFakeFile(name: string, bytes: Uint8Array<ArrayBuffer>): File {
  return new File([bytes], name, { type: "application/octet-stream" });
}

describe("uploader utilities & RFC 5987", () => {
  it("computes standard IEEE 802.3 CRC32 vectors", () => {
    const vector = new TextEncoder().encode("123456789");
    expect(crc32Hex(vector)).toBe("cbf43926");
    expect(crc32Hex(new Uint8Array(0))).toBe("00000000");
  });

  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.50 KB");
    expect(formatBytes(UPLOAD_CHUNK_SIZE)).toBe("4.00 MB");
    expect(formatBytes(1024 ** 3 * 12.5)).toBe("12.5 GB");
  });

  it("round-trips Vietnamese RFC 5987 Content-Disposition headers", () => {
    const fileName = "Báo cáo thiết kế MinDrop (v2.0)!.pdf";
    const encoded = encodeRfc5987Value(fileName);
    expect(encoded).toContain("%28v2.0%29%21.pdf");

    const header = buildRfc5987ContentDisposition(fileName);
    expect(header).toContain("attachment; filename=");
    expect(header).toContain("filename*=UTF-8''");
    expect(parseContentDispositionFilename(header)).toBe(fileName);
    expect(parseContentDispositionFilename('attachment; filename="plain.zip"')).toBe("plain.zip");
  });
});

describe("uploadFileChunked (4 MiB chunking, resume, cancel & errors)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("uploads a 9 MiB file in three 4 MiB chunks with matching CRC32 headers", async () => {
    const totalSize = UPLOAD_CHUNK_SIZE * 2 + 1024 * 1024; // 9 MiB -> 3 chunks
    const raw = makeDeterministicBytes(totalSize, 7);
    const file = makeFakeFile("báo-cáo-lớn.bin", raw);

    const putChunks: Array<{ idx: number; len: number; crc: string }> = [];
    let completed = false;
    let initBody: Record<string, unknown> | null = null;

    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith("/upload/init")) {
        initBody = JSON.parse(String(init?.body || "{}"));
        return new Response(JSON.stringify({ uploadId: "up-1", receivedChunks: [] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      const chunkMatch = url.match(/\/upload\/up-1\/chunk\/(\d+)$/);
      if (chunkMatch) {
        const idx = Number(chunkMatch[1]);
        const body = init?.body as Uint8Array;
        const headers = init?.headers as Record<string, string>;
        putChunks.push({ idx, len: body.byteLength, crc: headers["X-Chunk-Crc32"] });
        return new Response(null, { status: 200 });
      }
      if (url.endsWith("/upload/up-1/complete")) {
        completed = true;
        return new Response(null, { status: 200 });
      }
      return new Response("unexpected", { status: 500 });
    });
    vi.stubGlobal("fetch", fetchMock);

    const progressUpdates: Array<{ bytes: number; resumed: boolean }> = [];
    let capturedRemoteId = "";

    await uploadFileChunked(
      "tok123",
      file,
      "Thư mục/báo-cáo-lớn.bin",
      new AbortController().signal,
      (bytes, _speed, resumed) => progressUpdates.push({ bytes, resumed }),
      (id) => {
        capturedRemoteId = id;
      },
    );

    expect(capturedRemoteId).toBe("up-1");
    expect(initBody).toEqual({
      fileName: "báo-cáo-lớn.bin",
      relativePath: "Thư mục/báo-cáo-lớn.bin",
      totalSize,
      chunkSize: UPLOAD_CHUNK_SIZE,
      totalChunks: 3,
    });
    expect(putChunks).toHaveLength(3);
    expect(putChunks.map((c) => c.idx)).toEqual([0, 1, 2]);
    expect(putChunks.map((c) => c.len)).toEqual([
      UPLOAD_CHUNK_SIZE,
      UPLOAD_CHUNK_SIZE,
      1024 * 1024,
    ]);
    // Verify each chunk's CRC32 matches the actual slice
    expect(putChunks[0].crc).toBe(crc32Hex(raw.subarray(0, UPLOAD_CHUNK_SIZE)));
    expect(putChunks[1].crc).toBe(crc32Hex(raw.subarray(UPLOAD_CHUNK_SIZE, UPLOAD_CHUNK_SIZE * 2)));
    expect(putChunks[2].crc).toBe(crc32Hex(raw.subarray(UPLOAD_CHUNK_SIZE * 2)));
    expect(completed).toBe(true);
    expect(progressUpdates[progressUpdates.length - 1]).toEqual({
      bytes: totalSize,
      resumed: false,
    });
  });

  it("resumes cleanly by skipping already-received chunks", async () => {
    const totalSize = UPLOAD_CHUNK_SIZE * 2 + 512 * 1024; // 3 chunks
    const raw = makeDeterministicBytes(totalSize, 23);
    const file = makeFakeFile("resume-video.mkv", raw);

    const uploadedIndices: number[] = [];
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith("/upload/init")) {
        return new Response(JSON.stringify({ uploadId: "up-resume", receivedChunks: [0, 1] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      const chunkMatch = url.match(/\/upload\/up-resume\/chunk\/(\d+)$/);
      if (chunkMatch) {
        uploadedIndices.push(Number(chunkMatch[1]));
        return new Response(null, { status: 200 });
      }
      if (url.endsWith("/upload/up-resume/complete")) {
        return new Response(null, { status: 200 });
      }
      return new Response("unexpected", { status: 500 });
    });
    vi.stubGlobal("fetch", fetchMock);

    const progressUpdates: Array<{ bytes: number; resumed: boolean }> = [];
    await uploadFileChunked(
      "tok-res",
      file,
      "resume-video.mkv",
      new AbortController().signal,
      (bytes, _speed, resumed) => progressUpdates.push({ bytes, resumed }),
    );

    expect(uploadedIndices).toEqual([2]);
    expect(progressUpdates[0]).toEqual({
      bytes: UPLOAD_CHUNK_SIZE * 2,
      resumed: true,
    });
    expect(progressUpdates[progressUpdates.length - 1]).toEqual({
      bytes: totalSize,
      resumed: true,
    });
  });

  it("aborts cleanly on cancellation and issues DELETE via cancelRemoteUpload", async () => {
    const totalSize = UPLOAD_CHUNK_SIZE * 2;
    const file = makeFakeFile("cancel-me.iso", makeDeterministicBytes(totalSize, 3));
    const ctrl = new AbortController();
    let completeCalled = false;

    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith("/upload/init")) {
        return new Response(JSON.stringify({ uploadId: "up-cancel", receivedChunks: [] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      if (url.endsWith("/chunk/0")) {
        ctrl.abort();
        return new Response(null, { status: 200 });
      }
      if (url.endsWith("/complete")) {
        completeCalled = true;
        return new Response(null, { status: 200 });
      }
      if (init?.method === "DELETE" && url.endsWith("/upload/up-cancel")) {
        return new Response(null, { status: 204 });
      }
      return new Response("unexpected", { status: 500 });
    });
    vi.stubGlobal("fetch", fetchMock);

    await expect(
      uploadFileChunked("tok-c", file, "cancel-me.iso", ctrl.signal, () => {}),
    ).rejects.toMatchObject({ name: "AbortError" });
    expect(completeCalled).toBe(false);

    await cancelRemoteUpload("tok-c", "up-cancel");
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/s/tok-c/upload/up-cancel",
      expect.objectContaining({ method: "DELETE", credentials: "include" }),
    );
  });

  it("fails fast on fatal HTTP 507 (disk full) without retrying", async () => {
    const file = makeFakeFile("huge.bin", makeDeterministicBytes(1024, 5));
    let chunkCalls = 0;

    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith("/upload/init")) {
        return new Response(JSON.stringify({ uploadId: "up-507", receivedChunks: [] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      if (url.includes("/chunk/")) {
        chunkCalls += 1;
        return new Response("Insufficient Storage", { status: 507 });
      }
      return new Response("unexpected", { status: 500 });
    });
    vi.stubGlobal("fetch", fetchMock);

    await expect(
      uploadFileChunked("tok-507", file, "huge.bin", new AbortController().signal, () => {}),
    ).rejects.toBeInstanceOf(UploadHttpError);
    expect(chunkCalls).toBe(1);
  });
});
