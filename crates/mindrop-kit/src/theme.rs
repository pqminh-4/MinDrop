//! Theme tokens and component styles for MinDrop (Aegean Teal + Sky Slate).
//! Follows the macOS Sequoia / Arc Tactile Craft system:
//! - Calm 2-tone diagonal ambient wash
//! - Airy translucent frosted cards (84–90%) with crisp hairline edges
//! - Tactile Satin primary CTA (~6% vertical sheen)

use iced::widget::{button, container, progress_bar, scrollable, text_input};
use iced::{gradient, Background, Border, Color, Radians, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppId {
    MinDrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Sequoia Aegean Dark — Deep slate canvas with Aegean Teal + Sky Slate wash
    #[default]
    ObsidianAurora,
    /// Warm Porcelain Light — Alabaster surface with Aegean Mist + Sky Slate tint
    LuminousPearl,
    /// Optical Lite — Crisp flat opaque slate for low-spec / reduced-transparency hardware
    OpticalLite,
}

impl ThemeMode {
    pub fn is_light(self) -> bool {
        matches!(self, Self::LuminousPearl)
    }

    pub fn is_lite(self) -> bool {
        matches!(self, Self::OpticalLite)
    }

    pub fn label_vi(self) -> &'static str {
        match self {
            Self::ObsidianAurora => "Tối Sequoia",
            Self::LuminousPearl => "Sáng Porcelain",
            Self::OpticalLite => "Tối Giản",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::ObsidianAurora => "Sequoia Dark",
            Self::LuminousPearl => "Porcelain Light",
            Self::OpticalLite => "Optical Lite",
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
            ThemeMode::ObsidianAurora => Self {
                palette,
                canvas_base: hex(0x101417),
                surface_card: rgba(0x171E24, 0.86),
                surface_elevated: rgba(0x1C242B, 0.92),
                surface_inset: rgba(0x0E1318, 0.80),
                surface_subtle: rgba(0x202A33, 0.62),
                surface_rail: rgba(0x13191E, 0.88),
                border_hairline: rgba(0xE8F4F8, 0.10),
                border_strong: rgba(0xE8F4F8, 0.17),
                text_primary: hex(0xF1F6F9),
                text_secondary: hex(0xA6B6C2),
                text_muted: hex(0x738492),
                accent_from: hex(0x2DB6C8),
                accent_to: hex(0x5C9BE8),
                accent_satin_top: hex(0x1E8FA5),
                accent_satin_bottom: hex(0x15768A),
                accent_satin_edge: rgba(0x7CE1EE, 0.34),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x2DB6C8, 0.14),
                accent_border: rgba(0x4CCCE0, 0.34),
                accent_text: hex(0x63D6E6),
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
            ThemeMode::LuminousPearl => Self {
                palette,
                canvas_base: hex(0xF4F7F9),
                surface_card: rgba(0xFFFFFF, 0.86),
                surface_elevated: rgba(0xFFFFFF, 0.94),
                surface_inset: rgba(0xEAF0F4, 0.84),
                surface_subtle: rgba(0xE2EAF0, 0.72),
                surface_rail: rgba(0xF7FAFC, 0.88),
                border_hairline: rgba(0x0F1C26, 0.09),
                border_strong: rgba(0x0F1C26, 0.16),
                text_primary: hex(0x121D26),
                text_secondary: hex(0x4A5B68),
                text_muted: hex(0x708290),
                accent_from: hex(0x0F7E96),
                accent_to: hex(0x2D6CC7),
                accent_satin_top: hex(0x148299),
                accent_satin_bottom: hex(0x0E6B7F),
                accent_satin_edge: rgba(0x0A5363, 0.35),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x0F7E96, 0.10),
                accent_border: rgba(0x0F7E96, 0.30),
                accent_text: hex(0x0C6A80),
                ok: rgba(0x158A60, 0.36),
                ok_bg: rgba(0x158A60, 0.11),
                ok_text: hex(0x0E6E4B),
                warn: rgba(0xB87314, 0.36),
                warn_bg: rgba(0xD98A1A, 0.12),
                warn_text: hex(0x9A5B0C),
                danger: rgba(0xC93B4B, 0.36),
                danger_bg: rgba(0xC93B4B, 0.11),
                danger_text: hex(0xA62938),
            },
            ThemeMode::OpticalLite => Self {
                palette,
                canvas_base: hex(0x14191D),
                surface_card: hex(0x1B2228),
                surface_elevated: hex(0x212930),
                surface_inset: hex(0x12171B),
                surface_subtle: hex(0x242D35),
                surface_rail: hex(0x171D22),
                border_hairline: rgba(0xE8F4F8, 0.11),
                border_strong: rgba(0xE8F4F8, 0.18),
                text_primary: hex(0xF1F6F9),
                text_secondary: hex(0xA6B6C2),
                text_muted: hex(0x738492),
                accent_from: hex(0x2DB6C8),
                accent_to: hex(0x5C9BE8),
                accent_satin_top: hex(0x1C899E),
                accent_satin_bottom: hex(0x157387),
                accent_satin_edge: rgba(0x7CE1EE, 0.32),
                accent_on_satin: hex(0xFFFFFF),
                accent_soft: rgba(0x2DB6C8, 0.14),
                accent_border: rgba(0x4CCCE0, 0.34),
                accent_text: hex(0x63D6E6),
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
