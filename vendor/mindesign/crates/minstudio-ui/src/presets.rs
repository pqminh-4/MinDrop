//! MinDesign v3.2 — Four Architectural Layout Presets atop VisionOS Frosted Glass.
//!
//! 1. [`LayoutPreset::SpatialBento`]      — Option 1: Modular Bento cards + collapsed hover-expand pill dock.
//! 2. [`LayoutPreset::UltraMinimalFocus`] — Option 2: Open see-through canvas + centered Dynamic Island + single hero stage.
//! 3. [`LayoutPreset::ProWorkstation`]    — Option 3: Pinned dense high-frost left dock + multi-pane split + right inspector.
//! 4. [`LayoutPreset::TactileAurora`]     — Option 4: Sculptural 3D detached crystal slabs + Fresnel rim + luminous white CTA.

use crate::dock::FloatingDockState;
use crate::fonts::UI_SEMIBOLD;
use crate::theme::{
    StudioTheme, bento_card_style, focus_hero_stage_style, focus_island_style,
    tactile_slab_style, tactile_white_cta_style, workstation_inspector_style,
};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};
use minstudio_tokens::AppId;

/// Architectural layout direction selected per ecosystem product in MinDesign v3.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutPreset {
    /// Option 1 — Spatial Bento (balanced modular glass cards + hover-expand dock).
    #[default]
    SpatialBento,
    /// Option 2 — Ultra-Minimal Focus (open see-through backdrop + top Dynamic Island + focal hero).
    UltraMinimalFocus,
    /// Option 3 — Pro Workstation (pinned high-frost left dock + split panes + right telemetry/inspector).
    ProWorkstation,
    /// Option 4 — Tactile Aurora Glass (detached 3D crystal slabs + Fresnel rims + glowing white CTA).
    TactileAurora,
}

impl LayoutPreset {
    pub const ALL: [Self; 4] = [
        Self::SpatialBento,
        Self::UltraMinimalFocus,
        Self::ProWorkstation,
        Self::TactileAurora,
    ];

    /// Approved MinStudio Ecosystem v3.2 default preset per product.
    pub const fn default_for_app(app: AppId) -> Self {
        match app {
            AppId::MinStudio | AppId::MinDrop | AppId::MinPlayer => Self::TactileAurora,
            AppId::Min2Fa | AppId::MinClean | AppId::MinCapture | AppId::MinViewer => {
                Self::SpatialBento
            }
            AppId::MinKey | AppId::MinImage => Self::UltraMinimalFocus,
            AppId::MinPdf | AppId::MinPack | AppId::MinDownloader => Self::ProWorkstation,
        }
    }

    /// Initial [`FloatingDockState`] tailored for this architectural preset.
    pub fn initial_dock_state(self) -> FloatingDockState {
        match self {
            Self::ProWorkstation => FloatingDockState::pinned_expanded(),
            Self::UltraMinimalFocus => FloatingDockState::compact_minimal(),
            Self::SpatialBento | Self::TactileAurora => FloatingDockState::default(),
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::SpatialBento => "Spatial Bento",
            Self::UltraMinimalFocus => "Ultra-Minimal Focus",
            Self::ProWorkstation => "Pro Workstation",
            Self::TactileAurora => "Tactile Aurora Glass",
        }
    }

    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::SpatialBento => "Bento Không gian",
            Self::UltraMinimalFocus => "Tối giản Tập trung",
            Self::ProWorkstation => "Trạm Chuyên nghiệp",
            Self::TactileAurora => "Pha lê Xúc giác",
        }
    }
}

/// Option 1: Modular Spatial Bento glass tile with crisp specular top edge.
pub fn bento_tile<'a, Message: 'a>(
    t: StudioTheme,
    padding: u16,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .padding(padding)
        .style(bento_card_style(t))
        .into()
}

/// Option 2: Top centered Dynamic Island capsule for live status & quick toggles.
pub fn focus_dynamic_island<'a, Message: 'a>(
    t: StudioTheme,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        container(content)
            .padding(Padding::from([6, 16]))
            .style(focus_island_style(t)),
    )
    .width(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .into()
}

/// Option 2: Ultra-Minimal Focus centered hero stage that leaves generous open see-through acrylic canvas.
pub fn focus_stage_frame<'a, Message: 'a>(
    t: StudioTheme,
    max_width: f32,
    padding: u16,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        container(content)
            .max_width(max_width)
            .padding(padding)
            .style(focus_hero_stage_style(t)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

/// Option 3: Pro Workstation split pane combining primary workspace + dense high-frost right inspector.
pub fn workstation_split_frame<'a, Message: 'a>(
    t: StudioTheme,
    main_pane: impl Into<Element<'a, Message>>,
    inspector_pane: impl Into<Element<'a, Message>>,
    inspector_width: f32,
) -> Element<'a, Message> {
    let inspector = container(inspector_pane)
        .width(Length::Fixed(inspector_width))
        .height(Length::Fill)
        .padding(14)
        .style(workstation_inspector_style(t));

    row![
        container(main_pane)
            .width(Length::Fill)
            .height(Length::Fill),
        inspector,
    ]
    .spacing(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::Start)
    .into()
}

/// Option 4: Sculptural detached 3D crystal glass slab with Fresnel rim and Signature Aurora depth.
pub fn tactile_slab<'a, Message: 'a>(
    t: StudioTheme,
    padding: u16,
    elevated: bool,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .padding(padding)
        .style(tactile_slab_style(t, elevated))
        .into()
}

/// Option 4: Iconic glowing solid-white primary pill CTA (dark ink + Aurora bloom in dark themes;
/// high-contrast obsidian ink pill in light themes so WCAG AA >= 7:1 across all 5 ThemeModes).
pub fn tactile_white_cta<'a, Message: Clone + 'a>(
    t: StudioTheme,
    label: impl text::IntoFragment<'a>,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(text(label).font(UI_SEMIBOLD).size(13.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(Padding::from([10, 22]))
    .style(tactile_white_cta_style(t))
    .on_press(on_press)
    .into()
}

/// Option 2 helper: Stack top Dynamic Island above centered focus content cleanly.
pub fn focus_column_stage<'a, Message: 'a>(
    t: StudioTheme,
    island_content: impl Into<Element<'a, Message>>,
    hero_content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    column![
        focus_dynamic_island(t, island_content),
        container(hero_content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    ]
    .spacing(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_tokens::DOCK_METRICS;

    #[test]
    fn preset_defaults_match_approved_ecosystem_matrix() {
        assert_eq!(LayoutPreset::default_for_app(AppId::MinStudio), LayoutPreset::TactileAurora);
        assert_eq!(LayoutPreset::default_for_app(AppId::Min2Fa), LayoutPreset::SpatialBento);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinKey), LayoutPreset::UltraMinimalFocus);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinClean), LayoutPreset::SpatialBento);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinPdf), LayoutPreset::ProWorkstation);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinPack), LayoutPreset::ProWorkstation);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinImage), LayoutPreset::UltraMinimalFocus);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinDrop), LayoutPreset::TactileAurora);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinDownloader), LayoutPreset::ProWorkstation);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinCapture), LayoutPreset::SpatialBento);
        assert_eq!(LayoutPreset::default_for_app(AppId::MinPlayer), LayoutPreset::TactileAurora);
    }

    #[test]
    fn workstation_dock_starts_pinned_expanded() {
        let ws = LayoutPreset::ProWorkstation.initial_dock_state();
        assert!(ws.pinned);
        assert_eq!(ws.width, DOCK_METRICS.expanded_width);

        let minimal = LayoutPreset::UltraMinimalFocus.initial_dock_state();
        assert!(!minimal.pinned);
        assert_eq!(minimal.width, DOCK_METRICS.collapsed_width);
    }
}
