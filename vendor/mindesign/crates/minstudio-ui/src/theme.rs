use iced::gradient::Linear;
use iced::widget::{button, container, progress_bar, scrollable, slider, text_input};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};
use minstudio_tokens::{AppId, MinPalette, MoodId, RgbaColor, ThemeMode};

pub const fn to_iced(c: RgbaColor) -> Color {
    Color::from_rgba(c.r, c.g, c.b, c.a)
}

#[derive(Debug, Clone, Copy)]
pub struct StudioTheme {
    pub palette: MinPalette,
    pub is_dark: bool,
    pub is_lite: bool,
    pub canvas: Color,
    pub window_backdrop: Color,
    pub rail: Color,
    pub topbar: Color,
    pub surface_subtle: Color,
    pub surface_card: Color,
    pub surface_card_hover: Color,
    pub surface_elevated: Color,
    pub surface_inset: Color,
    pub border_hairline: Color,
    pub border_strong: Color,
    pub specular_top: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent_from: Color,
    pub accent_to: Color,
    pub accent_lobe3: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub text_on_accent: Color,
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

impl StudioTheme {
    pub fn new(app: AppId, mode: ThemeMode, mood: Option<MoodId>) -> Self {
        let p = MinPalette::resolve(app, mode, mood);
        Self {
            palette: p,
            is_dark: p.surface.is_dark,
            is_lite: p.surface.is_lite,
            canvas: to_iced(p.surface.canvas),
            window_backdrop: to_iced(p.surface.window_backdrop),
            rail: to_iced(p.surface.rail),
            topbar: to_iced(p.surface.topbar),
            surface_subtle: to_iced(p.surface.surface_subtle),
            surface_card: to_iced(p.surface.surface_card),
            surface_card_hover: to_iced(p.surface.surface_card_hover),
            surface_elevated: to_iced(p.surface.surface_elevated),
            surface_inset: to_iced(p.surface.surface_inset),
            border_hairline: to_iced(p.surface.border_hairline),
            border_strong: to_iced(p.surface.border_strong),
            specular_top: to_iced(p.surface.specular_top),
            text_primary: to_iced(p.surface.text_primary),
            text_secondary: to_iced(p.surface.text_secondary),
            text_muted: to_iced(p.surface.text_muted),
            accent_from: to_iced(p.accent_from),
            accent_to: to_iced(p.accent_to),
            accent_lobe3: to_iced(p.accent_lobe3),
            accent_text: to_iced(p.accent_text),
            accent_soft: to_iced(p.accent_soft),
            accent_border: to_iced(p.accent_border),
            text_on_accent: to_iced(p.text_on_accent),
            ok: to_iced(p.surface.ok),
            ok_bg: to_iced(p.surface.ok_bg),
            ok_text: to_iced(p.surface.ok_text),
            warn: to_iced(p.surface.warn),
            warn_bg: to_iced(p.surface.warn_bg),
            warn_text: to_iced(p.surface.warn_text),
            danger: to_iced(p.surface.danger),
            danger_bg: to_iced(p.surface.danger_bg),
            danger_text: to_iced(p.surface.danger_text),
        }
    }

    pub fn iced_theme(&self) -> Theme {
        Theme::custom(
            format!("MinStudio {}", self.palette.app.name()),
            iced::theme::Palette {
                background: self.canvas,
                text: self.text_primary,
                primary: self.accent_from,
                success: self.ok,
                warning: self.warn,
                danger: self.danger,
            },
        )
    }

    pub fn signature_gradient(&self) -> Background {
        let grad = Linear::new(Radians(2.356))
            .add_stop(0.0, self.accent_from)
            .add_stop(1.0, self.accent_to);
        Background::Gradient(Gradient::Linear(grad))
    }

    /// VisionOS Luminous Cut-Glass multi-stop gradient (top-lit Fresnel reflection + translucent body).
    pub fn cut_glass_bg(&self, elevated: bool) -> Background {
        if self.is_lite {
            return Background::Color(if elevated {
                self.surface_elevated
            } else {
                self.surface_card
            });
        }

        if self.is_dark {
            let top = Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.22 } else { 0.16 });
            let mid = Color::from_rgba(0.086, 0.133, 0.258, if elevated { 0.58 } else { 0.38 });
            let bot = Color::from_rgba(0.039, 0.067, 0.141, if elevated { 0.72 } else { 0.52 });
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.55))
                    .add_stop(0.0, top)
                    .add_stop(0.42, mid)
                    .add_stop(1.0, bot),
            ))
        } else {
            let top = Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.94 } else { 0.84 });
            let mid = Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.76 } else { 0.54 });
            let bot = Color::from_rgba(0.941, 0.973, 1.0, if elevated { 0.84 } else { 0.68 });
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.55))
                    .add_stop(0.0, top)
                    .add_stop(0.48, mid)
                    .add_stop(1.0, bot),
            ))
        }
    }
}

pub fn window_shell_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: if t.is_lite {
            Some(Background::Color(t.window_backdrop))
        } else {
            None
        },
        border: Border {
            color: t.border_strong,
            width: 1.0,
            radius: t.palette.window_radius.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn topbar_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(if t.is_lite {
            Background::Color(t.topbar)
        } else if t.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.11))
                    .add_stop(1.0, Color::from_rgba(0.055, 0.086, 0.176, 0.48)),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.86))
                    .add_stop(1.0, Color::from_rgba(0.953, 0.976, 1.0, 0.60)),
            ))
        }),
        border: Border {
            color: t.border_hairline,
            width: 0.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn rail_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(if t.is_lite {
            Background::Color(t.rail)
        } else {
            t.cut_glass_bg(false)
        }),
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
        text_color: Some(t.text_primary),
        background: Some(t.cut_glass_bg(false)),
        border: Border {
            color: if t.is_lite {
                t.border_hairline
            } else {
                t.border_strong
            },
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.48 } else { 0.13 }),
                offset: Vector::new(0.0, 14.0),
                blur_radius: 34.0,
            }
        },
        snap: true,
    }
}

pub fn glass_elevated_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(t.cut_glass_bg(true)),
        border: Border {
            color: t.specular_top,
            width: 1.2,
            radius: 18.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.62 } else { 0.18 }),
                offset: Vector::new(0.0, 20.0),
                blur_radius: 44.0,
            }
        },
        snap: true,
    }
}

/// Tier 3 VisionOS Floating Glass Pill Ornament (Dock / Transport Bar / Quick Action Strip).
pub fn glass_ornament_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(t.cut_glass_bg(true)),
        border: Border {
            color: if t.is_lite {
                t.border_strong
            } else {
                t.specular_top
            },
            width: 1.2,
            radius: 999.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color {
                    a: if t.is_dark { 0.34 } else { 0.22 },
                    ..t.accent_from
                },
                offset: Vector::new(0.0, 14.0),
                blur_radius: 36.0,
            }
        },
        snap: true,
    }
}

pub fn inset_box_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(Background::Color(t.surface_inset)),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn badge_pill_style(
    bg: Color,
    border_c: Color,
    fg: Color,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(fg),
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_c,
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn primary_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut style = button::Style {
            background: Some(t.signature_gradient()),
            text_color: t.text_on_accent,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if t.is_dark { 0.38 } else { 0.55 }),
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color {
                        a: 0.44,
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 22.0,
                }
            },
            snap: true,
        };
        if matches!(status, button::Status::Hovered) {
            style.background = Some(Background::Color(t.accent_to));
        } else if matches!(status, button::Status::Pressed) {
            style.shadow = Shadow::default();
        }
        style
    }
}

pub fn ghost_btn_style(
    t: StudioTheme,
    active: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            t.accent_soft
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => t.surface_card_hover,
                _ => t.surface_subtle,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { t.accent_text } else { t.text_primary },
            border: Border {
                color: if active { t.accent_border } else { t.border_hairline },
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
        let bg = if active {
            t.accent_soft
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            t.surface_subtle
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { t.accent_text } else { t.text_secondary },
            border: Border {
                color: if active { t.accent_border } else { Color::TRANSPARENT },
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn glass_input_style(
    t: StudioTheme,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| text_input::Style {
        background: Background::Color(t.surface_inset),
        border: Border {
            color: match status {
                text_input::Status::Focused { .. } => t.accent_from,
                text_input::Status::Hovered => t.border_strong,
                _ => t.border_hairline,
            },
            width: 1.0,
            radius: 12.0.into(),
        },
        icon: t.text_muted,
        placeholder: t.text_muted,
        value: t.text_primary,
        selection: t.accent_soft,
    }
}

pub fn glass_scrollable_style(
    t: StudioTheme,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_, status| {
        let scroller_color = match status {
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
                t.border_strong
            }
            _ => t.border_hairline,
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
                    radius: 8.0.into(),
                },
                shadow: Shadow::default(),
                icon: t.text_primary,
            },
        }
    }
}

pub fn glass_slider_style(t: StudioTheme) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(t.accent_from),
                Background::Color(t.border_hairline),
            ),
            width: 4.0,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            background: Background::Color(if t.is_dark { Color::WHITE } else { t.accent_from }),
            border_width: 1.5,
            border_color: t.accent_from,
        },
    }
}

pub fn glass_progress_style(t: StudioTheme) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(t.surface_inset),
        bar: t.signature_gradient(),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 999.0.into(),
        },
    }
}
