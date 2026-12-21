use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_theme() -> String {
    "vision_glass".to_string()
}

fn default_backdrop_frost() -> f32 {
    0.24
}

fn default_menu_expanded_frost() -> f32 {
    0.90
}

fn default_language() -> String {
    "vi".to_string()
}

fn default_shelf_side() -> String {
    "right".to_string()
}

fn default_parallel_streams() -> u8 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub device_name: String,
    pub download_dir: String,
    pub lan_only: bool,
    pub theme: String,        // "vision_glass" | "vision_glass_light" | "obsidian" | "frost" | "lite"
    pub language: String,     // "vi" | "en"
    #[serde(default = "default_backdrop_frost")]
    pub backdrop_frost: f32,
    #[serde(default = "default_menu_expanded_frost")]
    pub menu_expanded_frost: f32,
    #[serde(default)]
    pub clear_glass: bool,
    pub shelf_side: String,   // "right" | "left"
    pub shelf_enabled: bool,
    pub shelf_auto_wake: bool,
    pub bandwidth_limit_mbps: u32, // 0 = unlimited
    pub parallel_streams: u8,      // 1..=4
    pub auto_accept_trusted: bool,
    pub auto_copy_trusted_clipboard: bool,
    pub auto_check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            device_name: "MinDrop-PC".to_string(),
            download_dir: String::new(),
            lan_only: false,
            theme: default_theme(),
            language: default_language(),
            backdrop_frost: default_backdrop_frost(),
            menu_expanded_frost: default_menu_expanded_frost(),
            clear_glass: false,
            shelf_side: default_shelf_side(),
            shelf_enabled: default_true(),
            shelf_auto_wake: default_true(),
            bandwidth_limit_mbps: 0,
            parallel_streams: default_parallel_streams(),
            auto_accept_trusted: default_true(),
            auto_copy_trusted_clipboard: default_true(),
            auto_check_updates: default_true(),
        }
    }
}

impl AppSettings {
    pub fn default_with(device_name: String, download_dir: String) -> Self {
        Self {
            device_name,
            download_dir,
            lan_only: false,
            theme: default_theme(),
            language: "vi".to_string(),
            backdrop_frost: default_backdrop_frost(),
            menu_expanded_frost: default_menu_expanded_frost(),
            clear_glass: false,
            shelf_side: "right".to_string(),
            shelf_enabled: true,
            shelf_auto_wake: true,
            bandwidth_limit_mbps: 0,
            parallel_streams: 2,
            auto_accept_trusted: true,
            auto_copy_trusted_clipboard: true,
            auto_check_updates: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalIdentityInfo {
    pub endpoint_id: String,
    pub fingerprint: String,
    pub emoji_code: String,
    pub device_name: String,
    pub os_name: String,
    pub lan_only: bool,
    pub lan_ips: Vec<String>,
    pub p2p_ticket: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerInfo {
    pub endpoint_id: String,
    pub alias: String,
    pub os_name: String,
    pub fingerprint: String,
    pub emoji_code: String,
    pub source: String, // "lan" | "wan"
    pub lan_addrs: Vec<String>,
    pub trusted: bool,
    pub last_seen_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedItem {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileManifestItem {
    pub file_index: u32,
    pub relative_path: String,
    pub size_bytes: u64,
    pub total_chunks: u64,
    pub modified_unix_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub id: String,
    pub direction: String, // "send" | "receive"
    pub transport: String, // "lan_quic" | "wan_p2p" | "wan_relay" | "web_lan" | "web_wan"
    pub peer_name: String,
    pub peer_id: Option<String>,
    pub status: String, // "pending" | "active" | "paused" | "completed" | "cancelled" | "failed"
    pub total_bytes: u64,
    pub transferred_bytes: u64,
    pub speed_bps: u64,
    pub eta_seconds: u64,
    pub current_file: String,
    pub file_count: usize,
    pub completed_files: usize,
    pub verified_chunks: u64,
    pub total_chunks: u64,
    pub save_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingOfferEvent {
    pub transfer_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub sender_os: String,
    pub fingerprint: String,
    pub emoji_code: String,
    pub is_trusted: bool,
    pub kind: String, // "files" | "text"
    pub total_bytes: u64,
    pub items: Vec<FileManifestItem>,
    pub text_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedDevice {
    pub endpoint_id: String,
    pub alias: String,
    pub os_name: String,
    pub fingerprint: String,
    pub emoji_code: String,
    pub auto_accept_files: bool,
    pub auto_copy_clipboard: bool,
    pub trusted_at: i64,
    pub last_seen_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferHistoryRow {
    pub id: String,
    pub direction: String,
    pub transport: String,
    pub peer_name: String,
    pub peer_id: Option<String>,
    pub item_count: i64,
    pub total_bytes: i64,
    pub avg_speed_bps: i64,
    pub status: String,
    pub save_path: Option<String>,
    pub summary: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDropItem {
    pub id: String,
    pub direction: String, // "send" | "receive"
    pub peer_name: String,
    pub content: String,
    pub created_at: i64,
    pub auto_copied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebShareSharedFile {
    pub index: usize,
    pub name: String,
    pub relative_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebShareSessionInfo {
    pub active: bool,
    pub session_id: String,
    pub mode: String, // "lan" | "wan"
    pub lan_url: String,
    pub wan_url: Option<String>,
    pub active_url: String,
    pub qr_svg: String,
    pub pin_required: bool,
    pub pin_code: Option<String>,
    pub allow_upload: bool,
    pub burn_after_read: bool,
    pub expires_at_ms: Option<i64>,
    pub shared_files: Vec<WebShareSharedFile>,
    pub download_count: u64,
    pub upload_count: u64,
    pub tunnel_status: String, // "idle" | "downloading_binary" | "starting" | "connected" | "error"
    pub tunnel_error: Option<String>,
    pub selected_interface: String,
    pub available_interfaces: Vec<NetworkInterfaceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInterfaceItem {
    pub name: String,
    pub ip: String,
    pub is_preferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelProgressInfo {
    pub status: String, // "idle" | "downloading_binary" | "starting" | "connected" | "error"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
    pub public_url: Option<String>,
    pub error: Option<String>,
}

impl TunnelProgressInfo {
    pub fn idle() -> Self {
        Self {
            status: "idle".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            public_url: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    pub version: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub min_supported_version: String,
    #[serde(default)]
    pub notes_vi: String,
    #[serde(default)]
    pub notes_en: String,
    #[serde(default)]
    pub release_page_url: String,
    pub windows_x64: Option<ReleaseAssetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub mandatory: bool,
    pub notes_vi: String,
    pub notes_en: String,
    pub release_page_url: String,
    pub asset: Option<ReleaseAssetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub status: String, // "idle" | "checking" | "downloading" | "verifying" | "ready" | "error"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
    pub installer_path: Option<String>,
    pub error: Option<String>,
}

impl UpdateDownloadProgress {
    pub fn idle() -> Self {
        Self {
            status: "idle".into(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            installer_path: None,
            error: None,
        }
    }
}
