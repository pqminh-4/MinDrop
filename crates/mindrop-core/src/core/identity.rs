use std::fs;
use std::path::Path;

use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;

use crate::error::{AppResult, MinDropError};

const EMOJI_ALPHABET: [&str; 32] = [
    "💎", "🛰️", "⚡", "🌊", "🔥", "🌙", "🧭", "🛡️",
    "🚀", "🌌", "🔮", "🧊", "🌿", "🦊", "🦉", "🐳",
    "🎯", "🔑", "🪐", "🌈", "⚓", "🏔️", "🧲", "📡",
    "🌠", "🌀", "💠", "🫧", "🦋", "🦅", "🐉", "🌟",
];

#[derive(Clone)]
pub struct DeviceIdentity {
    secret_bytes: [u8; 32],
    public_bytes: [u8; 32],
}

impl DeviceIdentity {
    pub fn load_or_create(data_dir: &Path) -> AppResult<Self> {
        fs::create_dir_all(data_dir)?;
        let key_path = data_dir.join("identity.key");

        let secret_bytes: [u8; 32] = if key_path.exists() {
            let raw = fs::read(&key_path)?;
            if raw.len() == 32 {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&raw);
                arr
            } else {
                return Err(MinDropError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!(
                        "Corrupted identity.key (expected 32 bytes, found {} bytes) at {}",
                        raw.len(),
                        key_path.display()
                    ),
                )));
            }
        } else {
            Self::generate_and_save(&key_path)?
        };

        let signing = SigningKey::from_bytes(&secret_bytes);
        let public_bytes = signing.verifying_key().to_bytes();

        Ok(Self {
            secret_bytes,
            public_bytes,
        })
    }

    pub fn from_random() -> Self {
        let signing = SigningKey::generate(&mut OsRng);
        let secret_bytes = signing.to_bytes();
        let public_bytes = signing.verifying_key().to_bytes();
        Self {
            secret_bytes,
            public_bytes,
        }
    }

    fn generate_and_save(key_path: &Path) -> AppResult<[u8; 32]> {
        let signing = SigningKey::generate(&mut OsRng);
        let bytes = signing.to_bytes();
        fs::write(key_path, bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
        }
        Ok(bytes)
    }

    pub fn secret_bytes(&self) -> [u8; 32] {
        self.secret_bytes
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        self.public_bytes
    }

    /// Canonical Iroh EndpointId string derived from this Ed25519 keypair.
    pub fn endpoint_id_str(&self) -> String {
        iroh::SecretKey::from_bytes(&self.secret_bytes)
            .public()
            .to_string()
    }

    /// Consistent fingerprint matching `fingerprint_from_str(&endpoint_id)`.
    pub fn fingerprint(&self) -> String {
        fingerprint_from_str(&self.endpoint_id_str())
    }

    /// Consistent emoji code matching `emoji_from_str(&endpoint_id)`.
    pub fn emoji_code(&self) -> String {
        emoji_from_str(&self.endpoint_id_str())
    }
}

pub fn fingerprint_from_str(id_str: &str) -> String {
    fingerprint_from_bytes(id_str.as_bytes())
}

pub fn emoji_from_str(id_str: &str) -> String {
    emoji_from_bytes(id_str.as_bytes())
}

pub fn fingerprint_from_bytes(bytes: &[u8]) -> String {
    let digest = blake3::hash(bytes);
    let b = digest.as_bytes();
    format!(
        "{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}",
        b[0], b[1], b[2], b[3], b[4], b[5]
    )
}

pub fn emoji_from_bytes(bytes: &[u8]) -> String {
    let digest = blake3::hash(bytes);
    let b = digest.as_bytes();
    let e0 = EMOJI_ALPHABET[(b[6] as usize) % EMOJI_ALPHABET.len()];
    let e1 = EMOJI_ALPHABET[(b[7] as usize) % EMOJI_ALPHABET.len()];
    let e2 = EMOJI_ALPHABET[(b[8] as usize) % EMOJI_ALPHABET.len()];
    let e3 = EMOJI_ALPHABET[(b[9] as usize) % EMOJI_ALPHABET.len()];
    format!("{e0} {e1} {e2} {e3}")
}

pub fn current_os_name() -> String {
    #[cfg(target_os = "windows")]
    {
        "Windows".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        "macOS".to_string()
    }
    #[cfg(target_os = "linux")]
    {
        "Linux".to_string()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        "Desktop".to_string()
    }
}

pub fn default_device_name() -> String {
    hostname::get()
        .ok()
        .and_then(|s| s.into_string().ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "MinDrop-PC".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn identity_fingerprint_matches_endpoint_id_str_and_rejects_corrupt_key() {
        let dir = tempdir().unwrap();
        let id = DeviceIdentity::load_or_create(dir.path()).unwrap();
        let ep_id = id.endpoint_id_str();
        assert_eq!(id.fingerprint(), fingerprint_from_str(&ep_id));
        assert_eq!(id.emoji_code(), emoji_from_str(&ep_id));

        // Corrupting key file must fail cleanly rather than silently replacing identity
        let corrupt_dir = tempdir().unwrap();
        fs::write(corrupt_dir.path().join("identity.key"), b"short").unwrap();
        assert!(DeviceIdentity::load_or_create(corrupt_dir.path()).is_err());
    }
}
