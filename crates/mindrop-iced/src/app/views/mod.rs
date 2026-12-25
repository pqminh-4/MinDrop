pub mod modals;
pub mod radar;
pub mod settings;
pub mod transfers;
pub mod trusted;
pub mod web_portal;

use iced::widget::{button, column, container, row, scrollable, stack, text, Space};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Padding};
use mindrop_kit::chrome::{crafted_by_badge, unified_titlebar, TitlebarProps};
use mindrop_kit::fonts::{MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use mindrop_kit::shaders::aurora_backdrop;
use mindrop_kit::theme::{
    badge_pill_style, ghost_btn_style, glass_ornament_style, glass_scrollable_style, hex,
    nav_pill_btn_style, primary_btn_style, rail_style, window_shell_style, StudioTheme,
};
use mindrop_kit::widgets::h_divider;

use crate::app::state::{Message, MinDropApp, NavTab};

impl MinDropApp {
    pub fn view_main(&self, id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let titlebar = unified_titlebar(TitlebarProps {
            theme: t,
            subtitle: if self.is_vi {
                "Truyền Tệp P2P QUIC Không Giới Hạn & Cổng QR"
            } else {
                "Unlimited P2P QUIC Drop & QR Web Portal"
            },
            version: concat!("v", env!("CARGO_PKG_VERSION")),
            is_vi: self.is_vi,
            on_toggle_mode: Message::CycleThemeMode,
            on_toggle_lang: Message::ToggleLanguage,
            on_open_palette: None,
            on_minimize: Some(Message::MinimizeWindow(id)),
            on_maximize: Some(Message::ToggleMaximize(id)),
            on_close: Some(Message::CloseWindow(id)),
            on_drag: Some(Message::DragWindow(id)),
        });

        let active_count = self
            .active_transfers
            .values()
            .filter(|tr| matches!(tr.status.as_str(), "active" | "pending" | "paused"))
            .count();

        let is_light = t.palette.mode.is_light();
        let nav_items: [(NavTab, String, Color); 5] = [
            (
                NavTab::DropRadar,
                if self.is_vi { "Radar P2P" } else { "P2P Radar" }.to_string(),
                if is_light { hex(0x0F7E96) } else { hex(0x2DB6C8) },
            ),
            (
                NavTab::Transfers,
                if active_count > 0 {
                    format!(
                        "{} ({active_count})",
                        if self.is_vi { "Luồng truyền" } else { "Transfers" }
                    )
                } else if self.is_vi {
                    "Luồng truyền".to_string()
                } else {
                    "Transfers".to_string()
                },
                if is_light { hex(0x2D6CC7) } else { hex(0x5C9BE8) },
            ),
            (
                NavTab::WebPortal,
                if self.is_vi { "Cổng QR Web" } else { "Web Portal" }.to_string(),
                if is_light { hex(0x158A60) } else { hex(0x34B88A) },
            ),
            (
                NavTab::Trusted,
                if self.is_vi { "Tin cậy" } else { "Trusted" }.to_string(),
                if is_light { hex(0xB87314) } else { hex(0xE0A33A) },
            ),
            (
                NavTab::Settings,
                if self.is_vi { "Cài đặt" } else { "Settings" }.to_string(),
                if is_light { hex(0x5B6D7B) } else { hex(0x8EA0AE) },
            ),
        ];

        let mut rail_col = column![].spacing(6).padding(Padding::from([14, 10]));
        for (tab, label, dot_color) in nav_items {
            let is_active = self.active_tab == tab;
            let dot = container(Space::new().width(7).height(7)).style(move |_| container::Style {
                background: Some(Background::Color(if is_active {
                    dot_color
                } else {
                    Color {
                        a: 0.72,
                        ..dot_color
                    }
                })),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
            rail_col = rail_col.push(
                button(
                    row![dot, text(label).font(UI_SEMIBOLD).size(12.5)]
                        .spacing(9)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 12]))
                .style(nav_pill_btn_style(t, is_active))
                .on_press(Message::SelectTab(tab)),
            );
        }

        rail_col = rail_col
            .push(Space::new().height(Length::Fill))
            .push(h_divider(t))
            .push(
                button(
                    text(if self.shelf_id.is_some() {
                        if self.is_vi {
                            "Ẩn Khay Kính Nổi"
                        } else {
                            "Hide Edge Shelf"
                        }
                    } else if self.is_vi {
                        "Mở Khay Kính Nổi"
                    } else {
                        "Show Edge Shelf"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .width(Length::Fill)
                .padding(Padding::from([9, 10]))
                .style(ghost_btn_style(t, self.shelf_id.is_some(), 12.0))
                .on_press(Message::ToggleEdgeShelf),
            )
            .push(
                text("Alt + Shift + D")
                    .font(MONO_MEDIUM)
                    .size(10.0)
                    .color(t.text_muted),
            );

        let left_rail = container(rail_col)
            .width(Length::Fixed(188.0))
            .height(Length::Fill)
            .style(rail_style(t));

        let page_content: Element<'_, Message> = match self.active_tab {
            NavTab::DropRadar => self.view_drop_radar(id, t),
            NavTab::Transfers => self.view_transfers(t),
            NavTab::WebPortal => self.view_web_portal(t),
            NavTab::Trusted => self.view_trusted(t),
            NavTab::Settings => self.view_settings(t),
        };

        let mut body_col = column![].spacing(12).width(Length::Fill);

        if let Some(err) = &self.boot_error {
            body_col = body_col.push(
                container(
                    row![
                        text(if self.is_vi {
                            format!("Lỗi khởi tạo lõi MinDrop: {err}")
                        } else {
                            format!("MinDrop engine boot error: {err}")
                        })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.danger_text)
                        .width(Length::Fill),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 14]))
                .style(badge_pill_style(t.danger_bg, t.danger, t.danger_text)),
            );
        }

        if let Some(upd) = self
            .update_check
            .as_ref()
            .filter(|u| u.update_available && !self.update_banner_dismissed)
        {
            let ready_to_install = self.update_progress.status == "ready";
            let downloading = matches!(
                self.update_progress.status.as_str(),
                "downloading" | "verifying"
            );
            let action_btn: Element<'_, Message> = if ready_to_install {
                button(
                    text(if self.is_vi {
                        "Cài đặt bản mới ngay"
                    } else {
                        "Install Update Now"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([6, 12]))
                .style(primary_btn_style(t))
                .on_press(Message::ApplyDownloadedUpdate)
                .into()
            } else if downloading {
                text(format!(
                    "{} ({:.0}%)",
                    if self.is_vi { "Đang tải..." } else { "Downloading..." },
                    self.update_progress.percent.unwrap_or(0.0)
                ))
                .font(MONO_BOLD)
                .size(11.0)
                .color(t.accent_text)
                .into()
            } else {
                button(
                    text(if self.is_vi {
                        "Tải & Cập nhật"
                    } else {
                        "Download & Update"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([6, 12]))
                .style(primary_btn_style(t))
                .on_press(Message::StartDownloadUpdate)
                .into()
            };

            body_col = body_col.push(
                container(
                    row![
                        text(if self.is_vi {
                            format!(
                                "Có phiên bản mới MinDrop v{} (hiện tại v{})",
                                upd.latest_version, upd.current_version
                            )
                        } else {
                            format!(
                                "MinDrop v{} is available (current v{})",
                                upd.latest_version, upd.current_version
                            )
                        })
                        .font(UI_SEMIBOLD)
                        .size(12.0)
                        .color(t.accent_text)
                        .width(Length::Fill),
                        action_btn,
                        button(
                            text(if self.is_vi { "Chi tiết" } else { "Details" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([5, 10]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::SelectTab(NavTab::Settings)),
                        button(text("✕").size(10.5))
                            .padding(Padding::from([4, 8]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::DismissUpdateBanner),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([9, 14]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                )),
            );
        }

        body_col = body_col.push(page_content);

        let peers_label = if self.is_vi {
            format!("{} thiết bị", self.peers.len())
        } else {
            format!("{} peers", self.peers.len())
        };

        let footer_ornament = row![
            crafted_by_badge(t, self.is_vi),
            Space::new().width(Length::Fill),
            container(
                row![
                    text(if self.settings.lan_only {
                        "LAN ONLY"
                    } else {
                        "IROH QUIC + RELAY"
                    })
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text),
                    text("·").color(t.text_muted),
                    text(peers_label)
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_secondary),
                    text("·").color(t.text_muted),
                    text(if self.is_vi {
                        "Khay hệ thống sẵn sàng"
                    } else {
                        "Tray Active"
                    })
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.ok_text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([6, 14]))
            .style(glass_ornament_style(t)),
        ]
        .align_y(Alignment::Center)
        .padding(Padding::from([0, 20]));

        let right_pane = column![
            scrollable(
                container(body_col)
                    .padding(Padding::from([18, 22]))
                    .width(Length::Fill)
            )
            .height(Length::Fill)
            .style(glass_scrollable_style(t)),
            container(footer_ornament).padding(Padding::from([8, 0])),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let shell = container(
            column![
                titlebar,
                row![left_rail, right_pane].height(Length::Fill),
            ]
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(window_shell_style(t));

        let mut layers: Vec<Element<'_, Message>> = vec![aurora_backdrop(t), shell.into()];

        if let Some((msg, is_err)) = &self.toast {
            let (bg, border_c, fg) = if *is_err {
                (t.danger_bg, t.danger, t.danger_text)
            } else {
                (t.ok_bg, t.ok, t.ok_text)
            };
            let toast_banner = container(
                container(
                    row![
                        text(msg).font(UI_MEDIUM).size(12.5).color(fg),
                        button(text("✕").size(11.0).color(fg))
                            .padding(Padding::from([2, 6]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::DismissToast),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([9, 14]))
                .style(badge_pill_style(bg, border_c, fg)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .padding(Padding::from([64, 24]));
            layers.push(toast_banner.into());
        }

        if self.show_ticket_qr_modal {
            layers.push(self.view_ticket_qr_modal(t));
        }

        if let Some(offer) = &self.pending_offer {
            layers.push(self.view_incoming_offer_modal(offer, t));
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
