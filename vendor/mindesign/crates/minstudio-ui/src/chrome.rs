use crate::fonts::{DISPLAY_SEMIBOLD, MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use crate::theme::{
    badge_pill_style, ghost_btn_style, glass_card_style, topbar_style, StudioTheme,
};
use iced::widget::{button, column, container, row, svg, text, Space};
use iced::{Alignment, Element, Length, Padding};

pub const MINSTUDIO_LOGO_SVG: &[u8] = include_bytes!("../../../assets/brand/minstudio-logo.svg");

pub fn minstudio_logo<'a, Message: 'a>(size: f32) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(MINSTUDIO_LOGO_SVG))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

pub struct TitlebarProps<'a, Message> {
    pub theme: StudioTheme,
    pub subtitle: &'a str,
    pub version: &'a str,
    pub is_vi: bool,
    pub on_toggle_mode: Message,
    pub on_toggle_lang: Message,
    pub on_open_palette: Option<Message>,
    pub on_minimize: Option<Message>,
    pub on_maximize: Option<Message>,
    pub on_close: Option<Message>,
    pub on_drag: Option<Message>,
}

/// Unified MinStudio Glass Titlebar (44px / 48px) with Origami M mark, App identity,
/// optional Ctrl+K trigger, quick Mode/Language pills, and Windows 11 window controls.
pub fn unified_titlebar<'a, Message: Clone + 'a>(
    props: TitlebarProps<'a, Message>,
) -> Element<'a, Message> {
    let t = props.theme;
    let app = t.palette.app;
    let height = t.palette.titlebar_height.max(44.0);

    let brand_cluster = row![
        minstudio_logo(22.0),
        column![
            row![
                text(app.name())
                    .font(DISPLAY_SEMIBOLD)
                    .size(13.5)
                    .color(t.text_primary),
                container(
                    text(props.version)
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.accent_text)
                )
                .padding(Padding::from([2, 7]))
                .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(props.subtitle)
                .font(UI_MEDIUM)
                .size(10.5)
                .color(t.text_muted),
        ]
        .spacing(1),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let brand_area: Element<'a, Message> = if let Some(drag_msg) = props.on_drag {
        iced::widget::mouse_area(brand_cluster)
            .on_press(drag_msg)
            .into()
    } else {
        brand_cluster.into()
    };

    let center_slot: Element<'a, Message> = if let Some(pal_msg) = props.on_open_palette {
        let label = if props.is_vi {
            "Tìm nhanh lệnh, chuyển app..."
        } else {
            "Quick command, switch app..."
        };
        button(
            row![
                text(label).font(UI_MEDIUM).size(11.5).color(t.text_muted),
                Space::new().width(18),
                container(text("Ctrl+K").font(MONO_MEDIUM).size(10.5).color(t.text_secondary))
                    .padding(Padding::from([2, 6]))
                    .style(badge_pill_style(
                        t.surface_inset,
                        t.border_hairline,
                        t.text_secondary
                    )),
            ]
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([5, 12]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(pal_msg)
        .into()
    } else {
        Space::new().width(Length::Fill).into()
    };

    let mode_label = if props.is_vi {
        t.palette.mode.label_vi()
    } else {
        t.palette.mode.label_en()
    };

    let mut right_controls = row![
        button(text(mode_label).font(UI_SEMIBOLD).size(11.0))
            .padding(Padding::from([5, 10]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(props.on_toggle_mode),
        button(text(if props.is_vi { "VI" } else { "EN" }).font(MONO_MEDIUM).size(11.0))
            .padding(Padding::from([5, 9]))
            .style(ghost_btn_style(t, true, 999.0))
            .on_press(props.on_toggle_lang),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(m) = props.on_minimize {
        right_controls = right_controls.push(
            button(text("–").font(UI_MEDIUM).size(13.0))
                .padding(Padding::from([4, 10]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(m),
        );
    }
    if let Some(m) = props.on_maximize {
        right_controls = right_controls.push(
            button(text("□").font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(m),
        );
    }
    if let Some(m) = props.on_close {
        right_controls = right_controls.push(
            button(text("✕").font(UI_MEDIUM).size(11.5))
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(m),
        );
    }

    container(
        row![
            brand_area,
            Space::new().width(Length::Fill),
            center_slot,
            Space::new().width(Length::Fill),
            right_controls,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0, 14]))
    .style(topbar_style(t))
    .into()
}

pub fn crafted_by_badge<'a, Message: 'a>(t: StudioTheme, is_vi: bool) -> Element<'a, Message> {
    let label = if is_vi {
        "Crafted by MinStudio · Quốc Minh · Thuần Rust Iced"
    } else {
        "Crafted by MinStudio · Quốc Minh · Pure Rust Iced"
    };
    container(
        row![
            minstudio_logo(18.0),
            text(label).font(UI_MEDIUM).size(11.0).color(t.text_secondary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 12]))
    .style(glass_card_style(t))
    .into()
}
