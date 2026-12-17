pub mod assets;
pub mod network;
pub mod server;
pub mod tunnel;
pub mod zip_stream;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use rand::Rng;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};
use tokio_util::sync::CancellationToken;

use crate::core::db::AppDatabase;
use crate::core::fs_utils::{scan_paths, to_long_path};
use crate::core::types::{AppSettings, TextDropItem, TunnelProgressInfo, WebShareSessionInfo};
use crate::error::{AppResult, MinDropError};
use crate::p2p::protocol::DEFAULT_CHUNK_SIZE;
use crate::p2p::P2pEventSink;
use crate::webshare::network::{generate_qr_svg, list_lan_interfaces, preferred_lan_ip};
use crate::webshare::server::{
    build_webshare_router, random_hex_16, ActiveWebSession, PortalTextMsg, SharedFileEntry,
    WebServerState, WebShareServerEvent,
};
use crate::webshare::tunnel::{RunningTunnel, TunnelManager};

pub struct WebShareConfig {
    pub paths: Vec<PathBuf>,
    pub mode: String, // "lan" | "wan"
    pub pin_required: bool,
    pub allow_upload: bool,
    pub burn_after_read: bool,
    pub ttl_minutes: Option<u32>,
    pub interface_ip: Option<String>,
}

struct TunnelState {
    running: Option<RunningTunnel>,
    status: String,
    error: Option<String>,
}

#[derive(Clone)]
pub struct WebShareManager {
    state: WebServerState,
    port: Arc<RwLock<u16>>,
    selected_ip: Arc<RwLock<String>>,
    tunnel_mgr: Arc<TunnelManager>,
    tunnel_state: Arc<RwLock<TunnelState>>,
    tunnel_cancel: Arc<RwLock<Option<CancellationToken>>>,
    op_lock: Arc<Mutex<()>>,
    event_rx_started: Arc<Mutex<Option<mpsc::UnboundedReceiver<WebShareServerEvent>>>>,
}

impl WebShareManager {
    pub fn new(
        app_data_dir: &Path,
        settings: Arc<RwLock<AppSettings>>,
        db: AppDatabase,
        sink: Arc<dyn P2pEventSink>,
    ) -> Self {
        let (ws_tx, _) = broadcast::channel(64);
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let state = WebServerState {
            session: Arc::new(RwLock::new(None)),
            settings,
            db,
            sink,
            ws_tx,
            event_tx,
        };
        Self {
            state,
            port: Arc::new(RwLock::new(0)),
            selected_ip: Arc::new(RwLock::new(preferred_lan_ip())),
            tunnel_mgr: Arc::new(TunnelManager::new(app_data_dir)),
            tunnel_state: Arc::new(RwLock::new(TunnelState {
                running: None,
                status: "idle".into(),
                error: None,
            })),
            tunnel_cancel: Arc::new(RwLock::new(None)),
            op_lock: Arc::new(Mutex::new(())),
            event_rx_started: Arc::new(Mutex::new(Some(event_rx))),
        }
    }

    async fn ensure_event_loop_running(&self) {
        let maybe_rx = self.event_rx_started.lock().await.take();
        if let Some(mut rx) = maybe_rx {
            let mgr = self.clone();
            tokio::spawn(async move {
                while let Some(ev) = rx.recv().await {
                    match ev {
                        WebShareServerEvent::StateChanged => {
                            let info = mgr.current_info().await;
                            mgr.state.sink.on_webshare_changed(info);
                        }
                        WebShareServerEvent::BurnSession(target_sid) => {
                            let matches_active = mgr
                                .state
                                .session
                                .read()
                                .await
                                .as_ref()
                                .is_some_and(|s| s.session_id == target_sid);
                            if matches_active {
                                let info = mgr.stop_session().await;
                                mgr.state.sink.on_webshare_changed(info);
                            }
                        }
                    }
                }
            });
        }
    }

    pub async fn ensure_server_running(&self) -> AppResult<u16> {
        self.ensure_event_loop_running().await;
        let existing = *self.port.read().await;
        if existing > 0 {
            return Ok(existing);
        }
        let listener = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
            .await
            .map_err(|e| MinDropError::WebShare(format!("Failed to bind web share port: {e}")))?;
        let port = listener.local_addr()?.port();
        *self.port.write().await = port;

        let router = build_webshare_router(self.state.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                tracing::error!("WebShare Axum server stopped: {e}");
            }
        });
        Ok(port)
    }

    async fn scan_shared_files(paths: Vec<PathBuf>) -> AppResult<Vec<SharedFileEntry>> {
        if paths.is_empty() {
            return Ok(vec![]);
        }
        let (scanned, _, _, _) =
            tokio::task::spawn_blocking(move || scan_paths(&paths, DEFAULT_CHUNK_SIZE))
                .await
                .map_err(|e| MinDropError::WebShare(format!("Scan failed: {e}")))??;
        Ok(scanned
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let name = Path::new(&f.relative_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&f.relative_path)
                    .to_string();
                SharedFileEntry {
                    index: i,
                    name,
                    relative_path: f.relative_path,
                    absolute_path: f.absolute_path,
                    size_bytes: f.size_bytes,
                }
            })
            .collect())
    }

    pub async fn start_session(&self, cfg: WebShareConfig) -> AppResult<WebShareSessionInfo> {
        let _op_guard = self.op_lock.lock().await;
        let lan_only = self.state.settings.read().await.lan_only;
        if cfg.mode == "wan" && lan_only {
            return Err(MinDropError::WebShare(
                "LAN-only mode is enabled; disable LAN Only to use 4G/5G Web Share.".into(),
            ));
        }

        let port = self.ensure_server_running().await?;
        let files = Self::scan_shared_files(cfg.paths).await?;

        if let Some(ip) = cfg.interface_ip {
            if !ip.trim().is_empty() {
                *self.selected_ip.write().await = ip;
            }
        }

        let token = random_hex_16();
        let pin_code = if cfg.pin_required {
            let num: u32 = rand::thread_rng().gen_range(1000..=9999);
            Some(format!("{num:04}"))
        } else {
            None
        };
        let expires_at_ms = cfg
            .ttl_minutes
            .filter(|m| *m > 0)
            .map(|m| Utc::now().timestamp_millis() + (m as i64) * 60_000);

        let session = ActiveWebSession {
            session_id: uuid::Uuid::new_v4().to_string(),
            token,
            mode: cfg.mode.clone(),
            pin_code,
            auth_cookies: HashSet::new(),
            pin_fail_times: vec![],
            allow_upload: cfg.allow_upload,
            burn_after_read: cfg.burn_after_read,
            downloaded_indices: HashSet::new(),
            expires_at_ms,
            files,
            texts: vec![],
            uploads: HashMap::new(),
            download_count: 0,
            upload_count: 0,
        };
        let prev_session = self.state.session.write().await.replace(session);
        if let Some(old) = prev_session {
            cleanup_abandoned_uploads(old);
        }

        // Manage Cloudflare Quick Tunnel for 4G/5G WAN mode
        if cfg.mode == "wan" {
            self.stop_tunnel_inner().await;
            let cancel = CancellationToken::new();
            *self.tunnel_cancel.write().await = Some(cancel.clone());

            let initial_status = if self.tunnel_mgr.find_binary().is_some() {
                "starting"
            } else {
                "downloading_binary"
            };
            {
                let mut ts = self.tunnel_state.write().await;
                ts.status = initial_status.into();
                ts.error = None;
            }
            self.state.sink.on_tunnel_status(TunnelProgressInfo {
                status: initial_status.into(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: if initial_status == "downloading_binary" {
                    Some(0.0)
                } else {
                    None
                },
                public_url: None,
                error: None,
            });

            let sink = self.state.sink.clone();
            let mgr_watch = self.clone();
            let on_exit: Box<dyn FnOnce(String) + Send + 'static> = Box::new(move |err_msg| {
                tokio::spawn(async move {
                    {
                        let mut ts = mgr_watch.tunnel_state.write().await;
                        ts.running = None;
                        ts.status = "error".into();
                        ts.error = Some(err_msg.clone());
                    }
                    mgr_watch.state.sink.on_tunnel_status(TunnelProgressInfo {
                        status: "error".into(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: None,
                        public_url: None,
                        error: Some(err_msg),
                    });
                    let info = mgr_watch.current_info().await;
                    mgr_watch.state.sink.on_webshare_changed(info);
                });
            });

            match self
                .tunnel_mgr
                .start_quick_tunnel_with_progress(
                    port,
                    cancel,
                    |stage, downloaded, total| {
                        let percent = total
                            .filter(|t| *t > 0)
                            .map(|t| (downloaded as f64 / t as f64 * 100.0).clamp(0.0, 100.0) as f32);
                        sink.on_tunnel_status(TunnelProgressInfo {
                            status: stage.into(),
                            downloaded_bytes: downloaded,
                            total_bytes: total,
                            percent,
                            public_url: None,
                            error: None,
                        });
                    },
                    Some(on_exit),
                )
                .await
            {
                Ok(running) => {
                    let public_url = running.public_url.clone();
                    let mut ts = self.tunnel_state.write().await;
                    ts.running = Some(running);
                    ts.status = "connected".into();
                    ts.error = None;
                    drop(ts);
                    self.state.sink.on_tunnel_status(TunnelProgressInfo {
                        status: "connected".into(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: Some(100.0),
                        public_url: Some(public_url),
                        error: None,
                    });
                }
                Err(e) => {
                    let err_str = e.to_string();
                    let mut ts = self.tunnel_state.write().await;
                    ts.running = None;
                    ts.status = "error".into();
                    ts.error = Some(err_str.clone());
                    drop(ts);
                    self.state.sink.on_tunnel_status(TunnelProgressInfo {
                        status: "error".into(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: None,
                        public_url: None,
                        error: Some(err_str),
                    });
                }
            }
        } else {
            self.stop_tunnel_inner().await;
        }

        let info = self.current_info().await;
        self.state.sink.on_webshare_changed(info.clone());
        Ok(info)
    }

    /// Updates the list of shared files inside the CURRENT active session without regenerating
    /// the token/QR or restarting the Quick Tunnel, and broadcasts WS `files_updated`.
    pub async fn update_shared_files(&self, paths: Vec<PathBuf>) -> AppResult<WebShareSessionInfo> {
        let _op_guard = self.op_lock.lock().await;
        let files = Self::scan_shared_files(paths).await?;
        {
            let mut guard = self.state.session.write().await;
            let Some(sess) = guard.as_mut() else {
                return Err(MinDropError::WebShare("No active Web Share session".into()));
            };
            if sess.is_expired() {
                return Err(MinDropError::WebShare("Web Share session has expired".into()));
            }
            sess.files = files;
            sess.downloaded_indices.clear();
        }
        let _ = self
            .state
            .ws_tx
            .send(serde_json::json!({ "type": "files_updated" }).to_string());
        let info = self.current_info().await;
        self.state.sink.on_webshare_changed(info.clone());
        Ok(info)
    }

    pub async fn stop_session(&self) -> WebShareSessionInfo {
        // Cancel any in-flight tunnel download/startup immediately before acquiring op_lock
        if let Some(tok) = self.tunnel_cancel.read().await.as_ref() {
            tok.cancel();
        }
        let _op_guard = self.op_lock.lock().await;
        let old = self.state.session.write().await.take();
        if let Some(sess) = old {
            cleanup_abandoned_uploads(sess);
        }
        self.stop_tunnel_inner().await;
        let info = self.current_info().await;
        self.state.sink.on_webshare_changed(info.clone());
        info
    }

    pub async fn stop_tunnel(&self) {
        if let Some(tok) = self.tunnel_cancel.read().await.as_ref() {
            tok.cancel();
        }
        self.stop_tunnel_inner().await;
    }

    async fn stop_tunnel_inner(&self) {
        if let Some(tok) = self.tunnel_cancel.write().await.take() {
            tok.cancel();
        }
        let prev = {
            let mut ts = self.tunnel_state.write().await;
            ts.status = "idle".into();
            ts.error = None;
            ts.running.take()
        };
        if let Some(t) = prev {
            t.stop().await;
        }
        self.state.sink.on_tunnel_status(TunnelProgressInfo::idle());
    }

    pub fn is_tunnel_binary_installed(&self) -> bool {
        self.tunnel_mgr.find_binary().is_some()
    }

    pub async fn push_text_to_portal(&self, content: String) -> AppResult<TextDropItem> {
        let device_name = self.state.settings.read().await.device_name.clone();
        let now = Utc::now().timestamp_millis();
        let id = uuid::Uuid::new_v4().to_string();
        let msg = PortalTextMsg {
            id: id.clone(),
            sender: device_name,
            content: content.clone(),
            timestamp_ms: now,
        };
        {
            let mut guard = self.state.session.write().await;
            let Some(sess) = guard.as_mut() else {
                return Err(MinDropError::WebShare("No active Web Share session".into()));
            };
            sess.texts.insert(0, msg.clone());
        }
        let record = TextDropItem {
            id,
            direction: "send".into(),
            peer_name: "Mobile Browser".into(),
            content,
            created_at: now,
            auto_copied: false,
        };
        let _ = self.state.db.insert_text_drop(&record);
        if let Ok(payload) = serde_json::to_string(&serde_json::json!({
            "type": "text",
            "payload": &msg
        })) {
            let _ = self.state.ws_tx.send(payload);
        }
        Ok(record)
    }

    pub async fn set_interface_ip(&self, ip: String) -> WebShareSessionInfo {
        *self.selected_ip.write().await = ip;
        let info = self.current_info().await;
        self.state.sink.on_webshare_changed(info.clone());
        info
    }

    pub async fn current_info(&self) -> WebShareSessionInfo {
        let interfaces = list_lan_interfaces();
        let selected_ip = self.selected_ip.read().await.clone();
        let port = *self.port.read().await;
        let ts = self.tunnel_state.read().await;
        let tunnel_status = ts.status.clone();
        let tunnel_error = ts.error.clone();
        let wan_base = ts.running.as_ref().map(|r| r.public_url.clone());
        drop(ts);

        let guard = self.state.session.read().await;
        if let Some(sess) = guard.as_ref() {
            if !sess.is_expired() {
                let lan_url = format!("http://{selected_ip}:{port}/s/{}", sess.token);
                let wan_url = wan_base.map(|b| format!("{b}/s/{}", sess.token));
                let active_url = if sess.mode == "wan" {
                    wan_url.clone().unwrap_or_else(|| lan_url.clone())
                } else {
                    lan_url.clone()
                };
                let qr_svg = generate_qr_svg(&active_url);

                return WebShareSessionInfo {
                    active: true,
                    session_id: sess.session_id.clone(),
                    mode: sess.mode.clone(),
                    lan_url,
                    wan_url,
                    active_url,
                    qr_svg,
                    pin_required: sess.pin_code.is_some(),
                    pin_code: sess.pin_code.clone(),
                    allow_upload: sess.allow_upload,
                    burn_after_read: sess.burn_after_read,
                    expires_at_ms: sess.expires_at_ms,
                    shared_files: sess.shared_files_dto(),
                    download_count: sess.download_count,
                    upload_count: sess.upload_count,
                    tunnel_status,
                    tunnel_error,
                    selected_interface: selected_ip,
                    available_interfaces: interfaces,
                };
            }
        }

        WebShareSessionInfo {
            active: false,
            session_id: String::new(),
            mode: "lan".into(),
            lan_url: String::new(),
            wan_url: None,
            active_url: String::new(),
            qr_svg: String::new(),
            pin_required: false,
            pin_code: None,
            allow_upload: true,
            burn_after_read: false,
            expires_at_ms: None,
            shared_files: vec![],
            download_count: 0,
            upload_count: 0,
            tunnel_status,
            tunnel_error,
            selected_interface: selected_ip,
            available_interfaces: interfaces,
        }
    }
}

fn cleanup_abandoned_uploads(sess: ActiveWebSession) {
    if sess.uploads.is_empty() {
        return;
    }
    let paths: Vec<(PathBuf, PathBuf)> = sess
        .uploads
        .into_values()
        .map(|u| (u.part_path, u.state_path))
        .collect();
    std::thread::spawn(move || {
        for (part, state) in paths {
            let _ = std::fs::remove_file(to_long_path(&part));
            let _ = std::fs::remove_file(to_long_path(&state));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::{IncomingOfferEvent, PeerInfo, TextDropItem, TransferProgress};
    use std::sync::Mutex as StdMutex;
    use tempfile::tempdir;

    struct CaptureSink {
        tunnel_events: Arc<StdMutex<Vec<TunnelProgressInfo>>>,
        webshare_events: Arc<StdMutex<Vec<WebShareSessionInfo>>>,
    }

    impl P2pEventSink for CaptureSink {
        fn on_peers_changed(&self, _peers: Vec<PeerInfo>) {}
        fn on_transfer_progress(&self, _progress: TransferProgress) {}
        fn on_incoming_offer(&self, _offer: IncomingOfferEvent) {}
        fn on_text_received(&self, _item: TextDropItem) {}
        fn on_tunnel_status(&self, progress: TunnelProgressInfo) {
            self.tunnel_events.lock().unwrap().push(progress);
        }
        fn on_webshare_changed(&self, info: WebShareSessionInfo) {
            self.webshare_events.lock().unwrap().push(info);
        }
    }

    #[tokio::test]
    async fn webshare_live_file_update_preserves_token_and_emits_ws() {
        let dir = tempdir().unwrap();
        let f1 = dir.path().join("first.txt");
        let f2 = dir.path().join("second.txt");
        std::fs::write(&f1, b"one").unwrap();
        std::fs::write(&f2, b"two").unwrap();

        let db = AppDatabase::open_in_memory().unwrap();
        let settings = Arc::new(RwLock::new(AppSettings::default_with(
            "TestPC".into(),
            dir.path().to_string_lossy().into_owned(),
        )));
        let t_events = Arc::new(StdMutex::new(Vec::new()));
        let w_events = Arc::new(StdMutex::new(Vec::new()));
        let sink: Arc<dyn P2pEventSink> = Arc::new(CaptureSink {
            tunnel_events: t_events.clone(),
            webshare_events: w_events.clone(),
        });

        let mgr = WebShareManager::new(dir.path(), settings, db, sink);
        let updated = mgr.set_interface_ip("192.168.1.42".into()).await;
        assert_eq!(updated.selected_interface, "192.168.1.42");

        let mut ws_rx = mgr.state.ws_tx.subscribe();
        let started = mgr
            .start_session(WebShareConfig {
                paths: vec![f1.clone()],
                mode: "lan".into(),
                pin_required: false,
                allow_upload: true,
                burn_after_read: false,
                ttl_minutes: None,
                interface_ip: None,
            })
            .await
            .unwrap();
        assert!(started.active);
        assert_eq!(started.shared_files.len(), 1);
        let original_url = started.active_url.clone();

        let live = mgr.update_shared_files(vec![f1, f2]).await.unwrap();
        assert_eq!(live.active_url, original_url, "Live update must keep exact same QR URL");
        assert_eq!(live.shared_files.len(), 2);
        let ws_msg = ws_rx.try_recv().unwrap();
        assert!(ws_msg.contains("files_updated"));

        mgr.stop_tunnel().await;
        let captured = t_events.lock().unwrap();
        assert_eq!(captured.last().map(|e| e.status.as_str()), Some("idle"));
    }
}
