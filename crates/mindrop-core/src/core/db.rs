use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::core::types::{AppSettings, TextDropItem, TransferHistoryRow, TrustedDevice};
use crate::error::AppResult;

#[derive(Clone)]
pub struct AppDatabase {
    conn: Arc<Mutex<Connection>>,
}

impl AppDatabase {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS trusted_devices (
                endpoint_id TEXT PRIMARY KEY,
                alias TEXT NOT NULL,
                os_name TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                emoji_code TEXT NOT NULL DEFAULT '',
                auto_accept_files INTEGER NOT NULL DEFAULT 1,
                auto_copy_clipboard INTEGER NOT NULL DEFAULT 1,
                trusted_at INTEGER NOT NULL,
                last_seen_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS transfer_history (
                id TEXT PRIMARY KEY,
                direction TEXT NOT NULL,
                transport TEXT NOT NULL,
                peer_name TEXT NOT NULL,
                peer_id TEXT,
                item_count INTEGER NOT NULL,
                total_bytes INTEGER NOT NULL,
                avg_speed_bps INTEGER NOT NULL,
                status TEXT NOT NULL,
                save_path TEXT,
                summary TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                finished_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS text_drops (
                id TEXT PRIMARY KEY,
                direction TEXT NOT NULL,
                peer_name TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                auto_copied INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn load_settings(
        &self,
        default_name: String,
        default_download_dir: String,
    ) -> AppResult<AppSettings> {
        let conn = self.lock_conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(json) = raw {
            if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&json) {
                if parsed.device_name.trim().is_empty() {
                    parsed.device_name = default_name;
                }
                if parsed.download_dir.trim().is_empty() {
                    parsed.download_dir = default_download_dir;
                }
                parsed.parallel_streams = parsed.parallel_streams.clamp(1, 4);
                return Ok(parsed);
            }
        }
        Ok(AppSettings::default_with(default_name, default_download_dir))
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let json = serde_json::to_string(settings)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn upsert_trusted_device(&self, dev: &TrustedDevice) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO trusted_devices (
                endpoint_id, alias, os_name, fingerprint, emoji_code,
                auto_accept_files, auto_copy_clipboard, trusted_at, last_seen_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(endpoint_id) DO UPDATE SET
                alias = excluded.alias,
                os_name = excluded.os_name,
                fingerprint = excluded.fingerprint,
                emoji_code = excluded.emoji_code,
                auto_accept_files = excluded.auto_accept_files,
                auto_copy_clipboard = excluded.auto_copy_clipboard,
                last_seen_at = excluded.last_seen_at",
            params![
                dev.endpoint_id,
                dev.alias,
                dev.os_name,
                dev.fingerprint,
                dev.emoji_code,
                dev.auto_accept_files as i32,
                dev.auto_copy_clipboard as i32,
                dev.trusted_at,
                dev.last_seen_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_trusted_device(&self, endpoint_id: &str) -> AppResult<Option<TrustedDevice>> {
        let conn = self.lock_conn();
        let res = conn
            .query_row(
                "SELECT endpoint_id, alias, os_name, fingerprint, emoji_code,
                        auto_accept_files, auto_copy_clipboard, trusted_at, last_seen_at
                 FROM trusted_devices WHERE endpoint_id = ?1",
                params![endpoint_id],
                |row| {
                    Ok(TrustedDevice {
                        endpoint_id: row.get(0)?,
                        alias: row.get(1)?,
                        os_name: row.get(2)?,
                        fingerprint: row.get(3)?,
                        emoji_code: row.get(4)?,
                        auto_accept_files: row.get::<_, i32>(5)? != 0,
                        auto_copy_clipboard: row.get::<_, i32>(6)? != 0,
                        trusted_at: row.get(7)?,
                        last_seen_at: row.get(8)?,
                    })
                },
            )
            .optional()?;
        Ok(res)
    }

    pub fn list_trusted_devices(&self) -> AppResult<Vec<TrustedDevice>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT endpoint_id, alias, os_name, fingerprint, emoji_code,
                    auto_accept_files, auto_copy_clipboard, trusted_at, last_seen_at
             FROM trusted_devices ORDER BY trusted_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TrustedDevice {
                endpoint_id: row.get(0)?,
                alias: row.get(1)?,
                os_name: row.get(2)?,
                fingerprint: row.get(3)?,
                emoji_code: row.get(4)?,
                auto_accept_files: row.get::<_, i32>(5)? != 0,
                auto_copy_clipboard: row.get::<_, i32>(6)? != 0,
                trusted_at: row.get(7)?,
                last_seen_at: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn remove_trusted_device(&self, endpoint_id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM trusted_devices WHERE endpoint_id = ?1",
            params![endpoint_id],
        )?;
        Ok(())
    }

    pub fn update_trusted_permissions(
        &self,
        endpoint_id: &str,
        auto_accept_files: bool,
        auto_copy_clipboard: bool,
    ) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE trusted_devices SET auto_accept_files = ?1, auto_copy_clipboard = ?2
             WHERE endpoint_id = ?3",
            params![auto_accept_files as i32, auto_copy_clipboard as i32, endpoint_id],
        )?;
        Ok(())
    }

    pub fn touch_trusted_device(&self, endpoint_id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE trusted_devices SET last_seen_at = ?1 WHERE endpoint_id = ?2",
            params![Utc::now().timestamp_millis(), endpoint_id],
        )?;
        Ok(())
    }

    pub fn insert_history(&self, row: &TransferHistoryRow) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO transfer_history (
                id, direction, transport, peer_name, peer_id, item_count,
                total_bytes, avg_speed_bps, status, save_path, summary, started_at, finished_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                item_count = excluded.item_count,
                total_bytes = excluded.total_bytes,
                avg_speed_bps = excluded.avg_speed_bps,
                status = excluded.status,
                save_path = excluded.save_path,
                summary = excluded.summary,
                finished_at = excluded.finished_at",
            params![
                row.id,
                row.direction,
                row.transport,
                row.peer_name,
                row.peer_id,
                row.item_count,
                row.total_bytes,
                row.avg_speed_bps,
                row.status,
                row.save_path,
                row.summary,
                row.started_at,
                row.finished_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: usize) -> AppResult<Vec<TransferHistoryRow>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, direction, transport, peer_name, peer_id, item_count,
                    total_bytes, avg_speed_bps, status, save_path, summary, started_at, finished_at
             FROM transfer_history ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(TransferHistoryRow {
                id: row.get(0)?,
                direction: row.get(1)?,
                transport: row.get(2)?,
                peer_name: row.get(3)?,
                peer_id: row.get(4)?,
                item_count: row.get(5)?,
                total_bytes: row.get(6)?,
                avg_speed_bps: row.get(7)?,
                status: row.get(8)?,
                save_path: row.get(9)?,
                summary: row.get(10)?,
                started_at: row.get(11)?,
                finished_at: row.get(12)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_history_item(&self, id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM transfer_history WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM transfer_history", [])?;
        Ok(())
    }

    pub fn insert_text_drop(&self, item: &TextDropItem) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO text_drops (id, direction, peer_name, content, created_at, auto_copied)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.id,
                item.direction,
                item.peer_name,
                item.content,
                item.created_at,
                item.auto_copied as i32,
            ],
        )?;
        Ok(())
    }

    pub fn list_text_drops(&self, limit: usize) -> AppResult<Vec<TextDropItem>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, direction, peer_name, content, created_at, auto_copied
             FROM text_drops ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(TextDropItem {
                id: row.get(0)?,
                direction: row.get(1)?,
                peer_name: row.get(2)?,
                content: row.get(3)?,
                created_at: row.get(4)?,
                auto_copied: row.get::<_, i32>(5)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_text_drop(&self, id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM text_drops WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_text_drops(&self) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM text_drops", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_legacy_settings_json_without_new_fields() {
        let db = AppDatabase::open_in_memory().unwrap();
        let legacy_json = r#"{
            "deviceName": "Studio-Legacy",
            "downloadDir": "D:\\Downloads",
            "lanOnly": true,
            "theme": "obsidian",
            "language": "en",
            "shelfSide": "left",
            "shelfEnabled": false,
            "shelfAutoWake": true,
            "bandwidthLimitMbps": 150,
            "parallelStreams": 4,
            "autoAcceptTrusted": true,
            "autoCopyTrustedClipboard": false
        }"#;
        {
            let conn = db.lock_conn();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)",
                params![legacy_json],
            )
            .unwrap();
        }

        let loaded = db
            .load_settings("Fallback".into(), "C:\\Fallback".into())
            .unwrap();
        assert_eq!(loaded.device_name, "Studio-Legacy");
        assert!(loaded.lan_only);
        assert_eq!(loaded.bandwidth_limit_mbps, 150);
        // New field defaults cleanly without wiping legacy settings!
        assert!(loaded.auto_check_updates);
    }

    #[test]
    fn deletes_and_clears_history_and_text_drops() {
        let db = AppDatabase::open_in_memory().unwrap();
        db.insert_text_drop(&TextDropItem {
            id: "t1".into(),
            direction: "receive".into(),
            peer_name: "Phone".into(),
            content: "hello".into(),
            created_at: 100,
            auto_copied: false,
        })
        .unwrap();
        db.insert_text_drop(&TextDropItem {
            id: "t2".into(),
            direction: "send".into(),
            peer_name: "PC".into(),
            content: "world".into(),
            created_at: 200,
            auto_copied: false,
        })
        .unwrap();
        assert_eq!(db.list_text_drops(10).unwrap().len(), 2);
        db.delete_text_drop("t1").unwrap();
        assert_eq!(db.list_text_drops(10).unwrap().len(), 1);
        db.clear_text_drops().unwrap();
        assert!(db.list_text_drops(10).unwrap().is_empty());
    }
}
