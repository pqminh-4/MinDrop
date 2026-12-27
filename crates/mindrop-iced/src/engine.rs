//! FFI-free in-process Rust bridge between `mindrop-core` and `mindrop-iced`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use mindrop_core::core::db::AppDatabase;
use mindrop_core::core::fs_utils::{default_download_dir, scan_paths};
use mindrop_core::core::identity::{default_device_name, DeviceIdentity};
use mindrop_core::core::types::{
    AppSettings, IncomingOfferEvent, LocalIdentityInfo, PeerInfo, ReleaseAssetInfo, StagedItem,
    TextDropItem, TransferHistoryRow, TransferProgress, TrustedDevice, TunnelProgressInfo,
    UpdateCheckResult, UpdateDownloadProgress, WebShareSessionInfo,
};
use mindrop_core::core::updater::{
    check_for_update, download_and_verify_installer, spawn_silent_update,
};
use mindrop_core::p2p::protocol::DEFAULT_CHUNK_SIZE;
use mindrop_core::p2p::{P2pEventSink, P2pManager};
use mindrop_core::webshare::network::generate_qr_svg;
use mindrop_core::webshare::{WebShareConfig, WebShareManager};
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct EngineReadyPayload {
    pub local_info: LocalIdentityInfo,
    pub settings: AppSettings,
    pub peers: Vec<PeerInfo>,
    pub history: Vec<TransferHistoryRow>,
    pub text_drops: Vec<TextDropItem>,
    pub trusted: Vec<TrustedDevice>,
    pub webshare: WebShareSessionInfo,
    pub tunnel_binary_installed: bool,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Ready(Box<EngineReadyPayload>),
    BootError(String),
    PeersChanged(Vec<PeerInfo>),
    TransferProgress(Box<TransferProgress>),
    IncomingOffer(Box<IncomingOfferEvent>),
    TextReceived(TextDropItem),
    TunnelProgress(TunnelProgressInfo),
    WebShareChanged(Box<WebShareSessionInfo>),
    UpdateProgress(UpdateDownloadProgress),
}

struct IcedEventSink {
    tx: mpsc::UnboundedSender<EngineEvent>,
}

impl P2pEventSink for IcedEventSink {
    fn on_peers_changed(&self, peers: Vec<PeerInfo>) {
        let _ = self.tx.send(EngineEvent::PeersChanged(peers));
    }

    fn on_transfer_progress(&self, progress: TransferProgress) {
        let _ = self
            .tx
            .send(EngineEvent::TransferProgress(Box::new(progress)));
    }

    fn on_incoming_offer(&self, offer: IncomingOfferEvent) {
        let _ = self.tx.send(EngineEvent::IncomingOffer(Box::new(offer)));
    }

    fn on_text_received(&self, item: TextDropItem) {
        let _ = self.tx.send(EngineEvent::TextReceived(item));
    }

    fn on_tunnel_status(&self, progress: TunnelProgressInfo) {
        let _ = self.tx.send(EngineEvent::TunnelProgress(progress));
    }

    fn on_webshare_changed(&self, info: WebShareSessionInfo) {
        let _ = self
            .tx
            .send(EngineEvent::WebShareChanged(Box::new(info)));
    }
}

static EVENT_RX: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<EngineEvent>>>> = OnceLock::new();

pub fn take_event_receiver() -> Option<mpsc::UnboundedReceiver<EngineEvent>> {
    EVENT_RX.get().and_then(|m| m.lock().ok()?.take())
}

#[derive(Clone)]
pub struct MinDropHandle {
    pub db: AppDatabase,
    pub settings: Arc<RwLock<AppSettings>>,
    pub p2p: Arc<P2pManager>,
    pub webshare: Arc<WebShareManager>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
    update_cancel: Arc<RwLock<Option<CancellationToken>>>,
}

impl MinDropHandle {
    /// Initializes the real `mindrop-core` database, Ed25519 identity, Iroh P2P node,
    /// and Axum Web Share manager directly in-process (zero C-FFI, zero JSON overhead).
    pub fn start_default() -> Result<Self, String> {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("MinDrop");
        Self::start_in_dir(data_dir)
    }

    pub fn start_in_dir(data_dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&data_dir).map_err(|e| format!("Data dir error: {e}"))?;
        let identity = DeviceIdentity::load_or_create(&data_dir).map_err(|e| e.to_string())?;
        let db = AppDatabase::open(&data_dir.join("mindrop.db")).map_err(|e| e.to_string())?;
        let loaded_settings = db
            .load_settings(default_device_name(), default_download_dir())
            .map_err(|e| e.to_string())?;
        let settings = Arc::new(RwLock::new(loaded_settings));

        let (tx, rx) = mpsc::unbounded_channel();
        let _ = EVENT_RX.set(Mutex::new(Some(rx)));

        let sink: Arc<dyn P2pEventSink> = Arc::new(IcedEventSink { tx: tx.clone() });
        let p2p = Arc::new(P2pManager::new(
            identity,
            db.clone(),
            settings.clone(),
            sink.clone(),
        ));
        let webshare = Arc::new(WebShareManager::new(
            &data_dir,
            settings.clone(),
            db.clone(),
            sink,
        ));

        Ok(Self {
            db,
            settings,
            p2p,
            webshare,
            event_tx: tx,
            update_cancel: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn boot_and_snapshot(&self) -> Result<EngineEvent, String> {
        if let Err(err) = self.p2p.start(true).await {
            let msg = format!("P2P start warning: {err}");
            let _ = self.event_tx.send(EngineEvent::BootError(msg.clone()));
            return Err(msg);
        }

        let local_info = self.p2p.local_info().await.map_err(|e| e.to_string())?;
        let settings = self.settings.read().await.clone();
        let peers = self.p2p.list_peers().await;
        let history = self.db.list_history(200).unwrap_or_default();
        let text_drops = self.db.list_text_drops(100).unwrap_or_default();
        let trusted = self.db.list_trusted_devices().unwrap_or_default();
        let webshare = self.webshare.current_info().await;
        let tunnel_binary_installed = self.webshare.is_tunnel_binary_installed();

        Ok(EngineEvent::Ready(Box::new(EngineReadyPayload {
            local_info,
            settings,
            peers,
            history,
            text_drops,
            trusted,
            webshare,
            tunnel_binary_installed,
        })))
    }

    pub fn qr_svg_for(data: &str) -> String {
        generate_qr_svg(data)
    }

    pub async fn inspect_paths(&self, paths: Vec<PathBuf>) -> Result<Vec<StagedItem>, String> {
        tokio::task::spawn_blocking(move || scan_paths(&paths, DEFAULT_CHUNK_SIZE))
            .await
            .map_err(|e| format!("Scan task failed: {e}"))?
            .map(|(_, _, staged, _)| staged)
            .map_err(|e| e.to_string())
    }

    pub async fn send_files(&self, target: String, paths: Vec<PathBuf>) -> Result<String, String> {
        self.p2p
            .send_files(target, paths)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn send_text(&self, target: String, content: String) -> Result<TextDropItem, String> {
        self.p2p
            .send_text(target, content)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn respond_offer(
        &self,
        transfer_id: String,
        accept: bool,
        trust_sender: bool,
    ) -> Result<Option<Vec<TrustedDevice>>, String> {
        self.p2p
            .respond_offer(&transfer_id, accept, trust_sender)
            .await
            .map_err(|e| e.to_string())?;
        if trust_sender {
            let list = self.db.list_trusted_devices().unwrap_or_default();
            Ok(Some(list))
        } else {
            Ok(None)
        }
    }

    pub async fn pause_transfer(&self, transfer_id: String) -> Result<(), String> {
        self.p2p
            .pause_transfer(&transfer_id)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn resume_transfer(&self, transfer_id: String) -> Result<(), String> {
        self.p2p
            .resume_transfer(&transfer_id)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn cancel_transfer(&self, transfer_id: String) -> Result<(), String> {
        self.p2p
            .cancel_transfer(&transfer_id)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn dismiss_completed_transfers(&self) {
        self.p2p.dismiss_completed_transfers().await;
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_webshare(
        &self,
        paths: Vec<PathBuf>,
        mode: String,
        pin_required: bool,
        allow_upload: bool,
        burn_after_read: bool,
        ttl_minutes: Option<u32>,
        interface_ip: Option<String>,
    ) -> Result<WebShareSessionInfo, String> {
        self.webshare
            .start_session(WebShareConfig {
                paths,
                mode,
                pin_required,
                allow_upload,
                burn_after_read,
                ttl_minutes,
                interface_ip,
            })
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn update_webshare_files(
        &self,
        paths: Vec<PathBuf>,
    ) -> Result<WebShareSessionInfo, String> {
        self.webshare
            .update_shared_files(paths)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn stop_webshare(&self) -> WebShareSessionInfo {
        self.webshare.stop_session().await
    }

    pub async fn set_webshare_interface(&self, ip: String) -> WebShareSessionInfo {
        self.webshare.set_interface_ip(ip).await
    }

    pub async fn push_webshare_text(&self, content: String) -> Result<TextDropItem, String> {
        self.webshare
            .push_text_to_portal(content)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn save_settings(
        &self,
        updated: AppSettings,
    ) -> Result<(AppSettings, Option<LocalIdentityInfo>), String> {
        let prev = self.settings.read().await.clone();
        self.db.save_settings(&updated).map_err(|e| e.to_string())?;
        *self.settings.write().await = updated.clone();
        let mut refreshed_info = None;

        if prev.lan_only != updated.lan_only {
            if updated.lan_only {
                self.webshare.stop_tunnel().await;
            }
            self.p2p
                .restart_with_mode(updated.lan_only, true)
                .await
                .map_err(|e| e.to_string())?;
            refreshed_info = self.p2p.local_info().await.ok();
        } else if prev.device_name != updated.device_name {
            // Update mDNS alias live WITHOUT restarting the QUIC endpoint (active transfers stay alive!)
            self.p2p.update_device_alias(&updated.device_name).await;
            refreshed_info = self.p2p.local_info().await.ok();
        }
        Ok((updated, refreshed_info))
    }

    pub async fn trust_peer(
        &self,
        endpoint_id: String,
        alias: String,
        os_name: String,
    ) -> Result<Vec<TrustedDevice>, String> {
        self.p2p
            .trust_peer_now(&endpoint_id, &alias, &os_name)
            .await
            .map_err(|e| e.to_string())?;
        self.db.list_trusted_devices().map_err(|e| e.to_string())
    }

    pub async fn update_trusted_permissions(
        &self,
        endpoint_id: String,
        auto_accept_files: bool,
        auto_copy_clipboard: bool,
    ) -> Result<Vec<TrustedDevice>, String> {
        self.db
            .update_trusted_permissions(&endpoint_id, auto_accept_files, auto_copy_clipboard)
            .map_err(|e| e.to_string())?;
        self.db.list_trusted_devices().map_err(|e| e.to_string())
    }

    pub async fn remove_trusted(&self, endpoint_id: String) -> Result<Vec<TrustedDevice>, String> {
        self.db
            .remove_trusted_device(&endpoint_id)
            .map_err(|e| e.to_string())?;
        let peers = self.p2p.list_peers().await;
        let _ = self.event_tx.send(EngineEvent::PeersChanged(peers));
        self.db.list_trusted_devices().map_err(|e| e.to_string())
    }

    pub async fn refresh_history(&self) -> Vec<TransferHistoryRow> {
        self.db.list_history(200).unwrap_or_default()
    }

    pub async fn delete_history_item(&self, id: String) -> Result<Vec<TransferHistoryRow>, String> {
        self.db
            .delete_history_item(&id)
            .map_err(|e| e.to_string())?;
        Ok(self.db.list_history(200).unwrap_or_default())
    }

    pub async fn clear_history(&self) -> Result<(), String> {
        self.db.clear_history().map_err(|e| e.to_string())
    }

    pub async fn delete_text_drop(&self, id: String) -> Result<Vec<TextDropItem>, String> {
        self.db.delete_text_drop(&id).map_err(|e| e.to_string())?;
        Ok(self.db.list_text_drops(100).unwrap_or_default())
    }

    pub async fn clear_text_drops(&self) -> Result<(), String> {
        self.db.clear_text_drops().map_err(|e| e.to_string())
    }

    pub async fn check_for_updates(&self) -> Result<UpdateCheckResult, String> {
        let lan_only = self.settings.read().await.lan_only;
        check_for_update(env!("CARGO_PKG_VERSION"), lan_only, None)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn download_update(
        &self,
        version: String,
        min_supported_version: String,
        asset: ReleaseAssetInfo,
    ) -> Result<PathBuf, String> {
        let cancel = CancellationToken::new();
        if let Some(prev) = self.update_cancel.write().await.replace(cancel.clone()) {
            prev.cancel();
        }
        let tx = self.event_tx.clone();
        let res = download_and_verify_installer(
            &version,
            &min_supported_version,
            &asset,
            cancel,
            move |prog| {
                let _ = tx.send(EngineEvent::UpdateProgress(prog));
            },
        )
        .await;
        let _ = self.update_cancel.write().await.take();
        match res {
            Ok(p) => Ok(p),
            Err(e) => {
                let msg = e.to_string();
                let _ = self
                    .event_tx
                    .send(EngineEvent::UpdateProgress(UpdateDownloadProgress {
                        status: "error".into(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: None,
                        installer_path: None,
                        error: Some(msg.clone()),
                    }));
                Err(msg)
            }
        }
    }

    pub async fn cancel_update_download(&self) {
        if let Some(tok) = self.update_cancel.write().await.take() {
            tok.cancel();
        }
    }

    pub fn apply_downloaded_update(&self, installer_path: &std::path::Path) -> Result<(), String> {
        spawn_silent_update(installer_path).map_err(|e| e.to_string())
    }

    pub async fn shutdown(&self) {
        self.cancel_update_download().await;
        self.webshare.stop_tunnel().await;
        self.p2p.shutdown().await;
    }
}
