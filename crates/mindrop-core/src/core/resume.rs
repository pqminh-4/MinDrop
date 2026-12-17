use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::core::fs_utils::{atomic_replace_file, to_long_path};
use crate::error::{AppResult, MinDropError};

const MAGIC: &[u8; 4] = b"MDRS";
const VERSION: u8 = 1;

/// Compact binary chunk-completion bitmap persisted alongside `.mindrop.part`.
/// For a 50 GB file at 4 MiB chunks (12,800 chunks), this file is only ~1.6 KB.
#[derive(Debug, Clone)]
pub struct ResumeBitmap {
    pub transfer_id: String,
    pub file_size: u64,
    pub chunk_size: u32,
    pub total_chunks: u64,
    bits: Vec<u8>,
}

impl ResumeBitmap {
    pub fn new(transfer_id: String, file_size: u64, chunk_size: u32) -> Self {
        let safe_chunk = chunk_size.max(1);
        let total_chunks = if file_size == 0 {
            0
        } else {
            file_size.div_ceil(safe_chunk as u64)
        };
        let byte_len = (total_chunks as usize).div_ceil(8);
        Self {
            transfer_id,
            file_size,
            chunk_size: safe_chunk,
            total_chunks,
            bits: vec![0u8; byte_len],
        }
    }

    pub fn part_path(final_path: &Path) -> PathBuf {
        let mut s = final_path.as_os_str().to_os_string();
        s.push(".mindrop.part");
        PathBuf::from(s)
    }

    pub fn state_path(final_path: &Path) -> PathBuf {
        let mut s = final_path.as_os_str().to_os_string();
        s.push(".mindrop.state");
        PathBuf::from(s)
    }

    pub fn load_or_new(
        state_path: &Path,
        transfer_id: &str,
        file_size: u64,
        chunk_size: u32,
    ) -> Self {
        if let Ok(existing) = Self::load(state_path) {
            if existing.file_size == file_size && existing.chunk_size == chunk_size {
                return existing;
            }
        }
        Self::new(transfer_id.to_string(), file_size, chunk_size)
    }

    pub fn load(state_path: &Path) -> AppResult<Self> {
        let data = fs::read(to_long_path(state_path))?;
        if data.len() < 4 + 1 + 2 + 8 + 4 + 8 {
            return Err(MinDropError::Transfer("Corrupt resume state header".into()));
        }
        if &data[0..4] != MAGIC || data[4] != VERSION {
            return Err(MinDropError::Transfer("Unsupported resume state magic".into()));
        }
        let id_len = u16::from_le_bytes([data[5], data[6]]) as usize;
        let header_end = 7 + id_len + 8 + 4 + 8;
        if data.len() < header_end {
            return Err(MinDropError::Transfer("Truncated resume state".into()));
        }
        let transfer_id = String::from_utf8_lossy(&data[7..7 + id_len]).to_string();
        let off = 7 + id_len;
        let file_size = u64::from_le_bytes(data[off..off + 8].try_into().unwrap());
        let chunk_size = u32::from_le_bytes(data[off + 8..off + 12].try_into().unwrap());
        let total_chunks = u64::from_le_bytes(data[off + 12..off + 20].try_into().unwrap());
        if chunk_size == 0 {
            return Err(MinDropError::Transfer("Invalid resume state chunk_size=0".into()));
        }
        let expected_chunks = if file_size == 0 {
            0
        } else {
            file_size.div_ceil(chunk_size as u64)
        };
        if total_chunks != expected_chunks {
            return Err(MinDropError::Transfer("Mismatched resume state total_chunks".into()));
        }
        let expected_bits = (total_chunks as usize).div_ceil(8);
        if data.len() < header_end + expected_bits {
            return Err(MinDropError::Transfer("Truncated resume bitmap".into()));
        }
        let bits = data[header_end..header_end + expected_bits].to_vec();
        Ok(Self {
            transfer_id,
            file_size,
            chunk_size,
            total_chunks,
            bits,
        })
    }

    pub fn save_atomic(&self, state_path: &Path) -> AppResult<()> {
        let id_bytes = self.transfer_id.as_bytes();
        let id_len = u16::try_from(id_bytes.len())
            .map_err(|_| MinDropError::Transfer("Resume transfer_id too long".into()))?;
        let mut buf = Vec::with_capacity(7 + id_bytes.len() + 20 + self.bits.len());
        buf.extend_from_slice(MAGIC);
        buf.push(VERSION);
        buf.extend_from_slice(&id_len.to_le_bytes());
        buf.extend_from_slice(id_bytes);
        buf.extend_from_slice(&self.file_size.to_le_bytes());
        buf.extend_from_slice(&self.chunk_size.to_le_bytes());
        buf.extend_from_slice(&self.total_chunks.to_le_bytes());
        buf.extend_from_slice(&self.bits);

        let mut tmp = state_path.as_os_str().to_os_string();
        tmp.push(".tmp");
        let tmp_path = PathBuf::from(tmp);
        {
            let mut f = File::create(to_long_path(&tmp_path))?;
            f.write_all(&buf)?;
            f.sync_all()?;
        }
        atomic_replace_file(&tmp_path, state_path)?;
        Ok(())
    }

    pub fn is_chunk_done(&self, chunk_index: u64) -> bool {
        if chunk_index >= self.total_chunks {
            return false;
        }
        let byte_idx = (chunk_index / 8) as usize;
        let bit_idx = (chunk_index % 8) as u8;
        (self.bits[byte_idx] & (1 << bit_idx)) != 0
    }

    /// Marks chunk done and returns `true` if it transitioned from incomplete -> complete.
    pub fn mark_chunk_done(&mut self, chunk_index: u64) -> bool {
        if chunk_index < self.total_chunks {
            let byte_idx = (chunk_index / 8) as usize;
            let bit_idx = (chunk_index % 8) as u8;
            let mask = 1 << bit_idx;
            let was_done = (self.bits[byte_idx] & mask) != 0;
            self.bits[byte_idx] |= mask;
            !was_done
        } else {
            false
        }
    }

    pub fn completed_chunks(&self) -> u64 {
        let mut count = 0u64;
        for idx in 0..self.total_chunks {
            if self.is_chunk_done(idx) {
                count += 1;
            }
        }
        count
    }

    pub fn completed_chunk_indices(&self) -> Vec<u64> {
        let mut out = Vec::new();
        for idx in 0..self.total_chunks {
            if self.is_chunk_done(idx) {
                out.push(idx);
            }
        }
        out
    }

    pub fn completed_bytes(&self) -> u64 {
        let mut total = 0u64;
        for idx in 0..self.total_chunks {
            if self.is_chunk_done(idx) {
                total += self.chunk_len(idx) as u64;
            }
        }
        total
    }

    pub fn chunk_len(&self, chunk_index: u64) -> u32 {
        let Some(offset) = chunk_index.checked_mul(self.chunk_size as u64) else {
            return 0;
        };
        if offset >= self.file_size {
            return 0;
        }
        let remaining = self.file_size - offset;
        remaining.min(self.chunk_size as u64) as u32
    }

    pub fn missing_chunks(&self) -> Vec<u64> {
        let mut out = Vec::new();
        for idx in 0..self.total_chunks {
            if !self.is_chunk_done(idx) {
                out.push(idx);
            }
        }
        out
    }

    pub fn is_complete(&self) -> bool {
        self.completed_chunks() == self.total_chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_resume_bitmap_roundtrip_50gb() {
        let dir = tempdir().unwrap();
        let state_path = dir.path().join("movie.mkv.mindrop.state");
        let fifty_gb: u64 = 50 * 1024 * 1024 * 1024;
        let chunk_size: u32 = 4 * 1024 * 1024;

        let mut bmp = ResumeBitmap::new("xfer-50gb".into(), fifty_gb, chunk_size);
        assert_eq!(bmp.total_chunks, 12_800);
        for i in 0..5000 {
            assert!(bmp.mark_chunk_done(i));
        }
        // Duplicate mark returns false
        assert!(!bmp.mark_chunk_done(4999));
        bmp.save_atomic(&state_path).unwrap();

        let file_size_on_disk = fs::metadata(&state_path).unwrap().len();
        assert!(file_size_on_disk < 2048, "50GB bitmap should stay under 2KB");

        let loaded = ResumeBitmap::load(&state_path).unwrap();
        assert_eq!(loaded.completed_chunks(), 5000);
        assert_eq!(loaded.missing_chunks().len(), 7800);
        assert!(loaded.is_chunk_done(4999));
        assert!(!loaded.is_chunk_done(5000));
    }
}
