use std::path::PathBuf;

use bytes::{BufMut, Bytes, BytesMut};
use chrono::{DateTime, Datelike, Local, Timelike};
use crc32fast::Hasher;
use futures_util::Stream;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;

use crate::core::fs_utils::to_long_path;

const LOCAL_FILE_HEADER_SIG: u32 = 0x04034b50;
const DATA_DESCRIPTOR_SIG: u32 = 0x08074b50;
const CENTRAL_DIR_HEADER_SIG: u32 = 0x02014b50;
const ZIP64_EOCD_SIG: u32 = 0x06064b50;
const ZIP64_EOCD_LOCATOR_SIG: u32 = 0x07064b50;
const EOCD_SIG: u32 = 0x06054b50;

// Flags: bit 3 (data descriptor follows data) + bit 11 (UTF-8 filename)
const GP_FLAGS: u16 = 0x0008 | 0x0800;
const VERSION_ZIP64: u16 = 45; // 4.5 for ZIP64

#[derive(Debug, Clone)]
pub struct ZipEntrySpec {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

struct WrittenEntry {
    name_bytes: Vec<u8>,
    crc32: u32,
    size: u64,
    local_header_offset: u64,
    dos_time: u16,
    dos_date: u16,
}

fn dos_datetime_for_path(path: &std::path::Path) -> (u16, u16) {
    let dt: DateTime<Local> = std::fs::metadata(to_long_path(path))
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Local>::from)
        .unwrap_or_else(Local::now);

    let year = dt.year().clamp(1980, 2107) as u16;
    let month = dt.month().clamp(1, 12) as u16;
    let day = dt.day().clamp(1, 31) as u16;
    let hour = dt.hour().min(23) as u16;
    let minute = dt.minute().min(59) as u16;
    let second = (dt.second().min(59) / 2) as u16;

    let dos_time = (hour << 11) | (minute << 5) | second;
    let dos_date = ((year - 1980) << 9) | (month << 5) | day;
    (dos_time, dos_date)
}

/// Streams multiple files (including > 4 GB files via ZIP64 STORE mode) directly over HTTP
/// without creating any temporary archive on disk and using < 1 MiB of memory.
/// If `on_complete` is provided, it fires ONLY after the full archive (including EOCD) is flushed.
pub fn stream_files_as_zip64(
    entries: Vec<ZipEntrySpec>,
    on_complete: Option<Box<dyn FnOnce() + Send + 'static>>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static {
    let (tx, mut rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);

    tokio::spawn(async move {
        match write_zip64_stream(entries, &tx).await {
            Ok(()) => {
                if let Some(cb) = on_complete {
                    cb();
                }
            }
            Err(err) => {
                let _ = tx.send(Err(err)).await;
            }
        }
    });

    futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx))
}

async fn send_bytes(
    tx: &mpsc::Sender<Result<Bytes, std::io::Error>>,
    bytes: Bytes,
    offset: &mut u64,
) -> Result<(), std::io::Error> {
    *offset += bytes.len() as u64;
    tx.send(Ok(bytes))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "Client disconnected"))
}

async fn write_zip64_stream(
    entries: Vec<ZipEntrySpec>,
    tx: &mpsc::Sender<Result<Bytes, std::io::Error>>,
) -> Result<(), std::io::Error> {
    let mut offset: u64 = 0;
    let mut central_records: Vec<WrittenEntry> = Vec::with_capacity(entries.len());

    for entry in entries {
        let local_header_offset = offset;
        let name_bytes = entry.name.replace('\\', "/").into_bytes();
        let name_len = u16::try_from(name_bytes.len()).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "ZIP entry filename exceeds 65535 bytes",
            )
        })?;
        let (dos_time, dos_date) = dos_datetime_for_path(&entry.path);

        // Local File Header with ZIP64 extra field (sizes set to 0 because data descriptor is used)
        let mut lfh = BytesMut::with_capacity(30 + name_bytes.len() + 20);
        lfh.put_u32_le(LOCAL_FILE_HEADER_SIG);
        lfh.put_u16_le(VERSION_ZIP64);
        lfh.put_u16_le(GP_FLAGS);
        lfh.put_u16_le(0); // Compression: STORE (0)
        lfh.put_u16_le(dos_time);
        lfh.put_u16_le(dos_date);
        lfh.put_u32_le(0); // crc32 in data descriptor
        lfh.put_u32_le(0xFFFF_FFFF); // compressed size -> ZIP64
        lfh.put_u32_le(0xFFFF_FFFF); // uncompressed size -> ZIP64
        lfh.put_u16_le(name_len);
        lfh.put_u16_le(20); // ZIP64 extra field length (4 header + 16 payload)
        lfh.put_slice(&name_bytes);
        // ZIP64 extra field (tag 0x0001, size 16)
        lfh.put_u16_le(0x0001);
        lfh.put_u16_le(16);
        lfh.put_u64_le(0); // uncompressed size (in descriptor)
        lfh.put_u64_le(0); // compressed size (in descriptor)

        send_bytes(tx, lfh.freeze(), &mut offset).await?;

        // Stream raw file bytes directly from disk in 256 KiB slices while computing CRC32
        let mut file = File::open(to_long_path(&entry.path)).await?;
        let mut hasher = Hasher::new();
        let mut actual_size: u64 = 0;
        let mut buf = vec![0u8; 256 * 1024];

        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            actual_size += n as u64;
            send_bytes(tx, Bytes::copy_from_slice(&buf[..n]), &mut offset).await?;
        }

        let crc32 = hasher.finalize();

        // ZIP64 Data Descriptor (signature + crc32 + 8-byte comp size + 8-byte uncomp size)
        let mut dd = BytesMut::with_capacity(24);
        dd.put_u32_le(DATA_DESCRIPTOR_SIG);
        dd.put_u32_le(crc32);
        dd.put_u64_le(actual_size);
        dd.put_u64_le(actual_size);
        send_bytes(tx, dd.freeze(), &mut offset).await?;

        central_records.push(WrittenEntry {
            name_bytes,
            crc32,
            size: actual_size,
            local_header_offset,
            dos_time,
            dos_date,
        });
    }

    // Write Central Directory Records
    let cd_start = offset;
    for rec in &central_records {
        let mut cdh = BytesMut::with_capacity(46 + rec.name_bytes.len() + 28);
        cdh.put_u32_le(CENTRAL_DIR_HEADER_SIG);
        cdh.put_u16_le(VERSION_ZIP64); // version made by
        cdh.put_u16_le(VERSION_ZIP64); // version needed
        cdh.put_u16_le(GP_FLAGS);
        cdh.put_u16_le(0); // STORE
        cdh.put_u16_le(rec.dos_time);
        cdh.put_u16_le(rec.dos_date);
        cdh.put_u32_le(rec.crc32);
        cdh.put_u32_le(0xFFFF_FFFF);
        cdh.put_u32_le(0xFFFF_FFFF);
        cdh.put_u16_le(rec.name_bytes.len() as u16);
        cdh.put_u16_le(28); // ZIP64 extra: 4 + 8 + 8 + 8
        cdh.put_u16_le(0); // comment len
        cdh.put_u16_le(0); // disk start
        cdh.put_u16_le(0); // internal attr
        cdh.put_u32_le(0); // external attr
        cdh.put_u32_le(0xFFFF_FFFF); // local header offset -> ZIP64
        cdh.put_slice(&rec.name_bytes);
        // ZIP64 Extra Field
        cdh.put_u16_le(0x0001);
        cdh.put_u16_le(24);
        cdh.put_u64_le(rec.size);
        cdh.put_u64_le(rec.size);
        cdh.put_u64_le(rec.local_header_offset);

        send_bytes(tx, cdh.freeze(), &mut offset).await?;
    }

    let cd_size = offset - cd_start;
    let entry_count = central_records.len() as u64;

    // ZIP64 End of Central Directory Record
    let zip64_eocd_offset = offset;
    let mut z64 = BytesMut::with_capacity(56);
    z64.put_u32_le(ZIP64_EOCD_SIG);
    z64.put_u64_le(44); // remaining size
    z64.put_u16_le(VERSION_ZIP64);
    z64.put_u16_le(VERSION_ZIP64);
    z64.put_u32_le(0); // disk num
    z64.put_u32_le(0); // cd start disk
    z64.put_u64_le(entry_count);
    z64.put_u64_le(entry_count);
    z64.put_u64_le(cd_size);
    z64.put_u64_le(cd_start);
    send_bytes(tx, z64.freeze(), &mut offset).await?;

    // ZIP64 EOCD Locator
    let mut loc = BytesMut::with_capacity(20);
    loc.put_u32_le(ZIP64_EOCD_LOCATOR_SIG);
    loc.put_u32_le(0);
    loc.put_u64_le(zip64_eocd_offset);
    loc.put_u32_le(1);
    send_bytes(tx, loc.freeze(), &mut offset).await?;

    // Standard EOCD Record
    let mut eocd = BytesMut::with_capacity(22);
    eocd.put_u32_le(EOCD_SIG);
    eocd.put_u16_le(0);
    eocd.put_u16_le(0);
    eocd.put_u16_le(entry_count.min(0xFFFF) as u16);
    eocd.put_u16_le(entry_count.min(0xFFFF) as u16);
    eocd.put_u32_le(cd_size.min(0xFFFF_FFFF) as u32);
    eocd.put_u32_le(cd_start.min(0xFFFF_FFFF) as u32);
    eocd.put_u16_le(0);
    send_bytes(tx, eocd.freeze(), &mut offset).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tempfile::tempdir;

    #[tokio::test]
    async fn zip64_stream_produces_valid_extractable_archive_with_utf8_names() {
        let dir = tempdir().unwrap();
        let f1_path = dir.path().join("Báo cáo quý 4.txt");
        let f2_path = dir.path().join("data.bin");
        let f1_bytes = "Nội dung báo cáo MinDrop tiếng Việt!".as_bytes().to_vec();
        let f2_bytes: Vec<u8> = (0..120_000u32).map(|i| ((i * 13 + 5) % 251) as u8).collect();
        std::fs::write(&f1_path, &f1_bytes).unwrap();
        std::fs::write(&f2_path, &f2_bytes).unwrap();

        let completed = Arc::new(AtomicBool::new(false));
        let completed_clone = completed.clone();
        let stream = stream_files_as_zip64(
            vec![
                ZipEntrySpec {
                    name: "Thư mục/Báo cáo quý 4.txt".into(),
                    path: f1_path,
                    size: f1_bytes.len() as u64,
                },
                ZipEntrySpec {
                    name: "data.bin".into(),
                    path: f2_path,
                    size: f2_bytes.len() as u64,
                },
            ],
            Some(Box::new(move || completed_clone.store(true, Ordering::SeqCst))),
        );

        let mut archive = Vec::new();
        tokio::pin!(stream);
        while let Some(chunk) = stream.next().await {
            archive.extend_from_slice(&chunk.unwrap());
        }
        assert!(completed.load(Ordering::SeqCst));

        // Verify EOCD, ZIP64 Locator, ZIP64 EOCD, Central Directory, and extract both entries!
        let n = archive.len();
        assert!(n > 22 + 20 + 56);
        let eocd_off = n - 22;
        assert_eq!(
            u32::from_le_bytes(archive[eocd_off..eocd_off + 4].try_into().unwrap()),
            EOCD_SIG
        );
        let loc_off = eocd_off - 20;
        assert_eq!(
            u32::from_le_bytes(archive[loc_off..loc_off + 4].try_into().unwrap()),
            ZIP64_EOCD_LOCATOR_SIG
        );
        let z64_off = u64::from_le_bytes(archive[loc_off + 8..loc_off + 16].try_into().unwrap()) as usize;
        assert_eq!(
            u32::from_le_bytes(archive[z64_off..z64_off + 4].try_into().unwrap()),
            ZIP64_EOCD_SIG
        );
        let entries_cnt = u64::from_le_bytes(archive[z64_off + 24..z64_off + 32].try_into().unwrap());
        let cd_size = u64::from_le_bytes(archive[z64_off + 40..z64_off + 48].try_into().unwrap()) as usize;
        let cd_start = u64::from_le_bytes(archive[z64_off + 48..z64_off + 56].try_into().unwrap()) as usize;
        assert_eq!(entries_cnt, 2);
        assert_eq!(cd_start + cd_size, z64_off);

        // Parse Central Directory entries and verify extracted payloads + CRC32
        let mut cursor = cd_start;
        let mut extracted: Vec<(String, Vec<u8>)> = Vec::new();
        for _ in 0..entries_cnt {
            assert_eq!(
                u32::from_le_bytes(archive[cursor..cursor + 4].try_into().unwrap()),
                CENTRAL_DIR_HEADER_SIG
            );
            let cd_crc = u32::from_le_bytes(archive[cursor + 16..cursor + 20].try_into().unwrap());
            let name_len = u16::from_le_bytes(archive[cursor + 28..cursor + 30].try_into().unwrap()) as usize;
            let extra_len = u16::from_le_bytes(archive[cursor + 30..cursor + 32].try_into().unwrap()) as usize;
            let name = String::from_utf8(archive[cursor + 46..cursor + 46 + name_len].to_vec()).unwrap();
            let extra = &archive[cursor + 46 + name_len..cursor + 46 + name_len + extra_len];
            let uncomp_sz = u64::from_le_bytes(extra[4..12].try_into().unwrap()) as usize;
            let lfh_off = u64::from_le_bytes(extra[20..28].try_into().unwrap()) as usize;

            assert_eq!(
                u32::from_le_bytes(archive[lfh_off..lfh_off + 4].try_into().unwrap()),
                LOCAL_FILE_HEADER_SIG
            );
            let lfh_name_len = u16::from_le_bytes(archive[lfh_off + 26..lfh_off + 28].try_into().unwrap()) as usize;
            let lfh_extra_len = u16::from_le_bytes(archive[lfh_off + 28..lfh_off + 30].try_into().unwrap()) as usize;
            let data_start = lfh_off + 30 + lfh_name_len + lfh_extra_len;
            let data = archive[data_start..data_start + uncomp_sz].to_vec();
            assert_eq!(crc32fast::hash(&data), cd_crc);
            extracted.push((name, data));

            cursor += 46 + name_len + extra_len;
        }
        assert_eq!(extracted[0].0, "Thư mục/Báo cáo quý 4.txt");
        assert_eq!(extracted[0].1, f1_bytes);
        assert_eq!(extracted[1].0, "data.bin");
        assert_eq!(extracted[1].1, f2_bytes);
    }
}
