use chrono::{Local, TimeZone};
use minstudio_ui::ThemeMode;

pub fn next_theme_mode(mode: ThemeMode) -> ThemeMode {
    mode.next()
}

pub fn theme_mode_from_str(raw: &str) -> ThemeMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vision" | "vision_glass" | "visionglass" => ThemeMode::VisionGlass,
        "vision_light" | "vision_glass_light" | "visionglasslight" | "mist" => {
            ThemeMode::VisionGlassLight
        }
        "obsidian" | "obsidian_aurora" | "dark" => ThemeMode::ObsidianAurora,
        "frost" | "pearl" | "light" | "luminous_pearl" => ThemeMode::LuminousPearl,
        "lite" | "optical_lite" => ThemeMode::OpticalLite,
        _ => ThemeMode::VisionGlass,
    }
}

pub fn theme_mode_to_str(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::VisionGlass => "vision_glass",
        ThemeMode::VisionGlassLight => "vision_glass_light",
        ThemeMode::ObsidianAurora => "obsidian",
        ThemeMode::LuminousPearl => "frost",
        ThemeMode::OpticalLite => "lite",
    }
}

pub fn ttl_minutes_from_index(idx: usize) -> Option<u32> {
    match idx {
        0 => Some(15),
        1 => Some(60),
        _ => None,
    }
}

pub fn transport_badge(transport: &str) -> &str {
    match transport {
        "lan_quic" => "LAN QUIC",
        "wan_p2p" => "NAT P2P",
        "wan_relay" => "Relay E2EE",
        "web_lan" => "Wi-Fi Web",
        "web_wan" => "4G/5G HTTPS",
        other => other,
    }
}

pub fn integrity_algo_label(transport: &str) -> &'static str {
    match transport {
        "web_lan" | "web_wan" => "CRC32",
        _ => "BLAKE3",
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.2} {}", UNITS[u])
    }
}

pub fn format_eta(seconds: u64) -> String {
    if seconds == 0 {
        return "--:--".into();
    }
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn format_countdown_ms(remaining_ms: i64) -> String {
    if remaining_ms <= 0 {
        return "00:00".into();
    }
    let secs = (remaining_ms / 1000) as u64;
    format_eta(secs.max(1))
}

pub fn format_timestamp_ms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

pub fn format_date_time_ms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

/// Truncates a long filename in the middle so extensions remain visible and action buttons never clip.
pub fn truncate_middle(input: &str, max_chars: usize) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return input.to_string();
    }
    let head = (max_chars - 3) / 2;
    let tail = max_chars - 3 - head;
    let prefix: String = chars[..head].iter().collect();
    let suffix: String = chars[chars.len() - tail..].iter().collect();
    format!("{prefix}...{suffix}")
}

pub fn is_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && !trimmed.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_ui::{AppId, StudioTheme};

    #[test]
    fn cycles_and_serializes_all_five_mindesign_modes_for_mindrop() {
        let m1 = next_theme_mode(ThemeMode::VisionGlass);
        assert_eq!(m1, ThemeMode::VisionGlassLight);
        let m2 = next_theme_mode(m1);
        assert_eq!(m2, ThemeMode::ObsidianAurora);
        let m3 = next_theme_mode(m2);
        assert_eq!(m3, ThemeMode::LuminousPearl);
        let m4 = next_theme_mode(m3);
        assert_eq!(m4, ThemeMode::OpticalLite);
        let m5 = next_theme_mode(m4);
        assert_eq!(m5, ThemeMode::VisionGlass);

        for mode in ThemeMode::ALL {
            let s = theme_mode_to_str(mode);
            assert_eq!(theme_mode_from_str(s), mode);
            let st = StudioTheme::new(AppId::MinDrop, mode, None);
            assert_eq!(st.palette.app, AppId::MinDrop);
        }
    }

    #[test]
    fn formats_byte_sizes_eta_ttl_truncate_and_transport_cleanly() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024 * 1024), "1.00 MB");
        assert_eq!(format_bytes(5 * 1024 * 1024 * 1024), "5.00 GB");
        assert_eq!(format_eta(0), "--:--");
        assert_eq!(format_eta(125), "02:05");
        assert_eq!(format_eta(3665), "1:01:05");
        assert_eq!(ttl_minutes_from_index(0), Some(15));
        assert_eq!(ttl_minutes_from_index(1), Some(60));
        assert_eq!(ttl_minutes_from_index(2), None);
        assert_eq!(transport_badge("lan_quic"), "LAN QUIC");
        assert_eq!(transport_badge("web_wan"), "4G/5G HTTPS");
        assert_eq!(integrity_algo_label("lan_quic"), "BLAKE3");
        assert_eq!(integrity_algo_label("web_lan"), "CRC32");
        assert_eq!(truncate_middle("short.txt", 20), "short.txt");
        assert_eq!(truncate_middle("very_long_archive_name_2026_final.mkv", 18).chars().count(), 18);
        assert!(is_http_url("https://github.com/pqminh-4/MinDrop"));
        assert!(!is_http_url("not a url"));
    }
}
