use iced::widget::{button, column, container, image, row, svg, text, text_input, Space};
use iced::{window, Alignment, Border, Color, Element, Length, Padding};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_card_style, glass_elevated_style, glass_input_style,
    inset_box_style, primary_btn_style, StudioTheme,
};
use minstudio_ui::widgets::{metric_tile, section_heading};

use crate::app::format::{
    format_bytes, format_countdown_ms, format_timestamp_ms, is_http_url, truncate_middle,
};
use crate::app::state::{Message, MinDropApp, NavTab};

impl MinDropApp {
    pub fn view_drop_radar(&self, win_id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let is_hovering = self.drag_hover_window == Some(win_id);
        let total_staged: u64 = self.staged.iter().map(|s| s.size_bytes).sum();
        let total_str = format_bytes(total_staged);
        let peer_count = self.peers.len().to_string();
        let active_count = self
            .active_transfers
            .values()
            .filter(|tr| matches!(tr.status.as_str(), "active" | "pending" | "paused"))
            .count()
            .to_string();

        // 1. Magnetic Drop Zone & Staging Card
        let mut staged_list = column![].spacing(6);
        if self.staged.is_empty() {
            staged_list = staged_list.push(
                container(
                    column![
                        image(self.logo_handle.clone()).width(48).height(48),
                        text(if is_hovering {
                            if self.is_vi {
                                "Thả tệp hoặc thư mục vào đây ngay!"
                            } else {
                                "Drop files or folders here now!"
                            }
                        } else if self.is_vi {
                            "Kéo thả tệp để bắn ngay"
                        } else {
                            "Drop files to beam instantly"
                        })
                        .font(DISPLAY_BOLD)
                        .size(19.0)
                        .color(if is_hovering {
                            t.accent_text
                        } else {
                            t.text_primary
                        }),
                        text(if self.is_vi {
                            "Chia sẻ P2P không giới hạn 10–50 GB · Zero-Copy BLAKE3 · Hỗ trợ Khay Kính nổi"
                        } else {
                            "Unlimited 10–50 GB P2P drop · Zero-Copy BLAKE3 · Floating Edge Glass Shelf"
                        })
                        .font(UI_REGULAR)
                        .size(12.0)
                        .color(t.text_secondary),
                        row![
                            button(
                                text(if self.is_vi { "+ Chọn tệp" } else { "+ Pick Files" })
                                    .font(UI_SEMIBOLD)
                                    .size(12.5),
                            )
                            .padding(Padding::from([9, 16]))
                            .style(primary_btn_style(t))
                            .on_press(Message::PickFiles),
                            button(
                                text(if self.is_vi {
                                    "+ Chọn thư mục"
                                } else {
                                    "+ Pick Folder"
                                })
                                .font(UI_MEDIUM)
                                .size(12.5),
                            )
                            .padding(Padding::from([9, 14]))
                            .style(ghost_btn_style(t, false, 12.0))
                            .on_press(Message::PickFolder),
                        ]
                        .spacing(10),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(24)
                .center_x(Length::Fill)
                .style(move |th| {
                    let mut st = inset_box_style(t)(th);
                    if is_hovering {
                        st.border.color = t.accent_from;
                        st.border.width = 1.6;
                    }
                    st
                }),
            );
        } else {
            staged_list = staged_list.push(
                row![
                    column![
                        text(if self.is_vi { "SẴN SÀNG BẮN" } else { "READY TO BEAM" })
                            .font(MONO_BOLD)
                            .size(10.0)
                            .color(t.accent_text),
                        text(if self.is_vi {
                            format!("{} mục · {}", self.staged.len(), total_str)
                        } else {
                            format!("{} item(s) · {}", self.staged.len(), total_str)
                        })
                        .font(DISPLAY_SEMIBOLD)
                        .size(15.0)
                        .color(t.text_primary),
                    ]
                    .spacing(2),
                    Space::new().width(Length::Fill),
                    button(
                        text(if self.is_vi { "+ Tệp" } else { "+ Files" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    )
                    .padding(Padding::from([6, 11]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press(Message::PickFiles),
                    button(
                        text(if self.is_vi { "+ Thư mục" } else { "+ Folder" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([6, 11]))
                    .style(ghost_btn_style(t, false, 10.0))
                    .on_press(Message::PickFolder),
                    button(
                        text(if self.is_vi { "Đẩy lên QR" } else { "Sync QR" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([6, 11]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press_maybe((!self.web_busy).then_some(Message::SyncWebShareFiles)),
                    button(
                        text(if self.is_vi { "Xóa hết" } else { "Clear" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, false, 10.0))
                    .on_press(Message::ClearStaged),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );

            for (idx, item) in self.staged.iter().enumerate() {
                staged_list = staged_list.push(
                    container(
                        row![
                            column![
                                text(truncate_middle(&item.name, 48))
                                    .font(UI_SEMIBOLD)
                                    .size(12.5)
                                    .color(t.text_primary),
                                text(format!(
                                    "{} · {} {}",
                                    format_bytes(item.size_bytes),
                                    item.file_count,
                                    if self.is_vi { "tệp" } else { "file(s)" }
                                ))
                                .font(MONO_MEDIUM)
                                .size(10.5)
                                .color(t.text_muted),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(text("✕").size(11.0))
                                .padding(Padding::from([4, 8]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::RemoveStaged(idx)),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 12]))
                    .style(inset_box_style(t)),
                );
            }
        }

        let staging_card = container(staged_list)
            .width(Length::Fill)
            .padding(18)
            .style(glass_card_style(t));

        // 2. Nearby LAN Peers Card
        let mut peer_col = column![row![
            section_heading(
                t,
                if self.is_vi {
                    "THIẾT BỊ GẦN ĐÂY (mDNS + IROH)"
                } else {
                    "NEARBY PEERS (mDNS + IROH)"
                },
            ),
            Space::new().width(Length::Fill),
            text(if self.is_vi {
                "Đang quét mạng nội bộ..."
            } else {
                "Scanning LAN..."
            })
            .font(MONO_MEDIUM)
            .size(10.5)
            .color(t.text_muted),
        ]]
        .spacing(10);

        if self.peers.is_empty() {
            peer_col = peer_col.push(
                text(if self.is_vi {
                    "Chưa thấy PC nào khác trong LAN. Quét thẻ MinDrop Pass bên phải bằng iPhone/Android hoặc dán mã Ticket P2P bên dưới."
                } else {
                    "No other LAN PCs discovered yet. Scan the MinDrop Pass on the right with your phone or paste a P2P Ticket below."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            for peer in &self.peers {
                let selected = self.target_input == peer.endpoint_id;
                peer_col = peer_col.push(
                    container(
                        row![
                            column![
                                row![
                                    text(&peer.alias)
                                        .font(UI_SEMIBOLD)
                                        .size(13.5)
                                        .color(t.text_primary),
                                    text(&peer.emoji_code).size(13.0),
                                    container(
                                        text(if peer.trusted { "TRUSTED" } else { "LAN DIRECT" })
                                            .font(MONO_MEDIUM)
                                            .size(9.5)
                                            .color(t.ok_text),
                                    )
                                    .padding(Padding::from([2, 7]))
                                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(format!("{} · {}", peer.os_name, peer.fingerprint))
                                    .font(MONO_MEDIUM)
                                    .size(10.5)
                                    .color(t.text_muted),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            if !self.staged.is_empty() {
                                Element::from(
                                    button(
                                        text(if self.is_vi { "Bắn ngay" } else { "Beam Now" })
                                            .font(UI_SEMIBOLD)
                                            .size(11.5),
                                    )
                                    .padding(Padding::from([7, 12]))
                                    .style(primary_btn_style(t))
                                    .on_press(Message::SendStagedToPeer(peer.endpoint_id.clone())),
                                )
                            } else {
                                Element::from(Space::new().width(0))
                            },
                            button(
                                text(if selected {
                                    if self.is_vi { "Đã chọn" } else { "Selected" }
                                } else if self.is_vi {
                                    "Chọn"
                                } else {
                                    "Select"
                                })
                                .font(UI_MEDIUM)
                                .size(11.5),
                            )
                            .padding(Padding::from([7, 11]))
                            .style(ghost_btn_style(t, selected, 10.0))
                            .on_press(Message::SelectPeerTarget(peer.endpoint_id.clone())),
                            if !peer.trusted {
                                Element::from(
                                    button(
                                        text(if self.is_vi { "Tin cậy" } else { "Trust" })
                                            .font(UI_MEDIUM)
                                            .size(11.5),
                                    )
                                    .padding(Padding::from([7, 10]))
                                    .style(ghost_btn_style(t, false, 10.0))
                                    .on_press(Message::TrustPeer(peer.clone())),
                                )
                            } else {
                                Element::from(Space::new().width(0))
                            },
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(12)
                    .style(inset_box_style(t)),
                );
            }
        }

        let peers_card = container(peer_col)
            .width(Length::Fill)
            .padding(18)
            .style(glass_card_style(t));

        // 3. MinDrop Ed25519 Ticket Pass & NAT P2P Card (with QR modal button!)
        let ticket_card = container(
            column![
                row![
                    column![
                        text("MINDROP TICKET PASS · ED25519 NAT P2P")
                            .font(MONO_BOLD)
                            .size(10.0)
                            .color(t.accent_text),
                        text(
                            self.local_info
                                .as_ref()
                                .map(|i| i.device_name.as_str())
                                .unwrap_or("MinDrop")
                        )
                        .font(DISPLAY_SEMIBOLD)
                        .size(15.5)
                        .color(t.text_primary),
                    ]
                    .spacing(2),
                    Space::new().width(Length::Fill),
                    if let Some(info) = &self.local_info {
                        Element::from(
                            container(
                                text(format!("{}  {}", info.emoji_code, info.fingerprint))
                                    .font(MONO_MEDIUM)
                                    .size(11.0)
                                    .color(t.accent_text),
                            )
                            .padding(Padding::from([5, 10]))
                            .style(badge_pill_style(
                                t.accent_soft,
                                t.accent_border,
                                t.accent_text,
                            )),
                        )
                    } else {
                        Element::from(Space::new().width(0))
                    },
                    button(
                        text(if self.is_vi { "Mã QR" } else { "QR Code" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([7, 11]))
                    .style(ghost_btn_style(t, false, 10.0))
                    .on_press(Message::OpenTicketQrModal),
                    button(
                        text(if self.is_vi {
                            "Chép mã máy này"
                        } else {
                            "Copy My Ticket"
                        })
                        .font(UI_SEMIBOLD)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press(Message::CopyTicket),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text_input(
                        if self.is_vi {
                            "Dán mã mindrop1_... hoặc Endpoint ID để bắn xuyên NAT..."
                        } else {
                            "Paste mindrop1_... ticket or Endpoint ID for NAT P2P..."
                        },
                        &self.target_input,
                    )
                    .on_input(Message::TargetInputChanged)
                    .padding(Padding::from([9, 12]))
                    .style(glass_input_style(t)),
                    button(
                        text(if self.is_vi { "Bắn QUIC" } else { "Beam P2P" })
                            .font(UI_SEMIBOLD)
                            .size(12.0),
                    )
                    .padding(Padding::from([9, 16]))
                    .style(primary_btn_style(t))
                    .on_press(Message::SendStagedFiles),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(18)
        .style(glass_card_style(t));

        let text_drops_card = self.view_text_drops_card(t, true);

        let left_col = column![staging_card, peers_card, ticket_card, text_drops_card]
            .spacing(14)
            .width(Length::FillPortion(6));

        let right_col = column![
            self.view_stacked_mindrop_pass(t),
            row![
                metric_tile(
                    t,
                    total_str,
                    if self.is_vi { "Khay xếp" } else { "Staged" },
                ),
                metric_tile(
                    t,
                    peer_count,
                    if self.is_vi { "Máy LAN" } else { "Peers" },
                ),
                metric_tile(
                    t,
                    active_count,
                    if self.is_vi { "Luồng QUIC" } else { "Active" },
                ),
            ]
            .spacing(10),
        ]
        .spacing(14)
        .width(Length::FillPortion(4));

        row![left_col, right_col].spacing(18).into()
    }

    pub fn view_stacked_mindrop_pass(&self, t: StudioTheme) -> Element<'_, Message> {
        let ws = self.webshare.as_ref();
        let is_active = ws.is_some_and(|w| w.active);
        let is_wan = ws.is_some_and(|w| w.mode == "wan");

        let host_summary = format!(
            "{} · {}",
            self.local_info
                .as_ref()
                .map(|i| i.device_name.as_str())
                .unwrap_or(&self.settings.device_name),
            if is_wan {
                "4G/5G Tunnel"
            } else {
                ws.map(|w| w.selected_interface.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("LAN")
            }
        );

        let pass_header = row![
            image(self.logo_handle.clone()).width(28).height(28),
            text("MinDrop Pass")
                .font(DISPLAY_BOLD)
                .size(16.5)
                .color(t.text_primary),
            Space::new().width(Length::Fill),
            button(text("Studio →").font(UI_SEMIBOLD).size(11.0))
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, false, 10.0))
                .on_press(Message::SelectTab(NavTab::WebPortal)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let pass_body: Element<'_, Message> = if let Some(info) = ws.filter(|_| is_active) {
            let qr_box: Element<'_, Message> = if let Some(handle) = &self.webshare_qr_handle {
                container(
                    svg(handle.clone())
                        .width(Length::Fixed(186.0))
                        .height(Length::Fixed(186.0)),
                )
                .padding(12)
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
                Space::new().height(160).into()
            };

            let mode_badge = if is_wan {
                container(
                    text("4G/5G HTTPS")
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.accent_text),
                )
                .padding(Padding::from([4, 12]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                ))
            } else {
                container(
                    text(if self.is_vi {
                        "Wi-Fi Trực tiếp"
                    } else {
                        "Wi-Fi Direct"
                    })
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.ok_text),
                )
                .padding(Padding::from([4, 12]))
                .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text))
            };

            let ttl_badge: Element<'_, Message> = if let Some(exp) = info.expires_at_ms {
                let rem = exp - self.now_ms;
                container(
                    text(format!("TTL {}", format_countdown_ms(rem)))
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.warn_text),
                )
                .padding(Padding::from([4, 10]))
                .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text))
                .into()
            } else {
                Space::new().width(0).into()
            };

            column![
                qr_box,
                if let Some(pin) = &info.pin_code {
                    Element::from(
                        container(
                            text(format!(
                                "{}  {pin}",
                                if self.is_vi { "Mã PIN:" } else { "PIN:" }
                            ))
                            .font(MONO_BOLD)
                            .size(13.0)
                            .color(t.warn_text),
                        )
                        .padding(Padding::from([5, 14]))
                        .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
                    )
                } else {
                    Element::from(Space::new().height(0))
                },
                row![mode_badge, ttl_badge]
                    .spacing(6)
                    .align_y(Alignment::Center),
                text(host_summary)
                    .font(MONO_MEDIUM)
                    .size(11.0)
                    .color(t.text_secondary),
                row![
                    button(
                        text(if self.is_vi { "Chép link" } else { "Copy Link" })
                            .font(UI_SEMIBOLD)
                            .size(11.5)
                            .align_x(iced::alignment::Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 10]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press(Message::CopyWebUrl),
                    button(
                        text(if self.is_vi { "Đóng phiên" } else { "Stop Pass" })
                            .font(UI_MEDIUM)
                            .size(11.5)
                            .align_x(iced::alignment::Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 10]))
                    .style(ghost_btn_style(t, false, 10.0))
                    .on_press_maybe((!self.web_busy).then_some(Message::StopWebShare)),
                ]
                .spacing(8),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
            .into()
        } else {
            column![
                container(
                    column![
                        minstudio_logo(36.0),
                        text(if self.is_vi {
                            "Quét bằng Camera iPhone / Android — không cần cài app"
                        } else {
                            "Scan with iPhone / Android Camera — zero install"
                        })
                        .font(UI_REGULAR)
                        .size(11.5)
                        .color(t.text_secondary),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(24)
                .center_x(Length::Fill)
                .style(inset_box_style(t)),
                button(
                    text(if self.web_busy {
                        "..."
                    } else if self.is_vi {
                        "Bật mã QR ngay"
                    } else {
                        "Activate QR Pass"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.5)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 14]))
                .style(primary_btn_style(t))
                .on_press_maybe((!self.web_busy).then_some(Message::StartWebShare)),
                text(host_summary)
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.text_muted),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
            .into()
        };

        column![
            container(Space::new().height(6))
                .width(Length::Fill)
                .padding(Padding::from([0, 22]))
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(t.surface_subtle)),
                    border: Border {
                        color: t.border_hairline,
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    ..Default::default()
                }),
            container(column![pass_header, pass_body].spacing(14))
                .width(Length::Fill)
                .padding(20)
                .style(glass_elevated_style(t)),
        ]
        .spacing(4)
        .into()
    }

    pub fn view_text_drops_card(
        &self,
        t: StudioTheme,
        include_composer: bool,
    ) -> Element<'_, Message> {
        let count_label = if self.is_vi {
            format!("{} mục", self.text_drops.len())
        } else {
            format!("{} items", self.text_drops.len())
        };

        let mut header = row![
            section_heading(
                t,
                if self.is_vi {
                    "VĂN BẢN & CLIPBOARD DROP (NHẬN / GỬI)"
                } else {
                    "TEXT & CLIPBOARD DROPS (RECEIVED / SENT)"
                },
            ),
            Space::new().width(Length::Fill),
            text(count_label)
                .font(MONO_MEDIUM)
                .size(10.5)
                .color(t.accent_text),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if !self.text_drops.is_empty() {
            header = header.push(
                button(
                    text(if self.is_vi { "Xóa hết" } else { "Clear" })
                        .font(UI_MEDIUM)
                        .size(10.5),
                )
                .padding(Padding::from([3, 9]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::ClearTextDrops),
            );
        }

        let mut col = column![header].spacing(10);

        if include_composer {
            col = col.push(
                row![
                    text_input(
                        if self.is_vi {
                            "Nhập liên kết hoặc ghi chú để gửi tức thì (P2P / QR Web)..."
                        } else {
                            "Type a link or note to send instantly (P2P / QR Web)..."
                        },
                        &self.text_draft,
                    )
                    .on_input(Message::TextDraftChanged)
                    .on_submit(Message::SendTextDrop)
                    .padding(Padding::from([9, 12]))
                    .style(glass_input_style(t)),
                    button(
                        text(if self.is_vi { "Dán" } else { "Paste" })
                            .font(UI_MEDIUM)
                            .size(11.5),
                    )
                    .padding(Padding::from([9, 12]))
                    .style(ghost_btn_style(t, false, 10.0))
                    .on_press(Message::PasteClipboardToText),
                    button(
                        text(if self.is_vi { "Gửi chữ" } else { "Send" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    )
                    .padding(Padding::from([9, 14]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press(Message::SendTextDrop),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        if self.text_drops.is_empty() {
            col = col.push(
                text(if self.is_vi {
                    "Chưa có văn bản nào được nhận hoặc gửi. Văn bản từ PC khác hoặc trình duyệt điện thoại sẽ hiện ngay tại đây."
                } else {
                    "No text drops yet. Text sent from peers or mobile browsers will appear right here."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            let limit = if include_composer { 12 } else { 6 };
            for item in self.text_drops.iter().take(limit) {
                let is_recv = item.direction != "send";
                let dir_badge = if is_recv {
                    container(
                        text(if self.is_vi { "↙ NHẬN" } else { "↙ RECV" })
                            .font(MONO_BOLD)
                            .size(9.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text))
                } else {
                    container(
                        text(if self.is_vi { "↗ GỬI" } else { "↗ SENT" })
                            .font(MONO_BOLD)
                            .size(9.5)
                            .color(t.accent_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                    ))
                };

                let mut item_header = row![
                    dir_badge,
                    text(&item.peer_name)
                        .font(UI_SEMIBOLD)
                        .size(12.0)
                        .color(t.text_primary),
                    text(format_timestamp_ms(item.created_at))
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.text_muted),
                    if item.auto_copied {
                        Element::from(
                            container(
                                text("AUTO-COPIED")
                                    .font(MONO_MEDIUM)
                                    .size(9.0)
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
                        Element::from(Space::new().width(0))
                    },
                    Space::new().width(Length::Fill),
                ]
                .spacing(7)
                .align_y(Alignment::Center);

                if is_http_url(&item.content) {
                    item_header = item_header.push(
                        button(
                            text(if self.is_vi { "Mở link" } else { "Open URL" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, true, 8.0))
                        .on_press(Message::OpenExternalUrl(item.content.trim().to_string())),
                    );
                }

                item_header = item_header
                    .push(
                        button(
                            text(if self.is_vi { "Sao chép" } else { "Copy" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([4, 10]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::CopyTextContent(item.content.clone())),
                    )
                    .push(
                        button(text("✕").size(10.5))
                            .padding(Padding::from([4, 7]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::DeleteTextDrop(item.id.clone())),
                    );

                col = col.push(
                    container(
                        column![
                            item_header,
                            text(&item.content)
                                .font(UI_REGULAR)
                                .size(12.5)
                                .color(t.text_secondary),
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding(11)
                    .style(inset_box_style(t)),
                );
            }
        }

        container(col)
            .width(Length::Fill)
            .padding(18)
            .style(glass_card_style(t))
            .into()
    }
}
