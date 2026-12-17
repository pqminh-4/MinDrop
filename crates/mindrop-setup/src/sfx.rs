//! Pure Rust Single-File SFX engine for MinDrop MinSetup:
//! `[stub.exe][XZ/LZMA2 solid payload][96-byte footer with BLAKE3 + SHA-256][optional Authenticode cert table]`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use lzma_rust2::{XzOptions, XzReader, XzWriterMt};
use sha2::{Digest, Sha256};

pub const SFX_MAGIC: [u8; 16] = *b"MINDROP_SFX_V2\0\0";
/// 16 magic + 8 offset + 8 len + 32 blake3 + 32 sha256 = 96 bytes
pub const FOOTER_LEN: u64 = 96;

#[derive(Debug, Clone)]
pub struct SfxFooter {
    pub payload_offset: u64,
    pub payload_len: u64,
    pub payload_blake3: [u8; 32],
    pub payload_sha256: [u8; 32],
}

impl SfxFooter {
    pub fn short_blake3(&self) -> String {
        to_hex(&self.payload_blake3[..6])
    }

    pub fn short_sha256(&self) -> String {
        to_hex(&self.payload_sha256[..6])
    }
}

#[derive(Debug, Clone)]
pub struct PackReport {
    pub stub_bytes: u64,
    pub raw_payload_bytes: u64,
    pub compressed_bytes: u64,
    pub final_setup_bytes: u64,
    pub payload_blake3_hex: String,
    pub payload_sha256_hex: String,
    pub setup_sha256_hex: String,
}

#[derive(Debug, Clone)]
pub struct ExtractReport {
    pub extracted_files: Vec<PathBuf>,
    pub total_uncompressed_bytes: u64,
    pub uninstall_stub_bytes: u64,
}

#[derive(Debug, Clone, Copy)]
struct PeSecurityInfo {
    checksum_offset: u64,
    sec_dir_entry_offset: u64,
    cert_table_offset: u64,
    cert_table_size: u64,
}

/// Inspects a PE32 / PE32+ header to locate the Authenticode Security Directory (`DataDirectory[4]`)
/// and PE CheckSum offset. Returns `None` if `file` is not a valid PE binary.
fn inspect_pe_security(f: &mut File, file_len: u64) -> Option<PeSecurityInfo> {
    if file_len < 0x40 {
        return None;
    }
    f.seek(SeekFrom::Start(0)).ok()?;
    let mut dos = [0u8; 0x40];
    f.read_exact(&mut dos).ok()?;
    if &dos[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = u32::from_le_bytes(dos[0x3C..0x40].try_into().unwrap()) as u64;
    if e_lfanew + 24 + 2 > file_len {
        return None;
    }

    f.seek(SeekFrom::Start(e_lfanew)).ok()?;
    let mut pe_hdr = [0u8; 24];
    f.read_exact(&mut pe_hdr).ok()?;
    if &pe_hdr[0..4] != b"PE\0\0" {
        return None;
    }

    let opt_size = u16::from_le_bytes(pe_hdr[20..22].try_into().unwrap()) as u64;
    let opt_start = e_lfanew + 24;
    if opt_size < 128 || opt_start + opt_size > file_len {
        return None;
    }

    let mut magic_buf = [0u8; 2];
    f.read_exact(&mut magic_buf).ok()?;
    let opt_magic = u16::from_le_bytes(magic_buf);
    let data_dir_rel: u64 = match opt_magic {
        0x010B => 96,  // PE32
        0x020B => 112, // PE32+ (x64)
        _ => return None,
    };

    // DataDirectory[4] = IMAGE_DIRECTORY_ENTRY_SECURITY (each entry is 8 bytes)
    let sec_entry_rel = data_dir_rel + 4 * 8;
    if sec_entry_rel + 8 > opt_size {
        return None;
    }

    let sec_dir_entry_offset = opt_start + sec_entry_rel;
    let checksum_offset = opt_start + 64;

    f.seek(SeekFrom::Start(sec_dir_entry_offset)).ok()?;
    let mut sec_buf = [0u8; 8];
    f.read_exact(&mut sec_buf).ok()?;
    let cert_table_offset = u32::from_le_bytes(sec_buf[0..4].try_into().unwrap()) as u64;
    let cert_table_size = u32::from_le_bytes(sec_buf[4..8].try_into().unwrap()) as u64;

    Some(PeSecurityInfo {
        checksum_offset,
        sec_dir_entry_offset,
        cert_table_offset,
        cert_table_size,
    })
}

fn atomic_replace(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let src_w: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
        let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
        let ok = unsafe {
            MoveFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(windows))]
    {
        fs::rename(src, dst)
    }
}

pub fn validate_archive_entry_name(name: &str) -> Result<&str, String> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains(':')
        || name.contains('\0')
    {
        return Err(format!("Unsafe archive entry name: '{name}'"));
    }
    Ok(name)
}

/// Packs `[stub][XZ-LZMA2 solid payload][96-byte BLAKE3 + SHA-256 footer]`.
pub fn pack_installer(
    stub_path: &Path,
    files: &[PathBuf],
    out_path: &Path,
) -> Result<PackReport, String> {
    if files.is_empty() {
        return Err("No payload files specified for packaging".to_string());
    }
    let stub_bytes =
        fs::read(stub_path).map_err(|e| format!("Failed reading stub {}: {e}", stub_path.display()))?;
    let payload_offset = stub_bytes.len() as u64;

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating output dir: {e}"))?;
    }

    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 16) as u32)
        .unwrap_or(4);
    let mut opts = XzOptions::with_preset(6);
    opts.block_size = NonZeroU64::new(12 * 1024 * 1024);

    let mut compressed_buf: Vec<u8> = Vec::with_capacity(16 * 1024 * 1024);
    let mut raw_total: u64 = 0;

    {
        let mut xz = XzWriterMt::new(&mut compressed_buf, opts, workers)
            .map_err(|e| format!("Failed initializing XZ/LZMA2 encoder: {e}"))?;

        let count = files.len() as u32;
        xz.write_all(&count.to_le_bytes())
            .map_err(|e| format!("Archive header write error: {e}"))?;

        let mut io_buf = vec![0u8; 256 * 1024];
        for file_path in files {
            let name = file_path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| format!("Invalid payload file path: {}", file_path.display()))?;
            validate_archive_entry_name(name)?;

            let meta = fs::metadata(file_path)
                .map_err(|e| format!("Failed stat {}: {e}", file_path.display()))?;
            let raw_len = meta.len();
            raw_total = raw_total.saturating_add(raw_len);

            let name_bytes = name.as_bytes();
            let name_len = u16::try_from(name_bytes.len())
                .map_err(|_| format!("File name too long: {name}"))?;
            xz.write_all(&name_len.to_le_bytes())
                .map_err(|e| e.to_string())?;
            xz.write_all(name_bytes).map_err(|e| e.to_string())?;
            xz.write_all(&raw_len.to_le_bytes())
                .map_err(|e| e.to_string())?;

            let mut f = File::open(file_path)
                .map_err(|e| format!("Failed opening {}: {e}", file_path.display()))?;
            let mut copied: u64 = 0;
            loop {
                let n = f.read(&mut io_buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                xz.write_all(&io_buf[..n]).map_err(|e| e.to_string())?;
                copied += n as u64;
            }
            if copied != raw_len {
                return Err(format!("File size changed during packing: {name}"));
            }
        }

        xz.finish()
            .map_err(|e| format!("Failed finalizing XZ/LZMA2 stream: {e}"))?;
    }

    let payload_len = compressed_buf.len() as u64;
    let payload_blake3: [u8; 32] = *blake3::hash(&compressed_buf).as_bytes();
    let payload_sha256: [u8; 32] = Sha256::digest(&compressed_buf).into();

    let mut footer = [0u8; 96];
    footer[0..16].copy_from_slice(&SFX_MAGIC);
    footer[16..24].copy_from_slice(&payload_offset.to_le_bytes());
    footer[24..32].copy_from_slice(&payload_len.to_le_bytes());
    footer[32..64].copy_from_slice(&payload_blake3);
    footer[64..96].copy_from_slice(&payload_sha256);

    let mut setup_hasher = Sha256::new();
    let out_file = File::create(out_path)
        .map_err(|e| format!("Failed creating {}: {e}", out_path.display()))?;
    let mut w = BufWriter::with_capacity(512 * 1024, out_file);
    w.write_all(&stub_bytes).map_err(|e| e.to_string())?;
    setup_hasher.update(&stub_bytes);
    w.write_all(&compressed_buf).map_err(|e| e.to_string())?;
    setup_hasher.update(&compressed_buf);
    w.write_all(&footer).map_err(|e| e.to_string())?;
    setup_hasher.update(footer);
    w.flush().map_err(|e| e.to_string())?;

    let final_setup_bytes = payload_offset + payload_len + FOOTER_LEN;
    let setup_sha: [u8; 32] = setup_hasher.finalize().into();

    Ok(PackReport {
        stub_bytes: payload_offset,
        raw_payload_bytes: raw_total,
        compressed_bytes: payload_len,
        final_setup_bytes,
        payload_blake3_hex: to_hex(&payload_blake3),
        payload_sha256_hex: to_hex(&payload_sha256),
        setup_sha256_hex: to_hex(&setup_sha),
    })
}

/// Locates and validates the 96-byte `MINDROP_SFX_V2` footer, transparently supporting
/// Authenticode-signed PE executables where `signtool` appends 0..7 padding bytes +
/// a PKCS#7 certificate table (`DataDirectory[4]`) at EOF.
pub fn read_sfx_footer(exe_path: &Path) -> Result<SfxFooter, String> {
    let mut f =
        File::open(exe_path).map_err(|e| format!("Failed opening installer executable: {e}"))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Failed reading installer metadata: {e}"))?
        .len();
    if file_len < FOOTER_LEN {
        return Err("Installer executable does not contain an SFX payload".to_string());
    }

    // Determine effective end-of-SFX before any Authenticode PKCS#7 certificate table
    let effective_end = match inspect_pe_security(&mut f, file_len) {
        Some(sec)
            if sec.cert_table_offset > FOOTER_LEN
                && sec.cert_table_size > 0
                && sec.cert_table_offset.checked_add(sec.cert_table_size) == Some(file_len) =>
        {
            sec.cert_table_offset
        }
        _ => file_len,
    };

    // Scan up to 8 alignment bytes before `effective_end` (signtool pads to 8-byte boundary)
    let max_pad = 8u64.min(effective_end.saturating_sub(FOOTER_LEN));
    for pad in 0..=max_pad {
        let footer_start = effective_end - FOOTER_LEN - pad;
        f.seek(SeekFrom::Start(footer_start))
            .map_err(|e| format!("Footer seek failed: {e}"))?;
        let mut buf = [0u8; 96];
        f.read_exact(&mut buf)
            .map_err(|e| format!("Footer read failed: {e}"))?;
        if buf[0..16] != SFX_MAGIC {
            continue;
        }

        let payload_offset = u64::from_le_bytes(buf[16..24].try_into().unwrap());
        let payload_len = u64::from_le_bytes(buf[24..32].try_into().unwrap());
        let mut payload_blake3 = [0u8; 32];
        payload_blake3.copy_from_slice(&buf[32..64]);
        let mut payload_sha256 = [0u8; 32];
        payload_sha256.copy_from_slice(&buf[64..96]);

        let payload_end = payload_offset
            .checked_add(payload_len)
            .ok_or_else(|| "SFX footer offsets overflow".to_string())?;
        if payload_offset == 0 || payload_len == 0 || payload_end != footer_start {
            return Err(format!(
                "Corrupted SFX footer offsets (offset={payload_offset}, len={payload_len}, footer_start={footer_start})"
            ));
        }

        return Ok(SfxFooter {
            payload_offset,
            payload_len,
            payload_blake3,
            payload_sha256,
        });
    }

    Err("Missing MINDROP_SFX_V2 payload footer (running standalone stub?)".to_string())
}

/// Verifies BOTH BLAKE3 and SHA-256 of the compressed payload, atomically extracts all files
/// into `dest_dir`, and writes a clean PE uninstaller stub (`0..payload_offset`) to `Uninstall.exe`.
pub fn extract_sfx_payload<F>(
    exe_path: &Path,
    dest_dir: &Path,
    mut on_progress: F,
) -> Result<ExtractReport, String>
where
    F: FnMut(f32, String),
{
    let footer = read_sfx_footer(exe_path)?;
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating install directory {}: {e}", dest_dir.display()))?;

    // 1. Verify BLAKE3 & SHA-256 BEFORE writing a single target file
    on_progress(0.08, "verify".to_string());
    {
        let mut f = File::open(exe_path).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(footer.payload_offset))
            .map_err(|e| e.to_string())?;
        let mut reader = f.take(footer.payload_len);
        let mut b3 = blake3::Hasher::new();
        let mut sha = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut verified_bytes: u64 = 0;
        loop {
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            b3.update(&buf[..n]);
            sha.update(&buf[..n]);
            verified_bytes += n as u64;
            let frac = (verified_bytes as f32 / footer.payload_len.max(1) as f32).clamp(0.0, 1.0);
            on_progress(0.08 + frac * 0.10, "verify".to_string());
        }
        let actual_b3: [u8; 32] = *b3.finalize().as_bytes();
        let actual_sha: [u8; 32] = sha.finalize().into();
        if actual_b3 != footer.payload_blake3 {
            return Err(format!(
                "Payload BLAKE3 verification failed (expected {}, got {})",
                to_hex(&footer.payload_blake3),
                to_hex(&actual_b3)
            ));
        }
        if actual_sha != footer.payload_sha256 {
            return Err(format!(
                "Payload SHA-256 verification failed (expected {}, got {})",
                to_hex(&footer.payload_sha256),
                to_hex(&actual_sha)
            ));
        }
    }

    // 2. Decompress XZ/LZMA2 solid stream into dest_dir using atomic temp->rename replacement
    on_progress(0.18, "extract".to_string());
    let mut f = File::open(exe_path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(footer.payload_offset))
        .map_err(|e| e.to_string())?;
    let bounded = BufReader::with_capacity(256 * 1024, f.take(footer.payload_len));
    let mut xz = XzReader::new(bounded, true);

    let mut u32_buf = [0u8; 4];
    xz.read_exact(&mut u32_buf)
        .map_err(|e| format!("Failed reading archive file count: {e}"))?;
    let entry_count = u32::from_le_bytes(u32_buf);
    if entry_count == 0 || entry_count > 64 {
        return Err(format!("Unexpected archive entry count: {entry_count}"));
    }

    let mut extracted_files = Vec::with_capacity(entry_count as usize);
    let mut total_uncompressed: u64 = 0;
    let mut copy_buf = vec![0u8; 256 * 1024];

    for idx in 0..entry_count {
        let mut u16_buf = [0u8; 2];
        xz.read_exact(&mut u16_buf)
            .map_err(|e| format!("Failed reading entry {idx} name len: {e}"))?;
        let name_len = u16::from_le_bytes(u16_buf) as usize;
        let mut name_bytes = vec![0u8; name_len];
        xz.read_exact(&mut name_bytes)
            .map_err(|e| format!("Failed reading entry {idx} name: {e}"))?;
        let name = String::from_utf8(name_bytes)
            .map_err(|_| format!("Entry {idx} name is not valid UTF-8"))?;
        validate_archive_entry_name(&name)?;

        let mut u64_buf = [0u8; 8];
        xz.read_exact(&mut u64_buf)
            .map_err(|e| format!("Failed reading entry {idx} size: {e}"))?;
        let file_len = u64::from_le_bytes(u64_buf);

        let target_path = dest_dir.join(&name);
        let tmp_path = dest_dir.join(format!("{name}.mindrop_install.tmp"));
        let out_f = File::create(&tmp_path).map_err(|e| {
            format!(
                "Failed staging {} (check folder permissions): {e}",
                tmp_path.display()
            )
        })?;
        let mut w = BufWriter::with_capacity(256 * 1024, out_f);

        let mut remaining = file_len;
        let base_p = 0.18 + (idx as f32 / entry_count as f32) * 0.65;
        let span_p = 0.65 / entry_count as f32;
        let mut last_reported = 0u64;

        while remaining > 0 {
            let chunk = remaining.min(copy_buf.len() as u64) as usize;
            let n = xz
                .read(&mut copy_buf[..chunk])
                .map_err(|e| format!("Decompression error on {name}: {e}"))?;
            if n == 0 {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Unexpected EOF while extracting {name}"));
            }
            if let Err(e) = w.write_all(&copy_buf[..n]) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Disk write error on {name}: {e}"));
            }
            remaining -= n as u64;
            let done = file_len - remaining;
            if done.saturating_sub(last_reported) >= 512 * 1024 || remaining == 0 {
                last_reported = done;
                let frac = if file_len > 0 {
                    done as f32 / file_len as f32
                } else {
                    1.0
                };
                on_progress(base_p + frac * span_p, format!("file:{name}"));
            }
        }
        w.flush().map_err(|e| e.to_string())?;
        drop(w);

        if let Err(e) = atomic_replace(&tmp_path, &target_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Failed finalizing {} (is MinDrop still running?): {e}",
                target_path.display()
            ));
        }

        total_uncompressed = total_uncompressed.saturating_add(file_len);
        extracted_files.push(target_path);
    }

    // 3. Copy ONLY the clean stub (`0..footer.payload_offset`) to `Uninstall.exe`
    // and strip any stale PE Security Directory / CheckSum from Authenticode-signed installers.
    on_progress(0.88, "uninstaller".to_string());
    let uninstall_path = dest_dir.join("Uninstall.exe");
    let uninstall_stub_bytes =
        write_clean_uninstaller_stub(exe_path, &uninstall_path, footer.payload_offset)?;

    Ok(ExtractReport {
        extracted_files,
        total_uncompressed_bytes: total_uncompressed,
        uninstall_stub_bytes,
    })
}

fn write_clean_uninstaller_stub(
    setup_exe: &Path,
    uninstall_exe: &Path,
    stub_len: u64,
) -> Result<u64, String> {
    let tmp_path = uninstall_exe.with_extension("exe.tmp");
    let src = File::open(setup_exe)
        .map_err(|e| format!("Failed opening setup exe to create Uninstall.exe: {e}"))?;
    let dst = File::create(&tmp_path)
        .map_err(|e| format!("Failed creating {}: {e}", tmp_path.display()))?;
    let mut w = BufWriter::with_capacity(256 * 1024, dst);
    let copied = io::copy(&mut src.take(stub_len), &mut w)
        .map_err(|e| format!("Failed copying Uninstall.exe stub: {e}"))?;
    w.flush().map_err(|e| e.to_string())?;
    drop(w);
    if copied != stub_len {
        let _ = fs::remove_file(&tmp_path);
        return Err("Incomplete Uninstall.exe stub copy".to_string());
    }

    // If setup_exe was Authenticode-signed, zero out the stale PE Security Directory & CheckSum
    // on the stripped Uninstall.exe stub so Windows never sees a dangling certificate table.
    if let Ok(mut u_file) = OpenOptions::new().read(true).write(true).open(&tmp_path) {
        if let Some(sec) = inspect_pe_security(&mut u_file, copied) {
            if sec.cert_table_offset != 0 || sec.cert_table_size != 0 {
                let _ = u_file.seek(SeekFrom::Start(sec.checksum_offset));
                let _ = u_file.write_all(&[0u8; 4]);
                let _ = u_file.seek(SeekFrom::Start(sec.sec_dir_entry_offset));
                let _ = u_file.write_all(&[0u8; 8]);
                let _ = u_file.flush();
            }
        }
    }

    atomic_replace(&tmp_path, uninstall_exe)
        .map_err(|e| format!("Failed finalizing {}: {e}", uninstall_exe.display()))?;
    Ok(copied)
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constructs a minimal syntactically valid PE32+ (x64) stub buffer for testing Authenticode overlay handling.
    fn build_fake_pe64_stub(len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len.max(512)];
        buf[0..2].copy_from_slice(b"MZ");
        let lfanew: u32 = 0x80;
        buf[0x3C..0x40].copy_from_slice(&lfanew.to_le_bytes());
        let pe = lfanew as usize;
        buf[pe..pe + 4].copy_from_slice(b"PE\0\0");
        // SizeOfOptionalHeader = 240 (PE32+)
        buf[pe + 20..pe + 22].copy_from_slice(&240u16.to_le_bytes());
        let opt = pe + 24;
        // Optional Header Magic = 0x020B (PE32+)
        buf[opt..opt + 2].copy_from_slice(&0x020Bu16.to_le_bytes());
        buf
    }

    #[test]
    fn pack_and_extract_roundtrip_verifies_blake3_sha256_and_clean_uninstaller() {
        let tmp = std::env::temp_dir().join(format!(
            "mindrop_sfx_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&tmp).unwrap();

        let stub_path = tmp.join("stub.exe");
        let stub_data = build_fake_pe64_stub(8192);
        fs::write(&stub_path, &stub_data).unwrap();

        let app_bin = tmp.join("MinDrop.exe");
        let app_data: Vec<u8> = (0..65536).map(|i| ((i * 29 + 3) & 0xFF) as u8).collect();
        fs::write(&app_bin, &app_data).unwrap();

        let setup_path = tmp.join("MinDrop_test_setup.exe");
        let report = pack_installer(&stub_path, &[app_bin], &setup_path).unwrap();
        assert_eq!(report.stub_bytes, 8192);
        assert_eq!(report.raw_payload_bytes, 65536);
        assert_eq!(report.payload_blake3_hex.len(), 64);
        assert_eq!(report.payload_sha256_hex.len(), 64);

        let dest = tmp.join("installed");
        let ext = extract_sfx_payload(&setup_path, &dest, |_, _| {}).unwrap();
        assert_eq!(ext.extracted_files.len(), 1);
        assert_eq!(fs::read(dest.join("MinDrop.exe")).unwrap(), app_data);
        assert_eq!(fs::read(dest.join("Uninstall.exe")).unwrap(), stub_data);
        assert!(read_sfx_footer(&dest.join("Uninstall.exe")).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_authenticode_signed_pe_sfx_and_strips_cert_from_uninstaller() {
        let tmp = std::env::temp_dir().join(format!(
            "mindrop_sfx_signed_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&tmp).unwrap();

        let stub_path = tmp.join("stub.exe");
        let stub_data = build_fake_pe64_stub(4099); // deliberately unaligned length
        fs::write(&stub_path, &stub_data).unwrap();

        let app_bin = tmp.join("MinDrop.exe");
        let app_data = vec![0x5Au8; 16384];
        fs::write(&app_bin, &app_data).unwrap();

        let setup_path = tmp.join("MinDrop_signed_setup.exe");
        pack_installer(&stub_path, &[app_bin], &setup_path).unwrap();

        // Simulate `signtool.exe sign`: pad to 8-byte boundary, append PKCS#7 blob, write PE CheckSum + DataDirectory[4]
        let mut bytes = fs::read(&setup_path).unwrap();
        let pad_needed = (8 - (bytes.len() % 8)) % 8;
        bytes.extend(std::iter::repeat_n(0u8, pad_needed));
        let cert_offset = bytes.len() as u32;
        let fake_pkcs7 = vec![0x30u8; 4096];
        let cert_size = fake_pkcs7.len() as u32;
        bytes.extend_from_slice(&fake_pkcs7);

        let opt = 0x80usize + 24;
        // Write non-zero CheckSum and DataDirectory[4] (Security Directory)
        bytes[opt + 64..opt + 68].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let sec_entry = opt + 112 + 4 * 8;
        bytes[sec_entry..sec_entry + 4].copy_from_slice(&cert_offset.to_le_bytes());
        bytes[sec_entry + 4..sec_entry + 8].copy_from_slice(&cert_size.to_le_bytes());
        fs::write(&setup_path, &bytes).unwrap();

        // Footer and extraction MUST still succeed on the signed binary!
        let footer = read_sfx_footer(&setup_path).unwrap();
        assert_eq!(footer.payload_offset, stub_data.len() as u64);

        let dest = tmp.join("out");
        extract_sfx_payload(&setup_path, &dest, |_, _| {}).unwrap();
        assert_eq!(fs::read(dest.join("MinDrop.exe")).unwrap(), app_data);

        // Verify Uninstall.exe had stale CheckSum & DataDirectory[4] scrubbed clean!
        let uninst = fs::read(dest.join("Uninstall.exe")).unwrap();
        assert_eq!(&uninst[opt + 64..opt + 68], &[0u8; 4]);
        assert_eq!(&uninst[sec_entry..sec_entry + 8], &[0u8; 8]);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn detects_corrupted_payload_before_extracting() {
        let tmp = std::env::temp_dir().join(format!(
            "mindrop_sfx_corrupt_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&tmp).unwrap();

        let stub = tmp.join("stub.exe");
        let bin = tmp.join("MinDrop.exe");
        fs::write(&stub, b"MINDROP_STUB_BYTES").unwrap();
        fs::write(&bin, vec![0xCDu8; 4096]).unwrap();

        let setup = tmp.join("setup.exe");
        let report = pack_installer(&stub, &[bin], &setup).unwrap();

        let mut bytes = fs::read(&setup).unwrap();
        bytes[(report.stub_bytes + 4) as usize] ^= 0x01;
        fs::write(&setup, &bytes).unwrap();

        let dest = tmp.join("out");
        let res = extract_sfx_payload(&setup, &dest, |_, _| {});
        assert!(res.is_err());
        assert!(!dest.join("MinDrop.exe").exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
