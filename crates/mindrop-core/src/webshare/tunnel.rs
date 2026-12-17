use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::core::fs_utils::atomic_replace_file;
use crate::core::updater::build_http_client;
use crate::error::{AppResult, MinDropError};

/// Pinned official `cloudflare/cloudflared` release tag + cryptographic SHA-256 digests.
pub const PINNED_CLOUDFLARED_VERSION: &str = "2026.12.1";

#[cfg(windows)]
struct WinJobGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for WinJobGuard {}
#[cfg(windows)]
unsafe impl Sync for WinJobGuard {}

#[cfg(windows)]
impl Drop for WinJobGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
fn attach_kill_on_close_job(child: &Child) -> Option<WinJobGuard> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    let raw_handle = child.raw_handle()?;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return None;
        }
        let assigned = AssignProcessToJobObject(job, raw_handle as _);
        if assigned == 0 {
            CloseHandle(job);
            return None;
        }
        Some(WinJobGuard { handle: job })
    }
}

pub struct RunningTunnel {
    pub public_url: String,
    stop_tx: Option<oneshot::Sender<()>>,
    done_rx: Option<oneshot::Receiver<()>>,
}

impl RunningTunnel {
    pub async fn stop(mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(rx) = self.done_rx.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), rx).await;
        }
    }
}

impl Drop for RunningTunnel {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub struct TunnelManager {
    bin_dir: PathBuf,
}

impl TunnelManager {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            bin_dir: app_data_dir.join("bin"),
        }
    }

    pub fn local_binary_path(&self) -> PathBuf {
        #[cfg(windows)]
        {
            self.bin_dir.join("cloudflared.exe")
        }
        #[cfg(not(windows))]
        {
            self.bin_dir.join("cloudflared")
        }
    }

    pub fn find_binary(&self) -> Option<PathBuf> {
        // 1. Prefer user-installed system PATH cloudflared (if present) or our cached verified binary
        let local = self.local_binary_path();
        if local.exists() {
            return Some(local);
        }
        let cmd_name = if cfg!(windows) {
            "cloudflared.exe"
        } else {
            "cloudflared"
        };
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(cmd_name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    pub async fn ensure_binary(&self) -> AppResult<PathBuf> {
        self.ensure_binary_with_progress(CancellationToken::new(), |_, _| {})
            .await
    }

    pub async fn ensure_binary_with_progress<F>(
        &self,
        cancel: CancellationToken,
        mut on_progress: F,
    ) -> AppResult<PathBuf>
    where
        F: FnMut(u64, Option<u64>),
    {
        if let Some(found) = self.find_binary() {
            return Ok(found);
        }
        tokio::fs::create_dir_all(&self.bin_dir).await?;
        let dest = self.local_binary_path();
        let (url, expected_sha256) = pinned_download_for_platform().ok_or_else(|| {
            MinDropError::Tunnel(
                "Unsupported OS/architecture for automatic cloudflared download".into(),
            )
        })?;

        tracing::info!("Downloading pinned cloudflared {PINNED_CLOUDFLARED_VERSION} from {url}");
        on_progress(0, None);

        let client = build_http_client(Duration::from_secs(15), Duration::from_secs(300))?;
        let resp = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(MinDropError::Tunnel("cloudflared download cancelled".into()));
            }
            r = client.get(url).send() => {
                r.map_err(|e| MinDropError::Tunnel(format!("Download cloudflared failed: {e}")))?
            }
        };

        if !resp.status().is_success() {
            return Err(MinDropError::Tunnel(format!(
                "Cloudflare download returned HTTP {}",
                resp.status()
            )));
        }

        let total_len = resp.content_length();
        on_progress(0, total_len);

        let tmp = dest.with_extension("download");
        let mut out = tokio::fs::File::create(&tmp).await?;
        let mut stream = resp.bytes_stream();
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_reported: u64 = 0;

        while let Some(chunk_res) = tokio::select! {
            _ = cancel.cancelled() => {
                drop(out);
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(MinDropError::Tunnel("cloudflared download cancelled".into()));
            }
            next = stream.next() => next
        } {
            let data = chunk_res
                .map_err(|e| MinDropError::Tunnel(format!("Download stream error: {e}")))?;
            hasher.update(&data);
            out.write_all(&data).await?;
            downloaded = downloaded.saturating_add(data.len() as u64);
            if downloaded.saturating_sub(last_reported) >= 256 * 1024 {
                last_reported = downloaded;
                on_progress(downloaded, total_len);
            }
        }
        out.flush().await?;
        drop(out);
        on_progress(downloaded, total_len.or(Some(downloaded)));

        // Cryptographic SHA-256 verification against pinned Cloudflare release digest
        let actual_sha256 = hex::encode(hasher.finalize());
        if !actual_sha256.eq_ignore_ascii_case(expected_sha256) {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(MinDropError::Tunnel(format!(
                "cloudflared SHA-256 verification failed (expected {expected_sha256}, got {actual_sha256})"
            )));
        }

        atomic_replace_file(&tmp, &dest)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }

        Ok(dest)
    }

    pub async fn start_quick_tunnel(&self, local_port: u16) -> AppResult<RunningTunnel> {
        self.start_quick_tunnel_with_progress(
            local_port,
            CancellationToken::new(),
            |_, _, _| {},
            None,
        )
        .await
    }

    pub async fn start_quick_tunnel_with_progress<F>(
        &self,
        local_port: u16,
        cancel: CancellationToken,
        mut on_progress: F,
        on_unexpected_exit: Option<Box<dyn FnOnce(String) + Send + 'static>>,
    ) -> AppResult<RunningTunnel>
    where
        F: FnMut(&str, u64, Option<u64>),
    {
        let bin = self
            .ensure_binary_with_progress(cancel.clone(), |done, total| {
                on_progress("downloading_binary", done, total);
            })
            .await?;

        if cancel.is_cancelled() {
            return Err(MinDropError::Tunnel("Quick Tunnel start cancelled".into()));
        }

        on_progress("starting", 0, None);
        let mut cmd = Command::new(&bin);
        cmd.args([
            "tunnel",
            "--url",
            &format!("http://127.0.0.1:{local_port}"),
            "--no-autoupdate",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| MinDropError::Tunnel(format!("Failed to launch cloudflared: {e}")))?;

        #[cfg(windows)]
        let job = attach_kill_on_close_job(&child);

        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| MinDropError::Tunnel("Failed to capture cloudflared stderr".into()))?;

        let mut reader = BufReader::new(stderr).lines();
        let url_fut = async {
            while let Ok(Some(line)) = reader.next_line().await {
                if let Some(url) = extract_trycloudflare_url(&line) {
                    return Ok(url);
                }
            }
            Err(MinDropError::Tunnel(
                "cloudflared exited before assigning a trycloudflare.com URL".into(),
            ))
        };

        let wait_res = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                Err(MinDropError::Tunnel("Quick Tunnel start cancelled".into()))
            }
            r = tokio::time::timeout(Duration::from_secs(25), url_fut) => {
                match r {
                    Ok(Ok(u)) => Ok(u),
                    Ok(Err(e)) => {
                        let _ = child.kill().await;
                        Err(e)
                    }
                    Err(_) => {
                        let _ = child.kill().await;
                        Err(MinDropError::Tunnel(
                            "Timed out waiting for Cloudflare Quick Tunnel URL (25s)".into(),
                        ))
                    }
                }
            }
        };

        let public_url = wait_res?;

        // Drain stderr continuously so pipe never fills and stalls cloudflared
        tokio::spawn(async move {
            while let Ok(Some(_)) = reader.next_line().await {}
        });

        // Monitor child process health until explicit stop or unexpected crash
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let (done_tx, done_rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            #[cfg(windows)]
            let _job_guard = job;

            tokio::select! {
                _ = stop_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
                status = child.wait() => {
                    let msg = match status {
                        Ok(s) => format!("cloudflared exited unexpectedly ({s})"),
                        Err(e) => format!("cloudflared monitor error: {e}"),
                    };
                    if let Some(cb) = on_unexpected_exit {
                        cb(msg);
                    }
                }
            }
            let _ = done_tx.send(());
        });

        Ok(RunningTunnel {
            public_url,
            stop_tx: Some(stop_tx),
            done_rx: Some(done_rx),
        })
    }
}

fn extract_trycloudflare_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '|')
        .unwrap_or(rest.len());
    let candidate = &rest[..end];
    if candidate.contains(".trycloudflare.com") {
        Some(candidate.trim_end_matches('/').to_string())
    } else {
        None
    }
}

/// Returns `(download_url, expected_sha256_hex)` for the pinned `cloudflared` release.
pub fn pinned_download_for_platform() -> Option<(&'static str, &'static str)> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some((
            "https://github.com/cloudflare/cloudflared/releases/download/2026.12.1/cloudflared-windows-amd64.exe",
            "a2d069c637a199e208a83fc38247ae7cccd128d90d2335ed74f31224cb83db3b",
        ))
    }
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    {
        Some((
            "https://github.com/cloudflare/cloudflared/releases/download/2026.12.1/cloudflared-windows-386.exe",
            "a0ced322915f9daf6ec94d17c0873ee1b50a02a1f5a78768231bb0fdf7e0e34e",
        ))
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some((
            "https://github.com/cloudflare/cloudflared/releases/download/2026.12.1/cloudflared-linux-amd64",
            "0b11d07d65a43a66da5f9a883a8defe8aa5da0d69b4cfcf461601cd32cbf7657",
        ))
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Some((
            "https://github.com/cloudflare/cloudflared/releases/download/2026.12.1/cloudflared-linux-arm64",
            "b577984c074b37547753266775915340caf31b43893d26f62093bec172b89ae9",
        ))
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
    )))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_cloudflared_has_valid_sha256_and_url() {
        if let Some((url, sha)) = pinned_download_for_platform() {
            assert!(url.contains(PINNED_CLOUDFLARED_VERSION));
            assert_eq!(sha.len(), 64);
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert_eq!(
            extract_trycloudflare_url("INF |  https://demo-tunnel-123.trycloudflare.com/  |"),
            Some("https://demo-tunnel-123.trycloudflare.com".into())
        );
    }
}
