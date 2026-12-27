//! Theme tokens and component styles for MinDrop (Aegean Teal + Sky Slate).
//! Follows the macOS Sequoia / Arc Tactile Craft system:
//! - Calm 2-tone diagonal ambient wash
//! - Airy translucent frosted cards (84–90%) with crisp hairline edges
//! - Tactile Satin primary CTA (~6% vertical sheen)

use iced::widget::{button, container, progress_bar, scrollable, text_input};
use iced::{gradient, Background, Border, Color, Radians, Shadow, Theme, Vector};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppId {
    MinDrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    /// Sequoia Aegean Dark — Deep slate canvas (#101518) with Aegean Teal + Sky Slate wash
    #[default]
    #[serde(
        alias = "ObsidianAurora",
        alias = "obsidian_aurora",
        alias = "obsidian",
        alias = "sequoia_dark",
        alias = "sequoia",
        alias = "dark"
    )]
    SequoiaDark,
    /// Warm Porcelain Light — Alabaster surface (#F5F7F8) with Aegean Mist + Sky Slate tint
    #[serde(
        alias = "LuminousPearl",
        alias = "luminous_pearl",
        alias = "warm_porcelain",
        alias = "porcelain",
        alias = "frost",
        alias = "pearl",
        alias = "light"
    )]
    WarmPorcelain,
    /// Solid Lite (0-Blur) — Crisp flat opaque slate for low-spec / reduced-transparency hardware
    #[serde(
        alias = "OpticalLite",
        alias = "optical_lite",
        alias = "solid_lite",
        alias = "lite"
    )]
    SolidLite,
}

impl ThemeMode {
    pub fn is_light(self) -> bool {
        matches!(self, Self::WarmPorcelain)
    }

    pub fn is_lite(self) -> bool {
        matches!(self, Self::SolidLite)
    }

    pub fn from_config_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "warm_porcelain" | "warmporcelain" | "porcelain" | "frost" | "pearl"
            | "luminous_pearl" | "luminouspearl" | "light" => Self::WarmPorcelain,
            "solid_lite" | "solidlite" | "lite" | "optical_lite" | "opticallite" => Self::SolidLite,
            _ => Self::SequoiaDark,
        }
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::SequoiaDark => "sequoia_dark",
            Self::WarmPorcelain => "warm_porcelain",
            Self::SolidLite => "solid_lite",
        }
    }

    pub fn label_vi(self) -> &'static str {
        match self {
            Self::SequoiaDark => "Tối Sequoia",
            Self::WarmPorcelain => "Sáng Porcelain",
            Self::SolidLite => "Tối Giản",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::SequoiaDark => "Sequoia Dark",
            Self::WarmPorcelain => "Warm Porcelain",
            Self::SolidLite => "Solid Lite",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteInfo {
    pub app: AppId,
    pub mode: ThemeMode,
}

#[derive(Debug, Clone, Copy)]
pub struct StudioTheme {
    pub palette: PaletteInfo,
    pub canvas_base: Color,
    pub surface_card: Color,
    pub surface_elevated: Color,
    pub surface_inset: Color,
    pub surface_subtle: Color,
    pub surface_rail: Color,
    pub border_hairline: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent_from: Color,
    pub accent_to: Color,
    pub accent_satin_top: Color,
    pub accent_satin_bottom: Color,
    pub accent_satin_edge: Color,
    pub accent_on_satin: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_text: Color,
    pub ok: Color,
    pub ok_bg: Color,
    pub ok_text: Color,
    pub warn: Color,
    pub warn_bg: Color,
    pub warn_text: Color,
    pub danger: Color,
    pub danger_bg: Color,
    pub danger_text: Color,
}

pub const fn hex(rgb: u32) -> Color {
    Color::from_rgb(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    )
}

pub const fn rgba(rgb: u32, a: f32) -> Color {
    Color::from_rgba(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        a,
    )
}

impl StudioTheme {
    pub fn new(app: AppId, mode: ThemeMode, _custom_accent: Option<Color>) -> Self {
        let palette = PaletteInfo { app, mode };
        match mode {
            ThemeMode::SequoiaDark => Self {
                palette,
                canvas_base: hex(0x101518),
                surface_card: rgba(0x171F24, 0.86),
                surface_elevated: rgba(0x1C252B, 0.92),
                surface_inset: rgba(0x0E1317, 0.82),
                surface_subtle: rgba(0x202A32, 0.64),
                surface_rail: rgba(0x131A1F, 0.88),
                border_hairline: rgba(0xE8F4F6, 0.10),
                border_strong: rgba(0xE8F4F6, 0.18),
                text_primary: hex(0xF1F6F8),
                text_secondary: hex(0xA6B7C3),
                text_muted: hex(0x7F919F),
                accent_from: hex(0x1E9E99),
                accent_to: hex(0x5B89C2),
                accent_satin_top: hex(0x168480),
                accent_satin_bottom: hex(0x116B68),
                accent_satin_edge: rgba(0x6CDCD6, 0.34),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x1E9E99, 0.15),
                accent_border: rgba(0x4CCAC4, 0.34),
                accent_text: hex(0x54D3CD),
                ok: rgba(0x34B88A, 0.45),
                ok_bg: rgba(0x34B88A, 0.14),
                ok_text: hex(0x6EE0B8),
                warn: rgba(0xE0A33A, 0.46),
                warn_bg: rgba(0xE0A33A, 0.14),
                warn_text: hex(0xF2C672),
                danger: rgba(0xE06370, 0.48),
                danger_bg: rgba(0xE06370, 0.15),
                danger_text: hex(0xF497A1),
            },
            ThemeMode::WarmPorcelain => Self {
                palette,
                canvas_base: hex(0xF5F7F8),
                surface_card: rgba(0xFFFFFF, 0.88),
                surface_elevated: rgba(0xFFFFFF, 0.95),
                surface_inset: rgba(0xEBF0F2, 0.86),
                surface_subtle: rgba(0xE2E9ED, 0.76),
                surface_rail: rgba(0xF7F9FA, 0.90),
                border_hairline: rgba(0x0F1C24, 0.09),
                border_strong: rgba(0x0F1C24, 0.16),
                text_primary: hex(0x121D24),
                text_secondary: hex(0x435562),
                text_muted: hex(0x566875),
                accent_from: hex(0x168480),
                accent_to: hex(0x3E6DA8),
                accent_satin_top: hex(0x168480),
                accent_satin_bottom: hex(0x116B68),
                accent_satin_edge: rgba(0x0B4F4D, 0.34),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x168480, 0.10),
                accent_border: rgba(0x168480, 0.30),
                accent_text: hex(0x0E6B68),
                ok: rgba(0x158A60, 0.36),
                ok_bg: rgba(0x158A60, 0.11),
                ok_text: hex(0x0E6E4B),
                warn: rgba(0xB87314, 0.36),
                warn_bg: rgba(0xD98A1A, 0.12),
                warn_text: hex(0x8A5008),
                danger: rgba(0xC93B4B, 0.36),
                danger_bg: rgba(0xC93B4B, 0.11),
                danger_text: hex(0xA62434),
            },
            ThemeMode::SolidLite => Self {
                palette,
                canvas_base: hex(0x101518),
                surface_card: hex(0x182025),
                surface_elevated: hex(0x1E272D),
                surface_inset: hex(0x12171B),
                surface_subtle: hex(0x232D34),
                surface_rail: hex(0x151C20),
                border_hairline: rgba(0xE8F4F6, 0.11),
                border_strong: rgba(0xE8F4F6, 0.18),
                text_primary: hex(0xF1F6F8),
                text_secondary: hex(0xA6B7C3),
                text_muted: hex(0x7F919F),
                accent_from: hex(0x1E9E99),
                accent_to: hex(0x5B89C2),
                accent_satin_top: hex(0x168480),
                accent_satin_bottom: hex(0x116B68),
                accent_satin_edge: rgba(0x6CDCD6, 0.32),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x1E9E99, 0.15),
                accent_border: rgba(0x4CCAC4, 0.34),
                accent_text: hex(0x54D3CD),
                ok: rgba(0x34B88A, 0.45),
                ok_bg: rgba(0x34B88A, 0.14),
                ok_text: hex(0x6EE0B8),
                warn: rgba(0xE0A33A, 0.46),
                warn_bg: rgba(0xE0A33A, 0.14),
                warn_text: hex(0xF2C672),
                danger: rgba(0xE06370, 0.48),
                danger_bg: rgba(0xE06370, 0.15),
                danger_text: hex(0xF497A1),
            },
        }
    }

    pub fn iced_theme(self) -> Theme {
        let is_light = self.palette.mode.is_light();
        Theme::custom(
            if is_light {
                "MinDrop Porcelain Light".to_string()
            } else {
                "MinDrop Sequoia Aegean".to_string()
            },
            iced::theme::Palette {
                background: self.canvas_base,
                text: self.text_primary,
                primary: self.accent_from,
                success: self.ok_text,
                warning: self.warn_text,
                danger: self.danger_text,
            },
        )
    }
}

pub fn window_shell_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: None,
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn rail_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_rail)),
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn glass_card_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_card)),
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 14.0.into(),
        },
        shadow: if t.palette.mode.is_lite() {
            Shadow::default()
        } else if t.palette.mode.is_light() {
            Shadow {
                color: rgba(0x0F1C26, 0.06),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 0.0,
            }
        } else {
            Shadow {
                color: rgba(0x000000, 0.22),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 0.0,
            }
        },
        snap: true,
    }
}

pub fn glass_elevated_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_elevated)),
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_strong,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: if t.palette.mode.is_lite() {
            Shadow::default()
        } else if t.palette.mode.is_light() {
            Shadow {
                color: rgba(0x0F1C26, 0.08),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 0.0,
            }
        } else {
            Shadow {
                color: rgba(0x000000, 0.28),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 0.0,
            }
        },
        snap: true,
    }
}

pub fn inset_box_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_inset)),
        text_color: Some(t.text_primary),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 11.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn glass_ornament_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(t.surface_card)),
        text_color: Some(t.text_secondary),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn badge_pill_style(
    bg: Color,
    border_color: Color,
    text_color: Color,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(text_color),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Tactile macOS Sequoia Satin primary button (~6% vertical sheen + crisp 1px edge).
pub fn primary_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (top, bot, edge) = match status {
            button::Status::Hovered => (
                mix(t.accent_satin_top, Color::WHITE, 0.08),
                mix(t.accent_satin_bottom, Color::WHITE, 0.06),
                t.accent_satin_edge,
            ),
            button::Status::Pressed => (
                mix(t.accent_satin_top, Color::BLACK, 0.08),
                mix(t.accent_satin_bottom, Color::BLACK, 0.10),
                t.accent_satin_edge,
            ),
            button::Status::Disabled => (t.surface_subtle, t.surface_subtle, t.border_hairline),
            button::Status::Active => (t.accent_satin_top, t.accent_satin_bottom, t.accent_satin_edge),
        };
        let bg = if matches!(status, button::Status::Disabled) {
            Background::Color(t.surface_subtle)
        } else {
            Background::Gradient(iced::Gradient::Linear(
                gradient::Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, top)
                    .add_stop(1.0, bot),
            ))
        };
        button::Style {
            background: Some(bg),
            text_color: if matches!(status, button::Status::Disabled) {
                t.text_muted
            } else {
                t.accent_on_satin
            },
            border: Border {
                color: edge,
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn ghost_btn_style(
    t: StudioTheme,
    active: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let is_light = t.palette.mode.is_light();
        let hover_bg = if is_light {
            rgba(0x0F1C26, 0.06)
        } else {
            rgba(0xE8F4F8, 0.08)
        };
        let pressed_bg = if is_light {
            rgba(0x0F1C26, 0.10)
        } else {
            rgba(0xE8F4F8, 0.12)
        };
        let base_bg = if active {
            t.accent_soft
        } else if is_light {
            rgba(0xFFFFFF, 0.65)
        } else {
            rgba(0xFFFFFF, 0.035)
        };
        let bg = match status {
            button::Status::Hovered => {
                if active {
                    mix(t.accent_soft, t.accent_from, 0.12)
                } else {
                    hover_bg
                }
            }
            button::Status::Pressed => pressed_bg,
            button::Status::Disabled => t.surface_inset,
            button::Status::Active => base_bg,
        };
        let border_c = if active {
            t.accent_border
        } else if matches!(status, button::Status::Hovered) {
            t.border_strong
        } else {
            t.border_hairline
        };
        let fg = match status {
            button::Status::Disabled => t.text_muted,
            _ if active => t.accent_text,
            button::Status::Hovered => t.text_primary,
            _ => t.text_secondary,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn nav_pill_btn_style(
    t: StudioTheme,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let is_light = t.palette.mode.is_light();
        let bg = if active {
            t.accent_soft
        } else {
            match status {
                button::Status::Hovered => {
                    if is_light {
                        rgba(0x0F1C26, 0.05)
                    } else {
                        rgba(0xE8F4F8, 0.06)
                    }
                }
                button::Status::Pressed => {
                    if is_light {
                        rgba(0x0F1C26, 0.09)
                    } else {
                        rgba(0xE8F4F8, 0.10)
                    }
                }
                _ => Color::TRANSPARENT,
            }
        };
        let border_c = if active {
            t.accent_border
        } else {
            Color::TRANSPARENT
        };
        let fg = if active {
            t.accent_text
        } else if matches!(status, button::Status::Hovered) {
            t.text_primary
        } else {
            t.text_secondary
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn glass_input_style(
    t: StudioTheme,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let hovered = matches!(status, text_input::Status::Hovered);
        text_input::Style {
            background: Background::Color(t.surface_inset),
            border: Border {
                color: if focused {
                    t.accent_from
                } else if hovered {
                    t.border_strong
                } else {
                    t.border_hairline
                },
                width: if focused { 1.3 } else { 1.0 },
                radius: 10.0.into(),
            },
            icon: t.text_muted,
            placeholder: t.text_muted,
            value: t.text_primary,
            selection: t.accent_soft,
        }
    }
}

pub fn glass_progress_style(t: StudioTheme) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(t.surface_inset),
        bar: Background::Gradient(iced::Gradient::Linear(
            gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
                .add_stop(0.0, t.accent_from)
                .add_stop(1.0, t.accent_to),
        )),
        border: Border {
            color: t.border_hairline,
            width: 0.5,
            radius: 999.0.into(),
        },
    }
}

pub fn glass_scrollable_style(
    t: StudioTheme,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_, status| {
        let active = matches!(
            status,
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. }
        );
        let scroller_color = if active {
            t.accent_border
        } else {
            t.border_strong
        };
        let rail = scrollable::Rail {
            background: Some(Background::Color(Color::TRANSPARENT)),
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(scroller_color),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 999.0.into(),
                },
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(t.surface_elevated),
                border: Border {
                    color: t.border_hairline,
                    width: 1.0,
                    radius: 999.0.into(),
                },
                shadow: Shadow::default(),
                icon: t.text_secondary,
            },
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_canonical_and_legacy_theme_mode_names() {
        for (raw, expected) in [
            ("\"SequoiaDark\"", ThemeMode::SequoiaDark),
            ("\"ObsidianAurora\"", ThemeMode::SequoiaDark),
            ("\"obsidian\"", ThemeMode::SequoiaDark),
            ("\"sequoia_dark\"", ThemeMode::SequoiaDark),
            ("\"WarmPorcelain\"", ThemeMode::WarmPorcelain),
            ("\"LuminousPearl\"", ThemeMode::WarmPorcelain),
            ("\"frost\"", ThemeMode::WarmPorcelain),
            ("\"pearl\"", ThemeMode::WarmPorcelain),
            ("\"warm_porcelain\"", ThemeMode::WarmPorcelain),
            ("\"SolidLite\"", ThemeMode::SolidLite),
            ("\"OpticalLite\"", ThemeMode::SolidLite),
            ("\"optical_lite\"", ThemeMode::SolidLite),
            ("\"lite\"", ThemeMode::SolidLite),
            ("\"solid_lite\"", ThemeMode::SolidLite),
        ] {
            let parsed: ThemeMode = serde_json::from_str(raw).expect(raw);
            assert_eq!(parsed, expected, "serde failed for {raw}");
        }

        for mode in [
            ThemeMode::SequoiaDark,
            ThemeMode::WarmPorcelain,
            ThemeMode::SolidLite,
        ] {
            assert_eq!(ThemeMode::from_config_str(mode.as_config_str()), mode);
        }
        assert_eq!(ThemeMode::from_config_str("obsidian"), ThemeMode::SequoiaDark);
        assert_eq!(ThemeMode::from_config_str("frost"), ThemeMode::WarmPorcelain);
        assert_eq!(ThemeMode::from_config_str("optical_lite"), ThemeMode::SolidLite);
    }

    fn srgb_channel_to_linear(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn relative_luminance(c: Color) -> f32 {
        0.2126 * srgb_channel_to_linear(c.r)
            + 0.7152 * srgb_channel_to_linear(c.g)
            + 0.0722 * srgb_channel_to_linear(c.b)
    }

    fn composite_over(fg: Color, bg: Color) -> Color {
        let a = fg.a.clamp(0.0, 1.0);
        Color::from_rgb(
            fg.r * a + bg.r * (1.0 - a),
            fg.g * a + bg.g * (1.0 - a),
            fg.b * a + bg.b * (1.0 - a),
        )
    }

    fn contrast_ratio(fg: Color, bg: Color) -> f32 {
        let fg_opaque = composite_over(fg, bg);
        let l1 = relative_luminance(fg_opaque);
        let l2 = relative_luminance(bg);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn enforces_wcag_aa_contrast_across_all_three_theme_modes() {
        const WCAG_AA_NORMAL: f32 = 4.5;

        for mode in [
            ThemeMode::SequoiaDark,
            ThemeMode::WarmPorcelain,
            ThemeMode::SolidLite,
        ] {
            let t = StudioTheme::new(AppId::MinDrop, mode, None);
            let card = composite_over(t.surface_card, t.canvas_base);
            let elevated = composite_over(t.surface_elevated, t.canvas_base);
            let inset = composite_over(t.surface_inset, card);
            let rail = composite_over(t.surface_rail, t.canvas_base);
            let accent_badge = composite_over(t.accent_soft, card);
            let ok_badge = composite_over(t.ok_bg, card);
            let warn_badge = composite_over(t.warn_bg, card);
            let danger_badge = composite_over(t.danger_bg, card);

            let pairs: [(&str, Color, Color); 14] = [
                ("text_primary on canvas", t.text_primary, t.canvas_base),
                ("text_primary on card", t.text_primary, card),
                ("text_primary on elevated", t.text_primary, elevated),
                ("text_primary on inset", t.text_primary, inset),
                ("text_primary on rail", t.text_primary, rail),
                ("text_secondary on card", t.text_secondary, card),
                ("text_secondary on inset", t.text_secondary, inset),
                ("text_muted on card", t.text_muted, card),
                ("accent_text on card", t.accent_text, card),
                ("accent_text on accent_soft", t.accent_text, accent_badge),
                ("accent_on_satin on satin_top", t.accent_on_satin, t.accent_satin_top),
                ("accent_on_satin on satin_bottom", t.accent_on_satin, t.accent_satin_bottom),
                ("ok_text on ok_bg", t.ok_text, ok_badge),
                ("warn_text on warn_bg", t.warn_text, warn_badge),
            ];

            for (name, fg, bg) in pairs {
                let ratio = contrast_ratio(fg, bg);
                assert!(
                    ratio >= WCAG_AA_NORMAL,
                    "{mode:?} failed WCAG AA for `{name}`: contrast {ratio:.2}:1 < {WCAG_AA_NORMAL}:1"
                );
            }

            let danger_ratio = contrast_ratio(t.danger_text, danger_badge);
            assert!(
                danger_ratio >= WCAG_AA_NORMAL,
                "{mode:?} failed WCAG AA for `danger_text on danger_bg`: contrast {danger_ratio:.2}:1 < {WCAG_AA_NORMAL}:1"
            );
        }
    }
}
