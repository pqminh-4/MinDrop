//! Modular multi-window Pure Rust Iced 0.14 UI for MinDrop (MinDesign v3.2 Option 4 — Tactile Aurora Glass · Warp Sky-Teal).

pub mod edge_shelf;
pub mod format;
pub mod state;
pub mod update;
pub mod views;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

use chrono::Utc;
use iced::futures::SinkExt;
use iced::widget::image;
use iced::{window, Element, Size, Subscription, Task, Theme};
use mindrop_core::core::types::{AppSettings, TunnelProgressInfo, UpdateDownloadProgress};
use minstudio_ui::{
    AppId, BackdropStatus, GlassSettings, LayoutPreset, StudioTheme, ThemeMode,
};

use crate::engine::{take_event_receiver, MinDropHandle};
use crate::platform::{self, load_window_icon, take_platform_receiver, APP_ICON_PNG_BYTES};

pub use state::{Message, MinDropApp, NavTab, WindowKind};

impl MinDropApp {
    pub fn boot(start_minimized: bool) -> (Self, Task<Message>) {
        let (engine, boot_error) = match MinDropHandle::start_default() {
            Ok(h) => (Some(h), None),
            Err(err) => (None, Some(err)),
        };

        let default_settings = AppSettings::default_with(
            "MinDrop Workstation".into(),
            dirs::download_dir()
                .unwrap_or_else(std::env::temp_dir)
                .to_string_lossy()
                .into_owned(),
        );
        let startup_enabled = platform::is_startup_enabled();

        let main_settings = build_main_window_settings(!start_minimized);
        let (main_id, open_main) = window::open(main_settings);

        let mut windows = HashMap::new();
        windows.insert(main_id, WindowKind::Main);

        let app = Self {
            engine: engine.clone(),
            boot_error: boot_error.clone(),
            windows,
            main_id: Some(main_id),
            main_visible: !start_minimized,
            quitting: false,

            shelf_id: None,
            shelf_expanded: false,
            shelf_pinned: false,
            shelf_inline_qr: false,
            shelf_collapse_seq: 0,
            shelf_scale: None,
            drag_hover_window: None,

            logo_handle: image::Handle::from_bytes(APP_ICON_PNG_BYTES.to_vec()),
            theme_mode: ThemeMode::VisionGlass,
            backdrop_status: BackdropStatus::AcrylicActive,
            glass: GlassSettings::balanced(),
            dock: LayoutPreset::default_for_app(AppId::MinDrop).initial_dock_state(),
            glass_panel_open: false,
            cursor_norm: [-1.0, -1.0],
            main_size: Size::new(1220.0, 780.0),
            started_at: Instant::now(),
            last_dock_tick: None,
            is_vi: true,
            active_tab: NavTab::DropRadar,

            local_info: None,
            device_name_draft: default_settings.device_name.clone(),
            bandwidth_draft: default_settings.bandwidth_limit_mbps.to_string(),
            settings: default_settings,
            startup_enabled,
            peers: Vec::new(),
            staged: Vec::new(),
            target_input: String::new(),
            text_draft: String::new(),
            web_push_draft: String::new(),

            active_transfers: BTreeMap::new(),
            last_send_jobs: HashMap::new(),
            speed_history: Vec::new(),
            history: Vec::new(),
            history_query: String::new(),
            text_drops: Vec::new(),
            trusted: Vec::new(),
            pending_offer: None,
            offer_queue: VecDeque::new(),

            webshare_qr_handle: None,
            webshare_qr_cached_url: String::new(),
            ticket_qr_handle: None,
            show_ticket_qr_modal: false,

            webshare: None,
            web_mode_wan: false,
            web_pin_required: false,
            web_allow_upload: true,
            web_burn_after_read: false,
            web_ttl_index: 2, // Unlimited by default so auto-started LAN Pass never silently expires
            selected_interface_ip: None,
            web_busy: false,
            tunnel_binary_installed: false,
            tunnel_progress: TunnelProgressInfo::idle(),
            now_ms: Utc::now().timestamp_millis(),

            update_checking: false,
            update_check: None,
            update_progress: UpdateDownloadProgress::idle(),
            update_banner_dismissed: false,

            toast: boot_error.map(|e| (e, true)),
            toast_seq: 0,
        };

        let open_task = open_main.map(|id| Message::WindowOpened(WindowKind::Main, id));
        let boot_task = if let Some(handle) = engine {
            Task::perform(
                async move { handle.boot_and_snapshot().await },
                Message::EngineBooted,
            )
        } else {
            Task::none()
        };

        (app, Task::batch([open_task, boot_task]))
    }

    pub fn studio_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinDrop,
            self.theme_mode,
            None,
            self.backdrop_status,
            self.glass,
        )
    }

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(WindowKind::EdgeShelf) => "MinDrop Edge Shelf".into(),
            _ => format!("MinDrop v{} · MinStudio", env!("CARGO_PKG_VERSION")),
        }
    }

    pub fn theme(&self, id: window::Id) -> Theme {
        let t = self.studio_theme();
        match self.windows.get(&id).copied() {
            Some(WindowKind::EdgeShelf) => Theme::custom(
                "MinDrop EdgeShelf",
                iced::theme::Palette {
                    background: t.canvas,
                    text: t.text_primary,
                    primary: t.accent_from,
                    success: t.ok,
                    warning: t.warn,
                    danger: t.danger,
                },
            ),
            _ => t.iced_theme(),
        }
    }

    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        let p = theme.palette();
        iced::theme::Style {
            background_color: p.background,
            text_color: p.text,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let engine_sub = Subscription::run(engine_event_stream);
        let platform_sub = Subscription::run(platform_command_stream);
        let close_req = window::close_requests().map(Message::WindowCloseRequested);
        let close_done = window::close_events().map(Message::WindowClosed);
        let win_events = if self.theme_mode == ThemeMode::OpticalLite {
            iced::event::listen_with(listen_window_events_lite)
        } else {
            iced::event::listen_with(listen_window_events_full)
        };

        let mut subs = vec![engine_sub, platform_sub, close_req, close_done, win_events];

        if self.dock.is_animating() {
            subs.push(window::frames().map(Message::DockAnimTick));
        }

        // Only run 1s countdown tick when an active WebShare session actually has a finite TTL
        let has_finite_ttl = self
            .webshare
            .as_ref()
            .is_some_and(|w| w.active && w.expires_at_ms.is_some());
        if has_finite_ttl {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::TtlTick));
        }

        Subscription::batch(subs)
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let t = self.studio_theme();
        match self.windows.get(&id).copied() {
            Some(WindowKind::EdgeShelf) => self.view_edge_shelf(id, t),
            _ => self.view_main(id, t),
        }
    }
}

pub fn build_main_window_settings(visible: bool) -> window::Settings {
    #[cfg(target_os = "windows")]
    let platform_specific = window::settings::PlatformSpecific {
        drag_and_drop: true,
        skip_taskbar: false,
        undecorated_shadow: false,
        corner_preference: window::settings::platform::CornerPreference::Round,
    };
    #[cfg(not(target_os = "windows"))]
    let platform_specific = Default::default();

    window::Settings {
        size: Size::new(1220.0, 780.0),
        min_size: Some(Size::new(940.0, 640.0)),
        position: window::Position::Centered,
        visible,
        decorations: false,
        resizable: true,
        transparent: true,
        exit_on_close_request: false,
        icon: load_window_icon(),
        platform_specific,
        ..Default::default()
    }
}

pub fn build_shelf_window_settings(pos: iced::Point, size: Size) -> window::Settings {
    #[cfg(target_os = "windows")]
    let platform_specific = window::settings::PlatformSpecific {
        drag_and_drop: true,
        skip_taskbar: true,
        undecorated_shadow: false,
        corner_preference: window::settings::platform::CornerPreference::Round,
    };
    #[cfg(not(target_os = "windows"))]
    let platform_specific = Default::default();

    window::Settings {
        size,
        min_size: Some(Size::new(40.0, 120.0)),
        position: window::Position::Specific(pos),
        visible: true,
        decorations: false,
        resizable: false,
        level: window::Level::AlwaysOnTop,
        transparent: false,
        exit_on_close_request: false,
        icon: load_window_icon(),
        platform_specific,
        ..Default::default()
    }
}

fn listen_window_events_full(
    ev: iced::Event,
    _status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered(win_id)),
        iced::Event::Window(window::Event::FilesHoveredLeft) => {
            Some(Message::FilesHoveredLeft(win_id))
        }
        iced::Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::FileDropped(win_id, path))
        }
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(win_id, sz.width, sz.height))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(win_id, [position.x, position.y]))
        }
        _ => None,
    }
}

fn listen_window_events_lite(
    ev: iced::Event,
    _status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered(win_id)),
        iced::Event::Window(window::Event::FilesHoveredLeft) => {
            Some(Message::FilesHoveredLeft(win_id))
        }
        iced::Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::FileDropped(win_id, path))
        }
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(win_id, sz.width, sz.height))
        }
        _ => None,
    }
}

fn engine_event_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, async |mut output| {
        let Some(mut rx) = take_event_receiver() else {
            std::future::pending::<()>().await;
            return;
        };
        while let Some(ev) = rx.recv().await {
            if output.send(Message::EngineEventReceived(ev)).await.is_err() {
                break;
            }
        }
    })
}

fn platform_command_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(32, async |mut output| {
        let Some(mut rx) = take_platform_receiver() else {
            std::future::pending::<()>().await;
            return;
        };
        while let Some(cmd) = rx.recv().await {
            if output.send(Message::PlatformEvent(cmd)).await.is_err() {
                break;
            }
        }
    })
}
