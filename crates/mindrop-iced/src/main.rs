#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod platform;

use app::MinDropApp;
use mindrop_kit::{AppId, StudioTheme, ThemeMode};

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("mindrop_iced=info,mindrop_core=info,iroh=warn")
        .try_init();

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--smoke-test") {
        for mode in [
            ThemeMode::ObsidianAurora,
            ThemeMode::LuminousPearl,
            ThemeMode::OpticalLite,
        ] {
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
            "mindrop-iced v{} smoke-test OK: AppId::MinDrop (Sequoia Aegean) x 3 modes + {} embedded fonts + icon + edge-snap.",
            env!("CARGO_PKG_VERSION"),
            mindrop_kit::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    let mut qa_capture_path: Option<std::path::PathBuf> = None;
    let mut qa_light = false;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--qa-capture" && i + 1 < args.len() {
            qa_capture_path = Some(std::path::PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        }
        if args[i] == "--qa-light" {
            qa_light = true;
        }
        i += 1;
    }

    let start_minimized = args.iter().any(|a| a == "--minimized") && qa_capture_path.is_none();

    // Enforce Single-Instance in normal mode (skip during automated QA capture).
    let _single_instance_guard = if qa_capture_path.is_none() {
        let Some(guard) = platform::SingleInstanceGuard::try_acquire(!start_minimized) else {
            return Ok(());
        };
        Some(guard)
    } else {
        None
    };

    // Start native Windows System Tray + 30 Hz Edge-Drag / Alt+Shift+D Hotkey watcher.
    let _platform = if qa_capture_path.is_none() {
        Some(platform::init_platform_runtime(true))
    } else {
        None
    };

    let qa_for_boot = qa_capture_path.clone();
    let mut daemon_builder = iced::daemon(
        move || MinDropApp::boot(start_minimized, qa_for_boot.clone(), qa_light),
        MinDropApp::update,
        MinDropApp::view,
    )
    .title(MinDropApp::title)
    .theme(MinDropApp::theme)
    .subscription(MinDropApp::subscription)
    .default_font(mindrop_kit::fonts::UI_REGULAR)
    .antialiasing(true);

    for font_bytes in mindrop_kit::fonts::ALL_FONT_BYTES {
        daemon_builder = daemon_builder.font(*font_bytes);
    }

    let result = daemon_builder.run();
    platform::shutdown_platform_runtime();
    result
}
