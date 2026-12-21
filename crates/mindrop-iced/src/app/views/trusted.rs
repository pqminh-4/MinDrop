use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, inset_box_style, tactile_slab_style,
    tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::widgets::section_heading;

use crate::app::format::{format_date_time_ms, truncate_middle};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_trusted(&self, t: StudioTheme) -> Element<'_, Message> {
        // 1. Local Cryptographic Identity Card
        let identity_card = container(
            column![
                row![
                    section_heading(
                        t,
                        if self.is_vi {
                            "DANH TÍNH MẬT MÃ ED25519 CỦA MÁY NÀY"
                        } else {
                            "LOCAL ED25519 CRYPTOGRAPHIC IDENTITY"
                        },
                    ),
                    Space::new().width(Length::Fill),
                    button(
                        text(if self.is_vi { "Hiện mã QR" } else { "Show Ticket QR" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([6, 12]))
                    .style(ghost_btn_style(t, false, 9.0))
                    .on_press(Message::OpenTicketQrModal),
                    button(
                        text(if self.is_vi {
                            "Chép MinDrop Ticket"
                        } else {
                            "Copy MinDrop Ticket"
                        })
                        .font(UI_SEMIBOLD)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 15]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::CopyTicket),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                if let Some(info) = &self.local_info {
                    Element::from(
                        container(
                            column![
                                row![
                                    text(&info.device_name)
                                        .font(DISPLAY_SEMIBOLD)
                                        .size(16.0)
                                        .color(t.text_primary),
                                    text(&info.emoji_code).size(15.0),
                                    container(
                                        text(&info.fingerprint)
                                            .font(MONO_BOLD)
                                            .size(11.0)
                                            .color(t.accent_text),
                                    )
                                    .padding(Padding::from([3, 9]))
                                    .style(badge_pill_style(
                                        t.accent_soft,
                                        t.accent_border,
                                        t.accent_text,
                                    )),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(format!(
                                    "Endpoint ID: {}",
                                    truncate_middle(&info.endpoint_id, 54)
                                ))
                                .font(MONO_MEDIUM)
                                .size(11.0)
                                .color(t.text_muted),
                            ]
                            .spacing(6),
                        )
                        .width(Length::Fill)
                        .padding(12)
                        .style(inset_box_style(t)),
                    )
                } else {
                    Element::from(
                        text(if self.is_vi {
                            "Đang khởi tạo khóa Ed25519..."
                        } else {
                            "Initializing Ed25519 identity..."
                        })
                        .font(UI_REGULAR)
                        .size(12.0)
                        .color(t.text_muted),
                    )
                },
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, true));

        // 2. Trusted Peers List Card (with direct Beam Now + Select Target!)
        let mut list_col = column![
            row![
                section_heading(
                    t,
                    if self.is_vi {
                        "DANH SÁCH THIẾT BỊ TIN CẬY (TỰ ĐỘNG CHẤP NHẬN / BẮN NHANH)"
                    } else {
                        "TRUSTED DEVICES (AUTO-ACCEPT & ONE-CLICK BEAM)"
                    },
                ),
                Space::new().width(Length::Fill),
                text(format!("{}", self.trusted.len()))
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.accent_text),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.trusted.is_empty() {
            list_col = list_col.push(
                text(if self.is_vi {
                    "Chưa có thiết bị tin cậy nào. Nhấn 'Tin cậy' ở tab Radar P2P hoặc chọn 'Chấp nhận & Tin cậy' khi nhận tệp từ thiết bị thân quen."
                } else {
                    "No trusted devices yet. Click 'Trust' in P2P Radar or choose 'Accept & Trust' on an incoming offer."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            for dev in &self.trusted {
                let is_selected = self.target_input == dev.endpoint_id;
                let mut action_row = row![].spacing(6).align_y(Alignment::Center);

                if !self.staged.is_empty() {
                    action_row = action_row.push(
                        button(
                            text(if self.is_vi { "Bắn ngay" } else { "Beam Now" })
                                .font(UI_SEMIBOLD)
                                .size(11.5),
                        )
                        .padding(Padding::from([7, 14]))
                        .style(tactile_white_cta_style(t))
                        .on_press(Message::SendStagedToTrusted(dev.endpoint_id.clone())),
                    );
                }

                action_row = action_row
                    .push(
                        button(
                            text(if is_selected {
                                if self.is_vi { "Đích hiện tại" } else { "Selected" }
                            } else if self.is_vi {
                                "Chọn đích"
                            } else {
                                "Select"
                            })
                            .font(UI_MEDIUM)
                            .size(11.0),
                        )
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(t, is_selected, 8.0))
                        .on_press(Message::SelectTrustedTarget(dev.endpoint_id.clone())),
                    )
                    .push(
                        button(
                            text(if dev.auto_accept_files {
                                if self.is_vi { "✓ Tự nhận tệp" } else { "✓ Auto-Accept" }
                            } else if self.is_vi {
                                "○ Tự nhận tệp"
                            } else {
                                "○ Auto-Accept"
                            })
                            .font(UI_MEDIUM)
                            .size(11.0),
                        )
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(t, dev.auto_accept_files, 8.0))
                        .on_press(Message::ToggleTrustedAutoAccept(dev.endpoint_id.clone())),
                    )
                    .push(
                        button(
                            text(if dev.auto_copy_clipboard {
                                if self.is_vi { "✓ Tự chép chữ" } else { "✓ Auto-Copy" }
                            } else if self.is_vi {
                                "○ Tự chép chữ"
                            } else {
                                "○ Auto-Copy"
                            })
                            .font(UI_MEDIUM)
                            .size(11.0),
                        )
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(t, dev.auto_copy_clipboard, 8.0))
                        .on_press(Message::ToggleTrustedAutoCopy(dev.endpoint_id.clone())),
                    )
                    .push(
                        button(
                            text(if self.is_vi { "Gỡ" } else { "Remove" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::RemoveTrusted(dev.endpoint_id.clone())),
                    );

                list_col = list_col.push(
                    container(
                        column![
                            row![
                                column![
                                    row![
                                        text(&dev.alias)
                                            .font(UI_SEMIBOLD)
                                            .size(13.5)
                                            .color(t.text_primary),
                                        text(&dev.emoji_code).size(13.0),
                                        container(
                                            text("TRUSTED")
                                                .font(MONO_BOLD)
                                                .size(9.0)
                                                .color(t.ok_text),
                                        )
                                        .padding(Padding::from([2, 7]))
                                        .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                                    ]
                                    .spacing(7)
                                    .align_y(Alignment::Center),
                                    text(format!(
                                        "{} · {} · {} {}",
                                        dev.os_name,
                                        dev.fingerprint,
                                        if self.is_vi { "Lần cuối:" } else { "Last seen:" },
                                        format_date_time_ms(dev.last_seen_at),
                                    ))
                                    .font(MONO_MEDIUM)
                                    .size(10.5)
                                    .color(t.text_muted),
                                ]
                                .spacing(3)
                                .width(Length::Fill),
                            ],
                            action_row,
                        ]
                        .spacing(8),
                    )
                    .width(Length::Fill)
                    .padding(14)
                    .style(inset_box_style(t)),
                );
            }
        }

        let trusted_card = container(list_col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false));

        column![identity_card, trusted_card]
            .spacing(16)
            .width(Length::Fill)
            .into()
    }
}
