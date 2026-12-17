use std::net::SocketAddr;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use iroh::{EndpointAddr, EndpointId, RelayUrl};
use serde::{Deserialize, Serialize};

use crate::error::{AppResult, MinDropError};

const TICKET_PREFIX: &str = "mindrop1_";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MinDropTicket {
    pub endpoint_id: String,
    pub alias: String,
    pub os_name: String,
    pub ips: Vec<String>,
    pub relays: Vec<String>,
}

impl MinDropTicket {
    pub fn encode(&self) -> String {
        let json = serde_json::to_vec(self).unwrap_or_default();
        format!("{TICKET_PREFIX}{}", URL_SAFE_NO_PAD.encode(json))
    }

    pub fn decode(raw: &str) -> AppResult<Self> {
        let trimmed = raw.trim();
        let body = trimmed
            .strip_prefix(TICKET_PREFIX)
            .ok_or_else(|| MinDropError::Network("Invalid MinDrop ticket prefix".into()))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|e| MinDropError::Network(format!("Invalid ticket base64: {e}")))?;
        let ticket: MinDropTicket = serde_json::from_slice(&bytes)
            .map_err(|e| MinDropError::Network(format!("Invalid ticket JSON: {e}")))?;
        // Validate endpoint id parses cleanly
        let _: EndpointId = ticket
            .endpoint_id
            .parse()
            .map_err(|e| MinDropError::Network(format!("Invalid endpoint ID in ticket: {e}")))?;
        Ok(ticket)
    }

    pub fn to_endpoint_addr(&self) -> AppResult<EndpointAddr> {
        let id: EndpointId = self
            .endpoint_id
            .parse()
            .map_err(|e| MinDropError::Network(format!("Invalid endpoint ID: {e}")))?;
        let mut addr = EndpointAddr::new(id);
        for raw_ip in &self.ips {
            if let Ok(sock) = raw_ip.parse::<SocketAddr>() {
                addr = addr.with_ip_addr(sock);
            }
        }
        for raw_relay in &self.relays {
            if let Ok(url) = raw_relay.parse::<RelayUrl>() {
                addr = addr.with_relay_url(url);
            }
        }
        Ok(addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    #[test]
    fn test_p2p_ticket_roundtrip() {
        let key = SecretKey::from_bytes(&[7u8; 32]);
        let ticket = MinDropTicket {
            endpoint_id: key.public().to_string(),
            alias: "Studio-PC".into(),
            os_name: "Windows".into(),
            ips: vec!["192.168.1.50:41234".into()],
            relays: vec!["https://aps1-1.relay.n0.iroh-canary.iroh.link/".into()],
        };
        let encoded = ticket.encode();
        assert!(encoded.starts_with("mindrop1_"));
        let decoded = MinDropTicket::decode(&encoded).unwrap();
        assert_eq!(ticket, decoded);
        let addr = decoded.to_endpoint_addr().unwrap();
        assert_eq!(addr.id, key.public());
        assert_eq!(addr.ip_addrs().count(), 1);
    }
}
