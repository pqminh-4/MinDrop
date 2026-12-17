use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::core::types::{FileManifestItem, StagedItem};
use crate::error::{AppResult, MinDropError};

const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub file_index: u32,
    pub absolute_path: PathBuf,
    pub relative_path: String,
    pub size_bytes: u64,
    pub modified_unix_ms: i64,
}

pub type ScanResult = (Vec<ScannedFile>, Vec<FileManifestItem>, Vec<StagedItem>, u64);

/// Strictly sanitizes a peer-supplied relative path against directory traversal,
/// absolute paths, null bytes, and Windows reserved filenames.
pub fn sanitize_relative_path(raw: &str) -> AppResult<PathBuf> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(MinDropError::InvalidPath("Empty or null-byte path".into()));
    }

    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.starts_with("//") {
        return Err(MinDropError::InvalidPath(format!(
            "Absolute path not permitted: {raw}"
        )));
    }

    let mut clean = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(MinDropError::InvalidPath(format!(
                "Path traversal detected: {raw}"
            )));
        }
        // Reject Windows drive letter prefix like C:
        if seg.len() >= 2 && seg.as_bytes()[1] == b':' {
            return Err(MinDropError::InvalidPath(format!(
                "Drive prefix not permitted: {raw}"
            )));
        }
        let sanitized = sanitize_segment(seg);
        if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
            return Err(MinDropError::InvalidPath(format!(
                "Invalid path segment in: {raw}"
            )));
        }
        clean.push(sanitized);
    }

    if clean.as_os_str().is_empty() {
        return Err(MinDropError::InvalidPath("Path resolved to empty".into()));
    }

    // Final verification that only Normal components exist
    for comp in clean.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(MinDropError::InvalidPath(format!(
                "Non-normal path component in: {raw}"
            )));
        }
    }

    Ok(clean)
}

fn sanitize_segment(seg: &str) -> String {
    let mut s: String = seg
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();

    // Trim trailing spaces and dots (invalid on Windows)
    while s.ends_with(' ') || s.ends_with('.') {
        s.pop();
    }

    if s.is_empty() {
        return "_unnamed".to_string();
    }

    let stem = s
        .split('.')
        .next()
        .unwrap_or(&s)
        .trim_end()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem.as_str()) {
        format!("_{s}")
    } else {
        s
    }
}

/// Applies Windows extended-length path prefix (`\\?\`) when an absolute path is near MAX_PATH.
/// Normalizes forward slashes to backslashes so `\\?\` never receives invalid mixed separators.
pub fn to_long_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if raw.starts_with(r"\\?\") {
            return path.to_path_buf();
        }
        if raw.len() >= 240 {
            if let Ok(abs) = std::fs::canonicalize(path) {
                return abs;
            }
            let abs_path = if path.is_absolute() {
                path.to_path_buf()
            } else if let Ok(cwd) = std::env::current_dir() {
                cwd.join(path)
            } else {
                return path.to_path_buf();
            };
            let normalized = abs_path.to_string_lossy().replace('/', "\\");
            if let Some(unc_rest) = normalized.strip_prefix(r"\\") {
                return PathBuf::from(format!(r"\\?\UNC\{unc_rest}"));
            }
            return PathBuf::from(format!(r"\\?\{normalized}"));
        }
    }
    path.to_path_buf()
}

/// Returns available free bytes on the volume containing `path` (walking up to the nearest existing ancestor).
pub fn available_disk_space(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let mut probe = path;
        while !probe.exists() {
            if let Some(parent) = probe.parent() {
                if parent == probe {
                    break;
                }
                probe = parent;
            } else {
                break;
            }
        }
        let query_str = if probe.exists() {
            probe.to_string_lossy().into_owned()
        } else {
            path.ancestors()
                .last()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| r"C:\".to_string())
        };
        let wide: Vec<u16> = OsStr::new(&query_str)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut free_avail: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            Some(free_avail)
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Crash-atomic file replacement on Windows (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`)
/// and POSIX (`fs::rename`).
pub fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    let src_long = to_long_path(src);
    let dst_long = to_long_path(dst);

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        let src_w: Vec<u16> = src_long
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let dst_w: Vec<u16> = dst_long
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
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
            Err(std::io::Error::last_os_error())
        }
    }
    #[cfg(not(windows))]
    {
        fs::rename(src_long, dst_long)
    }
}

/// Scans an array of dropped file/folder paths without reading file contents.
pub fn scan_paths(paths: &[PathBuf], chunk_size: u32) -> AppResult<ScanResult> {
    if chunk_size == 0 {
        return Err(MinDropError::Transfer("Chunk size must be > 0".into()));
    }
    let mut scanned = Vec::new();
    let mut staged = Vec::new();
    let mut total_bytes: u64 = 0;

    for root in paths {
        if !root.exists() {
            return Err(MinDropError::NotFound(root.display().to_string()));
        }
        let meta = fs::metadata(root)?;
        let root_name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();

        if meta.is_file() {
            let size = meta.len();
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);

            let idx = scanned.len() as u32;
            scanned.push(ScannedFile {
                file_index: idx,
                absolute_path: root.clone(),
                relative_path: root_name.clone(),
                size_bytes: size,
                modified_unix_ms: modified,
            });
            staged.push(StagedItem {
                path: root.to_string_lossy().to_string(),
                name: root_name,
                size_bytes: size,
                is_dir: false,
                file_count: 1,
            });
            total_bytes = total_bytes.saturating_add(size);
        } else if meta.is_dir() {
            let start_idx = scanned.len();
            let mut dir_bytes: u64 = 0;
            walk_dir_recursive(root, &root_name, &mut scanned, &mut dir_bytes)?;
            let count = scanned.len() - start_idx;
            staged.push(StagedItem {
                path: root.to_string_lossy().to_string(),
                name: root_name,
                size_bytes: dir_bytes,
                is_dir: true,
                file_count: count,
            });
            total_bytes = total_bytes.saturating_add(dir_bytes);
        }
    }

    let manifest = scanned
        .iter()
        .map(|f| {
            let total_chunks = if f.size_bytes == 0 {
                0
            } else {
                f.size_bytes.div_ceil(chunk_size as u64)
            };
            FileManifestItem {
                file_index: f.file_index,
                relative_path: f.relative_path.clone(),
                size_bytes: f.size_bytes,
                total_chunks,
                modified_unix_ms: f.modified_unix_ms,
            }
        })
        .collect();

    Ok((scanned, manifest, staged, total_bytes))
}

fn walk_dir_recursive(
    dir: &Path,
    rel_prefix: &str,
    out: &mut Vec<ScannedFile>,
    dir_bytes: &mut u64,
) -> AppResult<()> {
    let entries = fs::read_dir(dir)?;
    for entry in entries {
        let entry = entry?;
        let file_type = entry.file_type()?;
        // Skip symlinks to prevent directory traversal loops
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = format!("{rel_prefix}/{name}");
        if file_type.is_dir() {
            walk_dir_recursive(&path, &rel, out, dir_bytes)?;
        } else if file_type.is_file() {
            let meta = entry.metadata()?;
            let size = meta.len();
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let idx = out.len() as u32;
            out.push(ScannedFile {
                file_index: idx,
                absolute_path: path,
                relative_path: rel,
                size_bytes: size,
                modified_unix_ms: modified,
            });
            *dir_bytes = dir_bytes.saturating_add(size);
        }
    }
    Ok(())
}

/// Resolves a non-colliding destination path if a completed file already exists.
pub fn resolve_unique_dest(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = dest.extension().and_then(|e| e.to_str());

    for n in 1..=9999 {
        let candidate_name = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem}-{}", uuid::Uuid::new_v4()))
}

pub fn default_download_dir() -> String {
    let base = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MinDrop").to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_path_sanitization() {
        assert!(sanitize_relative_path("../secret.txt").is_err());
        assert!(sanitize_relative_path("a/../../etc/passwd").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path(r"C:\Windows\System32\cmd.exe").is_err());
        assert!(sanitize_relative_path("bad\0name.bin").is_err());

        let reserved = sanitize_relative_path("folder/CON.txt").unwrap();
        assert_eq!(reserved, PathBuf::from("folder").join("_CON.txt"));

        let reserved_spaced = sanitize_relative_path("folder/CON .txt").unwrap();
        assert_eq!(reserved_spaced, PathBuf::from("folder").join("_CON .txt"));

        let viet = sanitize_relative_path("Tài liệu/Dự án 4K/Video thử nghiệm.mkv").unwrap();
        assert_eq!(
            viet,
            PathBuf::from("Tài liệu")
                .join("Dự án 4K")
                .join("Video thử nghiệm.mkv")
        );
    }

    #[test]
    fn test_atomic_replace_and_disk_space() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("new.tmp");
        let dst = dir.path().join("target.bin");
        fs::write(&dst, b"old-data").unwrap();
        fs::write(&src, b"new-data-v2").unwrap();

        atomic_replace_file(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"new-data-v2");

        #[cfg(windows)]
        {
            let free = available_disk_space(&dir.path().join("nonexistent_subdir"));
            assert!(free.unwrap_or(0) > 0);

            let long_forward = PathBuf::from(format!("C:/{}/file.bin", "a".repeat(250)));
            let converted = to_long_path(&long_forward);
            let s = converted.to_string_lossy();
            assert!(s.starts_with(r"\\?\"));
            assert!(!s.contains('/'));
        }
    }
}
