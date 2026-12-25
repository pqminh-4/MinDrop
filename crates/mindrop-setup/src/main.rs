//! MinDrop MinSetup — Split-Hero Pure Rust Iced 0.14 Self-Extracting Installer & Uninstaller
//! macOS Sequoia / Arc Tactile Craft (Aegean Teal + Sky Slate):
//! - Left 40%: Calm Aegean Slate backdrop + MinLogo v2.0 + Crafted by MinStudio · Quốc Minh
//! - Right 60%: Per-User (No UAC) / All Users (Program Files), live progress bar, BLAKE3 & SHA-256 verification badges.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use iced::alignment::Horizontal;
use iced::futures::SinkExt;
use iced::widget::{
    button, checkbox, column, container, image, mouse_area, progress_bar, row, stack, text,
    text_input, Space,
};
use iced::{window, Alignment, Element, Length, Padding, Size, Subscription, Task, Theme};
use mindrop_setup::sfx::{read_sfx_footer, SfxFooter};
use mindrop_setup::win_ops::{
    default_install_dir, detect_existing_install, infer_scope_from_path, launch_unelevated,
    query_drive_free_text, relaunch_elevated, relaunch_elevated_uninstall, requires_elevation,
    resolve_self_dir, run_install_blocking, run_install_blocking_with_progress,
    run_uninstall_blocking, schedule_temp_self_cleanup, try_spawn_temp_uninstaller,
    ExistingInstall, InstallOptions, InstallScope, SetupCliArgs, PRODUCT_VERSION,
};
use mindrop_kit::chrome::{crafted_by_badge, minstudio_logo};
use mindrop_kit::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use mindrop_kit::shaders::aurora_backdrop;
use mindrop_kit::theme::{
    badge_pill_style, ghost_btn_style, glass_card_style, glass_elevated_style, glass_input_style,
    glass_progress_style, inset_box_style, primary_btn_style, window_shell_style, StudioTheme,
};
use mindrop_kit::{AppId, ThemeMode};
use tokio::sync::mpsc;

const APP_ICON_PNG_BYTES: &[u8] = include_bytes!("../../mindrop-iced/assets/mindrop.png");
const COMPACT_SIZE: Size = Size::new(860.0, 520.0);
const EXPANDED_SIZE: Size = Size::new(860.0, 624.0);

type ProgressRxSlot = Mutex<Option<mpsc::UnboundedReceiver<(f32, String)>>>;

static PROGRESS_TX: OnceLock<mpsc::UnboundedSender<(f32, String)>> = OnceLock::new();
static PROGRESS_RX: OnceLock<ProgressRxSlot> = OnceLock::new();

fn init_progress_channel() {
    let (tx, rx) = mpsc::unbounded_channel();
    let _ = PROGRESS_TX.set(tx);
    let _ = PROGRESS_RX.set(Mutex::new(Some(rx)));
}

fn progress_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(32, async |mut output| {
        let Some(mut rx) = PROGRESS_RX.get().and_then(|m| m.lock().ok()?.take()) else {
            std::future::pending::<()>().await;
            return;
        };
        while let Some((pct, stage)) = rx.recv().await {
            if output.send(Message::ProgressUpdate(pct, stage)).await.is_err() {
                break;
            }
        }
    })
}

fn load_setup_icon() -> Option<window::Icon> {
    let img = ::image::load_from_memory(APP_ICON_PNG_BYTES).ok()?;
    let resized = img.resize_exact(64, 64, ::image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    window::icon::from_rgba(rgba.into_raw(), 64, 64).ok()
}

fn main() -> iced::Result {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let cli = SetupCliArgs::parse(&raw_args);

    if cli.smoke_test {
        for mode in [
            ThemeMode::ObsidianAurora,
            ThemeMode::LuminousPearl,
            ThemeMode::OpticalLite,
        ] {
            let t = StudioTheme::new(AppId::MinDrop, mode, None);
            assert_eq!(t.palette.app, AppId::MinDrop);
        }
        assert!(load_setup_icon().is_some());
        println!(
            "mindrop-setup v{PRODUCT_VERSION} smoke-test OK: Split-Hero MinSetup (Sequoia Aegean, BLAKE3 + SHA-256 LZMA2 SFX)."
        );
        return Ok(());
    }

    if cli.silent {
        let code = run_silent_headless(&cli);
        std::process::exit(code);
    }

    init_progress_channel();

    #[cfg(target_os = "windows")]
    let platform_specific = window::settings::PlatformSpecific {
        drag_and_drop: false,
        skip_taskbar: false,
        undecorated_shadow: false,
        corner_preference: window::settings::platform::CornerPreference::Round,
    };
    #[cfg(not(target_os = "windows"))]
    let platform_specific = Default::default();

    let mut app_builder = iced::application(
        move || SetupApp::boot(cli.clone()),
        SetupApp::update,
        SetupApp::view,
    )
    .title(|_: &SetupApp| format!("MinDrop v{PRODUCT_VERSION} — MinSetup"))
    .theme(SetupApp::theme)
    .subscription(SetupApp::subscription)
    .default_font(UI_REGULAR)
    .antialiasing(true)
    .window(window::Settings {
        size: COMPACT_SIZE,
        resizable: false,
        position: window::Position::Centered,
        decorations: false,
        transparent: false,
        icon: load_setup_icon(),
        platform_specific,
        ..window::Settings::default()
    });

    for font_bytes in mindrop_kit::fonts::ALL_FONT_BYTES {
        app_builder = app_builder.font(*font_bytes);
    }

    app_builder.run()
}

fn run_silent_headless(cli: &SetupCliArgs) -> i32 {
    if cli.uninstall {
        let target = cli.install_dir.clone().unwrap_or_else(resolve_self_dir);
        let scope = cli.scope.unwrap_or_else(|| infer_scope_from_path(&target));
        if requires_elevation(scope, &target) {
            return if relaunch_elevated_uninstall(&target, scope, cli.remove_data, true) {
                0
            } else {
                1
            };
        }
        if !cli.uninstall_from_temp {
            if let Ok(true) = try_spawn_temp_uninstaller(&target, scope, cli.remove_data, true) {
                return 0;
            }
        }
        match run_uninstall_blocking(&target, scope, cli.remove_data) {
            Ok(_) => {
                schedule_temp_self_cleanup();
                0
            }
            Err(_) => 1,
        }
    } else {
        let existing = detect_existing_install();
        let scope = cli
            .scope
            .or_else(|| existing.as_ref().map(|e| e.scope))
            .unwrap_or(InstallScope::CurrentUser);
        let target = cli
            .install_dir
            .clone()
            .or_else(|| existing.as_ref().map(|e| e.location.clone()))
            .unwrap_or_else(|| default_install_dir(scope));
        let setup_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("MinDrop-setup.exe"));
        let opts = InstallOptions {
            setup_exe,
            install_dir: target,
            scope,
            create_desktop_shortcut: !cli.no_shortcuts && cli.create_desktop.unwrap_or(true),
            create_start_menu_shortcut: !cli.no_shortcuts,
            start_with_windows: cli.start_with_windows.unwrap_or(false),
        };
        if requires_elevation(opts.scope, &opts.install_dir) {
            return if relaunch_elevated(&opts) { 0 } else { 1 };
        }
        if run_install_blocking(&opts).is_ok() {
            0
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupScreen {
    Express,
    Installing,
    Completed,
    UninstallConfirm,
    Uninstalling,
    UninstallCompleted,
    Error,
}

#[derive(Debug, Clone)]
enum Message {
    DragWindow,
    Minimize,
    Close,
    CycleTheme,
    ToggleLanguage,
    ToggleCustomDrawer,
    SetScope(InstallScope),
    InstallDirChanged(String),
    BrowseFolder,
    FolderPicked(Option<PathBuf>),
    ToggleDesktop(bool),
    ToggleStartup(bool),
    ToggleLaunchAfter(bool),
    ToggleRemoveData(bool),
    StartInstall,
    ProgressUpdate(f32, String),
    InstallFinished(Result<u64, String>),
    StartUninstall,
    UninstallFinished(Result<(), String>),
    Finish,
    Retry,
}

struct SetupApp {
    cli: SetupCliArgs,
    theme_mode: ThemeMode,
    vi: bool,
    logo: image::Handle,
    footer: Option<SfxFooter>,
    screen: SetupScreen,
    custom_expanded: bool,
    scope: InstallScope,
    install_dir: String,
    disk_free_text: String,
    existing: Option<ExistingInstall>,
    create_desktop: bool,
    start_with_windows: bool,
    launch_after: bool,
    remove_data: bool,
    progress: f32,
    progress_stage: String,
    error_message: String,
}

impl SetupApp {
    fn boot(cli: SetupCliArgs) -> (Self, Task<Message>) {
        let existing = if cli.uninstall {
            None
        } else {
            detect_existing_install()
        };
        let scope = cli
            .scope
            .or_else(|| existing.as_ref().map(|e| e.scope))
            .unwrap_or(InstallScope::CurrentUser);
        let dir = cli
            .install_dir
            .clone()
            .or_else(|| existing.as_ref().map(|e| e.location.clone()))
            .unwrap_or_else(|| {
                if cli.uninstall {
                    resolve_self_dir()
                } else {
                    default_install_dir(scope)
                }
            });

        let footer = env::current_exe().ok().and_then(|p| read_sfx_footer(&p).ok());
        let vi = true;
        let disk_free_text = query_drive_free_text(&dir, vi);

        let screen = if cli.uninstall {
            SetupScreen::UninstallConfirm
        } else {
            SetupScreen::Express
        };

        let app = Self {
            cli: cli.clone(),
            theme_mode: ThemeMode::ObsidianAurora,
            vi,
            logo: ::image::load_from_memory(APP_ICON_PNG_BYTES)
                .map(|img| {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    image::Handle::from_rgba(w, h, rgba.into_raw())
                })
                .unwrap_or_else(|_| image::Handle::from_bytes(APP_ICON_PNG_BYTES.to_vec())),
            footer,
            screen,
            custom_expanded: false,
            scope,
            install_dir: dir.to_string_lossy().to_string(),
            disk_free_text,
            existing,
            create_desktop: cli.create_desktop.unwrap_or(!cli.no_shortcuts),
            start_with_windows: cli.start_with_windows.unwrap_or(false),
            launch_after: true,
            remove_data: cli.remove_data,
            progress: 0.0,
            progress_stage: String::new(),
            error_message: String::new(),
        };

        let startup = if cli.elevated && !cli.uninstall {
            Task::done(Message::StartInstall)
        } else if cli.uninstall_from_temp || (cli.elevated && cli.uninstall) {
            Task::done(Message::StartUninstall)
        } else {
            Task::none()
        };

        (app, startup)
    }

    fn studio_theme(&self) -> StudioTheme {
        StudioTheme::new(AppId::MinDrop, self.theme_mode, None)
    }

    fn theme(&self) -> Theme {
        self.studio_theme().iced_theme()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::run(progress_stream)
    }

    fn refresh_disk_text(&mut self) {
        self.disk_free_text = query_drive_free_text(&PathBuf::from(self.install_dir.trim()), self.vi);
    }

    fn build_options(&self) -> InstallOptions {
        InstallOptions {
            setup_exe: env::current_exe().unwrap_or_else(|_| PathBuf::from("MinDrop-setup.exe")),
            install_dir: PathBuf::from(self.install_dir.trim()),
            scope: self.scope,
            create_desktop_shortcut: self.create_desktop,
            create_start_menu_shortcut: !self.cli.no_shortcuts,
            start_with_windows: self.start_with_windows,
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::DragWindow => window::oldest().and_then(window::drag),
            Message::Minimize => window::oldest().and_then(|id| window::minimize(id, true)),
            Message::Close => {
                if self.screen == SetupScreen::UninstallCompleted {
                    schedule_temp_self_cleanup();
                }
                window::oldest().and_then(window::close)
            }
            Message::CycleTheme => {
                self.theme_mode = match self.theme_mode {
                    ThemeMode::ObsidianAurora => ThemeMode::LuminousPearl,
                    ThemeMode::LuminousPearl => ThemeMode::OpticalLite,
                    ThemeMode::OpticalLite => ThemeMode::ObsidianAurora,
                };
                Task::none()
            }
            Message::ToggleLanguage => {
                self.vi = !self.vi;
                self.refresh_disk_text();
                Task::none()
            }
            Message::ToggleCustomDrawer => {
                self.custom_expanded = !self.custom_expanded;
                let next_sz = if self.custom_expanded {
                    EXPANDED_SIZE
                } else {
                    COMPACT_SIZE
                };
                window::oldest().and_then(move |id| window::resize(id, next_sz))
            }
            Message::SetScope(s) => {
                self.scope = s;
                self.install_dir = default_install_dir(s).to_string_lossy().to_string();
                self.refresh_disk_text();
                Task::none()
            }
            Message::InstallDirChanged(v) => {
                self.install_dir = v;
                self.refresh_disk_text();
                Task::none()
            }
            Message::BrowseFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::FolderPicked,
            ),
            Message::FolderPicked(Some(dir)) => {
                let tail = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let target = if tail.eq_ignore_ascii_case("MinDrop") {
                    dir
                } else {
                    dir.join("MinDrop")
                };
                self.install_dir = target.to_string_lossy().to_string();
                self.refresh_disk_text();
                Task::none()
            }
            Message::FolderPicked(None) => Task::none(),
            Message::ToggleDesktop(v) => {
                self.create_desktop = v;
                Task::none()
            }
            Message::ToggleStartup(v) => {
                self.start_with_windows = v;
                Task::none()
            }
            Message::ToggleLaunchAfter(v) => {
                self.launch_after = v;
                Task::none()
            }
            Message::ToggleRemoveData(v) => {
                self.remove_data = v;
                Task::none()
            }
            Message::StartInstall => {
                let opts = self.build_options();
                if requires_elevation(opts.scope, &opts.install_dir) {
                    if relaunch_elevated(&opts) {
                        return window::oldest().and_then(window::close);
                    }
                    self.error_message = if self.vi {
                        "Bạn đã hủy quyền quản trị (UAC). Hãy chọn chế độ \"Chỉ tôi\" để cài không cần quyền Admin.".into()
                    } else {
                        "Administrator UAC prompt cancelled. Switch to \"Per-User\" to install without Admin.".into()
                    };
                    self.screen = SetupScreen::Error;
                    return Task::none();
                }

                self.custom_expanded = false;
                self.screen = SetupScreen::Installing;
                self.progress = 2.0;
                self.progress_stage = "verify".into();
                let resize = window::oldest().and_then(|id| window::resize(id, COMPACT_SIZE));
                let work = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            run_install_blocking_with_progress(&opts, |frac, stage| {
                                if let Some(tx) = PROGRESS_TX.get() {
                                    let _ = tx.send(((frac * 100.0).clamp(0.0, 100.0), stage));
                                }
                            })
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::InstallFinished,
                );
                Task::batch([resize, work])
            }
            Message::ProgressUpdate(pct, stage) => {
                self.progress = pct;
                self.progress_stage = stage;
                Task::none()
            }
            Message::InstallFinished(res) => {
                match res {
                    Ok(_) => {
                        self.progress = 100.0;
                        self.screen = SetupScreen::Completed;
                    }
                    Err(e) => {
                        self.error_message = e;
                        self.screen = SetupScreen::Error;
                    }
                }
                Task::none()
            }
            Message::StartUninstall => {
                let target = PathBuf::from(self.install_dir.trim());
                let effective_scope = self.cli.scope.unwrap_or_else(|| infer_scope_from_path(&target));
                self.scope = effective_scope;

                if requires_elevation(self.scope, &target) {
                    if relaunch_elevated_uninstall(&target, self.scope, self.remove_data, false) {
                        return window::oldest().and_then(window::close);
                    }
                    self.error_message = if self.vi {
                        "Cần quyền Administrator (UAC) để gỡ cài đặt bản All Users trong Program Files.".into()
                    } else {
                        "Administrator UAC approval is required to uninstall an All-Users installation.".into()
                    };
                    self.screen = SetupScreen::Error;
                    return Task::none();
                }

                if !self.cli.uninstall_from_temp {
                    match try_spawn_temp_uninstaller(&target, self.scope, self.remove_data, false) {
                        Ok(true) => return window::oldest().and_then(window::close),
                        Ok(false) => {}
                        Err(e) => {
                            self.error_message = e;
                            self.screen = SetupScreen::Error;
                            return Task::none();
                        }
                    }
                }

                self.screen = SetupScreen::Uninstalling;
                self.progress = 45.0;
                let scope = self.scope;
                let remove_data = self.remove_data;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            run_uninstall_blocking(&target, scope, remove_data)
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::UninstallFinished,
                )
            }
            Message::UninstallFinished(res) => {
                match res {
                    Ok(_) => {
                        self.progress = 100.0;
                        self.screen = SetupScreen::UninstallCompleted;
                    }
                    Err(e) => {
                        self.error_message = e;
                        self.screen = SetupScreen::Error;
                    }
                }
                Task::none()
            }
            Message::Finish => {
                if self.screen == SetupScreen::Completed && self.launch_after {
                    let dir = PathBuf::from(self.install_dir.trim());
                    let exe = dir.join("MinDrop.exe");
                    if exe.is_file() {
                        // Launch Medium Integrity (non-elevated) so Explorer Drag-and-Drop works!
                        launch_unelevated(&exe, &dir);
                    }
                } else if self.screen == SetupScreen::UninstallCompleted {
                    schedule_temp_self_cleanup();
                }
                window::oldest().and_then(window::close)
            }
            Message::Retry => {
                self.error_message.clear();
                self.screen = if self.cli.uninstall {
                    SetupScreen::UninstallConfirm
                } else {
                    SetupScreen::Express
                };
                Task::none()
            }
        }
    }

    fn stage_subtitle(&self) -> String {
        let vi = self.vi;
        if let Some(fname) = self.progress_stage.strip_prefix("file:") {
            return if vi {
                format!("Đang giải nén LZMA2: {fname} ({:.0}%)", self.progress)
            } else {
                format!("Extracting LZMA2: {fname} ({:.0}%)", self.progress)
            };
        }
        match self.progress_stage.as_str() {
            "stop_running" => {
                if vi {
                    "Đang đóng tiến trình MinDrop đang chạy...".into()
                } else {
                    "Stopping running MinDrop processes...".into()
                }
            }
            "verify" => {
                if vi {
                    format!("Đang xác thực toàn vẹn BLAKE3 + SHA-256... ({:.0}%)", self.progress)
                } else {
                    format!("Verifying BLAKE3 + SHA-256 integrity... ({:.0}%)", self.progress)
                }
            }
            "uninstaller" => {
                if vi {
                    "Đang tạo trình gỡ cài đặt sạch Uninstall.exe...".into()
                } else {
                    "Creating clean Uninstall.exe stub...".into()
                }
            }
            "register" => {
                if vi {
                    "Đang tạo shortcut & đăng ký Windows Apps...".into()
                } else {
                    "Creating shortcuts & registering Windows Apps...".into()
                }
            }
            _ => {
                if vi {
                    format!("Đang cài đặt MinDrop... ({:.0}%)", self.progress)
                } else {
                    format!("Installing MinDrop... ({:.0}%)", self.progress)
                }
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let t = self.studio_theme();
        let vi = self.vi;
        let mode_label = if vi {
            t.palette.mode.label_vi()
        } else {
            t.palette.mode.label_en()
        };

        let top_bar = mouse_area(
            container(
                row![
                    minstudio_logo(18.0),
                    text("MinSetup")
                        .font(DISPLAY_SEMIBOLD)
                        .size(12.5)
                        .color(t.text_primary),
                    text("· MinDrop")
                        .font(UI_MEDIUM)
                        .size(11.5)
                        .color(t.text_muted),
                    Space::new().width(Length::Fill),
                    button(text(mode_label).font(UI_SEMIBOLD).size(10.5))
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::CycleTheme),
                    button(text(if vi { "VI" } else { "EN" }).font(MONO_MEDIUM).size(10.5))
                        .padding(Padding::from([4, 8]))
                        .style(ghost_btn_style(t, true, 999.0))
                        .on_press(Message::ToggleLanguage),
                    button(text("–").font(UI_MEDIUM).size(13.0))
                        .padding(Padding::from([3, 9]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::Minimize),
                    button(text("✕").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::Close),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(44.0))
            .padding(Padding::from([0, 16])),
        )
        .on_press(Message::DragWindow);

        let left_hero = self.view_split_hero_left(t);
        let right_content: Element<'_, Message> = match self.screen {
            SetupScreen::Express => self.view_express(t),
            SetupScreen::Installing => self.view_progress(
                t,
                if vi { "Đang cài đặt MinDrop..." } else { "Installing MinDrop..." },
                self.stage_subtitle(),
            ),
            SetupScreen::Completed => self.view_completed(t),
            SetupScreen::UninstallConfirm => self.view_uninstall_confirm(t),
            SetupScreen::Uninstalling => self.view_progress(
                t,
                if vi { "Đang gỡ cài đặt MinDrop..." } else { "Uninstalling MinDrop..." },
                if vi {
                    "Đang dừng tiến trình & dọn sạch shortcut, registry...".into()
                } else {
                    "Stopping processes & cleaning shortcuts and registry entries...".into()
                },
            ),
            SetupScreen::UninstallCompleted => self.view_uninstall_done(t),
            SetupScreen::Error => self.view_error(t),
        };

        let right_panel = container(right_content)
            .width(Length::FillPortion(6))
            .height(Length::Fill)
            .padding(22)
            .style(glass_elevated_style(t));

        let split_body = container(
            row![left_hero, right_panel]
                .spacing(16)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 4.0,
            right: 16.0,
            bottom: 16.0,
            left: 16.0,
        });

        let shell = container(
            column![top_bar, split_body]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(window_shell_style(t));

        stack![aurora_backdrop(t), shell]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_split_hero_left(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        let chip = |label: &'static str| {
            container(text(label).font(MONO_MEDIUM).size(10.0).color(t.text_secondary))
                .padding(Padding::from([4, 8]))
                .style(inset_box_style(t))
        };

        let brand_header = row![
            minstudio_logo(22.0),
            text("MinStudio")
                .font(DISPLAY_SEMIBOLD)
                .size(13.0)
                .color(t.text_primary),
            Space::new().width(Length::Fill),
            container(
                text("P2P QUIC")
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.accent_text),
            )
            .padding(Padding::from([3, 8]))
            .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let hero_center = column![
            container(image(self.logo.clone()).width(72).height(72))
                .padding(10)
                .style(glass_card_style(t)),
            text("MinDrop")
                .font(DISPLAY_BOLD)
                .size(23.0)
                .color(t.text_primary),
            container(
                text(format!("v{PRODUCT_VERSION} · Pure Rust Iced"))
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text),
            )
            .padding(Padding::from([3, 11]))
            .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
            text(if vi {
                "Truyền tệp P2P QUIC không giới hạn\nKhay Kính nổi & Cổng QR Web 2 chiều"
            } else {
                "Unlimited P2P QUIC File Drop\nFloating Edge Shelf & 2-Way QR Portal"
            })
            .font(UI_REGULAR)
            .size(11.5)
            .align_x(Horizontal::Center)
            .color(t.text_secondary),
            Space::new().height(4),
            row![chip("Iroh QUIC"), chip("Rust wgpu"), chip("Edge Shelf")].spacing(6),
        ]
        .spacing(10)
        .align_x(Alignment::Center);

        container(
            column![
                brand_header,
                Space::new().height(Length::Fill),
                hero_center,
                Space::new().height(Length::Fill),
                container(crafted_by_badge(t, vi))
                    .width(Length::Fill)
                    .align_x(Horizontal::Center),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::FillPortion(4))
        .height(Length::Fill)
        .padding(20)
        .style(glass_elevated_style(t))
        .into()
    }

    fn integrity_badges_row(&self, t: StudioTheme) -> Element<'_, Message> {
        let (b3_label, sha_label) = match &self.footer {
            Some(f) => (
                format!("BLAKE3 · {}", f.short_blake3()),
                format!("SHA-256 · {}", f.short_sha256()),
            ),
            None => ("BLAKE3 Verified".into(), "Ed25519 Ready".into()),
        };

        let pill = |label: String, ok: bool| {
            let (bg, border_c, fg) = if ok {
                (t.ok_bg, t.ok, t.ok_text)
            } else {
                (t.surface_inset, t.border_hairline, t.text_secondary)
            };
            container(text(label).font(MONO_MEDIUM).size(9.5).color(fg))
                .padding(Padding::from([3, 8]))
                .style(badge_pill_style(bg, border_c, fg))
        };

        row![
            pill(b3_label, true),
            pill(sha_label, true),
            pill("LZMA2 SFX".into(), false),
            pill("Win x64".into(), false),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_express(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        let is_user = self.scope == InstallScope::CurrentUser;

        let heading = if self.existing.is_some() {
            if vi { "Cập nhật MinDrop Native" } else { "Update MinDrop Native" }
        } else if vi {
            "Cài đặt MinDrop Native"
        } else {
            "Install MinDrop Native"
        };
        let primary_label = if self.existing.is_some() {
            if vi { "Cập nhật ngay" } else { "Update Now" }
        } else if vi {
            "Cài đặt ngay"
        } else {
            "Install Now"
        };

        let mut col = column![
            column![
                text(heading)
                    .font(DISPLAY_BOLD)
                    .size(20.0)
                    .color(t.text_primary),
                text(if vi {
                    "Thuần Rust Iced 0.14 — Không cần .NET, không cần WebView2, khởi động tức thì."
                } else {
                    "100% Pure Rust Iced 0.14 — Zero .NET, zero WebView2, instant startup."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_secondary),
            ]
            .spacing(4),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill);

        if let Some(ex) = &self.existing {
            col = col.push(
                container(
                    text(if vi {
                        format!("Đã phát hiện MinDrop v{} — Sẵn sàng nâng cấp sạch", ex.version)
                    } else {
                        format!("Detected MinDrop v{} — Ready for clean upgrade", ex.version)
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.accent_text),
                )
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(inset_box_style(t)),
            );
        }

        col = col.push(
            column![
                text(if vi { "PHẠM VI CÀI ĐẶT" } else { "INSTALLATION SCOPE" })
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(t.text_muted),
                row![
                    button(
                        text(if vi {
                            "Chỉ tôi (Không cần UAC)"
                        } else {
                            "Per-User (No UAC)"
                        })
                        .font(UI_SEMIBOLD)
                        .size(11.5)
                        .align_x(Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([9, 10]))
                    .style(ghost_btn_style(t, is_user, 10.0))
                    .on_press(Message::SetScope(InstallScope::CurrentUser)),
                    button(
                        text(if vi {
                            "Tất cả người dùng (Program Files)"
                        } else {
                            "All Users (Program Files)"
                        })
                        .font(UI_SEMIBOLD)
                        .size(11.5)
                        .align_x(Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([9, 10]))
                    .style(ghost_btn_style(t, !is_user, 10.0))
                    .on_press(Message::SetScope(InstallScope::AllUsers)),
                ]
                .spacing(8),
            ]
            .spacing(6),
        );

        col = col.push(
            container(
                row![
                    column![
                        text(&self.install_dir)
                            .font(MONO_MEDIUM)
                            .size(11.0)
                            .color(t.text_primary),
                        text(&self.disk_free_text)
                            .font(UI_REGULAR)
                            .size(10.5)
                            .color(t.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        text(if self.custom_expanded {
                            if vi { "Ẩn tùy chọn" } else { "Hide Options" }
                        } else if vi {
                            "Tùy chỉnh"
                        } else {
                            "Customize"
                        })
                        .font(UI_MEDIUM)
                        .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, self.custom_expanded, 8.0))
                    .on_press(Message::ToggleCustomDrawer),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(12)
            .style(inset_box_style(t)),
        );

        if self.custom_expanded {
            col = col.push(
                container(
                    column![
                        row![
                            text_input(r"C:\Program Files\MinDrop", &self.install_dir)
                                .on_input(Message::InstallDirChanged)
                                .padding(Padding::from([7, 10]))
                                .style(glass_input_style(t)),
                            button(text(if vi { "Chọn..." } else { "Browse..." }).size(11.5))
                                .padding(Padding::from([7, 12]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::BrowseFolder),
                        ]
                        .spacing(8),
                        checkbox(self.create_desktop)
                            .label(if vi {
                                "Tạo lối tắt ngoài màn hình nền (Desktop)"
                            } else {
                                "Create Desktop shortcut"
                            })
                            .on_toggle(Message::ToggleDesktop)
                            .size(16)
                            .text_size(12.0),
                        checkbox(self.start_with_windows)
                            .label(if vi {
                                "Khởi động cùng Windows (chạy ẩn vào Khay hệ thống)"
                            } else {
                                "Launch with Windows (minimized to System Tray)"
                            })
                            .on_toggle(Message::ToggleStartup)
                            .size(16)
                            .text_size(12.0),
                        checkbox(self.launch_after)
                            .label(if vi {
                                "Mở MinDrop ngay sau khi cài xong"
                            } else {
                                "Launch MinDrop immediately after setup"
                            })
                            .on_toggle(Message::ToggleLaunchAfter)
                            .size(16)
                            .text_size(12.0),
                    ]
                    .spacing(8),
                )
                .width(Length::Fill)
                .padding(12)
                .style(inset_box_style(t)),
            );
        }

        col = col
            .push(Space::new().height(Length::Fill))
            .push(self.integrity_badges_row(t))
            .push(
                button(
                    text(primary_label)
                        .font(DISPLAY_SEMIBOLD)
                        .size(13.5)
                        .align_x(Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([12, 18]))
                .style(primary_btn_style(t))
                .on_press(Message::StartInstall),
            );

        col.into()
    }

    fn view_progress(
        &self,
        t: StudioTheme,
        title: &'static str,
        subtitle: String,
    ) -> Element<'_, Message> {
        column![
            Space::new().height(Length::Fill),
            text(title)
                .font(DISPLAY_BOLD)
                .size(20.0)
                .color(t.text_primary),
            text(subtitle)
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_secondary),
            Space::new().height(8),
            progress_bar(0.0..=100.0, self.progress)
                .girth(9)
                .style(glass_progress_style(t)),
            self.integrity_badges_row(t),
            Space::new().height(Length::Fill),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_completed(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        column![
            Space::new().height(Length::Fill),
            container(
                text("INSTALL VERIFIED · BLAKE3 + SHA-256")
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(t.ok_text),
            )
            .padding(Padding::from([4, 10]))
            .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
            text(if vi {
                "Cài đặt MinDrop thành công!"
            } else {
                "MinDrop installed cleanly!"
            })
            .font(DISPLAY_BOLD)
            .size(22.0)
            .color(t.text_primary),
            text(&self.install_dir)
                .font(MONO_MEDIUM)
                .size(11.5)
                .color(t.text_secondary),
            checkbox(self.launch_after)
                .label(if vi {
                    "Mở MinDrop ngay bây giờ"
                } else {
                    "Launch MinDrop now"
                })
                .on_toggle(Message::ToggleLaunchAfter)
                .size(16)
                .text_size(12.5),
            Space::new().height(Length::Fill),
            button(
                text(if vi { "Hoàn tất" } else { "Finish" })
                    .font(DISPLAY_SEMIBOLD)
                    .size(13.5)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([12, 18]))
            .style(primary_btn_style(t))
            .on_press(Message::Finish),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_uninstall_confirm(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        column![
            text(if vi {
                "Gỡ cài đặt MinDrop"
            } else {
                "Uninstall MinDrop"
            })
            .font(DISPLAY_BOLD)
            .size(20.0)
            .color(t.text_primary),
            text(if vi {
                "Xóa toàn bộ tệp thực thi, shortcut và đăng ký hệ thống của MinDrop."
            } else {
                "Remove MinDrop binaries, shortcuts, startup hook, and Windows registry entries."
            })
            .font(UI_REGULAR)
            .size(12.0)
            .color(t.text_secondary),
            container(
                text(&self.install_dir)
                    .font(MONO_MEDIUM)
                    .size(11.5)
                    .color(t.text_primary),
            )
            .width(Length::Fill)
            .padding(12)
            .style(inset_box_style(t)),
            checkbox(self.remove_data)
                .label(if vi {
                    "Xóa luôn dữ liệu người dùng (khóa Ed25519, lịch sử & cài đặt SQLite)"
                } else {
                    "Also delete user data (Ed25519 identity, transfer history & SQLite settings)"
                })
                .on_toggle(Message::ToggleRemoveData)
                .size(16)
                .text_size(12.0),
            Space::new().height(Length::Fill),
            row![
                button(
                    text(if vi { "Hủy" } else { "Cancel" })
                        .font(UI_MEDIUM)
                        .size(12.5)
                        .align_x(Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([11, 14]))
                .style(ghost_btn_style(t, false, 12.0))
                .on_press(Message::Close),
                button(
                    text(if vi { "Gỡ cài đặt" } else { "Uninstall" })
                        .font(DISPLAY_SEMIBOLD)
                        .size(12.5)
                        .align_x(Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([11, 14]))
                .style(primary_btn_style(t))
                .on_press(Message::StartUninstall),
            ]
            .spacing(10),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_uninstall_done(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        column![
            Space::new().height(Length::Fill),
            text(if vi {
                "Đã gỡ cài đặt MinDrop sạch sẽ!"
            } else {
                "MinDrop uninstalled cleanly!"
            })
            .font(DISPLAY_BOLD)
            .size(21.0)
            .color(t.text_primary),
            text(if vi {
                "Mọi tiến trình, lối tắt và mục đăng ký đã được dọn gọn."
            } else {
                "All executables, shortcuts, and Windows entries have been removed."
            })
            .font(UI_REGULAR)
            .size(12.0)
            .color(t.text_secondary),
            Space::new().height(Length::Fill),
            button(
                text(if vi { "Đóng" } else { "Close" })
                    .font(DISPLAY_SEMIBOLD)
                    .size(13.0)
                    .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([12, 18]))
            .style(primary_btn_style(t))
            .on_press(Message::Finish),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_error(&self, t: StudioTheme) -> Element<'_, Message> {
        let vi = self.vi;
        column![
            text(if vi { "Không thể hoàn tất" } else { "Setup Error" })
                .font(DISPLAY_BOLD)
                .size(20.0)
                .color(t.danger_text),
            container(
                text(&self.error_message)
                    .font(MONO_MEDIUM)
                    .size(11.5)
                    .color(t.text_primary),
            )
            .width(Length::Fill)
            .padding(14)
            .style(inset_box_style(t)),
            Space::new().height(Length::Fill),
            row![
                button(text(if vi { "Quay lại" } else { "Back" }).font(UI_SEMIBOLD))
                    .width(Length::Fill)
                    .padding(Padding::from([10, 14]))
                    .style(primary_btn_style(t))
                    .on_press(Message::Retry),
                button(text(if vi { "Đóng" } else { "Close" }).font(UI_MEDIUM))
                    .width(Length::Fill)
                    .padding(Padding::from([10, 14]))
                    .style(ghost_btn_style(t, false, 12.0))
                    .on_press(Message::Close),
            ]
            .spacing(10),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
