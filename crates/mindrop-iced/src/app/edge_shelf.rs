use iced::widget::{
    button, column, container, image, mouse_area, progress_bar, row, scrollable, stack, svg, text,
    Space,
};
use iced::{window, Alignment, Border, Color, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::shaders::aurora_backdrop;
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_card_style, glass_progress_style,
    glass_scrollable_style, inset_box_style, primary_btn_style, tactile_slab_style,
    tactile_white_cta_style, window_shell_style, StudioTheme,
};
use minstudio_ui::widgets::h_divider;

use crate::app::format::{format_bytes, truncate_middle};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_edge_shelf(&self, id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let active_prog = self.primary_active_transfer();
        let pct = active_prog
            .filter(|tr| tr.total_bytes > 0)
            .map(|tr| (tr.transferred_bytes as f32 / tr.total_bytes as f32).clamp(0.0, 1.0))
            .unwrap_or(0.0);

        if !self.shelf_expanded {
            let pill = mouse_area(
                container(
                    column![
                        image(self.logo_handle.clone()).width(24).height(24),
                        if active_prog.is_some() {
                            Element::from(
                                text(format!("{:.0}%", pct * 100.0))
                                    .font(MONO_BOLD)
                                    .size(9.5)
                                    .color(t.accent_text),
                            )
                        } else if !self.staged.is_empty() {
                            Element::from(
                                container(
                                    text(format!("{}", self.staged.len()))
                                        .font(MONO_BOLD)
                                        .size(10.0)
                                        .color(t.accent_text),
                                )
                                .padding(Padding::from([2, 6]))
                                .style(badge_pill_style(
                                    t.accent_soft,
                                    t.accent_border,
                                    t.accent_text,
                                )),
                            )
                        } else {
                            Element::from(Space::new().height(4))
                        },
                        if !self.peers.is_empty() {
                            Element::from(
                                container(Space::new().width(7).height(7)).style(move |_| {
                                    container::Style {
                                        background: Some(iced::Background::Color(t.ok)),
                                        border: Border {
                                            radius: 999.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }
                                }),
                            )
                        } else {
                            Element::from(Space::new().height(4))
                        },
                        text("⋮").font(DISPLAY_BOLD).size(14.0).color(t.text_muted),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(window_shell_style(t)),
            )
            .on_enter(Message::ShelfExpand)
            .on_press(Message::ShelfExpand);

            return stack![aurora_backdrop(t), pill]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let is_hovering = self.drag_hover_window == Some(id);

        let header = row![
            image(self.logo_handle.clone()).width(22).height(22),
            text("MinDrop")
                .font(DISPLAY_SEMIBOLD)
                .size(13.5)
                .color(t.text_primary),
            Space::new().width(Length::Fill),
            button(
                text(if self.shelf_pinned { "PIN" } else { "Pin" })
                    .font(MONO_MEDIUM)
                    .size(10.0),
            )
            .padding(Padding::from([4, 8]))
            .style(ghost_btn_style(t, self.shelf_pinned, 8.0))
            .on_press(Message::ShelfTogglePin),
            button(
                text(if self.is_vi { "Chính" } else { "Main" })
                    .font(UI_MEDIUM)
                    .size(10.5),
            )
            .padding(Padding::from([4, 8]))
            .style(ghost_btn_style(t, false, 8.0))
            .on_press(Message::ShelfOpenDashboard),
            button(text("✕").font(UI_MEDIUM).size(11.0))
                .padding(Padding::from([4, 8]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::ShelfCollapse),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let center_body: Element<'_, Message> = if self.shelf_inline_qr {
            let ws = self.webshare.as_ref();
            let qr_elem: Element<'_, Message> = if let Some((info, handle)) =
                ws.filter(|w| w.active).zip(self.webshare_qr_handle.as_ref())
            {
                    column![
                        container(
                            svg(handle.clone())
                                .width(Length::Fixed(148.0))
                                .height(Length::Fixed(148.0)),
                        )
                        .padding(10)
                        .style(|_| container::Style {
                            background: Some(iced::Background::Color(Color::WHITE)),
                            border: Border {
                                radius: 14.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                        if let Some(pin) = &info.pin_code {
                            Element::from(
                                container(
                                    text(format!("PIN: {pin}"))
                                        .font(MONO_BOLD)
                                        .size(13.0)
                                        .color(t.warn_text),
                                )
                                .padding(Padding::from([4, 12]))
                                .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
                            )
                        } else {
                            Element::from(Space::new().height(0))
                        },
                        text(truncate_middle(&info.active_url, 36))
                            .font(MONO_MEDIUM)
                            .size(10.0)
                            .color(t.text_secondary),
                        row![
                            button(
                                text(if self.is_vi { "Chép link" } else { "Copy URL" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.0),
                            )
                            .padding(Padding::from([6, 12]))
                            .style(primary_btn_style(t))
                            .on_press(Message::CopyWebUrl),
                            button(
                                text(if self.is_vi { "Quay lại" } else { "Back" })
                                    .font(UI_MEDIUM)
                                    .size(11.0),
                            )
                            .padding(Padding::from([6, 12]))
                            .style(ghost_btn_style(t, false, 10.0))
                            .on_press(Message::ShelfCloseInlineQr),
                        ]
                        .spacing(8),
                    ]
                    .spacing(7)
                    .align_x(Alignment::Center)
                    .into()
                } else {
                    column![
                        text(if self.is_vi {
                            "Đang khởi tạo MinDrop Pass QR..."
                        } else {
                            "Activating MinDrop QR Pass..."
                        })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary),
                        button(text(if self.is_vi { "Đóng" } else { "Close" }).size(11.0))
                            .padding(Padding::from([5, 12]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::ShelfCloseInlineQr),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center)
                    .into()
                };

            container(qr_elem)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(12)
                .style(tactile_slab_style(t, false))
                .into()
        } else if self.staged.is_empty() {
            container(
                column![
                    image(self.logo_handle.clone()).width(42).height(42),
                    text(if is_hovering {
                        if self.is_vi {
                            "Thả tệp để xếp vào khay ngay!"
                        } else {
                            "Release to stage files!"
                        }
                    } else if self.is_vi {
                        "Thả tệp 10–50 GB vào đây"
                    } else {
                        "Drop 10–50 GB files here"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.5)
                    .color(if is_hovering {
                        t.accent_text
                    } else {
                        t.text_primary
                    }),
                    button(
                        text(if self.is_vi { "+ Chọn tệp" } else { "+ Pick Files" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    )
                    .padding(Padding::from([8, 16]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::PickFiles),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(12)
            .style(move |th| {
                let mut st = inset_box_style(t)(th);
                if is_hovering {
                    st.border.color = t.accent_from;
                    st.border.width = 1.6;
                }
                st
            })
            .into()
        } else {
            let total_sz: u64 = self.staged.iter().map(|s| s.size_bytes).sum();
            let mut list = column![].spacing(5);
            for (idx, item) in self.staged.iter().enumerate() {
                list = list.push(
                    container(
                        row![
                            text(truncate_middle(&item.name, 22))
                                .font(UI_MEDIUM)
                                .size(11.5)
                                .color(t.text_primary)
                                .width(Length::Fill),
                            text(format_bytes(item.size_bytes))
                                .font(MONO_MEDIUM)
                                .size(10.5)
                                .color(t.text_muted),
                            button(text("✕").size(10.0))
                                .padding(Padding::from([2, 6]))
                                .style(ghost_btn_style(t, false, 6.0))
                                .on_press(Message::RemoveStaged(idx)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([6, 8]))
                    .style(glass_card_style(t)),
                );
            }
            container(
                column![
                    row![
                        text(format!("{} • {}", self.staged.len(), format_bytes(total_sz)))
                            .font(MONO_BOLD)
                            .size(11.5)
                            .color(t.accent_text),
                        Space::new().width(Length::Fill),
                        button(text(if self.is_vi { "+ Tệp" } else { "+ Add" }).size(10.5))
                            .padding(Padding::from([3, 8]))
                            .style(ghost_btn_style(t, true, 8.0))
                            .on_press(Message::PickFiles),
                        button(text(if self.is_vi { "Xóa" } else { "Clear" }).size(10.5))
                            .padding(Padding::from([3, 8]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::ClearStaged),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    scrollable(list)
                        .height(Length::Fill)
                        .style(glass_scrollable_style(t)),
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(inset_box_style(t))
            .into()
        };

        let mut peer_strip = row![].spacing(6);
        if self.peers.is_empty() {
            peer_strip = peer_strip.push(
                text(if self.is_vi {
                    "Đang quét thiết bị LAN (mDNS)..."
                } else {
                    "Scanning LAN peers (mDNS)..."
                })
                .font(UI_REGULAR)
                .size(11.0)
                .color(t.text_muted),
            );
        } else {
            for peer in &self.peers {
                peer_strip = peer_strip.push(
                    button(
                        text(format!("{} {}", peer.emoji_code, peer.alias))
                            .font(UI_SEMIBOLD)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, !self.staged.is_empty(), 10.0))
                    .on_press(Message::SendStagedToPeer(peer.endpoint_id.clone())),
                );
            }
        }

        let quick_actions = row![
            button(
                text("QR Pass")
                    .font(UI_SEMIBOLD)
                    .size(11.0)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 6]))
            .style(tactile_white_cta_style(t))
            .on_press(Message::ShelfOpenInlineQr),
            button(
                text("Clipboard")
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 6]))
            .style(ghost_btn_style(t, false, 10.0))
            .on_press(Message::BlastClipboardQuick),
            button(
                text(if self.is_vi { "Bảng chính" } else { "Dashboard" })
                    .font(UI_MEDIUM)
                    .size(11.0)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 6]))
            .style(ghost_btn_style(t, false, 10.0))
            .on_press(Message::ShelfOpenDashboard),
        ]
        .spacing(6);

        let mut pod_col = column![
            header,
            h_divider(t),
            center_body,
            column![
                text(if self.is_vi { "THIẾT BỊ GẦN ĐÂY" } else { "NEARBY PEERS" })
                    .font(MONO_BOLD)
                    .size(9.5)
                    .color(t.text_muted),
                scrollable(peer_strip)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .style(glass_scrollable_style(t)),
            ]
            .spacing(4),
            quick_actions,
        ]
        .spacing(10)
        .padding(14)
        .height(Length::Fill);

        if let Some(tr) = active_prog {
            pod_col = pod_col.push(
                container(
                    column![
                        row![
                            text(truncate_middle(&tr.current_file, 22))
                                .font(UI_SEMIBOLD)
                                .size(11.0)
                                .color(t.text_primary)
                                .width(Length::Fill),
                            text(format!("{}/s", format_bytes(tr.speed_bps)))
                                .font(MONO_BOLD)
                                .size(10.5)
                                .color(t.accent_text),
                        ],
                        progress_bar(0.0..=1.0, pct)
                            .girth(5)
                            .style(glass_progress_style(t)),
                    ]
                    .spacing(5),
                )
                .padding(Padding::from([8, 10]))
                .style(tactile_slab_style(t, false)),
            );
        }

        // Inline mini-toast so Edge Shelf users see feedback even when Main Dashboard is hidden!
        if let Some((msg, is_err)) = &self.toast {
            let (bg, border_c, fg) = if *is_err {
                (t.danger_bg, t.danger, t.danger_text)
            } else {
                (t.ok_bg, t.ok, t.ok_text)
            };
            pod_col = pod_col.push(
                container(
                    row![
                        text(truncate_middle(msg, 36))
                            .font(UI_MEDIUM)
                            .size(10.5)
                            .color(fg)
                            .width(Length::Fill),
                        button(text("✕").size(9.5).color(fg))
                            .padding(Padding::from([1, 5]))
                            .style(ghost_btn_style(t, false, 6.0))
                            .on_press(Message::DismissToast),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([6, 9]))
                .style(badge_pill_style(bg, border_c, fg)),
            );
        }

        let pod_wrapped = mouse_area(
            container(pod_col)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(window_shell_style(t)),
        )
        .on_enter(Message::ShelfPodEntered)
        .on_exit(Message::ShelfPodExited);

        stack![aurora_backdrop(t), pod_wrapped]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
