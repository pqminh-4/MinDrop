use crate::fonts::{DISPLAY_SEMIBOLD, MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use crate::theme::{
    StudioTheme, badge_pill_style, close_btn_style, ghost_btn_style, glass_card_style,
    header_pill_style, topbar_style,
};
use iced::widget::{Space, button, column, container, mouse_area, row, svg, text};
use iced::{Alignment, Element, Length, Padding};
use minstudio_tokens::DOCK_METRICS;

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
    pub on_toggle_mode: Option<Message>,
    pub on_toggle_lang: Message,
    pub on_open_palette: Option<Message>,
    pub on_minimize: Option<Message>,
    pub on_maximize: Option<Message>,
    pub on_close: Option<Message>,
    pub on_drag: Option<Message>,
}

/// MinDesign v3 Borderless Spatial Floating Header.
///
/// Removes the traditional docked topbar and horizontal divider; renders 3 sleek floating frosted
/// pill clusters (Brand · Ctrl+K · Mode/Lang/Windows controls) directly over the continuous
/// see-through glass backdrop, with full drag-to-move hit space across empty gaps.
pub fn unified_titlebar<'a, Message: Clone + 'a>(
    props: TitlebarProps<'a, Message>,
) -> Element<'a, Message> {
    spatial_header(props)
}

pub fn spatial_header<'a, Message: Clone + 'a>(
    props: TitlebarProps<'a, Message>,
) -> Element<'a, Message> {
    let t = props.theme;
    let app = t.palette.app;
    let height = DOCK_METRICS.header_height.max(props.theme.palette.titlebar_height);

    // Cluster 1 (Left): Floating Brand Pill
    let brand_pill = container(
        row![
            minstudio_logo(20.0),
            text(app.name())
                .font(DISPLAY_SEMIBOLD)
                .size(13.0)
                .color(t.text_primary),
            container(
                text(props.version)
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.accent_text)
            )
            .padding(Padding::from([2, 7]))
            .style(badge_pill_style(
                t.accent_soft,
                t.accent_border,
                t.accent_text
            )),
            text(props.subtitle)
                .font(UI_MEDIUM)
                .size(10.5)
                .color(t.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 12]))
    .style(header_pill_style(t));

    let brand_area: Element<'a, Message> = if let Some(ref drag_msg) = props.on_drag {
        mouse_area(brand_pill).on_press(drag_msg.clone()).into()
    } else {
        brand_pill.into()
    };

    // Cluster 2 (Center): Optional Floating Command Palette Pill
    let center_slot: Element<'a, Message> = if let Some(pal_msg) = props.on_open_palette {
        let label = if props.is_vi {
            "Tìm nhanh lệnh, chuyển app..."
        } else {
            "Quick command, switch app..."
        };
        container(
            button(
                row![
                    text(label).font(UI_MEDIUM).size(11.0).color(t.text_secondary),
                    Space::new().width(14),
                    container(
                        text("Ctrl+K")
                            .font(MONO_MEDIUM)
                            .size(10.0)
                            .color(t.accent_text)
                    )
                    .padding(Padding::from([2, 6]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text
                    )),
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 12]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(pal_msg),
        )
        .style(header_pill_style(t))
        .into()
    } else {
        Space::new().width(0).into()
    };

    // Cluster 3 (Right): Optional Mode + Language + Windows Controls Floating Pill
    let mut right_row = row![].spacing(5).align_y(Alignment::Center);

    if let Some(toggle_mode_msg) = props.on_toggle_mode {
        let mode_label = if props.is_vi {
            t.palette.mode.label_vi()
        } else {
            t.palette.mode.label_en()
        };
        right_row = right_row.push(
            button(text(mode_label).font(UI_SEMIBOLD).size(10.5))
                .padding(Padding::from([4, 10]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(toggle_mode_msg),
        );
    }

    right_row = right_row.push(
        button(
            text(if props.is_vi { "VI" } else { "EN" })
                .font(MONO_MEDIUM)
                .size(10.5),
        )
        .padding(Padding::from([4, 8]))
        .style(ghost_btn_style(t, true, 999.0))
        .on_press(props.on_toggle_lang),
    );

    if let Some(m) = props.on_minimize {
        right_row = right_row.push(
            button(text("–").font(UI_MEDIUM).size(12.5))
                .padding(Padding::from([3, 9]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(m),
        );
    }
    if let Some(m) = props.on_maximize {
        right_row = right_row.push(
            button(text("□").font(UI_MEDIUM).size(10.5))
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(m),
        );
    }
    if let Some(m) = props.on_close {
        right_row = right_row.push(
            button(text("✕").font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([4, 9]))
                .style(close_btn_style(t))
                .on_press(m),
        );
    }

    let right_pill = container(right_row)
        .padding(Padding::from([4, 6]))
        .style(header_pill_style(t));

    // Draggable empty glass space between clusters
    let drag_spacer = |drag_opt: &Option<Message>| -> Element<'a, Message> {
        let sp = Space::new().width(Length::Fill).height(Length::Fill);
        if let Some(drag_msg) = drag_opt {
            mouse_area(sp).on_press(drag_msg.clone()).into()
        } else {
            sp.into()
        }
    };

    let drag_left = drag_spacer(&props.on_drag);
    let drag_right = drag_spacer(&props.on_drag);

    container(
        row![brand_area, drag_left, center_slot, drag_right, right_pill]
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding {
        top: 10.0,
        right: 14.0,
        bottom: 4.0,
        left: 14.0,
    })
    .style(topbar_style(t))
    .into()
}

pub fn crafted_by_badge<'a, Message: 'a>(t: StudioTheme, is_vi: bool) -> Element<'a, Message> {
    let label = if is_vi {
        "Phát triển bởi MinStudio · Quốc Minh · VisionOS Iced 0.14"
    } else {
        "Crafted by MinStudio · Quốc Minh · VisionOS Iced 0.14"
    };
    container(
        row![
            minstudio_logo(18.0),
            column![text(label).font(UI_MEDIUM).size(11.0).color(t.text_secondary)],
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 12]))
    .style(glass_card_style(t))
    .into()
}
