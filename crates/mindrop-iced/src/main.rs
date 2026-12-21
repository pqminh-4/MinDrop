#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod platform;

use app::MinDropApp;
use minstudio_ui::{AppId, LayoutPreset, StudioTheme, ThemeMode};

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("mindrop_iced=info,mindrop_core=info,iroh=warn")
        .try_init();

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--smoke-test") {
        let preset = LayoutPreset::default_for_app(AppId::MinDrop);
        assert_eq!(preset, LayoutPreset::TactileAurora);
        let initial_dock = preset.initial_dock_state();
        assert!(!initial_dock.pinned && initial_dock.width > 0.0);
        for mode in ThemeMode::ALL {
            let t = StudioTheme::new(AppId::MinDrop, mode, None);
            assert_eq!(t.palette.app, AppId::MinDrop);
        }
        assert!(
            platform::load_window_icon().is_some(),
            "Embedded MinDrop icon failed to decode"
        );
        let (pos, sz) = platform::compute_shelf_snap_geometry("right", false, Some(1.0));
        assert!(sz.width > 0.0 && sz.height > 0.0 && pos.x >= 0.0);
        println!(
            "mindrop-iced v{} smoke-test OK: AppId::MinDrop (Warp Sky-Teal) x 5 modes · MinDesign v3.2 Option 4 ({}) + {} embedded fonts + icon + edge-snap.",
            env!("CARGO_PKG_VERSION"),
            preset.label_en(),
            minstudio_ui::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    let start_minimized = args.iter().any(|a| a == "--minimized");

    // Enforce Single-Instance: if already running, wake the existing Dashboard and exit cleanly.
    let Some(_single_instance_guard) = platform::SingleInstanceGuard::try_acquire(!start_minimized)
    else {
        return Ok(());
    };

    // Start native Windows System Tray + 30 Hz Edge-Drag / Alt+Shift+D Hotkey watcher.
    let _platform = platform::init_platform_runtime(true);

    let mut daemon_builder = iced::daemon(
        move || MinDropApp::boot(start_minimized),
        MinDropApp::update,
        MinDropApp::view,
    )
    .title(MinDropApp::title)
    .theme(MinDropApp::theme)
    .style(MinDropApp::style)
    .subscription(MinDropApp::subscription)
    .default_font(minstudio_ui::fonts::UI_REGULAR)
    .antialiasing(true);

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        daemon_builder = daemon_builder.font(*font_bytes);
    }

    let result = daemon_builder.run();
    platform::shutdown_platform_runtime();
    result
}
