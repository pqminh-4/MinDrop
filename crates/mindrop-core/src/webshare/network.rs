use std::net::IpAddr;

use qrcode::render::svg;
use qrcode::QrCode;

use crate::core::types::NetworkInterfaceItem;

const VIRTUAL_KEYWORDS: [&str; 12] = [
    "vethernet",
    "wsl",
    "hyper-v",
    "docker",
    "vmware",
    "virtualbox",
    "vbox",
    "tailscale",
    "zerotier",
    "loopback",
    "hamachi",
    "nordlynx",
];

pub fn list_lan_interfaces() -> Vec<NetworkInterfaceItem> {
    let mut items = Vec::new();
    if let Ok(netifas) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in netifas {
            if let IpAddr::V4(v4) = ip {
                if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                let is_virtual = VIRTUAL_KEYWORDS.iter().any(|k| lower.contains(k));
                let is_private = v4.is_private();
                let is_preferred = is_private && !is_virtual;
                items.push(NetworkInterfaceItem {
                    name,
                    ip: v4.to_string(),
                    is_preferred,
                });
            }
        }
    }

    // Sort preferred physical LAN adapters first (192.168.* prioritized over 172.* / 10.*)
    items.sort_by(|a, b| {
        b.is_preferred
            .cmp(&a.is_preferred)
            .then_with(|| b.ip.starts_with("192.168.").cmp(&a.ip.starts_with("192.168.")))
            .then_with(|| a.name.cmp(&b.name))
    });

    if items.is_empty() {
        items.push(NetworkInterfaceItem {
            name: "Localhost".into(),
            ip: "127.0.0.1".into(),
            is_preferred: false,
        });
    }
    items
}

pub fn preferred_lan_ip() -> String {
    list_lan_interfaces()
        .into_iter()
        .next()
        .map(|i| i.ip)
        .unwrap_or_else(|| "127.0.0.1".into())
}

pub fn generate_qr_svg(data: &str) -> String {
    match QrCode::new(data.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(220, 220)
            .dark_color(svg::Color("#0f172a"))
            .light_color(svg::Color("#ffffff"))
            .quiet_zone(true)
            .build(),
        Err(_) => String::new(),
    }
}
