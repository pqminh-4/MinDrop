import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Archive,
  ArrowDownToLine,
  ArrowUpFromLine,
  Check,
  Copy,
  File as FileIcon,
  FolderUp,
  Globe,
  Lock,
  MessageSquare,
  Moon,
  RotateCcw,
  Search,
  Send,
  Sun,
  Trash2,
  UploadCloud,
  Wifi,
  X,
} from "lucide-react";
import { detectLang, PortalLang, t } from "./i18n";
import {
  cancelRemoteUpload,
  formatBytes,
  uploadFileChunked,
  UploadHttpError,
  UploadTaskState,
} from "./uploader";

interface SharedFile {
  index: number;
  name: string;
  relativePath: string;
  sizeBytes: number;
}

interface SessionInfo {
  deviceName: string;
  pinRequired: boolean;
  authenticated: boolean;
  allowUpload: boolean;
  burnAfterRead: boolean;
  mode: string;
  files: SharedFile[];
  texts: TextMessage[];
}

interface TextMessage {
  id: string;
  sender: string;
  content: string;
  timestampMs: number;
}

type PortalTheme = "dark" | "light";

function extractToken(): string {
  const match = window.location.pathname.match(/\/s\/([^/?#]+)/);
  if (match && match[1]) return match[1];
  const params = new URLSearchParams(window.location.search);
  return params.get("token") || "";
}

const THEME_STORAGE_KEY = "mindrop-portal-theme";

function readSavedTheme(): PortalTheme | null {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    // ignore storage errors
  }
  return null;
}

function systemPrefersLight(): boolean {
  try {
    return (
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: light)").matches
    );
  } catch {
    return false;
  }
}

function initialTheme(): PortalTheme {
  const saved = readSavedTheme();
  if (saved) return saved;
  return systemPrefersLight() ? "light" : "dark";
}

function getRelativePath(file: File): string {
  const withRel = file as File & { webkitRelativePath?: string };
  return withRel.webkitRelativePath && withRel.webkitRelativePath.trim().length > 0
    ? withRel.webkitRelativePath
    : file.name;
}

export default function App() {
  const token = useMemo(() => extractToken(), []);
  const [lang, setLang] = useState<PortalLang>(() => detectLang());
  const [theme, setTheme] = useState<PortalTheme>(() => initialTheme());
  const [hasExplicitTheme, setHasExplicitTheme] = useState<boolean>(
    () => readSavedTheme() !== null,
  );
  const copy = t(lang);

  const toggleTheme = () => {
    setTheme((prev) => {
      const next: PortalTheme = prev === "light" ? "dark" : "light";
      setHasExplicitTheme(true);
      try {
        window.localStorage.setItem(THEME_STORAGE_KEY, next);
      } catch {
        // ignore storage errors
      }
      return next;
    });
  };

  const [loading, setLoading] = useState(true);
  const [expired, setExpired] = useState(false);
  const [info, setInfo] = useState<SessionInfo | null>(null);
  const [pin, setPin] = useState("");
  const [pinErrorMsg, setPinErrorMsg] = useState<string | null>(null);
  const [tab, setTab] = useState<"receive" | "send" | "text">("receive");
  const [fileQuery, setFileQuery] = useState("");
  const [dragActive, setDragActive] = useState(false);
  const [uploads, setUploads] = useState<UploadTaskState[]>([]);
  const [texts, setTexts] = useState<TextMessage[]>([]);
  const [draftText, setDraftText] = useState("");
  const [textError, setTextError] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [wsConnected, setWsConnected] = useState(false);

  const abortMap = useRef<Map<string, AbortController>>(new Map());
  const queueRef = useRef<UploadTaskState[]>([]);
  const processingRef = useRef<boolean>(false);
  const cancelledIdsRef = useRef<Set<string>>(new Set());
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const folderInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "light") {
      root.classList.remove("dark");
      root.classList.add("light");
    } else {
      root.classList.remove("light");
      root.classList.add("dark");
    }
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute("content", theme === "light" ? "#F5F7F8" : "#101518");
    }
  }, [theme]);

  useEffect(() => {
    if (hasExplicitTheme || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const onChange = (e: MediaQueryListEvent) => {
      setTheme(e.matches ? "light" : "dark");
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [hasExplicitTheme]);

  const fetchInfo = async () => {
    if (!token) {
      setExpired(true);
      setLoading(false);
      return;
    }
    try {
      const res = await fetch(`/api/s/${token}/info`, { credentials: "include" });
      if (res.status === 404 || res.status === 410) {
        setExpired(true);
        setLoading(false);
        return;
      }
      if (!res.ok) {
        setExpired(true);
        setLoading(false);
        return;
      }
      const data = (await res.json()) as SessionInfo;
      setInfo(data);
      setTexts(data.texts || []);
      if (data.files.length === 0 && data.allowUpload && tab === "receive") {
        setTab("send");
      }
    } catch {
      setExpired(true);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchInfo();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [token]);

  useEffect(() => {
    if (!info || !info.authenticated || !token) return;
    let ws: WebSocket | null = null;
    let retryTimer: number | null = null;
    let closed = false;

    const connect = () => {
      const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
      ws = new WebSocket(`${proto}//${window.location.host}/api/s/${token}/ws`);
      ws.onopen = () => setWsConnected(true);
      ws.onclose = () => {
        setWsConnected(false);
        if (!closed) {
          retryTimer = window.setTimeout(connect, 2500);
        }
      };
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data);
          if (msg.type === "text") {
            setTexts((prev) => [msg.payload, ...prev.filter((x) => x.id !== msg.payload.id)]);
          } else if (msg.type === "files_updated") {
            fetchInfo();
          }
        } catch {
          // ignore non-json frames
        }
      };
    };

    connect();
    return () => {
      closed = true;
      if (retryTimer) window.clearTimeout(retryTimer);
      ws?.close();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info?.authenticated, token]);

  const handleUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    setPinErrorMsg(null);
    try {
      const res = await fetch(`/api/s/${token}/auth`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({ pin: pin.trim() }),
      });
      if (res.ok) {
        await fetchInfo();
      } else if (res.status === 429) {
        setPinErrorMsg(copy.tooManyAttempts);
      } else if (res.status === 410 || res.status === 404) {
        setExpired(true);
      } else {
        setPinErrorMsg(copy.wrongPin);
        setPin("");
      }
    } catch {
      setPinErrorMsg(copy.networkError);
    }
  };

  const processUploadQueue = async () => {
    if (processingRef.current || !token) return;
    processingRef.current = true;
    try {
      while (queueRef.current.length > 0) {
        const task = queueRef.current.shift()!;
        if (cancelledIdsRef.current.has(task.localId)) {
          cancelledIdsRef.current.delete(task.localId);
          continue;
        }

        const ctrl = new AbortController();
        abortMap.current.set(task.localId, ctrl);
        let remoteId: string | undefined;

        setUploads((prev) =>
          prev.map((u) =>
            u.localId === task.localId
              ? { ...u, status: "uploading", error: undefined, speedBps: 0 }
              : u,
          ),
        );

        try {
          await uploadFileChunked(
            token,
            task.file,
            task.relativePath,
            ctrl.signal,
            (uploadedBytes, speedBps, resumed) => {
              setUploads((prev) =>
                prev.map((u) =>
                  u.localId === task.localId ? { ...u, uploadedBytes, speedBps, resumed } : u,
                ),
              );
            },
            (id) => {
              remoteId = id;
              setUploads((prev) =>
                prev.map((u) => (u.localId === task.localId ? { ...u, remoteUploadId: id } : u)),
              );
            },
          );
          setUploads((prev) =>
            prev.map((u) =>
              u.localId === task.localId
                ? { ...u, status: "completed", uploadedBytes: u.totalSize, speedBps: 0 }
                : u,
            ),
          );
        } catch (err) {
          const isAbort = err instanceof DOMException && err.name === "AbortError";
          if (isAbort && remoteId) {
            void cancelRemoteUpload(token, remoteId);
          }
          if (err instanceof UploadHttpError && err.status === 410) {
            setExpired(true);
            queueRef.current = [];
            return;
          }
          if (err instanceof UploadHttpError && err.status === 401) {
            await fetchInfo();
            queueRef.current = [];
            return;
          }
          const friendlyError =
            err instanceof UploadHttpError && err.status === 507
              ? copy.diskFull
              : err instanceof Error
                ? err.message
                : String(err);

          setUploads((prev) =>
            prev.map((u) =>
              u.localId === task.localId
                ? {
                    ...u,
                    status: isAbort ? "cancelled" : "failed",
                    speedBps: 0,
                    error: isAbort ? undefined : friendlyError,
                  }
                : u,
            ),
          );
        } finally {
          abortMap.current.delete(task.localId);
        }
      }
    } finally {
      processingRef.current = false;
    }
  };

  const enqueueUploads = (files: FileList | File[]) => {
    const arr = Array.from(files);
    if (!arr.length || !token) return;

    const newTasks: UploadTaskState[] = arr.map((file) => ({
      localId: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      file,
      fileName: file.name,
      relativePath: getRelativePath(file),
      totalSize: file.size,
      uploadedBytes: 0,
      speedBps: 0,
      status: "queued",
    }));

    setUploads((prev) => [...newTasks, ...prev]);
    queueRef.current.push(...newTasks);
    void processUploadQueue();
  };

  const cancelUpload = (localId: string) => {
    const activeCtrl = abortMap.current.get(localId);
    if (activeCtrl) {
      activeCtrl.abort();
      return;
    }
    // Cancel queued task cleanly before it starts
    cancelledIdsRef.current.add(localId);
    queueRef.current = queueRef.current.filter((t) => t.localId !== localId);
    setUploads((prev) =>
      prev.map((u) => (u.localId === localId ? { ...u, status: "cancelled", speedBps: 0 } : u)),
    );
  };

  const retryUpload = (task: UploadTaskState) => {
    const refreshed: UploadTaskState = {
      ...task,
      status: "queued",
      error: undefined,
      speedBps: 0,
    };
    cancelledIdsRef.current.delete(task.localId);
    setUploads((prev) => prev.map((u) => (u.localId === task.localId ? refreshed : u)));
    queueRef.current.push(refreshed);
    void processUploadQueue();
  };

  const clearDoneUploads = () => {
    setUploads((prev) =>
      prev.filter((u) => u.status === "uploading" || u.status === "queued"),
    );
  };

  const handleDropFiles = (e: React.DragEvent) => {
    e.preventDefault();
    setDragActive(false);
    if (!info?.allowUpload) return;
    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      enqueueUploads(e.dataTransfer.files);
    }
  };

  const handleSendText = async (e: React.FormEvent) => {
    e.preventDefault();
    const content = draftText.trim();
    if (!content || !token) return;
    setTextError(null);
    try {
      const res = await fetch(`/api/s/${token}/text`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({ content }),
      });
      if (res.ok) {
        const created = (await res.json()) as TextMessage;
        setTexts((prev) => [created, ...prev.filter((x) => x.id !== created.id)]);
        setDraftText("");
      } else if (res.status === 410 || res.status === 404) {
        setExpired(true);
      } else if (res.status === 401) {
        await fetchInfo();
      } else {
        setTextError(copy.sendTextError);
      }
    } catch {
      setTextError(copy.networkError);
    }
  };

  const copySnippet = async (msg: TextMessage) => {
    try {
      await navigator.clipboard.writeText(msg.content);
    } catch {
      const ta = document.createElement("textarea");
      ta.value = msg.content;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand("copy");
      document.body.removeChild(ta);
    }
    setCopiedId(msg.id);
    window.setTimeout(() => setCopiedId(null), 1800);
  };

  const isLight = theme === "light";
  const fgPrimary = "md-fg";
  const fgSecondary = "md-fg-muted";

  const filteredFiles = useMemo(() => {
    if (!info) return [];
    const q = fileQuery.trim().toLowerCase();
    if (!q) return info.files;
    return info.files.filter(
      (f) => f.name.toLowerCase().includes(q) || f.relativePath.toLowerCase().includes(q),
    );
  }, [info, fileQuery]);

  const hasDoneUploads = uploads.some(
    (u) => u.status === "completed" || u.status === "failed" || u.status === "cancelled",
  );

  if (loading) {
    return (
      <div className="min-h-dvh flex items-center justify-center p-6">
        <div className="w-9 h-9 rounded-full border-2 border-[#1E9E99]/30 border-t-[#1E9E99] animate-spin" />
      </div>
    );
  }

  if (expired || !info) {
    return (
      <div className="min-h-dvh flex items-center justify-center p-6">
        <div className="glass-panel max-w-sm w-full rounded-3xl p-7 text-center space-y-3">
          <div className="w-12 h-12 rounded-2xl md-danger-pill mx-auto flex items-center justify-center">
            <X className="w-6 h-6" />
          </div>
          <h1 className={`text-lg font-semibold ${fgPrimary}`}>MinDrop</h1>
          <p className={`text-sm ${fgSecondary}`}>{copy.sessionExpired}</p>
        </div>
      </div>
    );
  }

  if (info.pinRequired && !info.authenticated) {
    return (
      <div className="min-h-dvh flex items-center justify-center p-5">
        <form onSubmit={handleUnlock} className="glass-panel max-w-sm w-full rounded-3xl p-7 space-y-5">
          <div className="flex items-center justify-between">
            <div className="w-11 h-11 rounded-2xl md-accent-pill flex items-center justify-center">
              <Lock className="w-5 h-5" />
            </div>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={toggleTheme}
                className={`p-1.5 rounded-full glass-item ${fgPrimary}`}
                aria-label="Toggle theme"
              >
                {isLight ? <Moon className="w-3.5 h-3.5" /> : <Sun className="w-3.5 h-3.5" />}
              </button>
              <button
                type="button"
                onClick={() => setLang(lang === "vi" ? "en" : "vi")}
                className={`text-xs font-medium px-2.5 py-1 rounded-full glass-item ${fgSecondary}`}
              >
                {lang.toUpperCase()}
              </button>
            </div>
          </div>
          <div>
            <h1 className={`text-lg font-semibold ${fgPrimary}`}>{copy.pinTitle}</h1>
            <p className={`text-xs mt-1 ${fgSecondary}`}>{copy.pinDesc}</p>
          </div>
          <input
            type="tel"
            inputMode="numeric"
            maxLength={6}
            value={pin}
            onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
            placeholder={copy.pinPlaceholder}
            autoFocus
            className="glass-input w-full text-center text-2xl tracking-[0.55em] font-mono py-3.5 px-4 rounded-2xl focus:outline-none"
          />
          {pinErrorMsg && <p className="text-xs md-danger-text text-center">{pinErrorMsg}</p>}
          <button
            type="submit"
            disabled={pin.length < 4}
            className="satin-cta w-full py-3.5 rounded-2xl font-semibold text-sm disabled:opacity-40 transition"
          >
            {copy.unlock}
          </button>
        </form>
      </div>
    );
  }

  return (
    <div className="min-h-dvh max-w-lg mx-auto px-4 pt-5 pb-10 flex flex-col gap-4">
      {/* Header */}
      <header className="glass-panel rounded-3xl px-5 py-4 flex items-center justify-between">
        <div className="flex items-center gap-3 min-w-0">
          <div className="w-10 h-10 rounded-2xl overflow-hidden border border-white/10 shrink-0 flex items-center justify-center bg-white/5">
            <img src="/portal/icon-128.png" alt="MinDrop" className="w-9 h-9 object-contain" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className={`font-semibold tracking-tight ${fgPrimary}`}>MinDrop</span>
              <span className="inline-flex items-center gap-1 text-[10px] font-semibold px-2 py-0.5 rounded-full md-ok-pill">
                {info.mode === "wan" ? <Globe className="w-3 h-3" /> : <Wifi className="w-3 h-3" />}
                {info.mode === "wan" ? "4G/5G HTTPS" : "Wi-Fi LAN"}
              </span>
            </div>
            <p className={`text-xs truncate ${fgSecondary}`}>
              {copy.connectedTo} <span className={`font-medium ${fgPrimary}`}>{info.deviceName}</span>
            </p>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <span
            title={wsConnected ? copy.wsOnline : copy.wsOffline}
            className={`w-2 h-2 rounded-full mr-1 ${
              wsConnected
                ? isLight
                  ? "bg-emerald-600"
                  : "bg-emerald-400"
                : isLight
                  ? "bg-amber-600"
                  : "bg-amber-400"
            }`}
          />
          <button
            type="button"
            onClick={toggleTheme}
            className={`p-1.5 rounded-full glass-item ${fgPrimary}`}
            aria-label="Toggle theme"
          >
            {isLight ? <Moon className="w-3.5 h-3.5" /> : <Sun className="w-3.5 h-3.5" />}
          </button>
          <button
            type="button"
            onClick={() => setLang(lang === "vi" ? "en" : "vi")}
            className={`text-xs font-medium px-2.5 py-1 rounded-full glass-item ${fgSecondary}`}
          >
            {lang.toUpperCase()}
          </button>
        </div>
      </header>

      {/* Segmented Navigation */}
      <nav className="glass-panel rounded-2xl p-1.5 grid grid-cols-3 gap-1">
        {[
          { id: "receive" as const, icon: ArrowDownToLine, label: copy.tabReceive, count: info.files.length },
          { id: "send" as const, icon: ArrowUpFromLine, label: copy.tabSend, count: uploads.length },
          { id: "text" as const, icon: MessageSquare, label: copy.tabText, count: texts.length },
        ].map((item) => {
          const Icon = item.icon;
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              onClick={() => setTab(item.id)}
              className={`flex items-center justify-center gap-1.5 py-2.5 rounded-xl text-xs font-semibold transition ${
                active
                  ? "md-tab-active shadow-sm"
                  : `${fgSecondary} hover:opacity-90 border border-transparent`
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              <span>{item.label}</span>
              {item.count > 0 && (
                <span className="text-[10px] font-semibold px-1.5 py-0.2 rounded-full md-accent-pill tabular">
                  {item.count}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Receive Tab */}
      {tab === "receive" && (
        <section className="glass-panel rounded-3xl p-4 space-y-3">
          {info.burnAfterRead && (
            <div className="text-xs font-medium px-3 py-2 rounded-xl md-warn-pill">
              {copy.burnNotice}
            </div>
          )}

          {info.files.length > 1 && (
            <a
              href={`/api/s/${token}/download-zip`}
              className="satin-cta flex items-center justify-center gap-2 w-full py-3 rounded-2xl font-semibold text-sm transition"
            >
              <Archive className="w-4 h-4" />
              <span>{copy.downloadAllZip}</span>
            </a>
          )}

          {info.files.length >= 5 && (
            <div className="relative">
              <Search className={`w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 ${fgSecondary}`} />
              <input
                type="text"
                value={fileQuery}
                onChange={(e) => setFileQuery(e.target.value)}
                placeholder={copy.searchFiles}
                className="glass-input w-full pl-9 pr-3 py-2.5 rounded-xl text-xs focus:outline-none"
              />
            </div>
          )}

          {info.files.length === 0 ? (
            <div className={`py-12 text-center text-sm ${fgSecondary}`}>{copy.noSharedFiles}</div>
          ) : filteredFiles.length === 0 ? (
            <div className={`py-8 text-center text-sm ${fgSecondary}`}>{copy.noMatchingFiles}</div>
          ) : (
            <div className="space-y-2.5">
              {filteredFiles.map((f) => (
                <div
                  key={f.index}
                  className="glass-item flex items-center justify-between gap-3 p-3.5 rounded-2xl"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl md-accent-pill flex items-center justify-center shrink-0">
                      <FileIcon className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <p className={`text-sm font-medium truncate ${fgPrimary}`}>{f.name}</p>
                      <p className={`text-xs tabular ${fgSecondary}`}>
                        {formatBytes(f.sizeBytes)}
                        {f.relativePath !== f.name ? ` · ${f.relativePath}` : ""}
                      </p>
                    </div>
                  </div>
                  <a
                    href={`/api/s/${token}/download/${f.index}`}
                    className="shrink-0 px-3.5 py-2 rounded-xl text-xs font-semibold md-accent-pill hover:brightness-110 transition"
                  >
                    {copy.download}
                  </a>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {/* Send Tab */}
      {tab === "send" && (
        <section
          className="glass-panel rounded-3xl p-4 space-y-4"
          onDragOver={(e) => {
            e.preventDefault();
            if (info.allowUpload) setDragActive(true);
          }}
          onDragLeave={() => setDragActive(false)}
          onDrop={handleDropFiles}
        >
          {!info.allowUpload ? (
            <div className={`py-12 text-center text-sm ${fgSecondary}`}>{copy.uploadDisabled}</div>
          ) : (
            <>
              <input
                ref={fileInputRef}
                type="file"
                multiple
                className="hidden"
                onChange={(e) => {
                  if (e.target.files) enqueueUploads(e.target.files);
                  e.target.value = "";
                }}
              />
              <input
                ref={folderInputRef}
                type="file"
                multiple
                webkitdirectory=""
                className="hidden"
                onChange={(e) => {
                  if (e.target.files) enqueueUploads(e.target.files);
                  e.target.value = "";
                }}
              />
              <div
                className={`w-full py-7 px-4 rounded-2xl transition flex flex-col items-center gap-3 text-center ${
                  dragActive ? "md-dropzone-active" : "md-dropzone"
                }`}
              >
                <div className="w-12 h-12 rounded-2xl md-accent-pill flex items-center justify-center">
                  <UploadCloud className="w-6 h-6" />
                </div>
                <span className={`text-sm font-semibold ${fgPrimary}`}>
                  {dragActive ? copy.dropActive : copy.pickFiles}
                </span>
                <span className={`text-xs max-w-xs ${fgSecondary}`}>{copy.dropHint}</span>
                <div className="flex items-center gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    className="satin-cta px-4 py-2 rounded-xl text-xs font-semibold transition"
                  >
                    {copy.pickFiles}
                  </button>
                  <button
                    type="button"
                    onClick={() => folderInputRef.current?.click()}
                    className={`inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold glass-item ${fgPrimary}`}
                  >
                    <FolderUp className="w-3.5 h-3.5 md-accent-text" />
                    <span>{copy.pickFolder}</span>
                  </button>
                </div>
              </div>

              {uploads.length > 0 && (
                <div className="space-y-2.5">
                  {hasDoneUploads && (
                    <div className="flex justify-end">
                      <button
                        type="button"
                        onClick={clearDoneUploads}
                        className={`inline-flex items-center gap-1 text-[11px] font-medium px-2.5 py-1 rounded-lg glass-item ${fgSecondary}`}
                      >
                        <Trash2 className="w-3 h-3" />
                        <span>{copy.clearDone}</span>
                      </button>
                    </div>
                  )}
                  {uploads.map((u) => {
                    const pct =
                      u.totalSize === 0
                        ? u.status === "completed"
                          ? 100
                          : 0
                        : Math.min(100, (u.uploadedBytes / u.totalSize) * 100);

                    const statusLabel = (() => {
                      switch (u.status) {
                        case "queued":
                          return copy.queued;
                        case "uploading":
                          if (u.speedBps > 0) return `${formatBytes(u.speedBps)}/s`;
                          return u.resumed ? copy.resuming : copy.uploading;
                        case "completed":
                          return copy.completed;
                        case "failed":
                          return copy.failed;
                        case "cancelled":
                          return copy.cancelled;
                      }
                    })();

                    return (
                      <div key={u.localId} className="glass-item p-3.5 rounded-2xl space-y-2">
                        <div className="flex items-center justify-between gap-2">
                          <span className={`text-sm font-medium truncate ${fgPrimary}`}>
                            {u.relativePath || u.fileName}
                          </span>
                          <div className="flex items-center gap-1.5 shrink-0">
                            {(u.status === "uploading" || u.status === "queued") && (
                              <button
                                type="button"
                                onClick={() => cancelUpload(u.localId)}
                                className="text-xs font-medium px-2.5 py-0.5 rounded-lg md-danger-pill"
                              >
                                {copy.cancel}
                              </button>
                            )}
                            {(u.status === "failed" || u.status === "cancelled") && (
                              <button
                                type="button"
                                onClick={() => retryUpload(u)}
                                className="inline-flex items-center gap-1 text-xs font-medium px-2.5 py-0.5 rounded-lg md-accent-pill"
                              >
                                <RotateCcw className="w-3 h-3" />
                                <span>{copy.retry}</span>
                              </button>
                            )}
                          </div>
                        </div>
                        <div className="w-full h-1.5 rounded-full bg-slate-500/20 overflow-hidden">
                          <div
                            className={`h-full transition-all duration-200 ${
                              u.status === "completed"
                                ? "bg-emerald-500"
                                : u.status === "failed"
                                  ? "bg-rose-500"
                                  : u.status === "queued"
                                    ? "bg-slate-400/50"
                                    : "bg-gradient-to-r from-[#1E9E99] to-[#5B89C2]"
                            }`}
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                        <div className={`flex items-center justify-between text-[11px] tabular ${fgSecondary}`}>
                          <span>
                            {formatBytes(u.uploadedBytes)} / {formatBytes(u.totalSize)} ({pct.toFixed(1)}%)
                          </span>
                          <span
                            className={
                              u.status === "completed"
                                ? "md-ok-text font-semibold"
                                : u.status === "failed"
                                  ? "md-danger-text font-semibold"
                                  : undefined
                            }
                          >
                            {statusLabel}
                          </span>
                        </div>
                        {u.error && (
                          <p className="text-[11px] md-danger-text break-words">{u.error}</p>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </section>
      )}

      {/* Text Tab */}
      {tab === "text" && (
        <section className="glass-panel rounded-3xl p-4 space-y-4">
          <form onSubmit={handleSendText} className="space-y-2.5">
            <textarea
              rows={3}
              value={draftText}
              onChange={(e) => setDraftText(e.target.value)}
              placeholder={copy.textPlaceholder}
              className="glass-input w-full rounded-2xl focus:outline-none p-3.5 text-sm resize-none"
            />
            {textError && <p className="text-xs md-danger-text">{textError}</p>}
            <button
              type="submit"
              disabled={!draftText.trim()}
              className="satin-cta w-full py-2.5 rounded-xl font-semibold text-xs flex items-center justify-center gap-1.5 disabled:opacity-40 transition"
            >
              <Send className="w-3.5 h-3.5" />
              <span>{copy.sendText}</span>
            </button>
          </form>

          {texts.length === 0 ? (
            <p className={`py-6 text-center text-xs ${fgSecondary}`}>{copy.emptyText}</p>
          ) : (
            <div className="space-y-2">
              {texts.map((m) => {
                const isUrl = /^https?:\/\/\S+$/i.test(m.content.trim());
                return (
                  <div key={m.id} className="glass-item p-3.5 rounded-2xl space-y-2">
                    <div className={`flex items-center justify-between text-[11px] ${fgSecondary}`}>
                      <span className="font-semibold md-accent-text">{m.sender}</span>
                      <button
                        type="button"
                        onClick={() => copySnippet(m)}
                        className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-lg glass-item ${fgPrimary}`}
                      >
                        {copiedId === m.id ? (
                          <Check className="w-3 h-3 md-ok-text" />
                        ) : (
                          <Copy className="w-3 h-3" />
                        )}
                        <span>{copiedId === m.id ? copy.copied : copy.copy}</span>
                      </button>
                    </div>
                    {isUrl ? (
                      <a
                        href={m.content.trim()}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="text-sm font-medium md-accent-text underline break-all block"
                      >
                        {m.content}
                      </a>
                    ) : (
                      <p className={`text-sm whitespace-pre-wrap break-words ${fgPrimary}`}>{m.content}</p>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}

      <footer className={`pt-2 text-center text-[11px] ${fgSecondary}`}>
        Crafted by <span className="font-semibold md-accent-text">MinStudio</span> · Quốc Minh
      </footer>
    </div>
  );
}
