use iced::widget::{button, column, container, progress_bar, row, svg, text, text_input, Space};
use iced::{Alignment, Border, Color, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_progress_style, inset_box_style,
    primary_btn_style, tactile_slab_style, tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::widgets::section_heading;

use crate::app::format::{format_bytes, format_countdown_ms, truncate_middle};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_web_portal(&self, t: StudioTheme) -> Element<'_, Message> {
        let ws = self.webshare.as_ref();
        let is_active = ws.is_some_and(|w| w.active);

        // 1. Mode & Network Adapter Configuration Card
        let mut config_col = column![
            section_heading(
                t,
                if self.is_vi {
                    "CHẾ ĐỘ KẾT NỐI & CHIA SẺ TRÌNH DUYỆT (KHÔNG CẦN CÀI APP)"
                } else {
                    "BROWSER PORTAL MODE & NETWORK ACCESS (ZERO INSTALL)"
                },
            ),
            row![
                button(
                    text(if self.is_vi {
                        "Wi-Fi / LAN Nội bộ (Tốc độ tối đa)"
                    } else {
                        "Wi-Fi / LAN Direct (Max Speed)"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.0),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 12]))
                .style(ghost_btn_style(t, !self.web_mode_wan, 11.0))
                .on_press(Message::SetWebModeWan(false)),
                button(
                    text("4G / 5G Internet (Quick Tunnel HTTPS)")
                        .font(UI_SEMIBOLD)
                        .size(12.0),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 12]))
                .style(ghost_btn_style(t, self.web_mode_wan, 11.0))
                .on_press(Message::SetWebModeWan(true)),
            ]
            .spacing(10),
        ]
        .spacing(12);

        if !self.web_mode_wan {
            if let Some(ifaces) = ws.map(|w| &w.available_interfaces).filter(|v| !v.is_empty()) {
                let mut iface_row = row![].spacing(6).align_y(Alignment::Center);
                for iface in ifaces.iter().take(4) {
                    let is_sel = self
                        .selected_interface_ip
                        .as_deref()
                        .unwrap_or_else(|| ws.map(|w| w.selected_interface.as_str()).unwrap_or(""))
                        == iface.ip;
                    iface_row = iface_row.push(
                        button(
                            text(format!("{} ({})", truncate_middle(&iface.name, 18), iface.ip))
                                .font(MONO_MEDIUM)
                                .size(10.5),
                        )
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(t, is_sel, 9.0))
                        .on_press(Message::SelectLanInterface(iface.ip.clone())),
                    );
                }
                config_col = config_col.push(
                    column![
                        text(if self.is_vi {
                            "Card mạng phát mã QR (tránh WSL / VPN ảo):"
                        } else {
                            "Network interface for QR URL (avoid WSL / VPN adapters):"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5)
                        .color(t.text_secondary),
                        iface_row,
                    ]
                    .spacing(6),
                );
            }
        } else {
            config_col = config_col.push(self.view_tunnel_status_panel(t));
        }

        // TTL selector & security toggles
        let ttl_labels = if self.is_vi {
            ["15 phút", "60 phút", "Không giới hạn"]
        } else {
            ["15 min", "60 min", "Unlimited"]
        };
        let mut ttl_row = row![
            text(if self.is_vi { "Tự đóng phiên:" } else { "Auto-Expire:" })
                .font(UI_MEDIUM)
                .size(11.5)
                .color(t.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (idx, lbl) in ttl_labels.iter().enumerate() {
            ttl_row = ttl_row.push(
                button(text(*lbl).font(MONO_MEDIUM).size(11.0))
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, self.web_ttl_index == idx, 9.0))
                    .on_press(Message::SetWebTtl(idx)),
            );
        }

        let options_row = row![
            button(
                text(if self.web_pin_required {
                    if self.is_vi { "✓ Khóa mã PIN 4 số" } else { "✓ Require 4-digit PIN" }
                } else if self.is_vi {
                    "○ Khóa mã PIN 4 số"
                } else {
                    "○ Require 4-digit PIN"
                })
                .font(UI_MEDIUM)
                .size(11.5),
            )
            .padding(Padding::from([7, 11]))
            .style(ghost_btn_style(t, self.web_pin_required, 9.0))
            .on_press(Message::ToggleWebPin),
            button(
                text(if self.web_allow_upload {
                    if self.is_vi { "✓ Cho phép tải lên" } else { "✓ Allow Uploads" }
                } else if self.is_vi {
                    "○ Cho phép tải lên"
                } else {
                    "○ Allow Uploads"
                })
                .font(UI_MEDIUM)
                .size(11.5),
            )
            .padding(Padding::from([7, 11]))
            .style(ghost_btn_style(t, self.web_allow_upload, 9.0))
            .on_press(Message::ToggleWebUpload),
            button(
                text(if self.web_burn_after_read {
                    if self.is_vi { "✓ Tự hủy sau 1 lượt tải" } else { "✓ Burn After Read" }
                } else if self.is_vi {
                    "○ Tự hủy sau 1 lượt tải"
                } else {
                    "○ Burn After Read"
                })
                .font(UI_MEDIUM)
                .size(11.5),
            )
            .padding(Padding::from([7, 11]))
            .style(ghost_btn_style(t, self.web_burn_after_read, 9.0))
            .on_press(Message::ToggleWebBurn),
        ]
        .spacing(8);

        let action_row: Element<'_, Message> = if is_active {
            row![
                button(
                    text(if self.web_busy {
                        if self.is_vi { "Đang cập nhật..." } else { "Syncing..." }
                    } else if self.is_vi {
                        "Đồng bộ tệp khay xếp (giữ nguyên QR)"
                    } else {
                        "Sync Staged Files (Keep QR)"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.0),
                )
                .padding(Padding::from([10, 18]))
                .style(tactile_white_cta_style(t))
                .on_press_maybe((!self.web_busy).then_some(Message::SyncWebShareFiles)),
                button(
                    text(if self.is_vi { "Áp dụng cài đặt mới" } else { "Restart Session" })
                        .font(UI_MEDIUM)
                        .size(12.0),
                )
                .padding(Padding::from([9, 12]))
                .style(ghost_btn_style(t, true, 10.0))
                .on_press_maybe((!self.web_busy).then_some(Message::StartWebShare)),
                button(
                    text(if self.is_vi { "Dừng cổng Web" } else { "Stop Portal" })
                        .font(UI_MEDIUM)
                        .size(12.0),
                )
                .padding(Padding::from([9, 12]))
                .style(ghost_btn_style(t, false, 10.0))
                .on_press_maybe((!self.web_busy).then_some(Message::StopWebShare)),
            ]
            .spacing(8)
            .into()
        } else {
            row![
                button(
                    text(if self.web_busy {
                        if self.is_vi { "Đang khởi tạo..." } else { "Starting..." }
                    } else if self.is_vi {
                        "Bật Cổng QR Web ngay"
                    } else {
                        "Start QR Web Portal"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.5),
                )
                .padding(Padding::from([10, 20]))
                .style(tactile_white_cta_style(t))
                .on_press_maybe((!self.web_busy).then_some(Message::StartWebShare)),
                text(if self.is_vi {
                    format!("Sẽ chia sẻ {} mục trong khay xếp.", self.staged.len())
                } else {
                    format!("Will share {} staged item(s).", self.staged.len())
                })
                .font(UI_REGULAR)
                .size(11.5)
                .color(t.text_muted),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        config_col = config_col.push(ttl_row).push(options_row).push(action_row);

        let config_card = container(config_col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false));

        // 2. Push Text to Connected Phone Browsers Card
        let push_text_card = container(
            column![
                section_heading(
                    t,
                    if self.is_vi {
                        "BẮN VĂN BẢN / LINK XUỐNG TRÌNH DUYỆT ĐIỆN THOẠI"
                    } else {
                        "PUSH TEXT / URL TO PHONE BROWSER (LIVE WEBSOCKET)"
                    },
                ),
                row![
                    text_input(
                        if self.is_vi {
                            "Nhập link hoặc ghi chú để đẩy tức thì sang điện thoại đang mở cổng QR..."
                        } else {
                            "Type a link or note to push live to connected phone browsers..."
                        },
                        &self.web_push_draft,
                    )
                    .on_input(Message::WebPushDraftChanged)
                    .on_submit(Message::PushWebText)
                    .padding(Padding::from([9, 12]))
                    .style(glass_input_style(t)),
                    button(
                        text(if self.is_vi { "Đẩy sang điện thoại" } else { "Push to Phone" })
                            .font(UI_SEMIBOLD)
                            .size(12.0),
                    )
                    .padding(Padding::from([9, 14]))
                    .style(primary_btn_style(t))
                    .on_press(Message::PushWebText),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, false));

        // 3. Right Column: Live QR Studio Pass + Live Session Counters & Shared File List
        let qr_panel = self.view_web_qr_studio_panel(t);

        let left_col = column![
            config_card,
            push_text_card,
            self.view_text_drops_card(t, false),
        ]
        .spacing(14)
        .width(Length::FillPortion(6));

        let right_col = column![qr_panel]
            .spacing(14)
            .width(Length::FillPortion(4));

        row![left_col, right_col].spacing(18).into()
    }

    fn view_tunnel_status_panel(&self, t: StudioTheme) -> Element<'_, Message> {
        let tp = &self.tunnel_progress;
        let mut col = column![
            row![
                text("CLOUDFLARE QUICK TUNNEL · PINNED SHA-256")
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(t.accent_text),
                Space::new().width(Length::Fill),
                text(if self.tunnel_binary_installed {
                    if self.is_vi { "cloudflared: Sẵn sàng" } else { "cloudflared: Installed" }
                } else if self.is_vi {
                    "Tự tải (~38 MB) khi bật 4G/5G"
                } else {
                    "Auto-download (~38 MB) on start"
                })
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(if self.tunnel_binary_installed {
                    t.ok_text
                } else {
                    t.text_muted
                }),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        match tp.status.as_str() {
            "downloading_binary" => {
                let pct = tp.percent.unwrap_or(0.0);
                col = col
                    .push(
                        text(if self.is_vi {
                            format!(
                                "Đang tải & xác minh SHA-256 cloudflared ({} / {})...",
                                format_bytes(tp.downloaded_bytes),
                                tp.total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "?".to_string())
                            )
                        } else {
                            format!(
                                "Downloading & verifying cloudflared SHA-256 ({} / {})...",
                                format_bytes(tp.downloaded_bytes),
                                tp.total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "?".to_string())
                            )
                        })
                        .font(UI_MEDIUM)
                        .size(11.5)
                        .color(t.accent_text),
                    )
                    .push(
                        progress_bar(0.0..=100.0, pct)
                            .girth(Length::Fixed(6.0))
                            .style(glass_progress_style(t)),
                    );
            }
            "starting" => {
                col = col.push(
                    text(if self.is_vi {
                        "Đang thiết lập đường hầm HTTPS an toàn tới Cloudflare..."
                    } else {
                        "Establishing encrypted HTTPS Quick Tunnel..."
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.warn_text),
                );
            }
            "connected" => {
                if let Some(url) = &tp.public_url {
                    col = col.push(
                        text(format!("HTTPS Ready: {url}"))
                            .font(MONO_MEDIUM)
                            .size(11.0)
                            .color(t.ok_text),
                    );
                }
            }
            "error" => {
                if let Some(err) = &tp.error {
                    col = col.push(
                        text(err)
                            .font(UI_REGULAR)
                            .size(11.5)
                            .color(t.danger_text),
                    );
                }
            }
            _ => {
                col = col.push(
                    text(if self.is_vi {
                        "Bật chế độ 4G/5G sẽ tạo tên miền *.trycloudflare.com HTTPS để điện thoại không chung Wi-Fi vẫn tải/gửi được."
                    } else {
                        "4G/5G mode opens a temporary *.trycloudflare.com HTTPS endpoint so phones outside your LAN can connect securely."
                    })
                    .font(UI_REGULAR)
                    .size(11.5)
                    .color(t.text_secondary),
                );
            }
        }

        container(col)
            .width(Length::Fill)
            .padding(12)
            .style(inset_box_style(t))
            .into()
    }

    fn view_web_qr_studio_panel(&self, t: StudioTheme) -> Element<'_, Message> {
        let ws = self.webshare.as_ref();
        let is_active = ws.is_some_and(|w| w.active);

        let mut col = column![
            row![
                text("WEB PORTAL STUDIO")
                    .font(MONO_BOLD)
                    .size(10.5)
                    .color(t.accent_text),
                Space::new().width(Length::Fill),
                container(
                    text(if is_active {
                        if self.is_vi { "ĐANG MỞ" } else { "ONLINE" }
                    } else if self.is_vi {
                        "TẮT"
                    } else {
                        "OFFLINE"
                    })
                    .font(MONO_BOLD)
                    .size(9.5)
                    .color(if is_active { t.ok_text } else { t.text_muted }),
                )
                .padding(Padding::from([3, 8]))
                .style(if is_active {
                    badge_pill_style(t.ok_bg, t.ok, t.ok_text)
                } else {
                    badge_pill_style(t.surface_inset, t.border_hairline, t.text_muted)
                }),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(12);

        if let Some(info) = ws.filter(|w| w.active) {
            if let Some(handle) = &self.webshare_qr_handle {
                col = col.push(
                    container(
                        container(
                            svg(handle.clone())
                                .width(Length::Fixed(216.0))
                                .height(Length::Fixed(216.0)),
                        )
                        .padding(14)
                        .style(|_| container::Style {
                            background: Some(iced::Background::Color(Color::WHITE)),
                            border: Border {
                                radius: 18.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                );
            }

            let mut badges = row![
                container(
                    text(if info.mode == "wan" {
                        "4G/5G HTTPS"
                    } else {
                        "WI-FI LAN"
                    })
                    .font(MONO_BOLD)
                    .size(10.5)
                    .color(t.accent_text),
                )
                .padding(Padding::from([4, 10]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                )),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if let Some(pin) = &info.pin_code {
                badges = badges.push(
                    container(
                        text(format!("PIN {pin}"))
                            .font(MONO_BOLD)
                            .size(11.0)
                            .color(t.warn_text),
                    )
                    .padding(Padding::from([4, 10]))
                    .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
                );
            }

            if let Some(exp) = info.expires_at_ms {
                badges = badges.push(
                    container(
                        text(format!("TTL {}", format_countdown_ms(exp - self.now_ms)))
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.warn_text),
                    )
                    .padding(Padding::from([4, 10]))
                    .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
                );
            }

            col = col
                .push(container(badges).width(Length::Fill).center_x(Length::Fill))
                .push(
                    container(
                        row![
                            text(truncate_middle(&info.active_url, 38))
                                .font(MONO_MEDIUM)
                                .size(11.0)
                                .color(t.text_primary)
                                .width(Length::Fill),
                            button(
                                text(if self.is_vi { "Chép" } else { "Copy" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.0),
                            )
                            .padding(Padding::from([5, 10]))
                            .style(ghost_btn_style(t, true, 8.0))
                            .on_press(Message::CopyWebUrl),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 10]))
                    .style(inset_box_style(t)),
                )
                .push({
                    let mini_metric = |val: String, lbl: &'static str| {
                        container(
                            column![
                                text(val).font(MONO_BOLD).size(16.0).color(t.accent_text),
                                text(lbl).font(UI_MEDIUM).size(10.5).color(t.text_secondary),
                            ]
                            .spacing(2),
                        )
                        .width(Length::Fill)
                        .padding(Padding::from([9, 10]))
                        .style(inset_box_style(t))
                    };
                    row![
                        mini_metric(
                            info.shared_files.len().to_string(),
                            if self.is_vi { "Tệp chia sẻ" } else { "Shared" },
                        ),
                        mini_metric(
                            info.download_count.to_string(),
                            if self.is_vi { "Lượt tải" } else { "Downloads" },
                        ),
                        mini_metric(
                            info.upload_count.to_string(),
                            if self.is_vi { "Đã nhận lên" } else { "Uploads" },
                        ),
                    ]
                    .spacing(8)
                });

            if !info.shared_files.is_empty() {
                let mut files_col = column![
                    text(if self.is_vi {
                        "Tệp đang hiển thị trên điện thoại:"
                    } else {
                        "Files currently live on portal:"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5)
                    .color(t.text_secondary),
                ]
                .spacing(5);

                for f in info.shared_files.iter().take(8) {
                    files_col = files_col.push(
                        row![
                            text(truncate_middle(&f.name, 28))
                                .font(UI_REGULAR)
                                .size(11.5)
                                .color(t.text_primary)
                                .width(Length::Fill),
                            text(format_bytes(f.size_bytes))
                                .font(MONO_MEDIUM)
                                .size(10.5)
                                .color(t.text_muted),
                        ]
                        .align_y(Alignment::Center),
                    );
                }
                if info.shared_files.len() > 8 {
                    files_col = files_col.push(
                        text(format!("+{} ...", info.shared_files.len() - 8))
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted),
                    );
                }

                col = col.push(
                    container(files_col)
                        .width(Length::Fill)
                        .padding(10)
                        .style(inset_box_style(t)),
                );
            }
        } else {
            col = col.push(
                container(
                    column![
                        text(if self.is_vi {
                            "Cổng QR đang tạm tắt"
                        } else {
                            "QR Web Portal is Offline"
                        })
                        .font(DISPLAY_BOLD)
                        .size(16.0)
                        .color(t.text_primary),
                        text(if self.is_vi {
                            "Bấm 'Bật Cổng QR Web ngay' để phát mã QR tải/nhận tệp 2 chiều qua trình duyệt."
                        } else {
                            "Click 'Start QR Web Portal' to generate a QR pass for instant 2-way browser transfers."
                        })
                        .font(UI_REGULAR)
                        .size(12.0)
                        .color(t.text_secondary),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(24)
                .center_x(Length::Fill)
                .style(inset_box_style(t)),
            );
        }

        let _ = DISPLAY_SEMIBOLD;
        container(col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, true))
            .into()
    }
}
