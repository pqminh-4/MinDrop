pub mod discovery;
pub mod protocol;
pub mod ticket;
pub mod transfer;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use iroh::endpoint::presets;
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use tokio::sync::{oneshot, RwLock};
use tokio_util::sync::CancellationToken;

use crate::core::db::AppDatabase;
use crate::core::identity::{
    current_os_name, emoji_from_str, fingerprint_from_str, DeviceIdentity,
};
use crate::core::types::{
    AppSettings, IncomingOfferEvent, LocalIdentityInfo, PeerInfo, TextDropItem, TransferProgress,
    TrustedDevice, TunnelProgressInfo, WebShareSessionInfo,
};
use crate::error::{AppResult, MinDropError};
use crate::p2p::discovery::LanDiscovery;
use crate::p2p::protocol::MINDROP_ALPN;
use crate::p2p::ticket::MinDropTicket;
use crate::p2p::transfer::{
    handle_incoming_connection, send_files_over_connection, send_text_over_connection,
    OfferDecision, TransferControl,
};

/// Callback bridge decoupling P2P & WebShare engine from UI runtime (enables pure Rust tests).
pub trait P2pEventSink: Send + Sync + 'static {
    fn on_peers_changed(&self, peers: Vec<PeerInfo>);
    fn on_transfer_progress(&self, progress: TransferProgress);
    fn on_incoming_offer(&self, offer: IncomingOfferEvent);
    fn on_text_received(&self, item: TextDropItem);
    fn on_tunnel_status(&self, _progress: TunnelProgressInfo) {}
    fn on_webshare_changed(&self, _info: WebShareSessionInfo) {}
}

#[derive(Default)]
pub struct NoopEventSink;
impl P2pEventSink for NoopEventSink {
    fn on_peers_changed(&self, _peers: Vec<PeerInfo>) {}
    fn on_transfer_progress(&self, _progress: TransferProgress) {}
    fn on_incoming_offer(&self, _offer: IncomingOfferEvent) {}
    fn on_text_received(&self, _item: TextDropItem) {}
}

struct RunningNode {
    endpoint: Endpoint,
    router: Router,
    discovery: Option<LanDiscovery>,
    lan_only: bool,
}

pub struct PendingOfferSlot {
    pub tx: oneshot::Sender<OfferDecision>,
    pub sender_id: String,
    pub sender_name: String,
    pub sender_os: String,
}

#[derive(Clone)]
pub struct P2pContext {
    pub identity: DeviceIdentity,
    pub db: AppDatabase,
    pub settings: Arc<RwLock<AppSettings>>,
    pub sink: Arc<dyn P2pEventSink>,
    pub active_controls: Arc<RwLock<HashMap<String, Arc<TransferControl>>>>,
    pub active_progress: Arc<RwLock<HashMap<String, TransferProgress>>>,
    pub pending_offers: Arc<RwLock<HashMap<String, PendingOfferSlot>>>,
}

impl P2pContext {
    pub async fn emit_progress(&self, prog: TransferProgress) {
        self.active_progress
            .write()
            .await
            .insert(prog.id.clone(), prog.clone());
        self.sink.on_transfer_progress(prog);
    }

    pub async fn prune_finished_progress(&self) {
        let mut guard = self.active_progress.write().await;
        if guard.len() > 64 {
            guard.retain(|_, p| matches!(p.status.as_str(), "pending" | "active" | "paused"));
        }
    }
}

#[derive(Clone)]
struct MinDropProtocolHandler {
    ctx: P2pContext,
}

impl std::fmt::Debug for MinDropProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MinDropProtocolHandler").finish()
    }
}

impl ProtocolHandler for MinDropProtocolHandler {
    async fn accept(&self, connection: iroh::endpoint::Connection) -> Result<(), AcceptError> {
        let ctx = self.ctx.clone();
        if let Err(err) = handle_incoming_connection(connection, ctx).await {
            tracing::warn!("Incoming P2P transfer session ended with error: {err}");
        }
        Ok(())
    }
}

pub struct P2pManager {
    pub ctx: P2pContext,
    node: Arc<RwLock<Option<RunningNode>>>,
    peers: Arc<RwLock<HashMap<String, PeerInfo>>>,
}

impl P2pManager {
    pub fn new(
        identity: DeviceIdentity,
        db: AppDatabase,
        settings: Arc<RwLock<AppSettings>>,
        sink: Arc<dyn P2pEventSink>,
    ) -> Self {
        let ctx = P2pContext {
            identity,
            db,
            settings,
            sink,
            active_controls: Arc::new(RwLock::new(HashMap::new())),
            active_progress: Arc::new(RwLock::new(HashMap::new())),
            pending_offers: Arc::new(RwLock::new(HashMap::new())),
        };
        Self {
            ctx,
            node: Arc::new(RwLock::new(None)),
            peers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn start(&self, enable_mdns: bool) -> AppResult<()> {
        let settings = self.ctx.settings.read().await.clone();
        self.bind_node(settings.lan_only, enable_mdns).await
    }

    pub async fn restart_with_mode(&self, lan_only: bool, enable_mdns: bool) -> AppResult<()> {
        self.shutdown().await;
        self.bind_node(lan_only, enable_mdns).await
    }

    /// Updates the advertised mDNS device name live without restarting the Iroh QUIC endpoint.
    pub async fn update_device_alias(&self, new_alias: &str) {
        let mut guard = self.node.write().await;
        if let Some(running) = guard.as_mut() {
            if let Some(disc) = running.discovery.as_mut() {
                if let Err(e) = disc.update_alias(new_alias) {
                    tracing::warn!("Live mDNS alias update failed: {e}");
                }
            }
        }
    }

    async fn bind_node(&self, lan_only: bool, enable_mdns: bool) -> AppResult<()> {
        let secret = SecretKey::from_bytes(&self.ctx.identity.secret_bytes());

        let endpoint = if lan_only {
            Endpoint::builder(presets::Minimal)
                .secret_key(secret)
                .bind()
                .await
                .map_err(|e| MinDropError::Network(format!("Failed to bind LAN endpoint: {e}")))?
        } else {
            Endpoint::builder(presets::N0)
                .secret_key(secret)
                .bind()
                .await
                .map_err(|e| MinDropError::Network(format!("Failed to bind P2P endpoint: {e}")))?
        };

        let handler = MinDropProtocolHandler {
            ctx: self.ctx.clone(),
        };
        let router = Router::builder(endpoint.clone())
            .accept(MINDROP_ALPN, handler)
            .spawn();

        let quic_port = endpoint
            .bound_sockets()
            .into_iter()
            .find(|s| s.is_ipv4())
            .or_else(|| endpoint.bound_sockets().into_iter().next())
            .map(|s| s.port())
            .unwrap_or(0);

        let discovery = if enable_mdns && quic_port > 0 {
            let alias = self.ctx.settings.read().await.device_name.clone();
            let my_id = endpoint.id().to_string();
            match LanDiscovery::start(
                my_id,
                alias,
                current_os_name(),
                quic_port,
                self.peers.clone(),
                self.ctx.db.clone(),
                self.ctx.sink.clone(),
            ) {
                Ok(d) => Some(d),
                Err(e) => {
                    tracing::warn!("mDNS LAN discovery unavailable (continuing without mDNS): {e}");
                    None
                }
            }
        } else {
            None
        };

        *self.node.write().await = Some(RunningNode {
            endpoint,
            router,
            discovery,
            lan_only,
        });
        Ok(())
    }

    pub async fn shutdown(&self) {
        // Cancel any active transfers cleanly before tearing down router
        let controls: Vec<Arc<TransferControl>> = self
            .ctx
            .active_controls
            .read()
            .await
            .values()
            .cloned()
            .collect();
        for c in controls {
            c.cancel();
        }
        let prev = self.node.write().await.take();
        if let Some(running) = prev {
            if let Some(d) = running.discovery {
                d.shutdown();
            }
            let _ = running.router.shutdown().await;
        }
    }

    pub async fn endpoint(&self) -> AppResult<Endpoint> {
        self.node
            .read()
            .await
            .as_ref()
            .map(|n| n.endpoint.clone())
            .ok_or_else(|| MinDropError::Network("P2P node is not running".into()))
    }

    pub async fn local_info(&self) -> AppResult<LocalIdentityInfo> {
        let guard = self.node.read().await;
        let running = guard
            .as_ref()
            .ok_or_else(|| MinDropError::Network("P2P node is not running".into()))?;
        let settings = self.ctx.settings.read().await.clone();
        let id = running.endpoint.id().to_string();
        let ticket = self.build_ticket_from_endpoint(&running.endpoint, &settings.device_name);
        let lan_ips = crate::webshare::network::list_lan_interfaces()
            .into_iter()
            .map(|i| i.ip)
            .collect();

        Ok(LocalIdentityInfo {
            endpoint_id: id.clone(),
            fingerprint: fingerprint_from_str(&id),
            emoji_code: emoji_from_str(&id),
            device_name: settings.device_name,
            os_name: current_os_name(),
            lan_only: running.lan_only,
            lan_ips,
            p2p_ticket: ticket.encode(),
        })
    }

    fn build_ticket_from_endpoint(&self, endpoint: &Endpoint, alias: &str) -> MinDropTicket {
        let ep_addr = endpoint.addr();
        let mut ips: Vec<String> = ep_addr.ip_addrs().map(|a| a.to_string()).collect();

        if let Some(port) = endpoint
            .bound_sockets()
            .into_iter()
            .find(|s| s.is_ipv4())
            .map(|s| s.port())
        {
            for iface in crate::webshare::network::list_lan_interfaces() {
                let candidate = format!("{}:{port}", iface.ip);
                if !ips.contains(&candidate) {
                    ips.push(candidate);
                }
            }
        }

        let relays: Vec<String> = ep_addr.relay_urls().map(|u| u.to_string()).collect();
        MinDropTicket {
            endpoint_id: endpoint.id().to_string(),
            alias: alias.to_string(),
            os_name: current_os_name(),
            ips,
            relays,
        }
    }

    pub async fn list_peers(&self) -> Vec<PeerInfo> {
        let mut list: Vec<PeerInfo> = self.peers.read().await.values().cloned().collect();
        for p in &mut list {
            p.trusted = self
                .ctx
                .db
                .get_trusted_device(&p.endpoint_id)
                .ok()
                .flatten()
                .is_some();
        }
        list.sort_by(|a, b| b.trusted.cmp(&a.trusted).then_with(|| a.alias.cmp(&b.alias)));
        list
    }

    pub async fn list_active_transfers(&self) -> Vec<TransferProgress> {
        self.ctx
            .active_progress
            .read()
            .await
            .values()
            .cloned()
            .collect()
    }

    pub async fn dismiss_completed_transfers(&self) {
        self.ctx
            .active_progress
            .write()
            .await
            .retain(|_, p| matches!(p.status.as_str(), "pending" | "active" | "paused"));
    }

    /// Connect and send files/folders to either a discovered LAN peer ID or an Internet P2P Ticket.
    pub async fn send_files(
        &self,
        target: String,
        paths: Vec<PathBuf>,
    ) -> AppResult<String> {
        let (addr, peer_name) = self.resolve_target(&target).await?;
        let endpoint = self.endpoint().await?;
        let transfer_id = uuid::Uuid::new_v4().to_string();
        let control = Arc::new(TransferControl::new(CancellationToken::new()));
        self.ctx
            .active_controls
            .write()
            .await
            .insert(transfer_id.clone(), control.clone());

        let ctx = self.ctx.clone();
        let tid = transfer_id.clone();

        tokio::spawn(async move {
            let res = send_files_over_connection(
                endpoint,
                addr,
                peer_name,
                tid.clone(),
                paths,
                ctx.clone(),
                control,
            )
            .await;
            ctx.active_controls.write().await.remove(&tid);
            ctx.prune_finished_progress().await;
            if let Err(err) = res {
                tracing::error!("Send transfer {tid} failed: {err}");
            }
        });

        Ok(transfer_id)
    }

    /// Blocking/awaitable version used by integration tests & direct callers.
    pub async fn send_files_sync(
        &self,
        addr: EndpointAddr,
        peer_name: String,
        paths: Vec<PathBuf>,
        control: Arc<TransferControl>,
    ) -> AppResult<String> {
        let endpoint = self.endpoint().await?;
        let transfer_id = uuid::Uuid::new_v4().to_string();
        self.ctx
            .active_controls
            .write()
            .await
            .insert(transfer_id.clone(), control.clone());
        let res = send_files_over_connection(
            endpoint,
            addr,
            peer_name,
            transfer_id.clone(),
            paths,
            self.ctx.clone(),
            control,
        )
        .await;
        self.ctx.active_controls.write().await.remove(&transfer_id);
        res.map(|_| transfer_id)
    }

    pub async fn send_text(&self, target: String, content: String) -> AppResult<TextDropItem> {
        let (addr, peer_name) = self.resolve_target(&target).await?;
        let endpoint = self.endpoint().await?;
        send_text_over_connection(endpoint, addr, peer_name, content, self.ctx.clone()).await
    }

    pub async fn respond_offer(
        &self,
        transfer_id: &str,
        accept: bool,
        trust_sender: bool,
    ) -> AppResult<()> {
        let slot = self
            .ctx
            .pending_offers
            .write()
            .await
            .remove(transfer_id)
            .ok_or_else(|| MinDropError::NotFound(format!("Pending offer {transfer_id}")))?;

        // Persist trusted peer synchronously BEFORE replying to avoid UI race condition
        if accept && trust_sender {
            let _ = self
                .trust_peer_now(&slot.sender_id, &slot.sender_name, &slot.sender_os)
                .await;
        }

        let _ = slot.tx.send(OfferDecision {
            accept,
            trust_sender: false, // already persisted above
        });
        Ok(())
    }

    pub async fn pause_transfer(&self, transfer_id: &str) -> AppResult<()> {
        if let Some(ctrl) = self.ctx.active_controls.read().await.get(transfer_id) {
            ctrl.pause();
            if let Some(mut p) = self.ctx.active_progress.read().await.get(transfer_id).cloned() {
                p.status = "paused".into();
                p.speed_bps = 0;
                p.eta_seconds = 0;
                self.ctx.emit_progress(p).await;
            }
            Ok(())
        } else {
            Err(MinDropError::NotFound(format!("Transfer {transfer_id}")))
        }
    }

    pub async fn resume_transfer(&self, transfer_id: &str) -> AppResult<()> {
        if let Some(ctrl) = self.ctx.active_controls.read().await.get(transfer_id) {
            ctrl.resume();
            if let Some(mut p) = self.ctx.active_progress.read().await.get(transfer_id).cloned() {
                p.status = "active".into();
                self.ctx.emit_progress(p).await;
            }
            Ok(())
        } else {
            Err(MinDropError::NotFound(format!("Transfer {transfer_id}")))
        }
    }

    pub async fn cancel_transfer(&self, transfer_id: &str) -> AppResult<()> {
        if let Some(ctrl) = self.ctx.active_controls.read().await.get(transfer_id) {
            ctrl.cancel();
            Ok(())
        } else {
            Err(MinDropError::NotFound(format!("Transfer {transfer_id}")))
        }
    }

    pub async fn trust_peer_now(
        &self,
        endpoint_id: &str,
        alias: &str,
        os_name: &str,
    ) -> AppResult<TrustedDevice> {
        let now = Utc::now().timestamp_millis();
        let dev = TrustedDevice {
            endpoint_id: endpoint_id.to_string(),
            alias: alias.to_string(),
            os_name: os_name.to_string(),
            fingerprint: fingerprint_from_str(endpoint_id),
            emoji_code: emoji_from_str(endpoint_id),
            auto_accept_files: true,
            auto_copy_clipboard: true,
            trusted_at: now,
            last_seen_at: now,
        };
        self.ctx.db.upsert_trusted_device(&dev)?;
        self.ctx.sink.on_peers_changed(self.list_peers().await);
        Ok(dev)
    }

    async fn resolve_target(&self, target: &str) -> AppResult<(EndpointAddr, String)> {
        let trimmed = target.trim();
        // 1. Check if it's a MinDrop Ticket (mindrop1_...)
        if trimmed.starts_with("mindrop1_") {
            let ticket = MinDropTicket::decode(trimmed)?;
            let addr = ticket.to_endpoint_addr()?;
            return Ok((addr, ticket.alias));
        }

        // 2. Check discovered LAN peers cache
        if let Some(peer) = self.peers.read().await.get(trimmed).cloned() {
            let ep_id: iroh::EndpointId = peer
                .endpoint_id
                .parse()
                .map_err(|e| MinDropError::Network(format!("Invalid peer endpoint ID: {e}")))?;
            let mut addr = EndpointAddr::new(ep_id);
            for raw in &peer.lan_addrs {
                if let Ok(sock) = raw.parse::<SocketAddr>() {
                    addr = addr.with_ip_addr(sock);
                }
            }
            return Ok((addr, peer.alias));
        }

        // 3. Direct EndpointId string (resolved via iroh Pkarr/DNS)
        let ep_id: iroh::EndpointId = trimmed
            .parse()
            .map_err(|e| MinDropError::Network(format!("Invalid target peer or ticket: {e}")))?;
        let name = self
            .ctx
            .db
            .get_trusted_device(trimmed)
            .ok()
            .flatten()
            .map(|d| d.alias)
            .unwrap_or_else(|| format!("Peer {}", &trimmed[..8.min(trimmed.len())]));
        Ok((EndpointAddr::new(ep_id), name))
    }
}
