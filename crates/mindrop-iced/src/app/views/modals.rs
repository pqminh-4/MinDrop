use iced::widget::{button, column, container, row, svg, text, Space};
use iced::{Alignment, Border, Color, Element, Length, Padding};
use mindrop_core::core::types::IncomingOfferEvent;
use minstudio_ui::fonts::{DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, inset_box_style, tactile_slab_style,
    tactile_white_cta_style, StudioTheme,
};

use crate::app::format::{format_bytes, truncate_middle};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_incoming_offer_modal<'a>(
        &self,
        offer: &'a IncomingOfferEvent,
        t: StudioTheme,
    ) -> Element<'a, Message> {
        let tid = offer.transfer_id.clone();
        let is_text = offer.kind == "text";
        let title_str = if is_text {
            if self.is_vi {
                "Văn bản P2P gửi đến"
            } else {
                "Incoming P2P Text Drop"
            }
        } else if self.is_vi {
            "Yêu cầu nhận tệp P2P đến"
        } else {
            "Incoming P2P File Offer"
        };

        let mut body = column![
            row![
                text(title_str)
                    .font(DISPLAY_SEMIBOLD)
                    .size(18.0)
                    .color(t.text_primary),
                Space::new().width(Length::Fill),
                if !self.offer_queue.is_empty() {
                    Element::from(
                        container(
                            text(if self.is_vi {
                                format!("+{} chờ", self.offer_queue.len())
                            } else {
                                format!("+{} queued", self.offer_queue.len())
                            })
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.accent_text),
                        )
                        .padding(Padding::from([3, 8]))
                        .style(badge_pill_style(
                            t.accent_soft,
                            t.accent_border,
                            t.accent_text,
                        )),
                    )
                } else {
                    Element::from(Space::new().width(0))
                },
            ]
            .align_y(Alignment::Center),
            text(format!(
                "{} ({}) · {}",
                offer.sender_name, offer.sender_os, offer.emoji_code
            ))
            .font(MONO_MEDIUM)
            .size(12.5)
            .color(t.accent_text),
            text(format!("Ed25519: {}", offer.fingerprint))
                .font(MONO_MEDIUM)
                .size(11.0)
                .color(t.text_muted),
        ]
        .spacing(10);

        if is_text {
            let preview = offer.text_preview.as_deref().unwrap_or("");
            body = body.push(
                container(
                    text(preview)
                        .font(UI_REGULAR)
                        .size(12.5)
                        .color(t.text_primary),
                )
                .width(Length::Fill)
                .padding(12)
                .style(inset_box_style(t)),
            );
        } else {
            let mut items_col = column![text(format!(
                "{} {} · {}",
                offer.items.len(),
                if self.is_vi { "tệp" } else { "file(s)" },
                format_bytes(offer.total_bytes)
            ))
            .font(MONO_BOLD)
            .size(12.0)
            .color(t.text_primary)]
            .spacing(4);

            for item in offer.items.iter().take(5) {
                items_col = items_col.push(
                    row![
                        text(truncate_middle(&item.relative_path, 42))
                            .font(UI_REGULAR)
                            .size(11.5)
                            .color(t.text_secondary)
                            .width(Length::Fill),
                        text(format_bytes(item.size_bytes))
                            .font(MONO_MEDIUM)
                            .size(11.0)
                            .color(t.text_muted),
                    ]
                    .spacing(8),
                );
            }
            if offer.items.len() > 5 {
                items_col = items_col.push(
                    text(format!("+{} …", offer.items.len() - 5))
                        .font(MONO_MEDIUM)
                        .size(11.0)
                        .color(t.text_muted),
                );
            }
            body = body.push(
                container(items_col)
                    .width(Length::Fill)
                    .padding(12)
                    .style(inset_box_style(t)),
            );
        }

        body = body.push(
            row![
                button(
                    text(if self.is_vi { "Nhận lần này" } else { "Accept Once" })
                        .font(UI_SEMIBOLD)
                )
                .padding(Padding::from([9, 18]))
                .style(tactile_white_cta_style(t))
                .on_press(Message::RespondOffer {
                    transfer_id: tid.clone(),
                    accept: true,
                    trust: false,
                }),
                button(
                    text(if self.is_vi {
                        "Nhận & Tin cậy"
                    } else {
                        "Accept & Trust"
                    })
                    .font(UI_SEMIBOLD),
                )
                .padding(Padding::from([9, 14]))
                .style(ghost_btn_style(t, true, 12.0))
                .on_press(Message::RespondOffer {
                    transfer_id: tid.clone(),
                    accept: true,
                    trust: true,
                }),
                button(text(if self.is_vi { "Từ chối" } else { "Decline" }).font(UI_MEDIUM))
                    .padding(Padding::from([9, 14]))
                    .style(ghost_btn_style(t, false, 12.0))
                    .on_press(Message::RespondOffer {
                        transfer_id: tid,
                        accept: false,
                        trust: false,
                    }),
            ]
            .spacing(10),
        );

        container(
            container(body)
                .width(Length::Fixed(480.0))
                .padding(24)
                .style(tactile_slab_style(t, true)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.01, 0.02, 0.05, 0.72,
            ))),
            ..Default::default()
        })
        .into()
    }

    pub fn view_ticket_qr_modal(&self, t: StudioTheme) -> Element<'_, Message> {
        let qr_box: Element<'_, Message> = if let Some(handle) = &self.ticket_qr_handle {
            container(
                svg(handle.clone())
                    .width(Length::Fixed(220.0))
                    .height(Length::Fixed(220.0)),
            )
            .padding(14)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::WHITE)),
                border: Border {
                    radius: 18.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        } else {
            text("QR unavailable").color(t.text_muted).into()
        };

        let subtitle = self
            .local_info
            .as_ref()
            .map(|i| format!("{} · {} · {}", i.device_name, i.emoji_code, i.fingerprint))
            .unwrap_or_default();

        let modal = column![
            row![
                text(if self.is_vi {
                    "Mã QR MinDrop Ticket Pass (P2P NAT)"
                } else {
                    "MinDrop P2P Ticket Pass QR"
                })
                .font(DISPLAY_SEMIBOLD)
                .size(16.5)
                .color(t.text_primary),
                Space::new().width(Length::Fill),
                button(text("✕").size(12.0))
                    .padding(Padding::from([4, 8]))
                    .style(ghost_btn_style(t, false, 8.0))
                    .on_press(Message::CloseTicketQrModal),
            ]
            .align_y(Alignment::Center),
            text(subtitle)
                .font(MONO_MEDIUM)
                .size(11.5)
                .color(t.accent_text),
            qr_box,
            text(if self.is_vi {
                "Quét hoặc sao chép mã mindrop1_... để thiết bị MinDrop khác kết nối thẳng xuyên NAT qua Iroh QUIC."
            } else {
                "Scan or copy this mindrop1_... ticket so another MinDrop PC can connect directly through NAT via Iroh QUIC."
            })
            .font(UI_REGULAR)
            .size(11.5)
            .color(t.text_secondary),
            row![
                button(
                    text(if self.is_vi { "Chép Ticket" } else { "Copy Ticket" })
                        .font(UI_SEMIBOLD)
                        .size(12.0),
                )
                .padding(Padding::from([9, 18]))
                .style(tactile_white_cta_style(t))
                .on_press(Message::CopyTicket),
                button(
                    text(if self.is_vi { "Đóng" } else { "Close" })
                        .font(UI_MEDIUM)
                        .size(12.0),
                )
                .padding(Padding::from([8, 16]))
                .style(ghost_btn_style(t, false, 10.0))
                .on_press(Message::CloseTicketQrModal),
            ]
            .spacing(10),
        ]
        .spacing(12)
        .align_x(Alignment::Center);

        container(
            container(modal)
                .width(Length::Fixed(420.0))
                .padding(24)
                .style(tactile_slab_style(t, true)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.01, 0.02, 0.05, 0.72,
            ))),
            ..Default::default()
        })
        .into()
    }
}
