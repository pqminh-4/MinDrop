use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::RwLock;

use crate::core::db::AppDatabase;
use crate::core::identity::{emoji_from_str, fingerprint_from_str};
use crate::core::types::PeerInfo;
use crate::error::{AppResult, MinDropError};
use crate::p2p::P2pEventSink;

const SERVICE_TYPE: &str = "_mindrop._udp.local.";

pub struct LanDiscovery {
    daemon: ServiceDaemon,
    service_fullname: String,
    my_endpoint_id: String,
    os_name: String,
    quic_port: u16,
}

impl LanDiscovery {
    pub fn start(
        my_endpoint_id: String,
        alias: String,
        os_name: String,
        quic_port: u16,
        peers: Arc<RwLock<HashMap<String, PeerInfo>>>,
        db: AppDatabase,
        sink: Arc<dyn P2pEventSink>,
    ) -> AppResult<Self> {
        let daemon = ServiceDaemon::new()
            .map_err(|e| MinDropError::Network(format!("mDNS init failed: {e}")))?;

        let service_info =
            Self::build_service_info(&my_endpoint_id, &alias, &os_name, quic_port)?;
        let service_fullname = service_info.get_fullname().to_string();
        daemon
            .register(service_info)
            .map_err(|e| MinDropError::Network(format!("mDNS register failed: {e}")))?;

        let receiver = daemon
            .browse(SERVICE_TYPE)
            .map_err(|e| MinDropError::Network(format!("mDNS browse failed: {e}")))?;

        let handle = tokio::runtime::Handle::current();
        let my_id_bg = my_endpoint_id.clone();
        std::thread::Builder::new()
            .name("mindrop-mdns".into())
            .spawn(move || {
                let mut fullname_to_id: HashMap<String, String> = HashMap::new();
                while let Ok(event) = receiver.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(info) => {
                            let peer_id = match info.get_property_val_str("id") {
                                Some(id) if !id.is_empty() => id.to_string(),
                                _ => continue,
                            };
                            if peer_id == my_id_bg {
                                continue;
                            }
                            let peer_alias = info
                                .get_property_val_str("name")
                                .unwrap_or("MinDrop PC")
                                .to_string();
                            let peer_os = info
                                .get_property_val_str("os")
                                .unwrap_or("Desktop")
                                .to_string();
                            let port = info
                                .get_property_val_str("port")
                                .and_then(|p| p.parse::<u16>().ok())
                                .unwrap_or(info.get_port());

                            let lan_addrs: Vec<String> = info
                                .get_addresses()
                                .iter()
                                .filter(|ip| !ip.is_loopback())
                                .map(|ip| format!("{ip}:{port}"))
                                .collect();

                            if lan_addrs.is_empty() {
                                continue;
                            }

                            let trusted = db
                                .get_trusted_device(&peer_id)
                                .ok()
                                .flatten()
                                .is_some();

                            let peer = PeerInfo {
                                endpoint_id: peer_id.clone(),
                                alias: peer_alias,
                                os_name: peer_os,
                                fingerprint: fingerprint_from_str(&peer_id),
                                emoji_code: emoji_from_str(&peer_id),
                                source: "lan".to_string(),
                                lan_addrs,
                                trusted,
                                last_seen_ms: Utc::now().timestamp_millis(),
                            };
                            fullname_to_id.insert(info.get_fullname().to_string(), peer_id.clone());

                            let peers_ref = peers.clone();
                            let sink_ref = sink.clone();
                            let db_ref = db.clone();
                            handle.spawn(async move {
                                let mut guard = peers_ref.write().await;
                                guard.insert(peer_id, peer);
                                let mut snapshot: Vec<PeerInfo> = guard.values().cloned().collect();
                                drop(guard);
                                for p in &mut snapshot {
                                    p.trusted = db_ref
                                        .get_trusted_device(&p.endpoint_id)
                                        .ok()
                                        .flatten()
                                        .is_some();
                                }
                                snapshot.sort_by(|a, b| {
                                    b.trusted
                                        .cmp(&a.trusted)
                                        .then_with(|| a.alias.cmp(&b.alias))
                                });
                                sink_ref.on_peers_changed(snapshot);
                            });
                        }
                        ServiceEvent::ServiceRemoved(_ty, fullname) => {
                            if let Some(peer_id) = fullname_to_id.remove(&fullname) {
                                let peers_ref = peers.clone();
                                let sink_ref = sink.clone();
                                handle.spawn(async move {
                                    let mut guard = peers_ref.write().await;
                                    guard.remove(&peer_id);
                                    let mut snapshot: Vec<PeerInfo> =
                                        guard.values().cloned().collect();
                                    drop(guard);
                                    snapshot.sort_by(|a, b| {
                                        b.trusted
                                            .cmp(&a.trusted)
                                            .then_with(|| a.alias.cmp(&b.alias))
                                    });
                                    sink_ref.on_peers_changed(snapshot);
                                });
                            }
                        }
                        _ => {}
                    }
                }
            })
            .ok();

        Ok(Self {
            daemon,
            service_fullname,
            my_endpoint_id,
            os_name,
            quic_port,
        })
    }

    fn build_service_info(
        my_endpoint_id: &str,
        alias: &str,
        os_name: &str,
        quic_port: u16,
    ) -> AppResult<ServiceInfo> {
        let short_id = &my_endpoint_id[..12.min(my_endpoint_id.len())];
        let instance_name = format!("mindrop-{short_id}");
        let host_name = format!("{instance_name}.local.");

        let mut props = HashMap::new();
        props.insert("id".to_string(), my_endpoint_id.to_string());
        props.insert("name".to_string(), alias.to_string());
        props.insert("os".to_string(), os_name.to_string());
        props.insert("port".to_string(), quic_port.to_string());

        ServiceInfo::new(
            SERVICE_TYPE,
            &instance_name,
            &host_name,
            "",
            quic_port,
            Some(props),
        )
        .map_err(|e| MinDropError::Network(format!("mDNS service info failed: {e}")))
        .map(|s| s.enable_addr_auto())
    }

    /// Re-registers the mDNS TXT record with an updated device alias without restarting Iroh QUIC.
    pub fn update_alias(&mut self, new_alias: &str) -> AppResult<()> {
        let service_info = Self::build_service_info(
            &self.my_endpoint_id,
            new_alias,
            &self.os_name,
            self.quic_port,
        )?;
        self.service_fullname = service_info.get_fullname().to_string();
        self.daemon
            .register(service_info)
            .map_err(|e| MinDropError::Network(format!("mDNS alias update failed: {e}")))?;
        Ok(())
    }

    pub fn shutdown(self) {
        let _ = self.daemon.unregister(&self.service_fullname);
        let _ = self.daemon.shutdown();
    }
}
