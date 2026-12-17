use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::core::fs_utils::atomic_replace_file;
use crate::core::types::{
    ReleaseAssetInfo, ReleaseManifest, UpdateCheckResult, UpdateDownloadProgress,
};
use crate::error::{AppResult, MinDropError};

pub const DEFAULT_UPDATE_MANIFEST_URL: &str =
    "https://github.com/pqminh-4/MinDrop/releases/latest/download/latest.json";

static RUSTLS_INIT: Once = Once::new();

/// Ensures the pure-Rust `ring` CryptoProvider is installed for `reqwest 0.13` (`rustls-no-provider`).
#[allow(deprecated)]
pub fn ensure_rustls_provider() {
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

pub fn build_http_client(
    connect_timeout: Duration,
    request_timeout: Duration,
) -> AppResult<reqwest::Client> {
    ensure_rustls_provider();
    reqwest::Client::builder()
        .connect_timeout(connect_timeout)
        .timeout(request_timeout)
        .user_agent(format!("MinDrop/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| MinDropError::Network(format!("HTTP client init failed: {e}")))
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn is_below_min_supported(current: &str, min_supported: &str) -> bool {
    if min_supported.trim().is_empty() {
        return false;
    }
    match (parse_semver(current), parse_semver(min_supported)) {
        (Some(cur), Some(min)) => cur < min,
        _ => false,
    }
}

/// Checks GitHub Releases `latest.json` for a newer MinDrop version.
/// Respects `lan_only`: refuses any outbound HTTP request when LAN-only mode is active.
pub async fn check_for_update(
    current_version: &str,
    lan_only: bool,
    manifest_url_override: Option<&str>,
) -> AppResult<UpdateCheckResult> {
    if lan_only {
        return Err(MinDropError::Network(
            "LAN-only mode is enabled; update checks are blocked.".into(),
        ));
    }

    let url = manifest_url_override.unwrap_or(DEFAULT_UPDATE_MANIFEST_URL);
    let client = build_http_client(Duration::from_secs(10), Duration::from_secs(15))?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| MinDropError::Network(format!("Update check failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(MinDropError::Network(format!(
            "Update manifest returned HTTP {}",
            resp.status()
        )));
    }

    let manifest: ReleaseManifest = resp
        .json()
        .await
        .map_err(|e| MinDropError::Network(format!("Invalid update manifest JSON: {e}")))?;

    Ok(evaluate_manifest(current_version, manifest))
}

pub fn evaluate_manifest(current_version: &str, manifest: ReleaseManifest) -> UpdateCheckResult {
    let update_available = is_newer_version(current_version, &manifest.version);
    let mandatory =
        update_available && is_below_min_supported(current_version, &manifest.min_supported_version);
    UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: manifest.version,
        update_available,
        mandatory,
        notes_vi: manifest.notes_vi,
        notes_en: manifest.notes_en,
        release_page_url: manifest.release_page_url,
        asset: manifest.windows_x64,
    }
}

/// Downloads the MinSetup installer to `%TEMP%\MinDrop-Update\`, verifies its exact SHA-256
/// digest against `latest.json`, and returns the verified executable path.
pub async fn download_and_verify_installer<F>(
    asset: &ReleaseAssetInfo,
    cancel: CancellationToken,
    mut on_progress: F,
) -> AppResult<PathBuf>
where
    F: FnMut(UpdateDownloadProgress),
{
    let expected_sha = asset.sha256.trim().to_ascii_lowercase();
    if expected_sha.len() != 64 || !expected_sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(MinDropError::Transfer(
            "Release manifest contains invalid SHA-256 digest".into(),
        ));
    }

    let safe_name = Path::new(&asset.file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && s.ends_with(".exe"))
        .unwrap_or("MinDrop-update-setup.exe");

    let update_dir = std::env::temp_dir().join("MinDrop-Update");
    tokio::fs::create_dir_all(&update_dir).await?;
    let final_path = update_dir.join(safe_name);
    let tmp_path = update_dir.join(format!("{safe_name}.download"));

    on_progress(UpdateDownloadProgress {
        status: "downloading".into(),
        downloaded_bytes: 0,
        total_bytes: if asset.size_bytes > 0 {
            Some(asset.size_bytes)
        } else {
            None
        },
        percent: Some(0.0),
        installer_path: None,
        error: None,
    });

    let client = build_http_client(Duration::from_secs(15), Duration::from_secs(600))?;
    let resp = tokio::select! {
        _ = cancel.cancelled() => {
            return Err(MinDropError::Transfer("Update download cancelled".into()));
        }
        r = client.get(&asset.url).send() => {
            r.map_err(|e| MinDropError::Network(format!("Update download failed: {e}")))?
        }
    };

    if !resp.status().is_success() {
        return Err(MinDropError::Network(format!(
            "Installer download returned HTTP {}",
            resp.status()
        )));
    }

    let total_bytes = resp.content_length().or(if asset.size_bytes > 0 {
        Some(asset.size_bytes)
    } else {
        None
    });

    let mut out = tokio::fs::File::create(&tmp_path).await?;
    let mut stream = resp.bytes_stream();
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_reported: u64 = 0;

    while let Some(chunk_res) = tokio::select! {
        _ = cancel.cancelled() => {
            drop(out);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(MinDropError::Transfer("Update download cancelled".into()));
        }
        next = stream.next() => next
    } {
        let data = chunk_res
            .map_err(|e| MinDropError::Network(format!("Update stream error: {e}")))?;
        hasher.update(&data);
        out.write_all(&data).await?;
        downloaded = downloaded.saturating_add(data.len() as u64);

        if downloaded.saturating_sub(last_reported) >= 256 * 1024 {
            last_reported = downloaded;
            let percent = total_bytes
                .filter(|t| *t > 0)
                .map(|t| (downloaded as f64 / t as f64 * 100.0).clamp(0.0, 100.0) as f32);
            on_progress(UpdateDownloadProgress {
                status: "downloading".into(),
                downloaded_bytes: downloaded,
                total_bytes,
                percent,
                installer_path: None,
                error: None,
            });
        }
    }

    out.flush().await?;
    drop(out);

    on_progress(UpdateDownloadProgress {
        status: "verifying".into(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        percent: Some(100.0),
        installer_path: None,
        error: None,
    });

    let actual_sha = hex::encode(hasher.finalize());
    if actual_sha != expected_sha {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(MinDropError::Transfer(format!(
            "Installer SHA-256 mismatch (expected {expected_sha}, got {actual_sha})"
        )));
    }

    atomic_replace_file(&tmp_path, &final_path)?;

    on_progress(UpdateDownloadProgress {
        status: "ready".into(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        percent: Some(100.0),
        installer_path: Some(final_path.to_string_lossy().to_string()),
        error: None,
    });

    Ok(final_path)
}

/// Spawns the verified MinSetup installer in silent upgrade mode targeting the current installation directory.
pub fn spawn_silent_update(installer_exe: &Path) -> AppResult<()> {
    if !installer_exe.is_file() {
        return Err(MinDropError::NotFound(installer_exe.display().to_string()));
    }
    let mut cmd = std::process::Command::new(installer_exe);
    cmd.arg("--silent");
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let trimmed = dir.to_string_lossy().trim_end_matches('\\').to_string();
            if !trimmed.is_empty() {
                cmd.arg("--install-dir").arg(trimmed);
            }
        }
    }
    cmd.spawn()
        .map_err(|e| MinDropError::Transfer(format!("Failed launching updater: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use axum::Router;
    use tokio::net::TcpListener;

    #[test]
    fn compares_semver_and_mandatory_floor() {
        assert!(is_newer_version("2.0.0", "2.0.1"));
        assert!(is_newer_version("2.0.0", "v2.1.0"));
        assert!(!is_newer_version("2.1.0", "2.1.0"));
        assert!(!is_newer_version("2.1.0", "2.0.9"));
        assert!(is_below_min_supported("1.9.5", "2.0.0"));
        assert!(!is_below_min_supported("2.0.0", "2.0.0"));
    }

    #[tokio::test]
    async fn blocks_update_check_in_lan_only_mode() {
        let res = check_for_update("2.0.0", true, Some("http://127.0.0.1:1/latest.json")).await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn checks_manifest_and_verifies_sha256_download() {
        let payload = b"FAKE_MINSETUP_PAYLOAD_BYTES_FOR_TEST".to_vec();
        let good_sha = hex::encode(Sha256::digest(&payload));
        let payload_len = payload.len() as u64;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let payload_clone = payload.clone();
        let good_sha_clone = good_sha.clone();
        let app = Router::new()
            .route(
                "/latest.json",
                get(move || {
                    let sha = good_sha_clone.clone();
                    async move {
                        format!(
                            r#"{{
                                "version": "2.1.0",
                                "publishedAt": "2026-12-20T00:00:00Z",
                                "minSupportedVersion": "2.0.0",
                                "notesVi": "- Sửa lỗi và cải tiến",
                                "notesEn": "- Bug fixes and improvements",
                                "releasePageUrl": "https://example.com/v2.1.0",
                                "windowsX64": {{
                                    "url": "http://127.0.0.1:{port}/MinDrop_2.1.0_x64-setup.exe",
                                    "sha256": "{sha}",
                                    "sizeBytes": {payload_len},
                                    "fileName": "MinDrop_2.1.0_x64-setup.exe"
                                }}
                            }}"#
                        )
                    }
                }),
            )
            .route(
                "/MinDrop_2.1.0_x64-setup.exe",
                get(move || {
                    let data = payload_clone.clone();
                    async move { data }
                }),
            );

        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let check = check_for_update("2.0.0", false, Some(&format!("http://127.0.0.1:{port}/latest.json")))
            .await
            .unwrap();
        assert!(check.update_available);
        assert!(!check.mandatory);
        assert_eq!(check.latest_version, "2.1.0");
        let asset = check.asset.unwrap();

        let path = download_and_verify_installer(&asset, CancellationToken::new(), |_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), payload);
        let _ = std::fs::remove_file(&path);

        // Wrong SHA-256 must be rejected
        let mut tampered = asset;
        tampered.sha256 = "0".repeat(64);
        let err = download_and_verify_installer(&tampered, CancellationToken::new(), |_| {}).await;
        assert!(err.is_err());
    }
}
