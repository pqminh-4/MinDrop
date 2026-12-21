use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

use iced::widget::{image, svg};
use iced::{window, Size};
use mindrop_core::core::types::{
    AppSettings, IncomingOfferEvent, LocalIdentityInfo, PeerInfo, StagedItem, TextDropItem,
    TransferHistoryRow, TransferProgress, TrustedDevice, TunnelProgressInfo, UpdateCheckResult,
    UpdateDownloadProgress, WebShareSessionInfo,
};
use minstudio_ui::{BackdropBlurMode, BackdropStatus, FloatingDockState, GlassSettings, ThemeMode};

use crate::engine::{EngineEvent, MinDropHandle};
use crate::platform::PlatformCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    EdgeShelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    DropRadar,
    Transfers,
    WebPortal,
    Trusted,
    Settings,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Window & Platform Lifecycle
    WindowOpened(WindowKind, window::Id),
    WindowCloseRequested(window::Id),
    WindowClosed(window::Id),
    DragWindow(window::Id),
    MinimizeWindow(window::Id),
    ToggleMaximize(window::Id),
    CloseWindow(window::Id),
    PlatformEvent(PlatformCommand),
    ShutdownComplete,
    TtlTick,

    // Edge Shelf Interactions & Auto-Snap
    ToggleEdgeShelf,
    ShelfScaleKnown(f32),
    ShelfExpand,
    ShelfCollapse,
    ShelfPodEntered,
    ShelfPodExited,
    ShelfAutoCollapse(u64),
    ShelfTogglePin,
    ShelfOpenInlineQr,
    ShelfCloseInlineQr,
    ShelfOpenDashboard,
    BlastClipboardQuick,

    // MinDesign v3.1 VisionOS Controls, Floating Dock & Live Glass Settings
    BackdropApplied(BackdropStatus),
    #[allow(dead_code)]
    CycleThemeMode,
    SetThemeMode(ThemeMode),
    ToggleGlassPanel,
    ApplyGlassSettings(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBackdropBlurMode(BackdropBlurMode),
    DockHover(bool),
    ToggleDockPin,
    DockAnimTick(Instant),
    CursorMoved(window::Id, [f32; 2]),
    WindowResized(window::Id, f32, f32),
    ToggleLanguage,
    SetLanguage(bool),
    SelectTab(NavTab),

    // Engine Lifecycle & Events
    EngineBooted(Result<EngineEvent, String>),
    EngineEventReceived(EngineEvent),
    HistoryRefreshed(Vec<TransferHistoryRow>),
    WebShareRefreshed(WebShareSessionInfo),

    // Staging & Drag-and-Drop
    PickFiles,
    PickFolder,
    FilesPicked(Vec<PathBuf>),
    FileHovered(window::Id),
    FilesHoveredLeft(window::Id),
    FileDropped(window::Id, PathBuf),
    PathsInspected(Result<Vec<StagedItem>, String>),
    RemoveStaged(usize),
    ClearStaged,

    // P2P Send, Ticket Pass & Text Drops
    CopyTicket,
    OpenTicketQrModal,
    CloseTicketQrModal,
    TargetInputChanged(String),
    SelectPeerTarget(String),
    SendStagedToPeer(String),
    SendStagedFiles,
    RetrySendTransfer(String),
    SendFilesDone(Result<(String, String, Vec<PathBuf>), String>),
    TextDraftChanged(String),
    PasteClipboardToText,
    SendTextDrop,
    SendTextDone(Result<TextDropItem, String>),
    CopyTextContent(String),
    OpenExternalUrl(String),
    DeleteTextDrop(String),
    ClearTextDrops,
    TextDropsUpdated(Result<Vec<TextDropItem>, String>),
    TextDropsCleared(Result<(), String>),

    // Transfers & Incoming Offers
    RespondOffer {
        transfer_id: String,
        accept: bool,
        trust: bool,
    },
    OfferResponded(Result<Option<Vec<TrustedDevice>>, String>),
    PauseTransfer(String),
    ResumeTransfer(String),
    CancelTransfer(String),
    DismissCompletedTransfers,
    TransferControlDone(Result<(), String>),
    OpenFolder(String),
    HistorySearchChanged(String),
    DeleteHistoryItem(String),
    HistoryItemDeleted(Result<Vec<TransferHistoryRow>, String>),
    ClearHistory,
    HistoryCleared(Result<(), String>),

    // Web Share Portal (QR + Live File Sync + LAN Adapter + 4G/5G Quick Tunnel)
    SetWebModeWan(bool),
    SelectLanInterface(String),
    SetWebTtl(usize),
    ToggleWebPin,
    ToggleWebUpload,
    ToggleWebBurn,
    StartWebShare,
    SyncWebShareFiles,
    StopWebShare,
    WebShareUpdated(Result<WebShareSessionInfo, String>),
    CopyWebUrl,
    WebPushDraftChanged(String),
    PushWebText,
    WebTextPushed(Result<TextDropItem, String>),

    // Trusted Devices
    TrustPeer(PeerInfo),
    SelectTrustedTarget(String),
    SendStagedToTrusted(String),
    ToggleTrustedAutoAccept(String),
    ToggleTrustedAutoCopy(String),
    RemoveTrusted(String),
    TrustedUpdated(Result<Vec<TrustedDevice>, String>),

    // Settings, Windows Startup & Auto-Updater
    DeviceNameChanged(String),
    BandwidthDraftChanged(String),
    PickDownloadDir,
    DownloadDirPicked(Option<PathBuf>),
    ToggleLanOnly,
    ToggleAutoAccept,
    ToggleAutoCopyClipboard,
    ToggleAutoCheckUpdates,
    ToggleShelfEnabled,
    ToggleShelfAutoWake,
    SetShelfSide(String),
    SetParallelStreams(u8),
    ToggleStartupWithWindows,
    SaveSettings,
    SettingsSaved(Result<(AppSettings, Option<LocalIdentityInfo>), String>),

    // Auto-Updater (latest.json + SHA-256 + MinSetup --silent)
    CheckForUpdates(bool), // bool = silent background check
    UpdateCheckDone(bool, Result<UpdateCheckResult, String>),
    StartDownloadUpdate,
    CancelDownloadUpdate,
    UpdateDownloadFinished(Result<PathBuf, String>),
    ApplyDownloadedUpdate,
    DismissUpdateBanner,

    // Toasts
    DismissToast,
    AutoDismissToast(u64),
}

pub struct MinDropApp {
    pub engine: Option<MinDropHandle>,
    pub boot_error: Option<String>,
    pub windows: HashMap<window::Id, WindowKind>,
    pub main_id: Option<window::Id>,
    pub main_visible: bool,
    pub quitting: bool,

    // Edge Shelf state
    pub shelf_id: Option<window::Id>,
    pub shelf_expanded: bool,
    pub shelf_pinned: bool,
    pub shelf_inline_qr: bool,
    pub shelf_collapse_seq: u64,
    pub shelf_scale: Option<f32>,
    pub drag_hover_window: Option<window::Id>,

    // Brand & Theme (MinDesign v3.1 VisionOS)
    pub logo_handle: image::Handle,
    pub theme_mode: ThemeMode,
    pub backdrop_status: BackdropStatus,
    pub glass: GlassSettings,
    pub dock: FloatingDockState,
    pub glass_panel_open: bool,
    pub cursor_norm: [f32; 2],
    pub main_size: Size,
    pub started_at: Instant,
    pub last_dock_tick: Option<Instant>,
    pub is_vi: bool,
    pub active_tab: NavTab,

    // Core Data
    pub local_info: Option<LocalIdentityInfo>,
    pub settings: AppSettings,
    pub startup_enabled: bool,
    pub device_name_draft: String,
    pub bandwidth_draft: String,
    pub peers: Vec<PeerInfo>,
    pub staged: Vec<StagedItem>,
    pub target_input: String,
    pub text_draft: String,
    pub web_push_draft: String,

    pub active_transfers: BTreeMap<String, TransferProgress>,
    pub last_send_jobs: HashMap<String, (String, Vec<PathBuf>)>,
    pub speed_history: Vec<f32>,
    pub history: Vec<TransferHistoryRow>,
    pub history_query: String,
    pub text_drops: Vec<TextDropItem>,
    pub trusted: Vec<TrustedDevice>,
    pub pending_offer: Option<IncomingOfferEvent>,
    pub offer_queue: VecDeque<IncomingOfferEvent>,

    // Cached SVG handles (avoids reparsing QR SVG every frame!)
    pub webshare_qr_handle: Option<svg::Handle>,
    pub webshare_qr_cached_url: String,
    pub ticket_qr_handle: Option<svg::Handle>,
    pub show_ticket_qr_modal: bool,

    // Web Share & Quick Tunnel
    pub webshare: Option<WebShareSessionInfo>,
    pub web_mode_wan: bool,
    pub web_pin_required: bool,
    pub web_allow_upload: bool,
    pub web_burn_after_read: bool,
    pub web_ttl_index: usize, // 0 = 15m, 1 = 60m, 2 = unlimited
    pub selected_interface_ip: Option<String>,
    pub web_busy: bool,
    pub tunnel_binary_installed: bool,
    pub tunnel_progress: TunnelProgressInfo,
    pub now_ms: i64,

    // In-App Auto-Updater
    pub update_checking: bool,
    pub update_check: Option<UpdateCheckResult>,
    pub update_progress: UpdateDownloadProgress,
    pub update_banner_dismissed: bool,

    pub toast: Option<(String, bool)>,
    pub toast_seq: u64,
}
