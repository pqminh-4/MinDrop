use crate::backdrop::{BackdropBlurMode, BackdropStatus, window_clear_color};
use iced::gradient::Linear;
use iced::widget::{button, container, progress_bar, scrollable, slider, text_input};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};
use minstudio_tokens::{AppId, DOCK_METRICS, MinPalette, MoodId, RgbaColor, ThemeMode, VISION_GLASS_SPEC};

pub const fn to_iced(c: RgbaColor) -> Color {
    Color::from_rgba(c.r, c.g, c.b, c.a)
}

/// User-adjustable optical clarity & expanded menu frost settings for VisionOS Glass modes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassSettings {
    /// Backdrop frost/tint density (`0.0` = ultra-clear see-through, `0.24` = balanced clear default, `1.0` = deep frosted).
    pub backdrop_frost: f32,
    /// Opacity/frost density of the Left Floating Pill Dock when expanded (`0.65..=0.98`, default `0.90`).
    pub menu_expanded_frost: f32,
    /// Native Windows 11 OS blur mode (`Win11Acrylic` vs `ClearGlass` 0-blur).
    pub blur_mode: BackdropBlurMode,
}

impl Default for GlassSettings {
    fn default() -> Self {
        Self::balanced()
    }
}

impl GlassSettings {
    /// Ultra-clear see-through glass: sharply reveals desktop wallpaper and underlying windows.
    pub const fn clear() -> Self {
        Self {
            backdrop_frost: 0.10,
            menu_expanded_frost: 0.90,
            blur_mode: BackdropBlurMode::ClearGlass,
        }
    }

    /// Balanced clear frosted glass (v3.1 default): lower backdrop opacity so behind-window context
    /// stays clearly visible while expanded menus remain dense and razor-sharp.
    pub const fn balanced() -> Self {
        Self {
            backdrop_frost: 0.24,
            menu_expanded_frost: 0.90,
            blur_mode: BackdropBlurMode::Win11Acrylic,
        }
    }

    /// Deeper frosted VisionOS glass for busy bright backgrounds.
    pub const fn frosted() -> Self {
        Self {
            backdrop_frost: 0.68,
            menu_expanded_frost: 0.94,
            blur_mode: BackdropBlurMode::Win11Acrylic,
        }
    }

    pub fn with_backdrop_frost(mut self, frost: f32) -> Self {
        self.backdrop_frost = frost.clamp(0.0, 1.0);
        self
    }

    pub fn with_menu_expanded_frost(mut self, frost: f32) -> Self {
        self.menu_expanded_frost = frost.clamp(0.65, 0.98);
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StudioTheme {
    pub palette: MinPalette,
    pub is_dark: bool,
    pub is_lite: bool,
    pub is_translucent: bool,
    pub backdrop_active: bool,
    pub backdrop_status: BackdropStatus,
    pub glass: GlassSettings,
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
        let default_status = if mode.is_translucent() {
            BackdropStatus::AcrylicActive
        } else {
            BackdropStatus::Disabled
        };
        Self::with_backdrop(app, mode, mood, default_status)
    }

    pub fn with_backdrop(
        app: AppId,
        mode: ThemeMode,
        mood: Option<MoodId>,
        backdrop_status: BackdropStatus,
    ) -> Self {
        Self::with_glass(app, mode, mood, backdrop_status, GlassSettings::default())
    }

    pub fn with_glass(
        app: AppId,
        mode: ThemeMode,
        mood: Option<MoodId>,
        backdrop_status: BackdropStatus,
        glass: GlassSettings,
    ) -> Self {
        let p = MinPalette::resolve(app, mode, mood);
        let is_translucent = p.surface.is_translucent;
        let backdrop_active = is_translucent && backdrop_status.is_translucent_active();
        Self {
            palette: p,
            is_dark: p.surface.is_dark,
            is_lite: p.surface.is_lite,
            is_translucent,
            backdrop_active,
            backdrop_status,
            glass,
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
                background: window_clear_color(*self, self.backdrop_status),
                text: self.text_primary,
                primary: self.accent_from,
                success: self.ok,
                warning: self.warn,
                danger: self.danger,
            },
        )
    }

    /// Use with `iced::application(...).style(|state, _| state.current_theme().application_style())`
    /// so Windows 11 DWM Acrylic compositing stays crystal clear behind transparent surfaces.
    pub fn application_style(&self) -> iced::theme::Style {
        iced::theme::Style {
            background_color: window_clear_color(*self, self.backdrop_status),
            text_color: self.text_primary,
        }
    }

    pub fn signature_gradient(&self) -> Background {
        let grad = Linear::new(Radians(2.356))
            .add_stop(0.0, self.accent_from)
            .add_stop(1.0, self.accent_to);
        Background::Gradient(Gradient::Linear(grad))
    }

    /// VisionOS Luminous Cut-Glass multi-stop gradient (top-lit Fresnel reflection + frosted body).
    pub fn cut_glass_bg(&self, elevated: bool) -> Background {
        if self.is_lite {
            return Background::Color(if elevated {
                self.surface_elevated
            } else {
                self.surface_card
            });
        }

        // Scale glass body opacity gently with user's `backdrop_frost` setting when translucent
        let alpha_scale = if self.is_translucent && self.backdrop_active {
            if elevated {
                0.78 + 0.24 * self.glass.backdrop_frost.clamp(0.0, 1.0)
            } else {
                0.62 + 0.40 * self.glass.backdrop_frost.clamp(0.0, 1.0)
            }
        } else {
            1.0
        };

        if self.is_dark {
            let top = Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.24 } else { 0.17 });
            let mid = Color::from_rgba(
                0.086,
                0.118,
                0.215,
                (if elevated { 0.62 } else { 0.42 }) * alpha_scale,
            );
            let bot = Color::from_rgba(
                0.043,
                0.067,
                0.133,
                (if elevated { 0.74 } else { 0.54 }) * alpha_scale,
            );
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.55))
                    .add_stop(0.0, top)
                    .add_stop(0.42, mid)
                    .add_stop(1.0, bot),
            ))
        } else {
            let top = Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.94 } else { 0.84 });
            let mid = Color::from_rgba(
                0.985,
                0.992,
                1.0,
                (if elevated { 0.78 } else { 0.56 }) * alpha_scale,
            );
            let bot = Color::from_rgba(
                0.935,
                0.968,
                1.0,
                (if elevated { 0.86 } else { 0.68 }) * alpha_scale,
            );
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
            color: if t.is_translucent {
                t.border_hairline
            } else {
                t.border_strong
            },
            width: 1.0,
            radius: t.palette.window_radius.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Borderless Spatial Header row container — completely transparent so DWM Acrylic flows edge-to-edge.
pub fn topbar_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: None,
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Floating Header capsule pill (Brand / Ctrl+K / Controls clusters in Borderless Spatial Header).
pub fn header_pill_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(t.text_primary),
        background: Some(t.cut_glass_bg(true)),
        border: Border {
            color: t.border_strong,
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.42 } else { 0.14 }),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            }
        },
        snap: true,
    }
}

/// VisionOS Left Floating Vertical Pill Dock with adaptive frosting:
/// - Collapsed (`expand_ratio = 0.0`): airy translucent glass pill letting the backdrop breathe.
/// - Expanded (`expand_ratio = 1.0`): dense high-frost surface (`menu_expanded_frost`, default ~90-93%)
///   so menu labels and sublabels stay razor-sharp over busy content or bright wallpapers.
pub fn floating_dock_style_expanded(
    t: StudioTheme,
    expand_ratio: f32,
) -> impl Fn(&Theme) -> container::Style {
    let ratio = expand_ratio.clamp(0.0, 1.0);
    move |_| {
        let bg = if t.is_lite {
            Background::Color(t.rail)
        } else {
            let target_alpha = t.glass.menu_expanded_frost.clamp(0.65, 0.98);
            if t.is_dark {
                let collapsed_mid = 0.42;
                let collapsed_bot = 0.54;
                let exp_top = (target_alpha - 0.06).max(0.55);
                let exp_mid = target_alpha.max(VISION_GLASS_SPEC.dock_expanded_alpha_dark * 0.85);
                let exp_bot = (target_alpha + 0.04).min(0.98);

                let top_a = 0.20 + (exp_top - 0.20) * ratio;
                let mid_a = collapsed_mid + (exp_mid - collapsed_mid) * ratio;
                let bot_a = collapsed_bot + (exp_bot - collapsed_bot) * ratio;

                Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(2.62))
                        .add_stop(0.0, Color::from_rgba(0.11, 0.15, 0.25, top_a))
                        .add_stop(0.42, Color::from_rgba(0.055, 0.082, 0.155, mid_a))
                        .add_stop(1.0, Color::from_rgba(0.032, 0.050, 0.105, bot_a)),
                ))
            } else {
                let collapsed_mid = 0.56;
                let collapsed_bot = 0.66;
                let exp_top = (target_alpha + 0.04).min(0.99);
                let exp_mid = target_alpha.max(VISION_GLASS_SPEC.dock_expanded_alpha_light * 0.85);
                let exp_bot = (target_alpha + 0.02).min(0.98);

                let top_a = 0.82 + (exp_top - 0.82) * ratio;
                let mid_a = collapsed_mid + (exp_mid - collapsed_mid) * ratio;
                let bot_a = collapsed_bot + (exp_bot - collapsed_bot) * ratio;

                Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(2.62))
                        .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, top_a))
                        .add_stop(0.48, Color::from_rgba(0.968, 0.984, 1.0, mid_a))
                        .add_stop(1.0, Color::from_rgba(0.935, 0.965, 1.0, bot_a)),
                ))
            }
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: if t.is_lite {
                    t.border_strong
                } else {
                    t.specular_top
                },
                width: 1.2 + 0.25 * ratio,
                radius: DOCK_METRICS.dock_radius.into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(
                        0.0,
                        0.0,
                        0.0,
                        if t.is_dark {
                            0.54 + 0.22 * ratio
                        } else {
                            0.18 + 0.10 * ratio
                        },
                    ),
                    offset: Vector::new(0.0, 16.0 + 6.0 * ratio),
                    blur_radius: 36.0 + 18.0 * ratio,
                }
            },
            snap: true,
        }
    }
}

/// VisionOS Left Floating Vertical Pill Dock (collapsed default style).
pub fn floating_dock_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    floating_dock_style_expanded(t, 0.0)
}

/// VisionOS Bottom Floating Action Dock (Horizontal Ornament Pill).
pub fn bottom_dock_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    glass_ornament_style(t)
}

pub fn rail_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    floating_dock_style(t)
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
            radius: 18.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.44 } else { 0.12 }),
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
            width: 1.25,
            radius: 22.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.66 } else { 0.18 }),
                offset: Vector::new(0.0, 22.0),
                blur_radius: 48.0,
            }
        },
        snap: true,
    }
}

/// Tier 3 VisionOS Floating Glass Pill Ornament (Bottom Action Dock / Transport Bar / Quick Strip).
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
            width: 1.25,
            radius: 999.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color {
                    a: if t.is_dark { 0.38 } else { 0.24 },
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
                color: Color::from_rgba(1.0, 1.0, 1.0, if t.is_dark { 0.42 } else { 0.60 }),
                width: 1.0,
                radius: 999.0.into(),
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
                color: if active {
                    t.accent_border
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// VisionOS Floating Dock navigation item style (pill highlight + luminous signature shadow).
pub fn dock_item_style(
    t: StudioTheme,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            t.accent_soft
        } else if hovered {
            t.surface_subtle
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                t.accent_text
            } else if hovered {
                t.text_primary
            } else {
                t.text_secondary
            },
            border: Border {
                color: if active {
                    t.accent_border
                } else if hovered {
                    t.border_hairline
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: DOCK_METRICS.dock_item_radius.into(),
            },
            shadow: if active && !t.is_lite {
                Shadow {
                    color: Color {
                        a: 0.28,
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    }
}

pub fn nav_pill_btn_style(
    t: StudioTheme,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    dock_item_style(t, active)
}

pub fn close_btn_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                t.danger_bg
            } else {
                Color::TRANSPARENT
            })),
            text_color: if hovered {
                t.danger_text
            } else {
                t.text_secondary
            },
            border: Border {
                color: if hovered {
                    t.danger
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 999.0.into(),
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
            background: Background::Color(if t.is_dark {
                Color::WHITE
            } else {
                t.accent_from
            }),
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

// ============================================================================
// MinDesign v3.2 — Architectural Preset Surface & CTA Styles
// ============================================================================

/// Option 1 (Spatial Bento): Modular Bento glass card with crisp 20px corners and balanced clarity.
pub fn bento_card_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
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
            radius: 20.0.into(),
        },
        shadow: if t.is_lite {
            Shadow::default()
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.42 } else { 0.11 }),
                offset: Vector::new(0.0, 14.0),
                blur_radius: 32.0,
            }
        },
        snap: true,
    }
}

/// Option 2 (Ultra-Minimal Focus): Floating top centered Dynamic Island status capsule.
pub fn focus_island_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if t.is_lite {
            Background::Color(t.surface_elevated)
        } else if t.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.6))
                    .add_stop(0.0, Color::from_rgba(0.14, 0.19, 0.30, 0.78))
                    .add_stop(1.0, Color::from_rgba(0.05, 0.08, 0.15, 0.86)),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.6))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.92))
                    .add_stop(1.0, Color::from_rgba(0.94, 0.97, 1.0, 0.86)),
            ))
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: if t.is_lite {
                    t.border_strong
                } else {
                    t.specular_top
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.56 } else { 0.14 }),
                    offset: Vector::new(0.0, 12.0),
                    blur_radius: 28.0,
                }
            },
            snap: true,
        }
    }
}

/// Option 2 (Ultra-Minimal Focus): Airy focal hero glass container that preserves see-through clarity.
pub fn focus_hero_stage_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if t.is_lite {
            Background::Color(t.surface_card)
        } else if t.is_dark {
            let frost = 0.24 + 0.32 * t.glass.backdrop_frost.clamp(0.0, 1.0);
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.5))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.14))
                    .add_stop(0.45, Color::from_rgba(0.08, 0.11, 0.20, frost))
                    .add_stop(1.0, Color::from_rgba(0.04, 0.06, 0.13, (frost + 0.14).min(0.84))),
            ))
        } else {
            let frost = 0.52 + 0.28 * t.glass.backdrop_frost.clamp(0.0, 1.0);
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.5))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.82))
                    .add_stop(1.0, Color::from_rgba(0.94, 0.97, 1.0, frost)),
            ))
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: if t.is_lite {
                    t.border_strong
                } else {
                    t.border_hairline
                },
                width: 1.0,
                radius: 26.0.into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.48 } else { 0.12 }),
                    offset: Vector::new(0.0, 20.0),
                    blur_radius: 46.0,
                }
            },
            snap: true,
        }
    }
}

/// Option 3 (Pro Workstation): High-frost dense right inspector / telemetry sidebar (~90% opacity)
/// ensuring razor-sharp legibility for JetBrains Mono tabular readouts and dense controls.
pub fn workstation_inspector_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let target_alpha = t.glass.menu_expanded_frost.clamp(0.74, 0.96);
        let bg = if t.is_lite {
            Background::Color(t.rail)
        } else if t.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.62))
                    .add_stop(0.0, Color::from_rgba(0.095, 0.132, 0.225, (target_alpha - 0.04).max(0.70)))
                    .add_stop(0.45, Color::from_rgba(0.052, 0.078, 0.148, target_alpha))
                    .add_stop(1.0, Color::from_rgba(0.032, 0.048, 0.098, (target_alpha + 0.03).min(0.97))),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.62))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, (target_alpha + 0.03).min(0.98)))
                    .add_stop(1.0, Color::from_rgba(0.94, 0.968, 1.0, target_alpha)),
            ))
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: t.border_strong,
                width: 1.0,
                radius: 20.0.into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.52 } else { 0.14 }),
                    offset: Vector::new(0.0, 14.0),
                    blur_radius: 36.0,
                }
            },
            snap: true,
        }
    }
}

/// Option 3 (Pro Workstation): Always-expanded dense high-frost left dock style.
pub fn workstation_dense_dock_style(t: StudioTheme) -> impl Fn(&Theme) -> container::Style {
    floating_dock_style_expanded(t, 1.0)
}

/// Option 4 (Tactile Aurora Glass): Sculptural 3D detached crystal slab with luminous top Fresnel
/// reflection, subtle Signature Aurora bottom rim, and deep spatial elevation shadow.
pub fn tactile_slab_style(t: StudioTheme, elevated: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if t.is_lite {
            Background::Color(if elevated {
                t.surface_elevated
            } else {
                t.surface_card
            })
        } else if t.is_dark {
            let aura_tint = Color::from_rgba(
                t.accent_from.r * 0.24 + 0.04,
                t.accent_from.g * 0.24 + 0.06,
                t.accent_from.b * 0.24 + 0.12,
                if elevated { 0.72 } else { 0.54 },
            );
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.48))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, if elevated { 0.28 } else { 0.21 }))
                    .add_stop(0.32, Color::from_rgba(0.085, 0.12, 0.22, if elevated { 0.64 } else { 0.46 }))
                    .add_stop(0.84, Color::from_rgba(0.045, 0.070, 0.145, if elevated { 0.76 } else { 0.58 }))
                    .add_stop(1.0, aura_tint),
            ))
        } else {
            let aura_tint = Color::from_rgba(
                0.86 + t.accent_from.r * 0.12,
                0.90 + t.accent_from.g * 0.08,
                0.96 + t.accent_from.b * 0.04,
                if elevated { 0.90 } else { 0.78 },
            );
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.48))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.96))
                    .add_stop(0.50, Color::from_rgba(0.96, 0.985, 1.0, if elevated { 0.86 } else { 0.72 }))
                    .add_stop(1.0, aura_tint),
            ))
        };

        container::Style {
            text_color: Some(t.text_primary),
            background: Some(bg),
            border: Border {
                color: if t.is_lite {
                    t.border_strong
                } else if elevated {
                    t.specular_top
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, if t.is_dark { 0.44 } else { 0.92 })
                },
                width: if elevated { 1.4 } else { 1.2 },
                radius: (if elevated { 26.0 } else { 24.0 }).into(),
            },
            shadow: if t.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: if elevated {
                        Color {
                            a: if t.is_dark { 0.42 } else { 0.22 },
                            ..t.accent_from
                        }
                    } else {
                        Color::from_rgba(0.0, 0.0, 0.0, if t.is_dark { 0.62 } else { 0.16 })
                    },
                    offset: Vector::new(0.0, if elevated { 22.0 } else { 16.0 }),
                    blur_radius: if elevated { 52.0 } else { 40.0 },
                }
            },
            snap: true,
        }
    }
}

/// Option 4 (Tactile Aurora Glass): Glowing solid-white primary CTA pill in dark modes (obsidian
/// ink text + Aurora bloom halo) and deep obsidian pill in light modes for maximum WCAG contrast.
pub fn tactile_white_cta_style(t: StudioTheme) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);

        let (bg, fg, border_c) = if t.is_dark {
            let base = if pressed {
                Color::from_rgb(0.84, 0.91, 0.98)
            } else if hovered {
                Color::WHITE
            } else {
                Color::from_rgb(0.95, 0.975, 1.0)
            };
            (
                Background::Color(base),
                Color::from_rgb(0.043, 0.071, 0.141), // #0B1224 deep ink
                Color::WHITE,
            )
        } else {
            let base = if pressed {
                Color::from_rgb(0.03, 0.06, 0.13)
            } else if hovered {
                Color::from_rgb(0.09, 0.14, 0.26)
            } else {
                Color::from_rgb(0.055, 0.09, 0.18)
            };
            (
                Background::Color(base),
                Color::from_rgb(0.973, 0.980, 1.0), // #F8FAFF crisp light ink
                t.accent_from,
            )
        };

        button::Style {
            background: Some(bg),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: if t.is_lite || pressed {
                Shadow::default()
            } else {
                Shadow {
                    color: Color {
                        a: if hovered { 0.62 } else { 0.44 },
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, if hovered { 10.0 } else { 8.0 }),
                    blur_radius: if hovered { 28.0 } else { 22.0 },
                }
            },
            snap: true,
        }
    }
}
