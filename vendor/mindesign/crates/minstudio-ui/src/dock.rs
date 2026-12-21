//! VisionOS Dual Spatial Ornaments Engine for Pure Rust Iced 0.14.
//!
//! Provides:
//! - [`FloatingDockState`]: smooth spring-interpolated hover-expand state (`60px` <-> `208px`) + Pin toggle.
//! - [`left_floating_dock`]: Vertical VisionOS Tab Bar Pill overlaid in Z-space (zero content reflow on hover).
//! - [`bottom_action_dock`]: Centered horizontal Floating Action Ornament Pill.
//! - [`spatial_shell`]: 4-layer Z-stack composer uniting DWM translucent shader, Borderless Spatial Header,
//!   main scrollable content with reserved gutters, Dual Floating Docks, and optional modal overlay.

use crate::fonts::{MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use crate::shaders::vision_backdrop;
use crate::theme::{
    StudioTheme, badge_pill_style, bottom_dock_style, dock_item_style,
    floating_dock_style_expanded, ghost_btn_style, glass_scrollable_style, window_shell_style,
};
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, stack, text};
use iced::{Alignment, Color, Element, Length, Padding};
use minstudio_tokens::DOCK_METRICS;

/// Hover-expand and Pin state for the Left Floating Vertical Pill Dock.
#[derive(Debug, Clone, Copy)]
pub struct FloatingDockState {
    pub hovered: bool,
    pub pinned: bool,
    pub width: f32,
}

impl Default for FloatingDockState {
    fn default() -> Self {
        Self {
            hovered: false,
            pinned: false,
            width: DOCK_METRICS.collapsed_width,
        }
    }
}

impl FloatingDockState {
    pub fn new(pinned: bool) -> Self {
        Self {
            hovered: false,
            pinned,
            width: if pinned {
                DOCK_METRICS.expanded_width
            } else {
                DOCK_METRICS.collapsed_width
            },
        }
    }

    /// Option 3 (Pro Workstation): starts pinned open with dense high-frost legibility.
    pub fn pinned_expanded() -> Self {
        Self::new(true)
    }

    /// Option 2 (Ultra-Minimal Focus): starts collapsed to a slim 60px floating pill.
    pub fn compact_minimal() -> Self {
        Self::new(false)
    }

    pub const fn target_width(&self) -> f32 {
        if self.pinned || self.hovered {
            DOCK_METRICS.expanded_width
        } else {
            DOCK_METRICS.collapsed_width
        }
    }

    pub const fn is_expanded(&self) -> bool {
        self.pinned || self.hovered
    }

    /// Normalized expansion ratio (`0.0` fully collapsed -> `1.0` fully expanded) used to
    /// smoothly ramp menu frosting/opacity for crisp label legibility when expanded.
    pub fn expand_progress(&self) -> f32 {
        let span = (DOCK_METRICS.expanded_width - DOCK_METRICS.collapsed_width).max(1.0);
        ((self.width - DOCK_METRICS.collapsed_width) / span).clamp(0.0, 1.0)
    }

    /// Whether the dock width is still interpolating towards its target.
    pub fn is_animating(&self) -> bool {
        (self.target_width() - self.width).abs() > 0.35
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
    }

    /// Advances exponential spring interpolation (`60px <-> 208px`).
    /// Returns `true` if `width` changed.
    pub fn tick(&mut self, dt_sec: f32) -> bool {
        let target = self.target_width();
        let diff = target - self.width;
        if diff.abs() <= 0.35 {
            if (self.width - target).abs() > f32::EPSILON {
                self.width = target;
                return true;
            }
            return false;
        }
        let factor = 1.0 - (-18.0 * dt_sec.clamp(0.001, 0.1)).exp();
        self.width += diff * factor;
        true
    }

    /// Reserved left gutter for main content so hover-expanding overlays cleanly in Z-space
    /// without ever causing text reflow or layout jitter.
    pub const fn reserved_left_gutter(&self) -> f32 {
        if self.pinned {
            DOCK_METRICS.expanded_width + DOCK_METRICS.margin * 2.0
        } else {
            DOCK_METRICS.collapsed_width + DOCK_METRICS.margin * 2.0
        }
    }
}

/// A single navigation entry inside the VisionOS Left Floating Vertical Pill Dock.
pub struct DockItem<'a, Message> {
    pub label: &'a str,
    pub sublabel: Option<&'a str>,
    pub monogram: &'a str,
    pub accent: Color,
    pub active: bool,
    pub on_press: Message,
}

/// Renders the VisionOS Left Floating Vertical Pill Dock (`60px` collapsed -> `208px` hover-expanded).
pub fn left_floating_dock<'a, Message: Clone + 'a>(
    theme: StudioTheme,
    state: FloatingDockState,
    items: Vec<DockItem<'a, Message>>,
    is_vi: bool,
    on_hover_enter: Message,
    on_hover_exit: Message,
    on_toggle_pin: Message,
) -> Element<'a, Message> {
    let show_labels = state.width >= 118.0;

    let mut list = column![].spacing(4).width(Length::Fill);

    for item in items {
        let orb = container(
            text(item.monogram)
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(if item.active {
                    theme.text_on_accent
                } else {
                    theme.text_primary
                }),
        )
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(badge_pill_style(
            if item.active {
                item.accent
            } else {
                Color {
                    a: if theme.is_dark { 0.24 } else { 0.18 },
                    ..item.accent
                }
            },
            if item.active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.55)
            } else {
                Color {
                    a: 0.45,
                    ..item.accent
                }
            },
            if item.active {
                theme.text_on_accent
            } else {
                theme.text_primary
            },
        ));

        let row_body: Element<'a, Message> = if show_labels {
            let text_col: Element<'a, Message> = if let Some(sub) = item.sublabel {
                column![
                    text(item.label)
                        .font(UI_SEMIBOLD)
                        .size(12.2)
                        .color(if item.active {
                            theme.accent_text
                        } else {
                            theme.text_primary
                        }),
                    text(sub)
                        .font(UI_MEDIUM)
                        .size(9.8)
                        .color(theme.text_secondary),
                ]
                .spacing(1)
                .into()
            } else {
                text(item.label)
                    .font(UI_SEMIBOLD)
                    .size(12.5)
                    .color(if item.active {
                        theme.accent_text
                    } else {
                        theme.text_primary
                    })
                    .into()
            };

            row![orb, text_col]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into()
        } else {
            container(orb)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .into()
        };

        let btn = button(row_body)
            .width(Length::Fill)
            .padding(if show_labels {
                Padding::from([6, 8])
            } else {
                Padding::from([6, 4])
            })
            .style(dock_item_style(theme, item.active))
            .on_press(item.on_press);

        list = list.push(btn);
    }

    let pin_label = if show_labels {
        if state.pinned {
            if is_vi { "Bỏ ghim Dock" } else { "Unpin Dock" }
        } else if is_vi {
            "Ghim cố định"
        } else {
            "Pin Dock"
        }
    } else if state.pinned {
        "●"
    } else {
        "○"
    };

    let pin_btn = button(
        container(text(pin_label).font(MONO_MEDIUM).size(10.5))
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([6, 8]))
    .style(ghost_btn_style(theme, state.pinned, 999.0))
    .on_press(on_toggle_pin);

    let dock_inner = column![
        scrollable(list)
            .height(Length::Fill)
            .style(glass_scrollable_style(theme)),
        Space::new().height(6),
        pin_btn,
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let pill = container(dock_inner)
        .width(Length::Fixed(state.width))
        .height(Length::Fill)
        .padding(Padding::from([10, 8]))
        .style(floating_dock_style_expanded(theme, state.expand_progress()));

    mouse_area(pill)
        .on_enter(on_hover_enter)
        .on_exit(on_hover_exit)
        .into()
}

/// Renders the VisionOS Bottom Floating Action Dock centered along the lower edge.
pub fn bottom_action_dock<'a, Message: 'a>(
    theme: StudioTheme,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        container(content)
            .padding(Padding::from([7, 12]))
            .style(bottom_dock_style(theme)),
    )
    .width(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .into()
}

/// Configuration props for [`spatial_shell`].
pub struct SpatialShellProps<'a, Message> {
    pub theme: StudioTheme,
    pub time_sec: f32,
    pub cursor_norm: [f32; 2],
    pub dock_state: FloatingDockState,
    pub header: Element<'a, Message>,
    pub left_dock: Element<'a, Message>,
    pub main_content: Element<'a, Message>,
    pub bottom_dock: Option<Element<'a, Message>>,
    pub modal_overlay: Option<Element<'a, Message>>,
}

/// Composes the complete 4-tier VisionOS Spatial Window:
/// - Z0: Translucent WGSL / DWM Acrylic Backdrop (`vision_backdrop`)
/// - Z1: Borderless Spatial Header + Main Content with non-reflowing gutter
/// - Z2: Floating Left Hover-Expand Pill Dock + Optional Bottom Floating Action Dock
/// - Z3: Optional Elevated Modal Overlay (e.g. Command Palette `Ctrl+K`)
pub fn spatial_shell<'a, Message: 'a>(props: SpatialShellProps<'a, Message>) -> Element<'a, Message> {
    let t = props.theme;
    let margin = DOCK_METRICS.margin;
    let left_gutter = props.dock_state.reserved_left_gutter();
    let has_bottom = props.bottom_dock.is_some();
    let bottom_clearance = if has_bottom {
        DOCK_METRICS.bottom_height + margin * 2.0
    } else {
        margin
    };

    // Z1: Header + Main Content (padded cleanly around collapsed/pinned dock + bottom ornament)
    let stage_layer = container(
        column![
            props.header,
            container(props.main_content)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 6.0,
                    right: 18.0,
                    bottom: bottom_clearance,
                    left: left_gutter,
                }),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(window_shell_style(t));

    // Z2-A: Left Floating Vertical Pill Dock overlaid in Z-space below the header
    let left_dock_layer = container(props.left_dock)
        .width(Length::Shrink)
        .height(Length::Fill)
        .padding(Padding {
            top: DOCK_METRICS.header_height + 10.0,
            right: 0.0,
            bottom: if has_bottom {
                DOCK_METRICS.bottom_height + margin * 1.6
            } else {
                margin
            },
            left: margin,
        });

    let mut layers: Vec<Element<'a, Message>> = vec![
        vision_backdrop(t, props.time_sec, props.cursor_norm),
        stage_layer.into(),
        left_dock_layer.into(),
    ];

    // Z2-B: Optional Bottom Floating Action Dock anchored cleanly at bottom-center
    if let Some(bottom) = props.bottom_dock {
        let bottom_layer = container(bottom)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(Padding {
                top: 0.0,
                right: margin,
                bottom: margin,
                left: left_gutter,
            });
        layers.push(bottom_layer.into());
    }

    // Z3: Optional Modal Overlay (Command Palette)
    if let Some(modal) = props.modal_overlay {
        layers.push(modal);
    }

    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_state_converges_smoothly_on_hover_and_pin() {
        let mut s = FloatingDockState::default();
        assert_eq!(s.width, DOCK_METRICS.collapsed_width);
        assert!(!s.is_animating());

        s.set_hovered(true);
        assert!(s.is_animating());
        assert_eq!(
            s.reserved_left_gutter(),
            DOCK_METRICS.collapsed_width + DOCK_METRICS.margin * 2.0
        );

        for _ in 0..60 {
            s.tick(0.016);
        }
        assert!((s.width - DOCK_METRICS.expanded_width).abs() < 0.5);
        assert!(!s.is_animating());

        s.toggle_pin();
        assert_eq!(
            s.reserved_left_gutter(),
            DOCK_METRICS.expanded_width + DOCK_METRICS.margin * 2.0
        );

        s.set_hovered(false);
        assert!(s.is_expanded()); // Remains expanded while pinned
    }
}
