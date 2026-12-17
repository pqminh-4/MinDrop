use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{DefaultBodyLimit, Path as AxumPath, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use bytes::Bytes;
use chrono::Utc;
use futures_util::Stream;
use rand::Rng;
use serde::{Deserialize, Serialize};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::{broadcast, mpsc, RwLock};
use tokio_util::io::ReaderStream;

use crate::core::db::AppDatabase;
use crate::core::fs_utils::{
    atomic_replace_file, available_disk_space, resolve_unique_dest, sanitize_relative_path,
    to_long_path,
};
use crate::core::resume::ResumeBitmap;
use crate::core::types::{
    AppSettings, TextDropItem, TransferHistoryRow, TransferProgress, WebShareSharedFile,
};
use crate::p2p::P2pEventSink;
use crate::webshare::assets::PortalAssets;
use crate::webshare::zip_stream::{stream_files_as_zip64, ZipEntrySpec};

const MAX_UPLOAD_CHUNK_BYTES: usize = 8 * 1024 * 1024; // 8 MiB safety cap per PUT

#[derive(Debug, Clone)]
pub enum WebShareServerEvent {
    StateChanged,
    BurnSession(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalTextMsg {
    pub id: String,
    pub sender: String,
    pub content: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone)]
pub struct SharedFileEntry {
    pub index: usize,
    pub name: String,
    pub relative_path: String,
    pub absolute_path: PathBuf,
    pub size_bytes: u64,
}

pub struct ActiveUpload {
    pub upload_id: String,
    pub file_name: String,
    pub final_path: PathBuf,
    pub part_path: PathBuf,
    pub state_path: PathBuf,
    pub total_size: u64,
    pub chunk_size: u32,
    pub bitmap: ResumeBitmap,
    pub started_at: Instant,
    pub started_ms: i64,
}

pub struct ActiveWebSession {
    pub session_id: String,
    pub token: String,
    pub mode: String, // "lan" | "wan"
    pub pin_code: Option<String>,
    pub auth_cookies: HashSet<String>,
    pub pin_fail_times: Vec<Instant>,
    pub allow_upload: bool,
    pub burn_after_read: bool,
    pub downloaded_indices: HashSet<usize>,
    pub expires_at_ms: Option<i64>,
    pub files: Vec<SharedFileEntry>,
    pub texts: Vec<PortalTextMsg>,
    pub uploads: HashMap<String, ActiveUpload>,
    pub download_count: u64,
    pub upload_count: u64,
}

impl ActiveWebSession {
    pub fn is_expired(&self) -> bool {
        if let Some(exp) = self.expires_at_ms {
            return Utc::now().timestamp_millis() > exp;
        }
        false
    }

    pub fn is_authenticated(&self, headers: &HeaderMap) -> bool {
        if self.pin_code.is_none() {
            return true;
        }
        if let Some(raw_cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for pair in raw_cookie.split(';') {
                let trimmed = pair.trim();
                if let Some(val) = trimmed.strip_prefix("md_auth=") {
                    if self.auth_cookies.contains(val) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn shared_files_dto(&self) -> Vec<WebShareSharedFile> {
        self.files
            .iter()
            .map(|f| WebShareSharedFile {
                index: f.index,
                name: f.name.clone(),
                relative_path: f.relative_path.clone(),
                size_bytes: f.size_bytes,
            })
            .collect()
    }
}

#[derive(Clone)]
pub struct WebServerState {
    pub session: Arc<RwLock<Option<ActiveWebSession>>>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub db: AppDatabase,
    pub sink: Arc<dyn P2pEventSink>,
    pub ws_tx: broadcast::Sender<String>,
    pub event_tx: mpsc::UnboundedSender<WebShareServerEvent>,
}

/// Stream wrapper that invokes `on_complete` ONLY when the underlying stream cleanly reaches EOF.
struct OnCompleteStream<S> {
    inner: S,
    on_complete: Option<Box<dyn FnOnce() + Send + 'static>>,
}

impl<S> OnCompleteStream<S> {
    fn new(inner: S, on_complete: Box<dyn FnOnce() + Send + 'static>) -> Self {
        Self {
            inner,
            on_complete: Some(on_complete),
        }
    }
}

impl<S: Stream + Unpin> Stream for OnCompleteStream<S> {
    type Item = S::Item;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_next(cx) {
            Poll::Ready(None) => {
                if let Some(cb) = this.on_complete.take() {
                    cb();
                }
                Poll::Ready(None)
            }
            other => other,
        }
    }
}

/// Formats an RFC 5987-compliant `Content-Disposition: attachment` header so Vietnamese /
/// non-ASCII filenames never trigger HTTP 500 `InvalidHeaderValue` errors.
pub fn content_disposition_attachment(filename: &str) -> String {
    let clean: String = filename.chars().filter(|c| !c.is_control()).collect();
    let ascii_fallback: String = clean
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | ';') {
                c
            } else if c == ' ' {
                ' '
            } else {
                '_'
            }
        })
        .collect();
    let ascii_trimmed = ascii_fallback.trim();
    let fallback = if ascii_trimmed.is_empty() {
        "download"
    } else {
        ascii_trimmed
    };
    let encoded = percent_encode_rfc5987(&clean);
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

fn percent_encode_rfc5987(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~');
        if safe {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

pub fn build_webshare_router(state: WebServerState) -> Router {
    Router::new()
        .route("/s/{token}", get(serve_portal_index))
        .route("/portal/{*path}", get(serve_portal_asset))
        .route("/api/s/{token}/info", get(api_session_info))
        .route("/api/s/{token}/auth", post(api_auth_pin))
        .route("/api/s/{token}/download/{index}", get(api_download_file))
        .route("/api/s/{token}/download-zip", get(api_download_zip))
        .route("/api/s/{token}/upload/init", post(api_upload_init))
        .route(
            "/api/s/{token}/upload/{upload_id}/chunk/{chunk_index}",
            put(api_upload_chunk).layer(DefaultBodyLimit::max(MAX_UPLOAD_CHUNK_BYTES)),
        )
        .route(
            "/api/s/{token}/upload/{upload_id}/complete",
            post(api_upload_complete),
        )
        .route(
            "/api/s/{token}/upload/{upload_id}",
            delete(api_upload_cancel),
        )
        .route("/api/s/{token}/text", post(api_post_text))
        .route("/api/s/{token}/ws", get(api_ws_handler))
        .with_state(state)
}

async fn serve_portal_index(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
) -> Response {
    let guard = state.session.read().await;
    let valid = guard
        .as_ref()
        .map(|s| s.token == token && !s.is_expired())
        .unwrap_or(false);
    drop(guard);

    if !valid {
        return (StatusCode::GONE, Html("<h1>MinDrop session expired</h1>")).into_response();
    }

    match PortalAssets::get("index.html") {
        Some(file) => {
            let html = String::from_utf8_lossy(file.data.as_ref()).to_string();
            Html(html).into_response()
        }
        None => (StatusCode::INTERNAL_SERVER_ERROR, "Portal bundle missing").into_response(),
    }
}

async fn serve_portal_asset(AxumPath(path): AxumPath<String>) -> Response {
    let clean = path.trim_start_matches('/');
    match PortalAssets::get(clean) {
        Some(content) => {
            let mime = mime_guess::from_path(clean).first_or_octet_stream();
            (
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                content.data.into_owned(),
            )
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionInfoResponse {
    device_name: String,
    pin_required: bool,
    authenticated: bool,
    allow_upload: bool,
    burn_after_read: bool,
    mode: String,
    files: Vec<WebShareSharedFile>,
    texts: Vec<PortalTextMsg>,
}

async fn api_session_info(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let guard = state.session.read().await;
    let Some(sess) = guard.as_ref() else {
        return StatusCode::GONE.into_response();
    };
    if sess.token != token || sess.is_expired() {
        return StatusCode::GONE.into_response();
    }

    let authed = sess.is_authenticated(&headers);
    let device_name = state.settings.read().await.device_name.clone();

    let payload = SessionInfoResponse {
        device_name,
        pin_required: sess.pin_code.is_some(),
        authenticated: authed,
        allow_upload: sess.allow_upload,
        burn_after_read: sess.burn_after_read,
        mode: sess.mode.clone(),
        files: if authed {
            sess.shared_files_dto()
        } else {
            vec![]
        },
        texts: if authed {
            sess.texts.clone()
        } else {
            vec![]
        },
    };
    Json(payload).into_response()
}

#[derive(Deserialize)]
struct AuthReq {
    pin: String,
}

async fn api_auth_pin(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    Json(req): Json<AuthReq>,
) -> Response {
    let mut guard = state.session.write().await;
    let Some(sess) = guard.as_mut() else {
        return StatusCode::GONE.into_response();
    };
    if sess.token != token || sess.is_expired() {
        return StatusCode::GONE.into_response();
    }

    // Rate limit brute-force PIN attempts (max 5 failures per 60s)
    let now = Instant::now();
    sess.pin_fail_times
        .retain(|t| now.duration_since(*t) < Duration::from_secs(60));
    if sess.pin_fail_times.len() >= 5 {
        return (StatusCode::TOO_MANY_REQUESTS, "Too many PIN attempts").into_response();
    }

    let ok = sess
        .pin_code
        .as_deref()
        .map(|expected| expected == req.pin.trim())
        .unwrap_or(true);
    if !ok {
        sess.pin_fail_times.push(now);
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let cookie_val = random_hex_16();
    sess.auth_cookies.insert(cookie_val.clone());
    let is_wan = sess.mode == "wan";

    let mut resp = StatusCode::OK.into_response();
    let cookie = if is_wan {
        format!("md_auth={cookie_val}; HttpOnly; SameSite=Lax; Path=/; Secure")
    } else {
        format!("md_auth={cookie_val}; HttpOnly; SameSite=Lax; Path=/")
    };
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

async fn api_download_file(
    State(state): State<WebServerState>,
    AxumPath((token, index)): AxumPath<(String, usize)>,
    headers: HeaderMap,
) -> Response {
    let (entry, session_id, burn_after_read) = {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Some(entry) = sess.files.iter().find(|f| f.index == index).cloned() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        sess.download_count += 1;
        (entry, sess.session_id.clone(), sess.burn_after_read)
    };

    let _ = state.event_tx.send(WebShareServerEvent::StateChanged);

    let Ok(mut file) = File::open(to_long_path(&entry.absolute_path)).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file_size = entry.size_bytes;
    let mime = mime_guess::from_path(&entry.name)
        .first_or_octet_stream()
        .to_string();
    let disp = content_disposition_attachment(&entry.name);

    let make_burn_hook = |should_burn: bool| -> Option<Box<dyn FnOnce() + Send + 'static>> {
        if !should_burn {
            return None;
        }
        let state_clone = state.clone();
        let sid = session_id.clone();
        Some(Box::new(move || {
            tokio::spawn(async move {
                let all_done = {
                    let mut guard = state_clone.session.write().await;
                    if let Some(sess) = guard.as_mut() {
                        if sess.session_id == sid {
                            sess.downloaded_indices.insert(index);
                            sess.downloaded_indices.len() >= sess.files.len()
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if all_done {
                    let _ = state_clone
                        .event_tx
                        .send(WebShareServerEvent::BurnSession(sid));
                }
            });
        }))
    };

    // Parse HTTP Range header for native multi-GB mobile browser streaming & resume
    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_byte_range(range_hdr, file_size) {
            let length = end - start + 1;
            if file.seek(SeekFrom::Start(start)).await.is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            let limited = file.take(length);
            let reader_stream = ReaderStream::with_capacity(limited, 256 * 1024);
            let body = if let Some(hook) = make_burn_hook(burn_after_read && end + 1 >= file_size) {
                Body::from_stream(OnCompleteStream::new(reader_stream, hook))
            } else {
                Body::from_stream(reader_stream)
            };

            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, mime)
                .header(header::CONTENT_DISPOSITION, disp)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, length.to_string())
                .header(
                    header::CONTENT_RANGE,
                    format!("bytes {start}-{end}/{file_size}"),
                )
                .body(body)
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        } else {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{file_size}"))
                .body(Body::empty())
                .unwrap();
        }
    }

    let reader_stream = ReaderStream::with_capacity(file, 256 * 1024);
    let body = if let Some(hook) = make_burn_hook(burn_after_read) {
        Body::from_stream(OnCompleteStream::new(reader_stream, hook))
    } else {
        Body::from_stream(reader_stream)
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_DISPOSITION, disp)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, file_size.to_string())
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn api_download_zip(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let (specs, session_id, burn_after_read) = {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        sess.download_count += 1;
        let specs = sess
            .files
            .iter()
            .map(|f| ZipEntrySpec {
                name: f.relative_path.clone(),
                path: f.absolute_path.clone(),
                size: f.size_bytes,
            })
            .collect::<Vec<_>>();
        (specs, sess.session_id.clone(), sess.burn_after_read)
    };

    if specs.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }

    let _ = state.event_tx.send(WebShareServerEvent::StateChanged);

    let on_complete: Option<Box<dyn FnOnce() + Send + 'static>> = if burn_after_read {
        let tx = state.event_tx.clone();
        Some(Box::new(move || {
            let _ = tx.send(WebShareServerEvent::BurnSession(session_id));
        }))
    } else {
        None
    };

    let stream = stream_files_as_zip64(specs, on_complete);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"MinDrop-Files.zip\"",
        )
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

struct PreparedUpload {
    upload_id: String,
    final_path: PathBuf,
    part_path: PathBuf,
    state_path: PathBuf,
    bitmap: ResumeBitmap,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadInitReq {
    file_name: String,
    #[serde(default)]
    relative_path: Option<String>,
    total_size: u64,
    chunk_size: u32,
    #[allow(dead_code)]
    total_chunks: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UploadInitResp {
    upload_id: String,
    received_chunks: Vec<u64>,
}

async fn api_upload_init(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UploadInitReq>,
) -> Response {
    let raw_rel = req
        .relative_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&req.file_name);
    let Ok(rel) = sanitize_relative_path(raw_rel) else {
        return (StatusCode::BAD_REQUEST, "Invalid file name").into_response();
    };
    let chunk_size = req.chunk_size.clamp(64 * 1024, 4 * 1024 * 1024);

    // 1. Validate session & check if an existing in-progress upload in this session matches (real Resume!)
    {
        let guard = state.session.read().await;
        let Some(sess) = guard.as_ref() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if !sess.allow_upload {
            return StatusCode::FORBIDDEN.into_response();
        }
        if let Some(existing) = sess.uploads.values().find(|u| {
            u.file_name == raw_rel && u.total_size == req.total_size && u.chunk_size == chunk_size
        }) {
            return Json(UploadInitResp {
                upload_id: existing.upload_id.clone(),
                received_chunks: existing.bitmap.completed_chunk_indices(),
            })
            .into_response();
        }
    }

    // 2. Perform all filesystem preparation & disk space verification off the async lock!
    let download_dir = PathBuf::from(state.settings.read().await.download_dir.clone());
    let total_size = req.total_size;
    let rel_clone = rel.clone();

    let prep_res = tokio::task::spawn_blocking(
        move || -> Result<PreparedUpload, (StatusCode, String)> {
            fs::create_dir_all(&download_dir)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            let candidate_final = download_dir.join(&rel_clone);
            if let Some(parent) = candidate_final.parent() {
                fs::create_dir_all(to_long_path(parent))
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            }

            // Check if a matching partial resume already exists on disk (e.g. after browser refresh)
            let state_check = ResumeBitmap::state_path(&candidate_final);
            let part_check = ResumeBitmap::part_path(&candidate_final);
            let can_resume_disk = state_check.exists()
                && part_check.exists()
                && ResumeBitmap::load(&state_check)
                    .map(|b| b.file_size == total_size && b.chunk_size == chunk_size)
                    .unwrap_or(false);

            let final_path = if can_resume_disk {
                candidate_final
            } else {
                resolve_unique_dest(&candidate_final)
            };
            let part_path = ResumeBitmap::part_path(&final_path);
            let state_path = ResumeBitmap::state_path(&final_path);

            let (upload_id, bitmap) = if can_resume_disk {
                let bmp = ResumeBitmap::load(&state_path)
                    .unwrap_or_else(|_| ResumeBitmap::new(uuid::Uuid::new_v4().to_string(), total_size, chunk_size));
                (bmp.transfer_id.clone(), bmp)
            } else {
                if let Some(avail) = available_disk_space(&download_dir) {
                    if total_size > avail {
                        return Err((
                            StatusCode::INSUFFICIENT_STORAGE,
                            format!(
                                "Insufficient disk space: required {total_size} bytes, available {avail} bytes"
                            ),
                        ));
                    }
                }
                let id = uuid::Uuid::new_v4().to_string();
                let bmp = ResumeBitmap::new(id.clone(), total_size, chunk_size);
                (id, bmp)
            };

            let f = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(to_long_path(&part_path))
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            f.set_len(total_size)
                .map_err(|e| (StatusCode::INSUFFICIENT_STORAGE, e.to_string()))?;
            bitmap
                .save_atomic(&state_path)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            Ok(PreparedUpload {
                upload_id,
                final_path,
                part_path,
                state_path,
                bitmap,
            })
        },
    )
    .await;

    let PreparedUpload {
        upload_id,
        final_path,
        part_path,
        state_path,
        bitmap,
    } = match prep_res {
        Ok(Ok(prep)) => prep,
        Ok(Err((code, msg))) => return (code, msg).into_response(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };

    let received_chunks = bitmap.completed_chunk_indices();

    // 3. Re-acquire session lock briefly to register the active upload
    let mut guard = state.session.write().await;
    let Some(sess) = guard.as_mut() else {
        return StatusCode::GONE.into_response();
    };
    if sess.token != token || sess.is_expired() {
        return StatusCode::GONE.into_response();
    }
    if !sess.allow_upload {
        return StatusCode::FORBIDDEN.into_response();
    }

    sess.uploads.insert(
        upload_id.clone(),
        ActiveUpload {
            upload_id: upload_id.clone(),
            file_name: raw_rel.to_string(),
            final_path,
            part_path,
            state_path,
            total_size,
            chunk_size,
            bitmap,
            started_at: Instant::now(),
            started_ms: Utc::now().timestamp_millis(),
        },
    );

    Json(UploadInitResp {
        upload_id,
        received_chunks,
    })
    .into_response()
}

async fn api_upload_chunk(
    State(state): State<WebServerState>,
    AxumPath((token, upload_id, chunk_index)): AxumPath<(String, String, u64)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Verify optional CRC32 integrity header
    if let Some(expected_crc) = headers
        .get("x-chunk-crc32")
        .and_then(|v| v.to_str().ok())
    {
        let actual_crc = format!("{:08x}", crc32fast::hash(&body));
        if !actual_crc.eq_ignore_ascii_case(expected_crc.trim()) {
            return (StatusCode::BAD_REQUEST, "Chunk CRC32 mismatch").into_response();
        }
    }

    let (part_path, offset, total_size, file_name, transport, prog_snapshot) = {
        let guard = state.session.read().await;
        let Some(sess) = guard.as_ref() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if !sess.allow_upload {
            return StatusCode::FORBIDDEN.into_response();
        }
        let Some(up) = sess.uploads.get(&upload_id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if chunk_index >= up.bitmap.total_chunks {
            return (StatusCode::BAD_REQUEST, "Chunk index out of range").into_response();
        }
        let expected_len = up.bitmap.chunk_len(chunk_index) as usize;
        if expected_len == 0 || body.len() != expected_len {
            return (
                StatusCode::BAD_REQUEST,
                format!(
                    "Invalid chunk length (got {}, expected {expected_len})",
                    body.len()
                ),
            )
                .into_response();
        }
        let Some(offset) = chunk_index.checked_mul(up.chunk_size as u64) else {
            return (StatusCode::BAD_REQUEST, "Chunk offset overflow").into_response();
        };
        if offset
            .checked_add(body.len() as u64)
            .is_none_or(|end| end > up.total_size)
        {
            return (StatusCode::BAD_REQUEST, "Chunk out of bounds").into_response();
        }
        let transport = if sess.mode == "wan" {
            "web_wan".to_string()
        } else {
            "web_lan".to_string()
        };
        (
            up.part_path.clone(),
            offset,
            up.total_size,
            up.file_name.clone(),
            transport,
            (up.started_at, up.bitmap.total_chunks),
        )
    };

    // Write chunk to disk off the async runtime
    let write_res = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .open(to_long_path(&part_path))?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(&body)?;
        Ok(())
    })
    .await;

    if !matches!(write_res, Ok(Ok(()))) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let (done_bytes, done_chunks, save_dir, maybe_state_save) = {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        let Some(up) = sess.uploads.get_mut(&upload_id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        up.bitmap.mark_chunk_done(chunk_index);
        let save_snap = if chunk_index.is_multiple_of(4) || up.bitmap.is_complete() {
            Some((up.bitmap.clone(), up.state_path.clone()))
        } else {
            None
        };
        (
            up.bitmap.completed_bytes(),
            up.bitmap.completed_chunks(),
            up.final_path
                .parent()
                .map(|p| p.to_string_lossy().to_string()),
            save_snap,
        )
    };

    if let Some((bmp, sp)) = maybe_state_save {
        let _ = tokio::task::spawn_blocking(move || bmp.save_atomic(&sp)).await;
    }

    let elapsed = prog_snapshot.0.elapsed().as_secs_f64().max(0.05);
    let speed = (done_bytes as f64 / elapsed) as u64;
    let eta = total_size
        .saturating_sub(done_bytes)
        .checked_div(speed)
        .unwrap_or(0);

    state.sink.on_transfer_progress(TransferProgress {
        id: upload_id,
        direction: "receive".into(),
        transport,
        peer_name: "Mobile Browser".into(),
        peer_id: None,
        status: "active".into(),
        total_bytes: total_size,
        transferred_bytes: done_bytes,
        speed_bps: speed,
        eta_seconds: eta,
        current_file: file_name,
        file_count: 1,
        completed_files: 0,
        verified_chunks: done_chunks,
        total_chunks: prog_snapshot.1,
        save_path: save_dir,
        error: None,
    });

    StatusCode::OK.into_response()
}

async fn api_upload_complete(
    State(state): State<WebServerState>,
    AxumPath((token, upload_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let (up, transport) = {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Some(up) = sess.uploads.remove(&upload_id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if !up.bitmap.is_complete() {
            sess.uploads.insert(upload_id, up);
            return (StatusCode::CONFLICT, "Upload incomplete: missing chunks").into_response();
        }
        sess.upload_count += 1;
        let transport = if sess.mode == "wan" {
            "web_wan".to_string()
        } else {
            "web_lan".to_string()
        };
        (up, transport)
    };

    let part_path = up.part_path.clone();
    let final_path = up.final_path.clone();
    let state_path = up.state_path.clone();
    let rename_res = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        atomic_replace_file(&part_path, &final_path)?;
        let _ = fs::remove_file(to_long_path(&state_path));
        Ok(())
    })
    .await;

    if !matches!(rename_res, Ok(Ok(()))) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let elapsed = up.started_at.elapsed().as_secs_f64().max(0.05);
    let avg_speed = (up.total_size as f64 / elapsed) as u64;
    let save_dir = up
        .final_path
        .parent()
        .map(|p| p.to_string_lossy().to_string());

    state.sink.on_transfer_progress(TransferProgress {
        id: up.upload_id.clone(),
        direction: "receive".into(),
        transport: transport.clone(),
        peer_name: "Mobile Browser".into(),
        peer_id: None,
        status: "completed".into(),
        total_bytes: up.total_size,
        transferred_bytes: up.total_size,
        speed_bps: avg_speed,
        eta_seconds: 0,
        current_file: up.file_name.clone(),
        file_count: 1,
        completed_files: 1,
        verified_chunks: up.bitmap.total_chunks,
        total_chunks: up.bitmap.total_chunks,
        save_path: save_dir.clone(),
        error: None,
    });

    let _ = state.db.insert_history(&TransferHistoryRow {
        id: up.upload_id,
        direction: "receive".into(),
        transport,
        peer_name: "Mobile Browser".into(),
        peer_id: None,
        item_count: 1,
        total_bytes: up.total_size as i64,
        avg_speed_bps: avg_speed as i64,
        status: "completed".into(),
        save_path: save_dir,
        summary: up.file_name,
        started_at: up.started_ms,
        finished_at: Some(Utc::now().timestamp_millis()),
    });

    let _ = state.event_tx.send(WebShareServerEvent::StateChanged);

    StatusCode::OK.into_response()
}

async fn api_upload_cancel(
    State(state): State<WebServerState>,
    AxumPath((token, upload_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let removed = {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        sess.uploads.remove(&upload_id)
    };
    if let Some(up) = removed {
        let _ = tokio::task::spawn_blocking(move || {
            let _ = fs::remove_file(to_long_path(&up.part_path));
            let _ = fs::remove_file(to_long_path(&up.state_path));
        })
        .await;
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

#[derive(Deserialize)]
struct PostTextReq {
    content: String,
}

async fn api_post_text(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<PostTextReq>,
) -> Response {
    let content = req.content.trim().to_string();
    if content.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let msg = PortalTextMsg {
        id: uuid::Uuid::new_v4().to_string(),
        sender: "Mobile Browser".into(),
        content: content.clone(),
        timestamp_ms: Utc::now().timestamp_millis(),
    };

    {
        let mut guard = state.session.write().await;
        let Some(sess) = guard.as_mut() else {
            return StatusCode::GONE.into_response();
        };
        if sess.token != token || sess.is_expired() {
            return StatusCode::GONE.into_response();
        }
        if !sess.is_authenticated(&headers) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        sess.texts.insert(0, msg.clone());
    }

    let drop_record = TextDropItem {
        id: msg.id.clone(),
        direction: "receive".into(),
        peer_name: "Mobile Browser".into(),
        content,
        created_at: msg.timestamp_ms,
        auto_copied: false,
    };
    let _ = state.db.insert_text_drop(&drop_record);
    state.sink.on_text_received(drop_record);

    if let Ok(ws_payload) = serde_json::to_string(&serde_json::json!({
        "type": "text",
        "payload": &msg
    })) {
        let _ = state.ws_tx.send(ws_payload);
    }

    Json(msg).into_response()
}

async fn api_ws_handler(
    State(state): State<WebServerState>,
    AxumPath(token): AxumPath<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let ok = {
        let guard = state.session.read().await;
        guard
            .as_ref()
            .map(|s| s.token == token && !s.is_expired() && s.is_authenticated(&headers))
            .unwrap_or(false)
    };
    if !ok {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let rx = state.ws_tx.subscribe();
    ws.on_upgrade(move |socket| handle_ws(socket, rx))
}

async fn handle_ws(mut socket: WebSocket, mut rx: broadcast::Receiver<String>) {
    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(txt) => {
                        if socket.send(Message::Text(txt.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

fn parse_byte_range(header_val: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header_val.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;

    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }

    let start: u64 = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

pub fn random_hex_16() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill(&mut bytes);
    hex::encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::p2p::NoopEventSink;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tempfile::tempdir;
    use tower::ServiceExt;

    fn make_test_app(
        share_files: Vec<SharedFileEntry>,
        recv_dir: PathBuf,
        pin: Option<&str>,
        burn: bool,
    ) -> (
        Router,
        String,
        mpsc::UnboundedReceiver<WebShareServerEvent>,
    ) {
        let db = AppDatabase::open_in_memory().unwrap();
        let settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Test-PC".into(),
            recv_dir.to_string_lossy().to_string(),
        )));
        let (ws_tx, _) = broadcast::channel(32);
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        let token = "testtoken123456".to_string();
        let sess = ActiveWebSession {
            session_id: "s1".into(),
            token: token.clone(),
            mode: "lan".into(),
            pin_code: pin.map(|s| s.to_string()),
            auth_cookies: HashSet::new(),
            pin_fail_times: vec![],
            allow_upload: true,
            burn_after_read: burn,
            downloaded_indices: HashSet::new(),
            expires_at_ms: None,
            files: share_files,
            texts: vec![],
            uploads: HashMap::new(),
            download_count: 0,
            upload_count: 0,
        };

        let state = WebServerState {
            session: Arc::new(RwLock::new(Some(sess))),
            settings,
            db,
            sink: Arc::new(NoopEventSink),
            ws_tx,
            event_tx,
        };
        (build_webshare_router(state), token, event_rx)
    }

    #[tokio::test]
    async fn test_webshare_pin_range_download_vietnamese_filename_zip_and_resumable_upload() {
        let share_dir = tempdir().unwrap();
        let recv_dir = tempdir().unwrap();

        let f1 = share_dir.path().join("Báo cáo quý 4 (Chính thức).bin");
        let f1_bytes: Vec<u8> = (0..500_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&f1, &f1_bytes).unwrap();

        let (app, token, _ev_rx) = make_test_app(
            vec![SharedFileEntry {
                index: 0,
                name: "Báo cáo quý 4 (Chính thức).bin".into(),
                relative_path: "Báo cáo quý 4 (Chính thức).bin".into(),
                absolute_path: f1,
                size_bytes: f1_bytes.len() as u64,
            }],
            recv_dir.path().to_path_buf(),
            Some("4242"),
            false,
        );

        // 1. Wrong PIN rejected
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/s/{token}/auth"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"pin":"0000"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 2. Correct PIN returns auth cookie
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/s/{token}/auth"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"pin":"4242"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // 3. Vietnamese filename full download MUST return 200 OK with RFC 5987 Content-Disposition!
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/s/{token}/download/0"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let disp = res
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(disp.contains("filename*=UTF-8''"));

        // 4. Range 206 Partial Content Download
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/s/{token}/download/0"))
                    .header(header::COOKIE, &cookie)
                    .header(header::RANGE, "bytes=100-199")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        let slice = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(slice.as_ref(), &f1_bytes[100..200]);

        // 5. ZIP64 Streaming Download
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/s/{token}/download-zip"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let zip_bytes = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&zip_bytes[0..4], b"PK\x03\x04");

        // 6. Chunked Upload + Overflow/Zero-Byte Rejection + Real Resume
        let up_payload: Vec<u8> = (0..180_000u32).map(|i| ((i * 7) % 256) as u8).collect();
        let chunk_size = 64 * 1024;
        let init_body = format!(
            r#"{{"fileName":"iphone_4k.mov","totalSize":{},"chunkSize":{},"totalChunks":3}}"#,
            up_payload.len(),
            chunk_size
        );
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/s/{token}/upload/init"))
                    .header(header::COOKIE, &cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(init_body.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let init_json: serde_json::Value =
            serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let upload_id = init_json["uploadId"].as_str().unwrap().to_string();

        // Reject overflow chunk_index & 0-byte chunk!
        let bad_ovf = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/s/{token}/upload/{upload_id}/chunk/{}", u64::MAX))
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(vec![1u8; 10]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_ovf.status(), StatusCode::BAD_REQUEST);

        let bad_zero = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/s/{token}/upload/{upload_id}/chunk/0"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_zero.status(), StatusCode::BAD_REQUEST);

        // Upload chunk 0 only, then call upload/init again to prove Resume returns [0]!
        let c0 = &up_payload[..chunk_size];
        let crc0 = format!("{:08x}", crc32fast::hash(c0));
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/s/{token}/upload/{upload_id}/chunk/0"))
                    .header(header::COOKIE, &cookie)
                    .header("x-chunk-crc32", crc0)
                    .body(Body::from(c0.to_vec()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let res_resume = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/s/{token}/upload/init"))
                    .header(header::COOKIE, &cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(init_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        let resume_json: serde_json::Value =
            serde_json::from_slice(&res_resume.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(resume_json["uploadId"].as_str().unwrap(), upload_id);
        assert_eq!(resume_json["receivedChunks"], serde_json::json!([0]));

        // Upload remaining chunks 1 & 2
        for idx in 1..3 {
            let start = idx * chunk_size;
            let end = up_payload.len().min(start + chunk_size);
            let chunk = &up_payload[start..end];
            let crc = format!("{:08x}", crc32fast::hash(chunk));
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri(format!("/api/s/{token}/upload/{upload_id}/chunk/{idx}"))
                        .header(header::COOKIE, &cookie)
                        .header("x-chunk-crc32", crc)
                        .body(Body::from(chunk.to_vec()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
        }

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/s/{token}/upload/{upload_id}/complete"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(fs::read(recv_dir.path().join("iphone_4k.mov")).unwrap(), up_payload);
    }

    #[tokio::test]
    async fn test_burn_after_read_fires_only_after_stream_eof() {
        let share_dir = tempdir().unwrap();
        let recv_dir = tempdir().unwrap();
        let f1 = share_dir.path().join("secret.txt");
        fs::write(&f1, b"top secret payload").unwrap();

        let (app, token, mut ev_rx) = make_test_app(
            vec![SharedFileEntry {
                index: 0,
                name: "secret.txt".into(),
                relative_path: "secret.txt".into(),
                absolute_path: f1,
                size_bytes: 18,
            }],
            recv_dir.path().to_path_buf(),
            None,
            true,
        );

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/s/{token}/download/0"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.as_ref(), b"top secret payload");

        // Expect StateChanged followed by BurnSession("s1") after stream finished
        let mut saw_burn = false;
        for _ in 0..4 {
            if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(1), ev_rx.recv()).await {
                if matches!(ev, WebShareServerEvent::BurnSession(ref id) if id == "s1") {
                    saw_burn = true;
                    break;
                }
            }
        }
        assert!(saw_burn, "BurnSession event must fire after stream EOF");
    }
}
