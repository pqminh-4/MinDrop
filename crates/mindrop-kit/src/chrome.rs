//! Native window chrome and brand elements for MinDrop (MinLogo v2.0).

use std::sync::OnceLock;

use iced::widget::{button, container, image, mouse_area, row, text, Space};
use iced::{Alignment, Background, Border, Element, Length, Padding};

use crate::fonts::{DISPLAY_SEMIBOLD, MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use crate::theme::{badge_pill_style, ghost_btn_style, glass_ornament_style, StudioTheme};

const MINDROP_LOGO_BYTES: &[u8] = include_bytes!("../../mindrop-iced/assets/mindrop.png");

fn decoded_logo_handle() -> &'static image::Handle {
    static HANDLE: OnceLock<image::Handle> = OnceLock::new();
    HANDLE.get_or_init(|| {
        if let Ok(img) = ::image::load_from_memory(MINDROP_LOGO_BYTES) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            image::Handle::from_rgba(w, h, rgba.into_raw())
        } else {
            image::Handle::from_bytes(MINDROP_LOGO_BYTES.to_vec())
        }
    })
}

/// Returns the synchronously decoded MinLogo v2.0 RGBA handle cached in `OnceLock`
/// so Frame 0 renders crisply on both `wgpu` and `tiny-skia` across desktop and setup.
pub fn logo_handle() -> image::Handle {
    decoded_logo_handle().clone()
}

/// Renders the official MinLogo v2.0 brand mark (sharp RGBA handle for both wgpu & tiny-skia).
pub fn minstudio_logo<'a, M: 'a>(size: f32) -> Element<'a, M> {
    image(logo_handle())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

pub fn crafted_by_badge<'a, M: 'a>(t: StudioTheme, is_vi: bool) -> Element<'a, M> {
    container(
        row![
            minstudio_logo(14.0),
            text(if is_vi {
                "Chế tác bởi MinStudio · Quốc Minh"
            } else {
                "Crafted by MinStudio · Quốc Minh"
            })
            .font(UI_MEDIUM)
            .size(10.5)
            .color(t.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([5, 11]))
    .style(glass_ornament_style(t))
    .into()
}

pub struct TitlebarProps<'a, M> {
    pub theme: StudioTheme,
    pub subtitle: &'a str,
    pub version: &'a str,
    pub is_vi: bool,
    pub on_toggle_mode: M,
    pub on_toggle_lang: M,
    pub on_open_palette: Option<M>,
    pub on_minimize: Option<M>,
    pub on_maximize: Option<M>,
    pub on_close: Option<M>,
    pub on_drag: Option<M>,
}

pub fn unified_titlebar<'a, M: Clone + 'a>(props: TitlebarProps<'a, M>) -> Element<'a, M> {
    let t = props.theme;
    let mode_label = if props.is_vi {
        t.palette.mode.label_vi()
    } else {
        t.palette.mode.label_en()
    };

    let mut left_group = row![
        minstudio_logo(22.0),
        text("MinDrop")
            .font(DISPLAY_SEMIBOLD)
            .size(13.5)
            .color(t.text_primary),
        container(
            text(props.version)
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(t.accent_text),
        )
        .padding(Padding::from([2, 7]))
        .style(badge_pill_style(
            t.accent_soft,
            t.accent_border,
            t.accent_text,
        )),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !props.subtitle.is_empty() {
        left_group = left_group
            .push(text("·").size(12.0).color(t.text_muted))
            .push(
                text(props.subtitle)
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
            );
    }

    let drag_region: Element<'a, M> = if let Some(on_drag) = props.on_drag {
        mouse_area(
            container(left_group)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center),
        )
        .on_press(on_drag)
        .into()
    } else {
        container(left_group)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .into()
    };

    let mut right_group = row![].spacing(6).align_y(Alignment::Center);

    if let Some(on_palette) = props.on_open_palette {
        right_group = right_group.push(
            button(text("⌘K").font(MONO_MEDIUM).size(10.5))
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(on_palette),
        );
    }

    right_group = right_group
        .push(
            button(text(mode_label).font(UI_SEMIBOLD).size(10.5))
                .padding(Padding::from([4, 10]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(props.on_toggle_mode),
        )
        .push(
            button(
                text(if props.is_vi { "VI" } else { "EN" })
                    .font(MONO_MEDIUM)
                    .size(10.5),
            )
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, true, 999.0))
            .on_press(props.on_toggle_lang),
        );

    if props.on_minimize.is_some() || props.on_maximize.is_some() || props.on_close.is_some() {
        right_group = right_group.push(Space::new().width(4));
    }

    if let Some(on_min) = props.on_minimize {
        right_group = right_group.push(
            button(text("–").font(UI_MEDIUM).size(12.5))
                .padding(Padding::from([3, 9]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(on_min),
        );
    }
    if let Some(on_max) = props.on_maximize {
        right_group = right_group.push(
            button(text("□").font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(on_max),
        );
    }
    if let Some(on_close) = props.on_close {
        right_group = right_group.push(
            button(text("✕").font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([4, 9]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(on_close),
        );
    }

    container(
        row![drag_region, right_group]
            .spacing(10)
            .align_y(Alignment::Center)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(46.0))
    .padding(Padding::from([0, 14]))
    .style(move |_| container::Style {
        background: Some(Background::Color(t.surface_rail)),
        border: Border {
            color: t.border_hairline,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    })
    .into()
}
