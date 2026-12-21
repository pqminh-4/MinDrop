pub mod modals;
pub mod radar;
pub mod settings;
pub mod transfers;
pub mod trusted;
pub mod web_portal;

use iced::widget::{button, column, container, row, scrollable, slider, stack, text, Space};
use iced::{window, Alignment, Element, Length, Padding};
use minstudio_ui::chrome::{crafted_by_badge, spatial_header, TitlebarProps};
use minstudio_ui::dock::{
    bottom_action_dock, left_floating_dock, spatial_shell, DockItem, SpatialShellProps,
};
use minstudio_ui::fonts::{MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_scrollable_style, glass_slider_style,
    tactile_slab_style, tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::{BackdropBlurMode, GlassSettings};

use crate::app::state::{Message, MinDropApp, NavTab};

impl MinDropApp {
    pub fn view_main(&self, id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let header = spatial_header(TitlebarProps {
            theme: t,
            subtitle: if self.is_vi {
                "Truyền Tệp P2P QUIC Không Giới Hạn · Warp Sky-Teal · Pha lê Xúc giác"
            } else {
                "Unlimited P2P QUIC Drop & Edge Glass Shelf · Warp Sky-Teal"
            },
            version: concat!("v", env!("CARGO_PKG_VERSION")),
            is_vi: self.is_vi,
            on_toggle_mode: None,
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

        let transfers_sub = if active_count > 0 {
            if self.is_vi { "Đang truyền" } else { "Active Sync" }
        } else if self.is_vi {
            "Lịch sử & Tốc độ"
        } else {
            "History & Speed"
        };

        let peers_sub = if !self.peers.is_empty() {
            if self.is_vi { "LAN đang mở" } else { "Peers Online" }
        } else if self.is_vi {
            "Quét thiết bị"
        } else {
            "Scanning LAN"
        };

        let web_sub = if self.webshare.as_ref().is_some_and(|w| w.active) {
            if self.is_vi { "QR đang bật" } else { "QR Live" }
        } else if self.is_vi {
            "Chia sẻ trình duyệt"
        } else {
            "Browser Share"
        };

        let trusted_sub = if self.is_vi {
            "Thiết bị tin cậy"
        } else {
            "Trusted Devices"
        };

        let dock_items = vec![
            DockItem {
                label: if self.is_vi { "Radar P2P" } else { "P2P Radar" },
                sublabel: Some(peers_sub),
                monogram: "RD",
                accent: t.accent_from,
                active: self.active_tab == NavTab::DropRadar,
                on_press: Message::SelectTab(NavTab::DropRadar),
            },
            DockItem {
                label: if self.is_vi { "Luồng truyền" } else { "Transfers" },
                sublabel: Some(transfers_sub),
                monogram: "TX",
                accent: t.accent_to,
                active: self.active_tab == NavTab::Transfers,
                on_press: Message::SelectTab(NavTab::Transfers),
            },
            DockItem {
                label: if self.is_vi { "Cổng QR Web" } else { "Web Portal" },
                sublabel: Some(web_sub),
                monogram: "QR",
                accent: t.accent_lobe3,
                active: self.active_tab == NavTab::WebPortal,
                on_press: Message::SelectTab(NavTab::WebPortal),
            },
            DockItem {
                label: if self.is_vi { "Tin cậy" } else { "Trusted" },
                sublabel: Some(trusted_sub),
                monogram: "TR",
                accent: t.ok,
                active: self.active_tab == NavTab::Trusted,
                on_press: Message::SelectTab(NavTab::Trusted),
            },
            DockItem {
                label: if self.is_vi { "Cài đặt" } else { "Settings" },
                sublabel: Some(if self.is_vi { "Kính & Hệ thống" } else { "Glass & System" }),
                monogram: "ST",
                accent: t.accent_text,
                active: self.active_tab == NavTab::Settings,
                on_press: Message::SelectTab(NavTab::Settings),
            },
        ];

        let left_dock = left_floating_dock(
            t,
            self.dock,
            dock_items,
            self.is_vi,
            Message::DockHover(true),
            Message::DockHover(false),
            Message::ToggleDockPin,
        );

        let page_content: Element<'_, Message> = match self.active_tab {
            NavTab::DropRadar => self.view_drop_radar(id, t),
            NavTab::Transfers => self.view_transfers(t),
            NavTab::WebPortal => self.view_web_portal(t),
            NavTab::Trusted => self.view_trusted(t),
            NavTab::Settings => self.view_settings(t),
        };

        let mut body_col = column![].spacing(16).width(Length::Fill);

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
                .padding(Padding::from([6, 14]))
                .style(tactile_white_cta_style(t))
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
                .padding(Padding::from([6, 14]))
                .style(tactile_white_cta_style(t))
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

        let bottom_row = row![
            crafted_by_badge(t, self.is_vi),
            text(if self.settings.lan_only { "LAN" } else { "QUIC" })
                .font(MONO_BOLD)
                .size(10.0)
                .color(t.accent_text),
            text(peers_label)
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(t.text_secondary),
            button(
                text(if self.shelf_id.is_some() {
                    if self.is_vi { "Ẩn Khay" } else { "Hide Shelf" }
                } else if self.is_vi {
                    "Khay Kính"
                } else {
                    "Edge Shelf"
                })
                .font(UI_SEMIBOLD)
                .size(10.5),
            )
            .padding(Padding::from([4, 9]))
            .style(ghost_btn_style(t, self.shelf_id.is_some(), 999.0))
            .on_press(Message::ToggleEdgeShelf),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // ThemeMode & Glass Clarity controls live exclusively inside Settings tab
        let bottom_dock = bottom_action_dock(t, bottom_row);

        let main_content = scrollable(
            container(body_col)
                .padding(Padding::from([10, 8]))
                .width(Length::Fill),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t))
        .into();

        let shell = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.started_at.elapsed().as_secs_f32(),
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content,
            bottom_dock: Some(bottom_dock),
            modal_overlay: None,
        });

        let mut layers: Vec<Element<'_, Message>> = vec![shell];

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

    #[allow(dead_code)]
    fn view_glass_settings_popover(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_clear = matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass);
        let presets = [
            (
                GlassSettings::clear(),
                if self.is_vi { "Siêu trong" } else { "Ultra Clear" },
            ),
            (
                GlassSettings::balanced(),
                if self.is_vi { "Cân bằng" } else { "Balanced" },
            ),
            (
                GlassSettings::frosted(),
                if self.is_vi { "Mờ sâu" } else { "Deep Frosted" },
            ),
        ];
        let mut preset_row = row![].spacing(6).align_y(Alignment::Center);
        for (preset, label) in presets {
            let active = self.glass.blur_mode == preset.blur_mode
                && (self.glass.backdrop_frost - preset.backdrop_frost).abs() < 0.03;
            preset_row = preset_row.push(
                button(text(label).font(UI_SEMIBOLD).size(11.0))
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(t, active, 10.0))
                    .on_press(Message::ApplyGlassSettings(preset)),
            );
        }

        let card = container(
            column![
                row![
                    text(if self.is_vi {
                        "Chỉnh kính VisionOS"
                    } else {
                        "VisionOS Glass Settings"
                    })
                    .font(UI_SEMIBOLD)
                    .size(13.0)
                    .color(t.text_primary),
                    Space::new().width(Length::Fill),
                    container(
                        text(self.backdrop_status.label())
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                    button(text("✕").size(10.5))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::ToggleGlassPanel),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                preset_row,
                row![
                    text(if self.is_vi {
                        "Độ mờ nền xuyên thấu"
                    } else {
                        "Backdrop Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.accent_text),
                ],
                slider(
                    0.0_f32..=1.0_f32,
                    self.glass.backdrop_frost,
                    Message::SetBackdropFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    text(if self.is_vi {
                        "Độ mờ menu mở rộng"
                    } else {
                        "Expanded Menu Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.ok_text),
                ],
                slider(
                    0.65_f32..=0.98_f32,
                    self.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    button(text("Win11 Acrylic").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, !is_clear, 10.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::Win11Acrylic)),
                    button(text("ClearGlass (0-Blur)").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, is_clear, 10.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::ClearGlass)),
                ]
                .spacing(8),
            ]
            .spacing(9),
        )
        .width(Length::Fixed(340.0))
        .padding(18)
        .style(tactile_slab_style(t, true));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 16.0,
                bottom: 72.0,
                left: 16.0,
            })
            .into()
    }
}
