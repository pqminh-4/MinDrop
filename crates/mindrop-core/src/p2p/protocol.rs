use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::core::types::FileManifestItem;
use crate::error::{AppResult, MinDropError};

pub const MINDROP_ALPN: &[u8] = b"mindrop/xfer/1";
pub const DEFAULT_CHUNK_SIZE: u32 = 4 * 1024 * 1024; // 4 MiB per chunk
pub const MIN_CHUNK_SIZE: u32 = 64 * 1024; // 64 KiB floor
pub const MAX_CHUNK_SIZE: u32 = 8 * 1024 * 1024; // 8 MiB ceiling (prevents OOM DoS)
pub const MAX_OFFER_FILES: usize = 100_000;
pub const CHUNK_MAGIC: [u8; 4] = *b"MDCH";
pub const CHUNK_HEADER_LEN: usize = 52; // 4 magic + 4 file_idx + 8 chunk_idx + 4 len + 32 blake3
const MAX_CONTROL_FRAME: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OfferKind {
    Files,
    Text { content: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferOffer {
    pub transfer_id: String,
    pub sender_name: String,
    pub sender_os: String,
    pub chunk_size: u32,
    pub total_bytes: u64,
    pub items: Vec<FileManifestItem>,
    pub kind: OfferKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileResumeHint {
    pub file_index: u32,
    /// Indices of already-verified chunks on the receiver. Empty means start from chunk 0.
    pub completed_chunks: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferAccept {
    pub transfer_id: String,
    pub accepted: bool,
    pub reason: Option<String>,
    pub resume_hints: Vec<FileResumeHint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "msg", rename_all = "snake_case")]
pub enum ControlMsg {
    Offer(TransferOffer),
    Accept(TransferAccept),
    Cancel { reason: String },
    Complete { verified_files: usize },
}

#[derive(Debug, Clone, Copy)]
pub struct ChunkHeader {
    pub file_index: u32,
    pub chunk_index: u64,
    pub payload_len: u32,
    pub blake3_hash: [u8; 32],
}

impl ChunkHeader {
    pub fn encode(&self) -> [u8; CHUNK_HEADER_LEN] {
        let mut buf = [0u8; CHUNK_HEADER_LEN];
        buf[0..4].copy_from_slice(&CHUNK_MAGIC);
        buf[4..8].copy_from_slice(&self.file_index.to_le_bytes());
        buf[8..16].copy_from_slice(&self.chunk_index.to_le_bytes());
        buf[16..20].copy_from_slice(&self.payload_len.to_le_bytes());
        buf[20..52].copy_from_slice(&self.blake3_hash);
        buf
    }

    pub fn decode(buf: &[u8; CHUNK_HEADER_LEN]) -> AppResult<Self> {
        if buf[0..4] != CHUNK_MAGIC {
            return Err(MinDropError::Transfer("Invalid chunk frame magic".into()));
        }
        let file_index = u32::from_le_bytes(buf[4..8].try_into().unwrap());
        let chunk_index = u64::from_le_bytes(buf[8..16].try_into().unwrap());
        let payload_len = u32::from_le_bytes(buf[16..20].try_into().unwrap());
        let mut blake3_hash = [0u8; 32];
        blake3_hash.copy_from_slice(&buf[20..52]);
        Ok(Self {
            file_index,
            chunk_index,
            payload_len,
            blake3_hash,
        })
    }
}

pub async fn write_control_msg<W: AsyncWrite + Unpin>(
    writer: &mut W,
    msg: &ControlMsg,
) -> AppResult<()> {
    let data = serde_json::to_vec(msg)?;
    if data.len() > MAX_CONTROL_FRAME {
        return Err(MinDropError::Transfer("Control frame too large".into()));
    }
    writer.write_all(&(data.len() as u32).to_be_bytes()).await?;
    writer.write_all(&data).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_control_msg<R: AsyncRead + Unpin>(reader: &mut R) -> AppResult<ControlMsg> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_CONTROL_FRAME {
        return Err(MinDropError::Transfer(format!(
            "Invalid control frame size: {len}"
        )));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    let msg: ControlMsg = serde_json::from_slice(&payload)?;
    Ok(msg)
}
