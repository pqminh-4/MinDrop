use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use tokio::sync::{mpsc, oneshot, Notify};
use tokio_util::sync::CancellationToken;

use crate::core::fs_utils::{
    atomic_replace_file, available_disk_space, resolve_unique_dest, sanitize_relative_path,
    scan_paths, to_long_path,
};
use crate::core::identity::{current_os_name, emoji_from_str, fingerprint_from_str};
use crate::core::resume::ResumeBitmap;
use crate::core::types::{
    FileManifestItem, IncomingOfferEvent, TextDropItem, TransferHistoryRow, TransferProgress,
    TrustedDevice,
};
use crate::error::{AppResult, MinDropError};
use crate::p2p::protocol::{
    read_control_msg, write_control_msg, ChunkHeader, ControlMsg, FileResumeHint, OfferKind,
    TransferAccept, TransferOffer, CHUNK_HEADER_LEN, DEFAULT_CHUNK_SIZE, MAX_CHUNK_SIZE,
    MAX_OFFER_FILES, MINDROP_ALPN, MIN_CHUNK_SIZE,
};
use crate::p2p::{P2pContext, PendingOfferSlot};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const OFFER_ACCEPT_TIMEOUT: Duration = Duration::from_secs(130);
const TEXT_ACCEPT_TIMEOUT: Duration = Duration::from_secs(95);

#[derive(Debug, Clone)]
pub struct OfferDecision {
    pub accept: bool,
    pub trust_sender: bool,
}

pub struct TransferControl {
    paused: AtomicBool,
    paused_since: Mutex<Option<Instant>>,
    accumulated_pause_ms: AtomicU64,
    resume_notify: Notify,
    cancel: CancellationToken,
}

impl TransferControl {
    pub fn new(cancel: CancellationToken) -> Self {
        Self {
            paused: AtomicBool::new(false),
            paused_since: Mutex::new(None),
            accumulated_pause_ms: AtomicU64::new(0),
            resume_notify: Notify::new(),
            cancel,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn pause(&self) {
        if !self.paused.swap(true, Ordering::SeqCst) {
            let mut slot = self.paused_since.lock().unwrap_or_else(|e| e.into_inner());
            *slot = Some(Instant::now());
        }
    }

    pub fn resume(&self) {
        if self.paused.swap(false, Ordering::SeqCst) {
            let mut slot = self.paused_since.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(since) = slot.take() {
                self.accumulated_pause_ms
                    .fetch_add(since.elapsed().as_millis() as u64, Ordering::Relaxed);
            }
            self.resume_notify.notify_waiters();
        }
    }

    pub fn active_elapsed_secs(&self, started_instant: Instant) -> f64 {
        let total_ms = started_instant.elapsed().as_millis() as u64;
        let mut paused_ms = self.accumulated_pause_ms.load(Ordering::Relaxed);
        if let Ok(slot) = self.paused_since.lock() {
            if let Some(since) = *slot {
                paused_ms = paused_ms.saturating_add(since.elapsed().as_millis() as u64);
            }
        }
        let active_ms = total_ms.saturating_sub(paused_ms).max(50);
        active_ms as f64 / 1000.0
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        self.resume_notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    pub async fn wait_if_paused(&self) -> AppResult<()> {
        while self.paused.load(Ordering::SeqCst) {
            if self.cancel.is_cancelled() {
                return Err(MinDropError::Transfer("Transfer cancelled".into()));
            }
            tokio::select! {
                _ = self.resume_notify.notified() => {},
                _ = self.cancel.cancelled() => {
                    return Err(MinDropError::Transfer("Transfer cancelled".into()));
                }
            }
        }
        if self.cancel.is_cancelled() {
            return Err(MinDropError::Transfer("Transfer cancelled".into()));
        }
        Ok(())
    }
}

/// Positional read from an already-open `File` without mutating any shared seek cursor.
fn read_exact_at(file: &File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut done = 0usize;
        while done < buf.len() {
            let n = file.seek_read(&mut buf[done..], offset + done as u64)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Unexpected EOF reading source chunk",
                ));
            }
            done += n;
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buf, offset)
    }
}

/// Positional write to an already-open `File` without mutating any shared seek cursor.
fn write_all_at(file: &File, offset: u64, buf: &[u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut done = 0usize;
        while done < buf.len() {
            let n = file.seek_write(&buf[done..], offset + done as u64)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "Zero bytes written to .mindrop.part",
                ));
            }
            done += n;
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(buf, offset)
    }
}

fn detect_transport_label(conn: &Connection) -> String {
    let paths = conn.paths();
    let has_direct_lan = paths.iter().any(|p| {
        if !p.is_selected() {
            return false;
        }
        if let TransportAddr::Ip(ip) = p.remote_addr() {
            return is_private_ip(ip.ip());
        }
        false
    });
    if has_direct_lan {
        return "lan_quic".to_string();
    }
    let has_direct_wan = paths
        .iter()
        .any(|p| p.is_selected() && p.remote_addr().is_ip());
    if has_direct_wan {
        "wan_p2p".to_string()
    } else {
        "wan_relay".to_string()
    }
}

fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

#[allow(clippy::too_many_arguments)]
async fn emit_send_failure(
    ctx: &P2pContext,
    transfer_id: &str,
    transport: &str,
    peer_name: &str,
    peer_id: &str,
    status: &str,
    total_bytes: u64,
    transferred_bytes: u64,
    current_file: &str,
    file_count: usize,
    completed_files: usize,
    verified_chunks: u64,
    total_chunks: u64,
    summary: &str,
    started_ms: i64,
    err_msg: String,
) {
    ctx.emit_progress(TransferProgress {
        id: transfer_id.to_string(),
        direction: "send".into(),
        transport: transport.to_string(),
        peer_name: peer_name.to_string(),
        peer_id: Some(peer_id.to_string()),
        status: status.to_string(),
        total_bytes,
        transferred_bytes,
        speed_bps: 0,
        eta_seconds: 0,
        current_file: current_file.to_string(),
        file_count,
        completed_files,
        verified_chunks,
        total_chunks,
        save_path: None,
        error: Some(err_msg),
    })
    .await;

    let _ = ctx.db.insert_history(&TransferHistoryRow {
        id: transfer_id.to_string(),
        direction: "send".into(),
        transport: transport.to_string(),
        peer_name: peer_name.to_string(),
        peer_id: Some(peer_id.to_string()),
        item_count: file_count as i64,
        total_bytes: total_bytes as i64,
        avg_speed_bps: 0,
        status: status.to_string(),
        save_path: None,
        summary: summary.to_string(),
        started_at: started_ms,
        finished_at: Some(Utc::now().timestamp_millis()),
    });
}

/// Sends files/folders with zero-copy 4 MiB streaming, BLAKE3 per-chunk verification,
/// resume skip negotiation, lock-free positional I/O, and multi-stream parallel QUIC transfer.
pub async fn send_files_over_connection(
    endpoint: Endpoint,
    addr: EndpointAddr,
    peer_name: String,
    transfer_id: String,
    paths: Vec<PathBuf>,
    ctx: P2pContext,
    control: Arc<TransferControl>,
) -> AppResult<()> {
    let started_ms = Utc::now().timestamp_millis();
    let settings = ctx.settings.read().await.clone();
    let chunk_size = DEFAULT_CHUNK_SIZE;
    let peer_id_str = addr.id.to_string();

    let (scanned, manifest, _staged, total_bytes) =
        tokio::task::spawn_blocking(move || scan_paths(&paths, chunk_size))
            .await
            .map_err(|e| MinDropError::Transfer(format!("Scan join error: {e}")))??;

    if scanned.is_empty() {
        return Err(MinDropError::Transfer("No files found to send".into()));
    }

    let total_chunks: u64 = manifest.iter().map(|m| m.total_chunks).sum();
    let first_name = manifest
        .first()
        .map(|m| m.relative_path.clone())
        .unwrap_or_default();
    let summary = if manifest.len() == 1 {
        first_name.clone()
    } else {
        format!("{} (+{} files)", first_name, manifest.len() - 1)
    };

    ctx.emit_progress(TransferProgress {
        id: transfer_id.clone(),
        direction: "send".into(),
        transport: "lan_quic".into(),
        peer_name: peer_name.clone(),
        peer_id: Some(peer_id_str.clone()),
        status: "pending".into(),
        total_bytes,
        transferred_bytes: 0,
        speed_bps: 0,
        eta_seconds: 0,
        current_file: first_name.clone(),
        file_count: manifest.len(),
        completed_files: 0,
        verified_chunks: 0,
        total_chunks,
        save_path: None,
        error: None,
    })
    .await;

    let cancel_tok = control.cancel_token();
    let conn_res = tokio::select! {
        _ = cancel_tok.cancelled() => {
            Err(MinDropError::Transfer("Transfer cancelled".into()))
        }
        r = tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(addr, MINDROP_ALPN)) => {
            match r {
                Ok(Ok(c)) => Ok(c),
                Ok(Err(e)) => Err(MinDropError::Network(format!("QUIC connect failed: {e}"))),
                Err(_) => Err(MinDropError::Network("QUIC connect timed out (30s)".into())),
            }
        }
    };
    let conn = match conn_res {
        Ok(c) => c,
        Err(err) => {
            let st = if control.is_cancelled() {
                "cancelled"
            } else {
                "failed"
            };
            emit_send_failure(
                &ctx,
                &transfer_id,
                "lan_quic",
                &peer_name,
                &peer_id_str,
                st,
                total_bytes,
                0,
                &first_name,
                manifest.len(),
                0,
                0,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    let transport = detect_transport_label(&conn);
    let bi_res = conn
        .open_bi()
        .await
        .map_err(|e| MinDropError::Network(format!("Open control stream failed: {e}")));
    let (mut ctrl_send, mut ctrl_recv) = match bi_res {
        Ok(pair) => pair,
        Err(err) => {
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                "failed",
                total_bytes,
                0,
                &first_name,
                manifest.len(),
                0,
                0,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    let offer = TransferOffer {
        transfer_id: transfer_id.clone(),
        sender_name: settings.device_name.clone(),
        sender_os: current_os_name(),
        chunk_size,
        total_bytes,
        items: manifest.clone(),
        kind: OfferKind::Files,
    };
    if let Err(err) = write_control_msg(&mut ctrl_send, &ControlMsg::Offer(offer)).await {
        emit_send_failure(
            &ctx,
            &transfer_id,
            &transport,
            &peer_name,
            &peer_id_str,
            "failed",
            total_bytes,
            0,
            &first_name,
            manifest.len(),
            0,
            0,
            total_chunks,
            &summary,
            started_ms,
            err.to_string(),
        )
        .await;
        return Err(err);
    }

    let accept_res = tokio::select! {
        _ = cancel_tok.cancelled() => {
            let _ = write_control_msg(&mut ctrl_send, &ControlMsg::Cancel { reason: "Cancelled by sender".into() }).await;
            Err(MinDropError::Transfer("Transfer cancelled".into()))
        }
        r = tokio::time::timeout(OFFER_ACCEPT_TIMEOUT, read_control_msg(&mut ctrl_recv)) => {
            match r {
                Ok(Ok(m)) => Ok(m),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(MinDropError::Transfer("Timed out waiting for recipient response".into())),
            }
        }
    };
    let accept_msg = match accept_res {
        Ok(m) => m,
        Err(err) => {
            let st = if control.is_cancelled() {
                "cancelled"
            } else {
                "failed"
            };
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                st,
                total_bytes,
                0,
                &first_name,
                manifest.len(),
                0,
                0,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    let accept = match accept_msg {
        ControlMsg::Accept(a) => a,
        ControlMsg::Cancel { reason } => {
            let err = MinDropError::Transfer(format!("Peer cancelled: {reason}"));
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                "cancelled",
                total_bytes,
                0,
                &first_name,
                manifest.len(),
                0,
                0,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
        _ => {
            let err = MinDropError::Transfer("Unexpected control response".into());
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                "failed",
                total_bytes,
                0,
                &first_name,
                manifest.len(),
                0,
                0,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    if !accept.accepted {
        let reason = accept
            .reason
            .unwrap_or_else(|| "Declined by recipient".into());
        emit_send_failure(
            &ctx,
            &transfer_id,
            &transport,
            &peer_name,
            &peer_id_str,
            "cancelled",
            total_bytes,
            0,
            &first_name,
            manifest.len(),
            0,
            0,
            total_chunks,
            &summary,
            started_ms,
            reason.clone(),
        )
        .await;
        return Err(MinDropError::Transfer(reason));
    }

    // Build resume skip map from receiver hints
    let mut skip_map: HashMap<u32, HashSet<u64>> = HashMap::new();
    for hint in accept.resume_hints {
        skip_map.insert(hint.file_index, hint.completed_chunks.into_iter().collect());
    }

    // Build job queue of (file_index, chunk_index) for missing chunks only
    let mut queue = VecDeque::new();
    let mut already_bytes: u64 = 0;
    let mut already_chunks: u64 = 0;
    let mut remaining_per_file: HashMap<u32, u64> = HashMap::new();
    let mut initial_completed_files: usize = 0;

    for item in &manifest {
        let done_set = skip_map.get(&item.file_index);
        let mut rem_for_file = 0u64;
        for c_idx in 0..item.total_chunks {
            if done_set.map(|s| s.contains(&c_idx)).unwrap_or(false) {
                let offset = c_idx * (chunk_size as u64);
                let len = (item.size_bytes.saturating_sub(offset)).min(chunk_size as u64);
                already_bytes += len;
                already_chunks += 1;
            } else {
                queue.push_back((item.file_index, c_idx));
                rem_for_file += 1;
            }
        }
        if rem_for_file == 0 {
            initial_completed_files += 1;
        } else {
            remaining_per_file.insert(item.file_index, rem_for_file);
        }
    }

    // Pre-open source files once so parallel workers perform lock-free positional reads
    let open_files_res = tokio::task::spawn_blocking(move || -> AppResult<HashMap<u32, Arc<File>>> {
        let mut map = HashMap::with_capacity(scanned.len());
        for f in scanned {
            let handle = File::open(to_long_path(&f.absolute_path))?;
            map.insert(f.file_index, Arc::new(handle));
        }
        Ok(map)
    })
    .await
    .map_err(|e| MinDropError::Transfer(format!("Open source files join error: {e}")))?;

    let open_files = match open_files_res {
        Ok(m) => Arc::new(m),
        Err(err) => {
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                "failed",
                total_bytes,
                already_bytes,
                &first_name,
                manifest.len(),
                initial_completed_files,
                already_chunks,
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    let queue = Arc::new(Mutex::new(queue));
    let remaining_per_file = Arc::new(Mutex::new(remaining_per_file));
    let manifest_map: Arc<HashMap<u32, FileManifestItem>> = Arc::new(
        manifest
            .iter()
            .map(|m| (m.file_index, m.clone()))
            .collect(),
    );

    let transferred_bytes = Arc::new(AtomicU64::new(already_bytes));
    let verified_chunks = Arc::new(AtomicU64::new(already_chunks));
    let completed_files = Arc::new(AtomicUsize::new(initial_completed_files));
    let session_bytes = Arc::new(AtomicU64::new(0));
    let started_instant = Instant::now();
    let current_file_name = Arc::new(Mutex::new(first_name.clone()));

    let worker_count = (settings.parallel_streams.clamp(1, 4) as usize)
        .min(queue.lock().unwrap().len().max(1));
    let bw_limit_bps: u64 = if settings.bandwidth_limit_mbps > 0 {
        (settings.bandwidth_limit_mbps as u64) * 1_000_000 / 8
    } else {
        0
    };

    // Progress reporter task (respects paused state cleanly)
    let prog_cancel = CancellationToken::new();
    let prog_handle = {
        let prog_cancel = prog_cancel.clone();
        let ctx = ctx.clone();
        let control = control.clone();
        let transfer_id = transfer_id.clone();
        let transport = transport.clone();
        let peer_name = peer_name.clone();
        let peer_id_str = peer_id_str.clone();
        let transferred_bytes = transferred_bytes.clone();
        let verified_chunks = verified_chunks.clone();
        let completed_files = completed_files.clone();
        let session_bytes = session_bytes.clone();
        let current_file_name = current_file_name.clone();
        let file_count = manifest.len();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(150));
            loop {
                tokio::select! {
                    _ = prog_cancel.cancelled() => break,
                    _ = interval.tick() => {
                        let done = transferred_bytes.load(Ordering::Relaxed);
                        let is_paused = control.is_paused();
                        let (speed, eta, status_str) = if is_paused {
                            (0u64, 0u64, "paused")
                        } else {
                            let sess = session_bytes.load(Ordering::Relaxed);
                            let elapsed = control.active_elapsed_secs(started_instant);
                            let spd = (sess as f64 / elapsed) as u64;
                            let rem_eta = total_bytes.saturating_sub(done).checked_div(spd).unwrap_or(0);
                            (spd, rem_eta, "active")
                        };
                        let cur = current_file_name
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        ctx.emit_progress(TransferProgress {
                            id: transfer_id.clone(),
                            direction: "send".into(),
                            transport: transport.clone(),
                            peer_name: peer_name.clone(),
                            peer_id: Some(peer_id_str.clone()),
                            status: status_str.into(),
                            total_bytes,
                            transferred_bytes: done,
                            speed_bps: speed,
                            eta_seconds: eta,
                            current_file: cur,
                            file_count,
                            completed_files: completed_files.load(Ordering::Relaxed),
                            verified_chunks: verified_chunks.load(Ordering::Relaxed),
                            total_chunks,
                            save_path: None,
                            error: None,
                        })
                        .await;
                    }
                }
            }
        })
    };

    // Spawn parallel QUIC uni-stream workers
    let mut workers = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let conn = conn.clone();
        let queue = queue.clone();
        let open_files = open_files.clone();
        let manifest_map = manifest_map.clone();
        let remaining_per_file = remaining_per_file.clone();
        let control = control.clone();
        let transferred_bytes = transferred_bytes.clone();
        let verified_chunks = verified_chunks.clone();
        let completed_files = completed_files.clone();
        let session_bytes = session_bytes.clone();
        let current_file_name = current_file_name.clone();

        workers.push(tokio::spawn(async move {
            let mut send_stream = conn
                .open_uni()
                .await
                .map_err(|e| MinDropError::Network(format!("Open QUIC data stream failed: {e}")))?;

            loop {
                control.wait_if_paused().await?;
                let next_job = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                let Some((file_idx, chunk_idx)) = next_job else {
                    break;
                };

                let chunk_started = Instant::now();
                let file_handle = open_files
                    .get(&file_idx)
                    .cloned()
                    .ok_or_else(|| MinDropError::Transfer("Missing open source file".into()))?;
                let item = manifest_map
                    .get(&file_idx)
                    .ok_or_else(|| MinDropError::Transfer("Missing manifest item".into()))?
                    .clone();
                {
                    *current_file_name.lock().unwrap_or_else(|e| e.into_inner()) =
                        item.relative_path.clone();
                }

                let offset = chunk_idx * (chunk_size as u64);
                let expected_len =
                    (item.size_bytes.saturating_sub(offset)).min(chunk_size as u64) as usize;

                let (chunk_data, hash) =
                    tokio::task::spawn_blocking(move || -> AppResult<(Vec<u8>, [u8; 32])> {
                        let mut buf = vec![0u8; expected_len];
                        read_exact_at(&file_handle, offset, &mut buf)?;
                        let digest = *blake3::hash(&buf).as_bytes();
                        Ok((buf, digest))
                    })
                    .await
                    .map_err(|e| MinDropError::Transfer(format!("Disk read task failed: {e}")))??;

                let header = ChunkHeader {
                    file_index: file_idx,
                    chunk_index: chunk_idx,
                    payload_len: chunk_data.len() as u32,
                    blake3_hash: hash,
                };
                send_stream
                    .write_all(&header.encode())
                    .await
                    .map_err(|e| MinDropError::Network(format!("QUIC header write failed: {e}")))?;
                send_stream
                    .write_all(&chunk_data)
                    .await
                    .map_err(|e| MinDropError::Network(format!("QUIC chunk write failed: {e}")))?;

                let len = chunk_data.len() as u64;
                transferred_bytes.fetch_add(len, Ordering::Relaxed);
                session_bytes.fetch_add(len, Ordering::Relaxed);
                verified_chunks.fetch_add(1, Ordering::Relaxed);

                {
                    let mut rem_map = remaining_per_file.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(rem) = rem_map.get_mut(&file_idx) {
                        *rem = rem.saturating_sub(1);
                        if *rem == 0 {
                            completed_files.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }

                // Accurate, cancellable per-worker bandwidth limiter (subtracts actual elapsed I/O + send time)
                if bw_limit_bps > 0 {
                    let per_worker_bps = (bw_limit_bps / worker_count as u64).max(64 * 1024);
                    let ideal = Duration::from_secs_f64(len as f64 / per_worker_bps as f64);
                    let spent = chunk_started.elapsed();
                    if let Some(sleep_dur) = ideal.checked_sub(spent) {
                        if sleep_dur > Duration::from_millis(2) {
                            let cancel_tok = control.cancel_token();
                            tokio::select! {
                                _ = cancel_tok.cancelled() => {
                                    return Err(MinDropError::Transfer("Transfer cancelled".into()));
                                }
                                _ = tokio::time::sleep(sleep_dur) => {}
                            }
                        }
                    }
                }
            }

            send_stream
                .finish()
                .map_err(|e| MinDropError::Network(format!("QUIC finish failed: {e}")))?;
            Ok::<(), MinDropError>(())
        }));
    }

    let mut worker_err: Option<MinDropError> = None;
    for w in workers {
        match w.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if worker_err.is_none() {
                    worker_err = Some(e);
                }
            }
            Err(e) => {
                if worker_err.is_none() {
                    worker_err = Some(MinDropError::Transfer(format!("Worker panicked: {e}")));
                }
            }
        }
    }

    prog_cancel.cancel();
    let _ = prog_handle.await;
    drop(open_files);

    if let Some(err) = worker_err {
        let status = if control.is_cancelled() {
            "cancelled"
        } else {
            "failed"
        };
        let _ = write_control_msg(
            &mut ctrl_send,
            &ControlMsg::Cancel {
                reason: err.to_string(),
            },
        )
        .await;
        let cur_name = current_file_name
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        emit_send_failure(
            &ctx,
            &transfer_id,
            &transport,
            &peer_name,
            &peer_id_str,
            status,
            total_bytes,
            transferred_bytes.load(Ordering::Relaxed),
            &cur_name,
            manifest.len(),
            completed_files.load(Ordering::Relaxed),
            verified_chunks.load(Ordering::Relaxed),
            total_chunks,
            &summary,
            started_ms,
            err.to_string(),
        )
        .await;
        return Err(err);
    }

    // Wait for receiver Complete confirmation, then cleanly close QUIC connection
    let final_msg_res = read_control_msg(&mut ctrl_recv).await;
    let _ = ctrl_send.finish();
    conn.close(0u32.into(), b"done");
    let final_msg = match final_msg_res {
        Ok(m) => m,
        Err(err) => {
            let cur_name = current_file_name
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            emit_send_failure(
                &ctx,
                &transfer_id,
                &transport,
                &peer_name,
                &peer_id_str,
                "failed",
                total_bytes,
                transferred_bytes.load(Ordering::Relaxed),
                &cur_name,
                manifest.len(),
                completed_files.load(Ordering::Relaxed),
                verified_chunks.load(Ordering::Relaxed),
                total_chunks,
                &summary,
                started_ms,
                err.to_string(),
            )
            .await;
            return Err(err);
        }
    };

    if let ControlMsg::Cancel { reason } = final_msg {
        let err = MinDropError::Transfer(format!("Receiver aborted: {reason}"));
        let cur_name = current_file_name
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        emit_send_failure(
            &ctx,
            &transfer_id,
            &transport,
            &peer_name,
            &peer_id_str,
            "cancelled",
            total_bytes,
            transferred_bytes.load(Ordering::Relaxed),
            &cur_name,
            manifest.len(),
            completed_files.load(Ordering::Relaxed),
            verified_chunks.load(Ordering::Relaxed),
            total_chunks,
            &summary,
            started_ms,
            err.to_string(),
        )
        .await;
        return Err(err);
    }

    let elapsed = control.active_elapsed_secs(started_instant).max(0.01);
    let avg_speed = (session_bytes.load(Ordering::Relaxed) as f64 / elapsed) as u64;

    let cur_name_done = current_file_name
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    ctx.emit_progress(TransferProgress {
        id: transfer_id.clone(),
        direction: "send".into(),
        transport: transport.clone(),
        peer_name: peer_name.clone(),
        peer_id: Some(peer_id_str.clone()),
        status: "completed".into(),
        total_bytes,
        transferred_bytes: total_bytes,
        speed_bps: avg_speed,
        eta_seconds: 0,
        current_file: cur_name_done,
        file_count: manifest.len(),
        completed_files: manifest.len(),
        verified_chunks: total_chunks,
        total_chunks,
        save_path: None,
        error: None,
    })
    .await;

    let _ = ctx.db.insert_history(&TransferHistoryRow {
        id: transfer_id,
        direction: "send".into(),
        transport,
        peer_name,
        peer_id: Some(peer_id_str),
        item_count: manifest.len() as i64,
        total_bytes: total_bytes as i64,
        avg_speed_bps: avg_speed as i64,
        status: "completed".into(),
        save_path: None,
        summary,
        started_at: started_ms,
        finished_at: Some(Utc::now().timestamp_millis()),
    });
    Ok(())
}

/// Sends a lightweight E2EE Text/Clipboard drop over Iroh QUIC.
pub async fn send_text_over_connection(
    endpoint: Endpoint,
    addr: EndpointAddr,
    peer_name: String,
    content: String,
    ctx: P2pContext,
) -> AppResult<TextDropItem> {
    let settings = ctx.settings.read().await.clone();
    let conn = tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(addr, MINDROP_ALPN))
        .await
        .map_err(|_| MinDropError::Network("Connect for text drop timed out (30s)".into()))?
        .map_err(|e| MinDropError::Network(format!("Connect for text drop failed: {e}")))?;

    let (mut ctrl_send, mut ctrl_recv) = conn
        .open_bi()
        .await
        .map_err(|e| MinDropError::Network(format!("Open control stream failed: {e}")))?;

    let transfer_id = uuid::Uuid::new_v4().to_string();
    let offer = TransferOffer {
        transfer_id: transfer_id.clone(),
        sender_name: settings.device_name,
        sender_os: current_os_name(),
        chunk_size: DEFAULT_CHUNK_SIZE,
        total_bytes: content.len() as u64,
        items: vec![],
        kind: OfferKind::Text {
            content: content.clone(),
        },
    };
    write_control_msg(&mut ctrl_send, &ControlMsg::Offer(offer)).await?;
    let reply = tokio::time::timeout(TEXT_ACCEPT_TIMEOUT, read_control_msg(&mut ctrl_recv))
        .await
        .map_err(|_| MinDropError::Transfer("Timed out waiting for text drop acceptance".into()))??;
    let _ = ctrl_send.finish();
    conn.close(0u32.into(), b"done");
    if let ControlMsg::Accept(a) = reply {
        if !a.accepted {
            return Err(MinDropError::Transfer(
                a.reason.unwrap_or_else(|| "Text drop declined".into()),
            ));
        }
    }

    let record = TextDropItem {
        id: transfer_id,
        direction: "send".into(),
        peer_name,
        content,
        created_at: Utc::now().timestamp_millis(),
        auto_copied: false,
    };
    let _ = ctx.db.insert_text_drop(&record);
    Ok(record)
}

struct ActiveReceiveFile {
    final_path: PathBuf,
    part_path: PathBuf,
    state_path: PathBuf,
    file_handle: Option<Arc<File>>,
    size_bytes: u64,
    bitmap: ResumeBitmap,
    dirty_chunks: u32,
    was_complete: bool,
}

async fn reject_offer_and_close(
    ctrl_send: &mut iroh::endpoint::SendStream,
    conn: &Connection,
    transfer_id: String,
    reason: String,
) {
    let _ = write_control_msg(
        ctrl_send,
        &ControlMsg::Accept(TransferAccept {
            transfer_id,
            accepted: false,
            reason: Some(reason),
            resume_hints: vec![],
        }),
    )
    .await;
    let _ = ctrl_send.finish();
    let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
}

/// Handles an incoming Iroh QUIC connection (either Files or Text Drop).
pub async fn handle_incoming_connection(conn: Connection, ctx: P2pContext) -> AppResult<()> {
    let remote_id = conn.remote_id().to_string();
    let transport = detect_transport_label(&conn);
    let (mut ctrl_send, mut ctrl_recv) = conn
        .accept_bi()
        .await
        .map_err(|e| MinDropError::Network(format!("Accept control stream failed: {e}")))?;

    let first_msg = read_control_msg(&mut ctrl_recv).await?;
    let offer = match first_msg {
        ControlMsg::Offer(o) => o,
        _ => return Err(MinDropError::Transfer("Expected TransferOffer".into())),
    };

    let settings = ctx.settings.read().await.clone();
    let trusted_entry = ctx.db.get_trusted_device(&remote_id).ok().flatten();
    let is_trusted = trusted_entry.is_some();

    // Handle Text Drop immediately
    if let OfferKind::Text { content } = offer.kind {
        let auto_copy = trusted_entry
            .as_ref()
            .map(|d| d.auto_copy_clipboard && settings.auto_copy_trusted_clipboard)
            .unwrap_or(false);
        let auto_accept = is_trusted && settings.auto_accept_trusted;

        let accepted = if auto_accept {
            let _ = ctx.db.touch_trusted_device(&remote_id);
            true
        } else {
            let (tx, rx) = oneshot::channel();
            ctx.pending_offers.write().await.insert(
                offer.transfer_id.clone(),
                PendingOfferSlot {
                    tx,
                    sender_id: remote_id.clone(),
                    sender_name: offer.sender_name.clone(),
                    sender_os: offer.sender_os.clone(),
                },
            );
            ctx.sink.on_incoming_offer(IncomingOfferEvent {
                transfer_id: offer.transfer_id.clone(),
                sender_id: remote_id.clone(),
                sender_name: offer.sender_name.clone(),
                sender_os: offer.sender_os.clone(),
                fingerprint: fingerprint_from_str(&remote_id),
                emoji_code: emoji_from_str(&remote_id),
                is_trusted,
                kind: "text".into(),
                total_bytes: content.len() as u64,
                items: vec![],
                text_preview: Some(content.chars().take(240).collect()),
            });
            match tokio::time::timeout(Duration::from_secs(90), rx).await {
                Ok(Ok(decision)) => {
                    if decision.accept && decision.trust_sender {
                        let _ = upsert_trusted(&ctx, &remote_id, &offer.sender_name, &offer.sender_os);
                    }
                    decision.accept
                }
                _ => {
                    ctx.pending_offers.write().await.remove(&offer.transfer_id);
                    false
                }
            }
        };

        write_control_msg(
            &mut ctrl_send,
            &ControlMsg::Accept(TransferAccept {
                transfer_id: offer.transfer_id.clone(),
                accepted,
                reason: if accepted { None } else { Some("Declined".into()) },
                resume_hints: vec![],
            }),
        )
        .await?;
        let _ = ctrl_send.finish();

        if accepted {
            let item = TextDropItem {
                id: offer.transfer_id,
                direction: "receive".into(),
                peer_name: offer.sender_name,
                content,
                created_at: Utc::now().timestamp_millis(),
                auto_copied: auto_copy,
            };
            let _ = ctx.db.insert_text_drop(&item);
            ctx.sink.on_text_received(item);
        }
        let _ = tokio::time::timeout(Duration::from_secs(3), conn.closed()).await;
        return Ok(());
    }

    // Strict manifest validation BEFORE prompting user or touching disk (BUG-01)
    if offer.chunk_size < MIN_CHUNK_SIZE || offer.chunk_size > MAX_CHUNK_SIZE {
        let reason = format!(
            "Invalid chunk size {} (allowed {}..={})",
            offer.chunk_size, MIN_CHUNK_SIZE, MAX_CHUNK_SIZE
        );
        reject_offer_and_close(&mut ctrl_send, &conn, offer.transfer_id, reason.clone()).await;
        return Err(MinDropError::Transfer(reason));
    }

    if offer.items.is_empty() || offer.items.len() > MAX_OFFER_FILES {
        let reason = format!(
            "Invalid file count {} (allowed 1..={})",
            offer.items.len(),
            MAX_OFFER_FILES
        );
        reject_offer_and_close(&mut ctrl_send, &conn, offer.transfer_id, reason.clone()).await;
        return Err(MinDropError::Transfer(reason));
    }

    let mut seen_indices = HashSet::with_capacity(offer.items.len());
    let mut verified_total_bytes: u64 = 0;
    let mut verified_total_chunks: u64 = 0;
    for item in &offer.items {
        if !seen_indices.insert(item.file_index) {
            let reason = format!("Duplicate file_index {} in manifest", item.file_index);
            reject_offer_and_close(&mut ctrl_send, &conn, offer.transfer_id, reason.clone()).await;
            return Err(MinDropError::Transfer(reason));
        }
        sanitize_relative_path(&item.relative_path)?;
        verified_total_bytes = verified_total_bytes.saturating_add(item.size_bytes);
        let chunks = if item.size_bytes == 0 {
            0
        } else {
            item.size_bytes.div_ceil(offer.chunk_size as u64)
        };
        verified_total_chunks = verified_total_chunks.saturating_add(chunks);
    }

    // Handle Files Transfer Offer
    let auto_accept = trusted_entry
        .as_ref()
        .map(|d| d.auto_accept_files && settings.auto_accept_trusted)
        .unwrap_or(false);

    let decision = if auto_accept {
        let _ = ctx.db.touch_trusted_device(&remote_id);
        OfferDecision {
            accept: true,
            trust_sender: false,
        }
    } else {
        let (tx, rx) = oneshot::channel();
        ctx.pending_offers.write().await.insert(
            offer.transfer_id.clone(),
            PendingOfferSlot {
                tx,
                sender_id: remote_id.clone(),
                sender_name: offer.sender_name.clone(),
                sender_os: offer.sender_os.clone(),
            },
        );
        ctx.sink.on_incoming_offer(IncomingOfferEvent {
            transfer_id: offer.transfer_id.clone(),
            sender_id: remote_id.clone(),
            sender_name: offer.sender_name.clone(),
            sender_os: offer.sender_os.clone(),
            fingerprint: fingerprint_from_str(&remote_id),
            emoji_code: emoji_from_str(&remote_id),
            is_trusted,
            kind: "files".into(),
            total_bytes: verified_total_bytes,
            items: offer.items.clone(),
            text_preview: None,
        });
        match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(d)) => d,
            _ => {
                ctx.pending_offers.write().await.remove(&offer.transfer_id);
                OfferDecision {
                    accept: false,
                    trust_sender: false,
                }
            }
        }
    };

    if !decision.accept {
        reject_offer_and_close(
            &mut ctrl_send,
            &conn,
            offer.transfer_id,
            "Declined by user".into(),
        )
        .await;
        return Ok(());
    }

    if decision.trust_sender {
        let _ = upsert_trusted(&ctx, &remote_id, &offer.sender_name, &offer.sender_os);
    }

    let base_dir = PathBuf::from(&settings.download_dir);
    fs::create_dir_all(&base_dir)?;

    // Pre-check disk space before pre-allocating .mindrop.part files
    if let Some(available) = available_disk_space(&base_dir) {
        if verified_total_bytes > available {
            let err = MinDropError::InsufficientDiskSpace {
                required: verified_total_bytes,
                available,
            };
            reject_offer_and_close(&mut ctrl_send, &conn, offer.transfer_id, err.to_string()).await;
            return Err(err);
        }
    }

    let mut file_states: HashMap<u32, Arc<Mutex<ActiveReceiveFile>>> = HashMap::new();
    let mut resume_hints: Vec<FileResumeHint> = Vec::new();
    let mut initial_done_bytes: u64 = 0;
    let mut initial_done_chunks: u64 = 0;
    let mut initial_completed_files: usize = 0;
    let mut first_dest_path: Option<PathBuf> = None;
    let mut claimed_dests: HashSet<PathBuf> = HashSet::new();

    for item in &offer.items {
        let rel = sanitize_relative_path(&item.relative_path)?;
        let candidate_final = base_dir.join(&rel);
        if let Some(parent) = candidate_final.parent() {
            fs::create_dir_all(to_long_path(parent))?;
        }

        // Check if an existing partial resume matches this exact file name & size
        let state_check = ResumeBitmap::state_path(&candidate_final);
        let part_check = ResumeBitmap::part_path(&candidate_final);
        let can_resume_in_place = !claimed_dests.contains(&candidate_final)
            && state_check.exists()
            && part_check.exists()
            && ResumeBitmap::load(&state_check)
                .map(|b| b.file_size == item.size_bytes && b.chunk_size == offer.chunk_size)
                .unwrap_or(false);

        let mut final_path = if can_resume_in_place {
            candidate_final
        } else {
            resolve_unique_dest(&candidate_final)
        };
        while !claimed_dests.insert(final_path.clone()) {
            let alt = final_path.with_file_name(format!(
                "{}_{}",
                item.file_index,
                final_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file")
            ));
            final_path = resolve_unique_dest(&alt);
        }

        if first_dest_path.is_none() {
            first_dest_path = Some(final_path.clone());
        }

        let part_path = ResumeBitmap::part_path(&final_path);
        let state_path = ResumeBitmap::state_path(&final_path);
        let bitmap = ResumeBitmap::load_or_new(
            &state_path,
            &offer.transfer_id,
            item.size_bytes,
            offer.chunk_size,
        );

        let completed = bitmap.completed_chunk_indices();
        initial_done_bytes += bitmap.completed_bytes();
        initial_done_chunks += completed.len() as u64;
        let already_complete = bitmap.is_complete();
        if already_complete {
            initial_completed_files += 1;
        }

        if !completed.is_empty() {
            resume_hints.push(FileResumeHint {
                file_index: item.file_index,
                completed_chunks: completed,
            });
        }

        // Open .mindrop.part with explicit truncate(false) so existing resumed chunks stay intact
        let part_file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(to_long_path(&part_path))?;
        part_file.set_len(item.size_bytes)?;
        bitmap.save_atomic(&state_path)?;

        file_states.insert(
            item.file_index,
            Arc::new(Mutex::new(ActiveReceiveFile {
                final_path,
                part_path,
                state_path,
                file_handle: Some(Arc::new(part_file)),
                size_bytes: item.size_bytes,
                bitmap,
                dirty_chunks: 0,
                was_complete: already_complete,
            })),
        );
    }

    write_control_msg(
        &mut ctrl_send,
        &ControlMsg::Accept(TransferAccept {
            transfer_id: offer.transfer_id.clone(),
            accepted: true,
            reason: None,
            resume_hints,
        }),
    )
    .await?;

    let started_ms = Utc::now().timestamp_millis();
    let started_instant = Instant::now();
    let total_chunks = verified_total_chunks;
    let received_bytes = Arc::new(AtomicU64::new(initial_done_bytes));
    let session_bytes = Arc::new(AtomicU64::new(0));
    let verified_chunks = Arc::new(AtomicU64::new(initial_done_chunks));
    let completed_files = Arc::new(AtomicUsize::new(initial_completed_files));
    let current_file = Arc::new(Mutex::new(
        offer
            .items
            .first()
            .map(|i| i.relative_path.clone())
            .unwrap_or_default(),
    ));
    let file_states = Arc::new(file_states);
    let item_names: Arc<HashMap<u32, String>> = Arc::new(
        offer
            .items
            .iter()
            .map(|i| (i.file_index, i.relative_path.clone()))
            .collect(),
    );
    let cancel = CancellationToken::new();
    let control = Arc::new(TransferControl::new(cancel.clone()));
    ctx.active_controls
        .write()
        .await
        .insert(offer.transfer_id.clone(), control.clone());

    let save_dir_str = first_dest_path
        .as_ref()
        .and_then(|p| p.parent())
        .unwrap_or(&base_dir)
        .to_string_lossy()
        .to_string();

    // Progress emitter loop (respects paused state cleanly)
    let prog_cancel = CancellationToken::new();
    let prog_task = {
        let prog_cancel = prog_cancel.clone();
        let ctx = ctx.clone();
        let control = control.clone();
        let tid = offer.transfer_id.clone();
        let transport = transport.clone();
        let sender_name = offer.sender_name.clone();
        let remote_id = remote_id.clone();
        let received_bytes = received_bytes.clone();
        let session_bytes = session_bytes.clone();
        let verified_chunks = verified_chunks.clone();
        let completed_files = completed_files.clone();
        let current_file = current_file.clone();
        let total_bytes = verified_total_bytes;
        let file_count = offer.items.len();
        let save_dir_str = save_dir_str.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(150));
            loop {
                tokio::select! {
                    _ = prog_cancel.cancelled() => break,
                    _ = interval.tick() => {
                        let done = received_bytes.load(Ordering::Relaxed);
                        let is_paused = control.is_paused();
                        let (speed, eta, status_str) = if is_paused {
                            (0u64, 0u64, "paused")
                        } else {
                            let sess = session_bytes.load(Ordering::Relaxed);
                            let elapsed = control.active_elapsed_secs(started_instant);
                            let spd = (sess as f64 / elapsed) as u64;
                            let rem_eta = total_bytes.saturating_sub(done).checked_div(spd).unwrap_or(0);
                            (spd, rem_eta, "active")
                        };
                        let cur_file_snap = current_file
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        ctx.emit_progress(TransferProgress {
                            id: tid.clone(),
                            direction: "receive".into(),
                            transport: transport.clone(),
                            peer_name: sender_name.clone(),
                            peer_id: Some(remote_id.clone()),
                            status: status_str.into(),
                            total_bytes,
                            transferred_bytes: done,
                            speed_bps: speed,
                            eta_seconds: eta,
                            current_file: cur_file_snap,
                            file_count,
                            completed_files: completed_files.load(Ordering::Relaxed),
                            verified_chunks: verified_chunks.load(Ordering::Relaxed),
                            total_chunks,
                            save_path: Some(save_dir_str.clone()),
                            error: None,
                        })
                        .await;
                    }
                }
            }
        })
    };

    // Dedicated cancel-safe control reader task (BUG-02 fix)
    let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<AppResult<ControlMsg>>(8);
    let ctrl_reader_task = tokio::spawn(async move {
        loop {
            match read_control_msg(&mut ctrl_recv).await {
                Ok(msg) => {
                    if ctrl_tx.send(Ok(msg)).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = ctrl_tx.send(Err(e)).await;
                    break;
                }
            }
        }
    });

    // Accept incoming QUIC data uni-streams concurrently until all chunks are verified
    let chunk_size = offer.chunk_size;
    let mut stream_handles = Vec::new();
    let mut receive_error: Option<MinDropError> = None;
    let done_notify = Arc::new(Notify::new());

    while verified_chunks.load(Ordering::Acquire) < total_chunks {
        tokio::select! {
            _ = done_notify.notified() => {
                if verified_chunks.load(Ordering::Acquire) >= total_chunks {
                    break;
                }
            }
            _ = cancel.cancelled() => {
                receive_error = Some(MinDropError::Transfer("Cancelled by user".into()));
                break;
            }
            ctrl_opt = ctrl_rx.recv() => {
                match ctrl_opt {
                    Some(Ok(ControlMsg::Cancel { reason })) => {
                        receive_error = Some(MinDropError::Transfer(format!("Sender cancelled: {reason}")));
                        cancel.cancel();
                        break;
                    }
                    Some(Err(_)) | None => {
                        if verified_chunks.load(Ordering::Acquire) < total_chunks {
                            cancel.cancel();
                        }
                        break;
                    }
                    _ => {}
                }
            }
            uni_res = conn.accept_uni() => {
                match uni_res {
                    Ok(mut recv_stream) => {
                        let file_states = file_states.clone();
                        let item_names = item_names.clone();
                        let received_bytes = received_bytes.clone();
                        let session_bytes = session_bytes.clone();
                        let verified_chunks = verified_chunks.clone();
                        let completed_files = completed_files.clone();
                        let current_file = current_file.clone();
                        let control_child = control.clone();
                        let cancel_child = cancel.clone();
                        let done_notify_child = done_notify.clone();

                        stream_handles.push(tokio::spawn(async move {
                            let res: AppResult<()> = async {
                                loop {
                                    // True 2-way pause: pauses stream reads & triggers QUIC flow-control backpressure
                                    control_child.wait_if_paused().await?;

                                    let mut hdr_buf = [0u8; CHUNK_HEADER_LEN];
                                    match recv_stream.read_exact(&mut hdr_buf).await {
                                        Ok(_) => {}
                                        Err(iroh::endpoint::ReadExactError::FinishedEarly(0)) => break,
                                        Err(e) => {
                                            return Err(MinDropError::Network(format!("Chunk header read failed: {e}")));
                                        }
                                    }
                                    let hdr = ChunkHeader::decode(&hdr_buf)?;
                                    if hdr.payload_len > chunk_size {
                                        return Err(MinDropError::Transfer("Chunk exceeds negotiated size".into()));
                                    }
                                    let mut payload = vec![0u8; hdr.payload_len as usize];
                                    recv_stream
                                        .read_exact(&mut payload)
                                        .await
                                        .map_err(|e| MinDropError::Network(format!("Chunk body read failed: {e}")))?;

                                    if let Some(name) = item_names.get(&hdr.file_index) {
                                        *current_file.lock().unwrap_or_else(|e| e.into_inner()) = name.clone();
                                    }

                                    let state_arc = file_states
                                        .get(&hdr.file_index)
                                        .cloned()
                                        .ok_or_else(|| MinDropError::Transfer("Unknown file index".into()))?;

                                    let len = payload.len() as u64;
                                    let (newly_verified, file_just_completed) =
                                        tokio::task::spawn_blocking(move || -> AppResult<(bool, bool)> {
                                            // 1. Verify BLAKE3 integrity before touching disk
                                            let actual = *blake3::hash(&payload).as_bytes();
                                            if actual != hdr.blake3_hash {
                                                return Err(MinDropError::IntegrityMismatch {
                                                    chunk_index: hdr.chunk_index,
                                                });
                                            }

                                            // 2. Validate offset & length and grab Arc<File> briefly under lock
                                            let (file_handle, offset) = {
                                                let st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                                                let expected = st.bitmap.chunk_len(hdr.chunk_index) as usize;
                                                if expected == 0 || payload.len() != expected {
                                                    return Err(MinDropError::Transfer(format!(
                                                        "Chunk {} length mismatch (got {}, expected {})",
                                                        hdr.chunk_index,
                                                        payload.len(),
                                                        expected
                                                    )));
                                                }
                                                let offset = hdr
                                                    .chunk_index
                                                    .checked_mul(chunk_size as u64)
                                                    .ok_or_else(|| MinDropError::Transfer("Chunk offset overflow".into()))?;
                                                if offset.checked_add(len).is_none_or(|end| end > st.size_bytes) {
                                                    return Err(MinDropError::Transfer("Chunk writes past EOF".into()));
                                                }
                                                let fh = st
                                                    .file_handle
                                                    .clone()
                                                    .ok_or_else(|| MinDropError::Transfer("Receive file handle closed".into()))?;
                                                (fh, offset)
                                            };

                                            // 3. Perform lock-free positional disk write so parallel QUIC streams run concurrently!
                                            write_all_at(&file_handle, offset, &payload)?;

                                            // 4. Update bitmap & deduplicate chunk count
                                            let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                                            let is_new = st.bitmap.mark_chunk_done(hdr.chunk_index);
                                            let mut just_completed = false;
                                            if is_new {
                                                st.dirty_chunks += 1;
                                                let now_complete = st.bitmap.is_complete();
                                                if now_complete && !st.was_complete {
                                                    st.was_complete = true;
                                                    just_completed = true;
                                                }
                                                if st.dirty_chunks >= 8 || now_complete {
                                                    st.bitmap.save_atomic(&st.state_path)?;
                                                    st.dirty_chunks = 0;
                                                }
                                            }
                                            Ok((is_new, just_completed))
                                        })
                                        .await
                                        .map_err(|e| MinDropError::Transfer(format!("Disk write task failed: {e}")))??;

                                    if file_just_completed {
                                        completed_files.fetch_add(1, Ordering::Relaxed);
                                    }
                                    if newly_verified {
                                        received_bytes.fetch_add(len, Ordering::Relaxed);
                                        session_bytes.fetch_add(len, Ordering::Relaxed);
                                        let now_verified = verified_chunks.fetch_add(1, Ordering::Release) + 1;
                                        if now_verified >= total_chunks {
                                            done_notify_child.notify_one();
                                        }
                                    }
                                }
                                Ok(())
                            }
                            .await;
                            if res.is_err() {
                                cancel_child.cancel();
                            }
                            res
                        }));
                    }
                    Err(_) => break,
                }
            }
        }
    }

    ctrl_reader_task.abort();

    for h in stream_handles {
        match h.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if receive_error.is_none() {
                    receive_error = Some(e);
                }
            }
            Err(e) => {
                if receive_error.is_none() {
                    receive_error = Some(MinDropError::Transfer(format!(
                        "Receive worker panicked: {e}"
                    )));
                }
            }
        }
    }

    prog_cancel.cancel();
    let _ = prog_task.await;
    ctx.active_controls.write().await.remove(&offer.transfer_id);

    // Flush all state bitmaps and drop open File handles BEFORE renaming on Windows!
    let mut all_complete = receive_error.is_none();
    for state_arc in file_states.values() {
        let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(fh) = st.file_handle.take() {
            let _ = fh.sync_data();
            drop(fh);
        }
        let _ = st.bitmap.save_atomic(&st.state_path);
        if !st.bitmap.is_complete() {
            all_complete = false;
        }
    }

    let summary = if offer.items.len() == 1 {
        offer.items[0].relative_path.clone()
    } else {
        format!(
            "{} (+{} files)",
            offer
                .items
                .first()
                .map(|x| x.relative_path.as_str())
                .unwrap_or("files"),
            offer.items.len().saturating_sub(1)
        )
    };

    if !all_complete {
        // Keep .mindrop.part and .mindrop.state intact on disk so next attempt resumes right where it stopped!
        let err_msg = receive_error
            .as_ref()
            .map(|e| e.to_string())
            .unwrap_or_else(|| {
                "Transfer interrupted — partial progress saved for resume".into()
            });
        let status = if cancel.is_cancelled() {
            "cancelled"
        } else {
            "paused"
        };
        let _ = write_control_msg(
            &mut ctrl_send,
            &ControlMsg::Cancel {
                reason: err_msg.clone(),
            },
        )
        .await;
        let cur_file_err = current_file
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        ctx.emit_progress(TransferProgress {
            id: offer.transfer_id.clone(),
            direction: "receive".into(),
            transport: transport.clone(),
            peer_name: offer.sender_name.clone(),
            peer_id: Some(remote_id.clone()),
            status: status.into(),
            total_bytes: verified_total_bytes,
            transferred_bytes: received_bytes.load(Ordering::Relaxed),
            speed_bps: 0,
            eta_seconds: 0,
            current_file: cur_file_err,
            file_count: offer.items.len(),
            completed_files: completed_files.load(Ordering::Relaxed),
            verified_chunks: verified_chunks.load(Ordering::Relaxed),
            total_chunks,
            save_path: Some(save_dir_str.clone()),
            error: Some(err_msg.clone()),
        })
        .await;
        let _ = ctx.db.insert_history(&TransferHistoryRow {
            id: offer.transfer_id,
            direction: "receive".into(),
            transport,
            peer_name: offer.sender_name,
            peer_id: Some(remote_id),
            item_count: offer.items.len() as i64,
            total_bytes: verified_total_bytes as i64,
            avg_speed_bps: 0,
            status: status.into(),
            save_path: Some(save_dir_str),
            summary,
            started_at: started_ms,
            finished_at: Some(Utc::now().timestamp_millis()),
        });
        ctx.prune_finished_progress().await;
        return Err(MinDropError::Transfer(err_msg));
    }

    // Finalize: atomically rename every .mindrop.part -> final_path and delete .mindrop.state
    for state_arc in file_states.values() {
        let st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
        atomic_replace_file(&st.part_path, &st.final_path)?;
        let _ = fs::remove_file(to_long_path(&st.state_path));
    }

    write_control_msg(
        &mut ctrl_send,
        &ControlMsg::Complete {
            verified_files: offer.items.len(),
        },
    )
    .await?;
    let _ = ctrl_send.finish();

    let elapsed = control.active_elapsed_secs(started_instant).max(0.01);
    let avg_speed = (session_bytes.load(Ordering::Relaxed) as f64 / elapsed) as u64;

    let cur_file_done = current_file
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    ctx.emit_progress(TransferProgress {
        id: offer.transfer_id.clone(),
        direction: "receive".into(),
        transport: transport.clone(),
        peer_name: offer.sender_name.clone(),
        peer_id: Some(remote_id.clone()),
        status: "completed".into(),
        total_bytes: verified_total_bytes,
        transferred_bytes: verified_total_bytes,
        speed_bps: avg_speed,
        eta_seconds: 0,
        current_file: cur_file_done,
        file_count: offer.items.len(),
        completed_files: offer.items.len(),
        verified_chunks: total_chunks,
        total_chunks,
        save_path: Some(save_dir_str.clone()),
        error: None,
    })
    .await;

    let _ = ctx.db.insert_history(&TransferHistoryRow {
        id: offer.transfer_id,
        direction: "receive".into(),
        transport,
        peer_name: offer.sender_name,
        peer_id: Some(remote_id),
        item_count: offer.items.len() as i64,
        total_bytes: verified_total_bytes as i64,
        avg_speed_bps: avg_speed as i64,
        status: "completed".into(),
        save_path: Some(save_dir_str),
        summary,
        started_at: started_ms,
        finished_at: Some(Utc::now().timestamp_millis()),
    });
    ctx.prune_finished_progress().await;

    let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
    Ok(())
}

fn upsert_trusted(
    ctx: &P2pContext,
    endpoint_id: &str,
    alias: &str,
    os_name: &str,
) -> AppResult<()> {
    let now = Utc::now().timestamp_millis();
    ctx.db.upsert_trusted_device(&TrustedDevice {
        endpoint_id: endpoint_id.to_string(),
        alias: alias.to_string(),
        os_name: os_name.to_string(),
        fingerprint: fingerprint_from_str(endpoint_id),
        emoji_code: emoji_from_str(endpoint_id),
        auto_accept_files: true,
        auto_copy_clipboard: true,
        trusted_at: now,
        last_seen_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::AppDatabase;
    use crate::core::identity::DeviceIdentity;
    use crate::core::types::AppSettings;
    use crate::p2p::{NoopEventSink, P2pEventSink, P2pManager};
    use std::io::Write;
    use tempfile::tempdir;
    use tokio::sync::RwLock;

    struct ProgressCaptureSink {
        events: Arc<Mutex<Vec<TransferProgress>>>,
    }

    impl P2pEventSink for ProgressCaptureSink {
        fn on_peers_changed(&self, _peers: Vec<crate::core::types::PeerInfo>) {}
        fn on_transfer_progress(&self, progress: TransferProgress) {
            self.events.lock().unwrap().push(progress);
        }
        fn on_incoming_offer(&self, _offer: IncomingOfferEvent) {}
        fn on_text_received(&self, _item: TextDropItem) {}
    }

    fn loopback_addr(ep: &Endpoint) -> EndpointAddr {
        let mut target_addr = EndpointAddr::new(ep.id());
        for sock in ep.bound_sockets() {
            if sock.is_ipv4() {
                target_addr = target_addr.with_ip_addr(std::net::SocketAddr::new(
                    std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                    sock.port(),
                ));
            }
        }
        target_addr
    }

    #[tokio::test]
    async fn test_chunked_blake3_streaming_and_resume() {
        let src_dir = tempdir().unwrap();
        let dst_dir = tempdir().unwrap();

        let src_file = src_dir.path().join("project_archive_4k.bin");
        let mut payload = vec![0u8; 10 * 1024 * 1024];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = ((i * 31 + 17) % 251) as u8;
        }
        fs::write(&src_file, &payload).unwrap();
        let expected_hash = blake3::hash(&payload);

        let sender_id = DeviceIdentity::from_random();
        let receiver_id = DeviceIdentity::from_random();
        let sender_db = AppDatabase::open_in_memory().unwrap();
        let receiver_db = AppDatabase::open_in_memory().unwrap();

        let sender_settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Sender-PC".into(),
            src_dir.path().to_string_lossy().to_string(),
        )));
        sender_settings.write().await.lan_only = true;
        sender_settings.write().await.parallel_streams = 2;

        let receiver_settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Receiver-PC".into(),
            dst_dir.path().to_string_lossy().to_string(),
        )));
        receiver_settings.write().await.lan_only = true;

        let sender = P2pManager::new(
            sender_id,
            sender_db,
            sender_settings,
            Arc::new(NoopEventSink),
        );
        let receiver = P2pManager::new(
            receiver_id,
            receiver_db.clone(),
            receiver_settings,
            Arc::new(NoopEventSink),
        );

        sender.start(false).await.unwrap();
        receiver.start(false).await.unwrap();

        let sender_ep_id = sender.endpoint().await.unwrap().id().to_string();
        receiver
            .trust_peer_now(&sender_ep_id, "Sender-PC", "Windows")
            .await
            .unwrap();

        let expected_dst = dst_dir.path().join("project_archive_4k.bin");
        let part_path = ResumeBitmap::part_path(&expected_dst);
        let state_path = ResumeBitmap::state_path(&expected_dst);
        {
            let mut f = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&part_path)
                .unwrap();
            f.set_len(payload.len() as u64).unwrap();
            f.write_all(&payload[..DEFAULT_CHUNK_SIZE as usize])
                .unwrap();

            let mut bmp = ResumeBitmap::new(
                "prev-interrupted".into(),
                payload.len() as u64,
                DEFAULT_CHUNK_SIZE,
            );
            bmp.mark_chunk_done(0);
            bmp.save_atomic(&state_path).unwrap();
        }

        let target_addr = loopback_addr(&receiver.endpoint().await.unwrap());
        let ctrl = Arc::new(TransferControl::new(CancellationToken::new()));
        sender
            .send_files_sync(target_addr, "Receiver-PC".into(), vec![src_file], ctrl)
            .await
            .unwrap();

        assert!(expected_dst.exists());
        assert!(!part_path.exists());
        assert!(!state_path.exists());
        let received = fs::read(&expected_dst).unwrap();
        assert_eq!(blake3::hash(&received), expected_hash);

        sender.shutdown().await;
        receiver.shutdown().await;
    }

    #[tokio::test]
    async fn test_rejects_malicious_chunk_size_zero_and_oversized() {
        let dst_dir = tempdir().unwrap();
        let sender_id = DeviceIdentity::from_random();
        let receiver_id = DeviceIdentity::from_random();

        let sender_settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Evil-PC".into(),
            dst_dir.path().to_string_lossy().to_string(),
        )));
        sender_settings.write().await.lan_only = true;
        let receiver_settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Victim-PC".into(),
            dst_dir.path().to_string_lossy().to_string(),
        )));
        receiver_settings.write().await.lan_only = true;

        let sender = P2pManager::new(
            sender_id,
            AppDatabase::open_in_memory().unwrap(),
            sender_settings,
            Arc::new(NoopEventSink),
        );
        let receiver = P2pManager::new(
            receiver_id,
            AppDatabase::open_in_memory().unwrap(),
            receiver_settings,
            Arc::new(NoopEventSink),
        );
        sender.start(false).await.unwrap();
        receiver.start(false).await.unwrap();

        let sender_ep = sender.endpoint().await.unwrap();
        let receiver_ep = receiver.endpoint().await.unwrap();
        receiver
            .trust_peer_now(&sender_ep.id().to_string(), "Evil-PC", "Windows")
            .await
            .unwrap();

        for bad_chunk_size in [0u32, 1024, u32::MAX] {
            let conn = sender_ep
                .connect(loopback_addr(&receiver_ep), MINDROP_ALPN)
                .await
                .unwrap();
            let (mut send, mut recv) = conn.open_bi().await.unwrap();
            let offer = TransferOffer {
                transfer_id: format!("evil-{bad_chunk_size}"),
                sender_name: "Evil-PC".into(),
                sender_os: "Windows".into(),
                chunk_size: bad_chunk_size,
                total_bytes: 100,
                items: vec![FileManifestItem {
                    file_index: 0,
                    relative_path: "a.bin".into(),
                    size_bytes: 100,
                    total_chunks: 1,
                    modified_unix_ms: 0,
                }],
                kind: OfferKind::Files,
            };
            write_control_msg(&mut send, &ControlMsg::Offer(offer))
                .await
                .unwrap();
            let resp = read_control_msg(&mut recv).await.unwrap();
            match resp {
                ControlMsg::Accept(a) => assert!(!a.accepted, "bad chunk_size={bad_chunk_size} must be rejected"),
                other => panic!("Expected reject Accept, got {other:?}"),
            }
            conn.close(0u32.into(), b"done");
        }

        sender.shutdown().await;
        receiver.shutdown().await;
    }

    #[tokio::test]
    async fn test_send_cancelled_before_connect_emits_terminal_state() {
        let src_dir = tempdir().unwrap();
        let src_file = src_dir.path().join("doc.txt");
        fs::write(&src_file, b"hello mindrop").unwrap();

        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(ProgressCaptureSink {
            events: events.clone(),
        });

        let settings = Arc::new(RwLock::new(AppSettings::default_with(
            "Sender".into(),
            src_dir.path().to_string_lossy().to_string(),
        )));
        settings.write().await.lan_only = true;
        let sender = P2pManager::new(
            DeviceIdentity::from_random(),
            AppDatabase::open_in_memory().unwrap(),
            settings,
            sink,
        );
        sender.start(false).await.unwrap();

        let fake_peer = DeviceIdentity::from_random();
        let fake_ep_id: iroh::EndpointId = fake_peer.endpoint_id_str().parse().unwrap();
        let unreachable_addr = EndpointAddr::new(fake_ep_id)
            .with_ip_addr("127.0.0.1:1".parse().unwrap());

        let ctrl = Arc::new(TransferControl::new(CancellationToken::new()));
        ctrl.cancel();
        let res = sender
            .send_files_sync(unreachable_addr, "Ghost".into(), vec![src_file], ctrl)
            .await;
        assert!(res.is_err());

        {
            let captured = events.lock().unwrap();
            assert_eq!(captured.last().map(|p| p.status.as_str()), Some("cancelled"));
        }

        sender.shutdown().await;
    }
}
