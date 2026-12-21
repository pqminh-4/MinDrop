use iced::widget::{button, column, container, progress_bar, row, slider, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_progress_style, glass_slider_style,
    inset_box_style, tactile_slab_style, tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::widgets::section_heading;
use minstudio_ui::{BackdropBlurMode, GlassSettings, LayoutPreset, ThemeMode};

use crate::app::format::{format_bytes, truncate_middle};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_settings(&self, t: StudioTheme) -> Element<'_, Message> {
        // 1. General & Appearance Card
        let general_card = container(
            column![
                section_heading(
                    t,
                    if self.is_vi {
                        "THIẾT BỊ, THƯ MỤC LƯU & GIAO DIỆN"
                    } else {
                        "DEVICE IDENTITY, DOWNLOADS & APPEARANCE"
                    },
                ),
                row![
                    text(if self.is_vi { "Tên thiết bị:" } else { "Device Name:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    text_input(
                        if self.is_vi { "Tên hiển thị trên LAN..." } else { "LAN display name..." },
                        &self.device_name_draft,
                    )
                    .on_input(Message::DeviceNameChanged)
                    .padding(Padding::from([8, 12]))
                    .style(glass_input_style(t)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Thư mục nhận tệp:" } else { "Download Folder:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    container(
                        text(truncate_middle(&self.settings.download_dir, 56))
                            .font(MONO_MEDIUM)
                            .size(11.0)
                            .color(t.text_primary),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 12]))
                    .style(inset_box_style(t)),
                    button(
                        text(if self.is_vi { "Chọn thư mục" } else { "Browse" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    )
                    .padding(Padding::from([8, 14]))
                    .style(ghost_btn_style(t, true, 10.0))
                    .on_press(Message::PickDownloadDir),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Kiến trúc UI:" } else { "Layout Preset:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    container(
                        text(if self.is_vi {
                            format!(
                                "Option 4 · {} (MinDesign v3.2)",
                                LayoutPreset::TactileAurora.label_vi()
                            )
                        } else {
                            format!(
                                "Option 4 · {} (MinDesign v3.2)",
                                LayoutPreset::TactileAurora.label_en()
                            )
                        })
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(t.accent_text),
                    )
                    .padding(Padding::from([5, 12]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                    )),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Giao diện:" } else { "Theme Mode:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    button(text("Vision Glass").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(
                            t,
                            self.theme_mode == ThemeMode::VisionGlass,
                            9.0,
                        ))
                        .on_press(Message::SetThemeMode(ThemeMode::VisionGlass)),
                    button(text("Vision Mist").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(
                            t,
                            self.theme_mode == ThemeMode::VisionGlassLight,
                            9.0,
                        ))
                        .on_press(Message::SetThemeMode(ThemeMode::VisionGlassLight)),
                    button(text("Obsidian").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(
                            t,
                            self.theme_mode == ThemeMode::ObsidianAurora,
                            9.0,
                        ))
                        .on_press(Message::SetThemeMode(ThemeMode::ObsidianAurora)),
                    button(text("Pearl").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(
                            t,
                            self.theme_mode == ThemeMode::LuminousPearl,
                            9.0,
                        ))
                        .on_press(Message::SetThemeMode(ThemeMode::LuminousPearl)),
                    button(text("Lite").font(UI_MEDIUM).size(11.0))
                        .padding(Padding::from([6, 10]))
                        .style(ghost_btn_style(
                            t,
                            self.theme_mode == ThemeMode::OpticalLite,
                            9.0,
                        ))
                        .on_press(Message::SetThemeMode(ThemeMode::OpticalLite)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Kính mờ:" } else { "Glass Preset:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    button(
                        text(if self.is_vi { "Siêu trong" } else { "Ultra Clear" })
                            .font(UI_MEDIUM)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(
                        t,
                        matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass),
                        9.0,
                    ))
                    .on_press(Message::ApplyGlassSettings(GlassSettings::clear())),
                    button(
                        text(if self.is_vi { "Cân bằng" } else { "Balanced" })
                            .font(UI_MEDIUM)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(
                        t,
                        matches!(self.glass.blur_mode, BackdropBlurMode::Win11Acrylic)
                            && (self.glass.backdrop_frost - 0.24).abs() < 0.05,
                        9.0,
                    ))
                    .on_press(Message::ApplyGlassSettings(GlassSettings::balanced())),
                    button(
                        text(if self.is_vi { "Mờ sâu" } else { "Deep Frosted" })
                            .font(UI_MEDIUM)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(
                        t,
                        matches!(self.glass.blur_mode, BackdropBlurMode::Win11Acrylic)
                            && self.glass.backdrop_frost > 0.55,
                        9.0,
                    ))
                    .on_press(Message::ApplyGlassSettings(GlassSettings::frosted())),
                    Space::new().width(Length::Fill),
                    button(
                        text(if matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass) {
                            "ClearGlass (0-Blur)"
                        } else {
                            "Win11 Acrylic"
                        })
                        .font(MONO_MEDIUM)
                        .size(10.5),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, true, 9.0))
                    .on_press(Message::SetBackdropBlurMode(self.glass.blur_mode.toggle())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Độ mờ nền:" } else { "Backdrop Frost:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    slider(
                        0.0_f32..=1.0_f32,
                        self.glass.backdrop_frost,
                        Message::SetBackdropFrost,
                    )
                    .step(0.01_f32)
                    .width(Length::Fill)
                    .style(glass_slider_style(t)),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.accent_text)
                        .width(Length::Fixed(44.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Mờ menu rộng:" } else { "Expanded Menu:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    slider(
                        0.65_f32..=0.98_f32,
                        self.glass.menu_expanded_frost,
                        Message::SetMenuExpandedFrost,
                    )
                    .step(0.01_f32)
                    .width(Length::Fill)
                    .style(glass_slider_style(t)),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.ok_text)
                    .width(Length::Fixed(44.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi { "Ngôn ngữ:" } else { "Language:" })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.text_secondary)
                        .width(Length::Fixed(140.0)),
                    button(text("Tiếng Việt").font(UI_MEDIUM).size(11.5))
                        .padding(Padding::from([7, 12]))
                        .style(ghost_btn_style(t, self.is_vi, 9.0))
                        .on_press(Message::SetLanguage(true)),
                    button(text("English").font(UI_MEDIUM).size(11.5))
                        .padding(Padding::from([7, 12]))
                        .style(ghost_btn_style(t, !self.is_vi, 9.0))
                        .on_press(Message::SetLanguage(false)),
                    Space::new().width(Length::Fill),
                    button(
                        text(if self.startup_enabled {
                            if self.is_vi {
                                "✓ Khởi động cùng Windows"
                            } else {
                                "✓ Launch with Windows"
                            }
                        } else if self.is_vi {
                            "○ Khởi động cùng Windows"
                        } else {
                            "○ Launch with Windows"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, self.startup_enabled, 9.0))
                    .on_press(Message::ToggleStartupWithWindows),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, true));

        // 2. Floating Edge Glass Shelf Settings Slab
        let shelf_card = container(
            column![
                section_heading(
                    t,
                    if self.is_vi {
                        "KHAY KÍNH NỔI CẠNH MÀN HÌNH (EDGE GLASS SHELF)"
                    } else {
                        "FLOATING EDGE GLASS SHELF"
                    },
                ),
                row![
                    button(
                        text(if self.settings.shelf_enabled {
                            if self.is_vi { "✓ Bật Khay Kính nổi" } else { "✓ Edge Shelf Enabled" }
                        } else if self.is_vi {
                            "○ Bật Khay Kính nổi"
                        } else {
                            "○ Edge Shelf Enabled"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, self.settings.shelf_enabled, 9.0))
                    .on_press(Message::ToggleShelfEnabled),
                    button(
                        text(if self.settings.shelf_auto_wake {
                            if self.is_vi {
                                "✓ Tự mở khi kéo tệp ra cạnh"
                            } else {
                                "✓ Auto-Wake on Drag to Edge"
                            }
                        } else if self.is_vi {
                            "○ Tự mở khi kéo tệp ra cạnh"
                        } else {
                            "○ Auto-Wake on Drag to Edge"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, self.settings.shelf_auto_wake, 9.0))
                    .on_press(Message::ToggleShelfAutoWake),
                    Space::new().width(Length::Fill),
                    text(if self.is_vi { "Vị trí:" } else { "Dock Side:" })
                        .font(UI_MEDIUM)
                        .size(11.5)
                        .color(t.text_secondary),
                    button(text(if self.is_vi { "Cạnh trái" } else { "Left" }).font(UI_MEDIUM).size(11.5))
                        .padding(Padding::from([7, 11]))
                        .style(ghost_btn_style(t, self.settings.shelf_side == "left", 9.0))
                        .on_press(Message::SetShelfSide("left".into())),
                    button(text(if self.is_vi { "Cạnh phải" } else { "Right" }).font(UI_MEDIUM).size(11.5))
                        .padding(Padding::from([7, 11]))
                        .style(ghost_btn_style(t, self.settings.shelf_side != "left", 9.0))
                        .on_press(Message::SetShelfSide("right".into())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, false));

        // 3. Network, Security & QUIC Engine Performance Slab
        let mut streams_row = row![
            text(if self.is_vi {
                "Số luồng song song QUIC:"
            } else {
                "Parallel QUIC Streams:"
            })
            .font(UI_MEDIUM)
            .size(12.0)
            .color(t.text_secondary)
            .width(Length::Fixed(170.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for n in 1u8..=4u8 {
            streams_row = streams_row.push(
                button(text(format!("{n}x")).font(MONO_BOLD).size(11.5))
                    .padding(Padding::from([6, 12]))
                    .style(ghost_btn_style(t, self.settings.parallel_streams == n, 9.0))
                    .on_press(Message::SetParallelStreams(n)),
            );
        }

        let network_card = container(
            column![
                section_heading(
                    t,
                    if self.is_vi {
                        "MẠNG, BẢO MẬT & HIỆU NĂNG LÕI QUIC"
                    } else {
                        "NETWORK, PRIVACY & QUIC ENGINE TUNING"
                    },
                ),
                row![
                    button(
                        text(if self.settings.lan_only {
                            if self.is_vi {
                                "✓ Chỉ LAN (Tắt Relay & Update)"
                            } else {
                                "✓ Strict LAN-Only Mode"
                            }
                        } else if self.is_vi {
                            "○ Chỉ LAN (Tắt Relay & Update)"
                        } else {
                            "○ Strict LAN-Only Mode"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, self.settings.lan_only, 9.0))
                    .on_press(Message::ToggleLanOnly),
                    button(
                        text(if self.settings.auto_accept_trusted {
                            if self.is_vi {
                                "✓ Tự nhận tệp máy tin cậy"
                            } else {
                                "✓ Auto-Accept Trusted Files"
                            }
                        } else if self.is_vi {
                            "○ Tự nhận tệp máy tin cậy"
                        } else {
                            "○ Auto-Accept Trusted Files"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(t, self.settings.auto_accept_trusted, 9.0))
                    .on_press(Message::ToggleAutoAccept),
                    button(
                        text(if self.settings.auto_copy_trusted_clipboard {
                            if self.is_vi {
                                "✓ Tự chép clipboard tin cậy"
                            } else {
                                "✓ Auto-Copy Trusted Text"
                            }
                        } else if self.is_vi {
                            "○ Tự chép clipboard tin cậy"
                        } else {
                            "○ Auto-Copy Trusted Text"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5),
                    )
                    .padding(Padding::from([7, 12]))
                    .style(ghost_btn_style(
                        t,
                        self.settings.auto_copy_trusted_clipboard,
                        9.0,
                    ))
                    .on_press(Message::ToggleAutoCopyClipboard),
                ]
                .spacing(8),
                streams_row,
                row![
                    text(if self.is_vi {
                        "Giới hạn băng thông (MB/s, 0 = tối đa):"
                    } else {
                        "Bandwidth Cap (MB/s, 0 = unlimited):"
                    })
                    .font(UI_MEDIUM)
                    .size(12.0)
                    .color(t.text_secondary),
                    text_input("0", &self.bandwidth_draft)
                        .on_input(Message::BandwidthDraftChanged)
                        .width(Length::Fixed(110.0))
                        .padding(Padding::from([7, 10]))
                        .style(glass_input_style(t)),
                    Space::new().width(Length::Fill),
                    button(
                        text(if self.is_vi {
                            "Lưu tất cả cài đặt"
                        } else {
                            "Save All Settings"
                        })
                        .font(UI_SEMIBOLD)
                        .size(12.5),
                    )
                    .padding(Padding::from([10, 20]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::SaveSettings),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, false));

        // 4. In-App Auto-Updater Card (latest.json + SHA-256 + MinSetup --silent)
        let updater_card = self.view_updater_card(t);

        column![general_card, shelf_card, network_card, updater_card]
            .spacing(16)
            .width(Length::Fill)
            .into()
    }

    fn view_updater_card(&self, t: StudioTheme) -> Element<'_, Message> {
        let mut col = column![
            row![
                section_heading(
                    t,
                    if self.is_vi {
                        "CẬP NHẬT PHẦN MỀM TỰ ĐỘNG (SHA-256 VERIFIED)"
                    } else {
                        "IN-APP AUTO-UPDATER (SHA-256 VERIFIED)"
                    },
                ),
                Space::new().width(Length::Fill),
                container(
                    text(concat!("v", env!("CARGO_PKG_VERSION")))
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(t.accent_text),
                )
                .padding(Padding::from([3, 9]))
                .style(badge_pill_style(
                    t.accent_soft,
                    t.accent_border,
                    t.accent_text,
                )),
            ]
            .align_y(Alignment::Center),
            row![
                button(
                    text(if self.settings.auto_check_updates {
                        if self.is_vi {
                            "✓ Tự kiểm tra bản mới khi mở app"
                        } else {
                            "✓ Auto-check on startup"
                        }
                    } else if self.is_vi {
                        "○ Tự kiểm tra bản mới khi mở app"
                    } else {
                        "○ Auto-check on startup"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5),
                )
                .padding(Padding::from([7, 12]))
                .style(ghost_btn_style(t, self.settings.auto_check_updates, 9.0))
                .on_press(Message::ToggleAutoCheckUpdates),
                Space::new().width(Length::Fill),
                button(
                    text(if self.update_checking {
                        if self.is_vi { "Đang kiểm tra..." } else { "Checking..." }
                    } else if self.is_vi {
                        "Kiểm tra cập nhật"
                    } else {
                        "Check for Updates"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([7, 14]))
                .style(ghost_btn_style(t, true, 9.0))
                .on_press_maybe((!self.update_checking).then_some(Message::CheckForUpdates(false))),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(12);

        if self.settings.lan_only {
            col = col.push(
                text(if self.is_vi {
                    "Đang bật chế độ 'Chỉ LAN' — MinDrop sẽ không tự động kết nối GitHub để kiểm tra cập nhật."
                } else {
                    "Strict LAN-Only mode is enabled — automatic GitHub update checks are paused."
                })
                .font(UI_REGULAR)
                .size(11.5)
                .color(t.warn_text),
            );
        }

        if let Some(upd) = &self.update_check {
            if upd.update_available {
                let notes = if self.is_vi {
                    if !upd.notes_vi.trim().is_empty() {
                        upd.notes_vi.as_str()
                    } else {
                        upd.notes_en.as_str()
                    }
                } else if !upd.notes_en.trim().is_empty() {
                    upd.notes_en.as_str()
                } else {
                    upd.notes_vi.as_str()
                };

                let mut box_col = column![
                    row![
                        text(if self.is_vi {
                            format!("Phiên bản mới MinDrop v{}", upd.latest_version)
                        } else {
                            format!("New Version Available: MinDrop v{}", upd.latest_version)
                        })
                        .font(DISPLAY_SEMIBOLD)
                        .size(14.5)
                        .color(t.accent_text),
                        if upd.mandatory {
                            Element::from(
                                container(
                                    text(if self.is_vi { "QUAN TRỌNG" } else { "RECOMMENDED" })
                                        .font(MONO_BOLD)
                                        .size(9.5)
                                        .color(t.warn_text),
                                )
                                .padding(Padding::from([2, 8]))
                                .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text)),
                            )
                        } else {
                            Element::from(Space::new().width(0))
                        },
                        Space::new().width(Length::Fill),
                        if !upd.release_page_url.is_empty() {
                            Element::from(
                                button(
                                    text(if self.is_vi {
                                        "Xem GitHub Release ↗"
                                    } else {
                                        "Release Notes ↗"
                                    })
                                    .font(UI_MEDIUM)
                                    .size(11.0),
                                )
                                .padding(Padding::from([5, 10]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::OpenExternalUrl(upd.release_page_url.clone())),
                            )
                        } else {
                            Element::from(Space::new().width(0))
                        },
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8);

                if !notes.trim().is_empty() {
                    box_col = box_col.push(
                        text(notes)
                            .font(UI_REGULAR)
                            .size(12.0)
                            .color(t.text_secondary),
                    );
                }

                if let Some(asset) = &upd.asset {
                    box_col = box_col.push(
                        text(format!(
                            "{} · {} · SHA-256: {}...",
                            asset.file_name,
                            format_bytes(asset.size_bytes),
                            &asset.sha256[..asset.sha256.len().min(16)],
                        ))
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_muted),
                    );
                }

                match self.update_progress.status.as_str() {
                    "downloading" | "verifying" => {
                        let pct = self.update_progress.percent.unwrap_or(0.0);
                        box_col = box_col
                            .push(
                                progress_bar(0.0..=100.0, pct)
                                    .girth(Length::Fixed(7.0))
                                    .style(glass_progress_style(t)),
                            )
                            .push(
                                row![
                                    text(if self.update_progress.status == "verifying" {
                                        if self.is_vi {
                                            "Đang kiểm tra chữ ký SHA-256..."
                                        } else {
                                            "Verifying SHA-256 checksum..."
                                        }
                                    } else if self.is_vi {
                                        "Đang tải bộ cài MinDrop-Setup..."
                                    } else {
                                        "Downloading MinDrop-Setup installer..."
                                    })
                                    .font(MONO_MEDIUM)
                                    .size(11.0)
                                    .color(t.accent_text)
                                    .width(Length::Fill),
                                    text(format!("{pct:.0}%"))
                                        .font(MONO_BOLD)
                                        .size(11.0)
                                        .color(t.text_primary),
                                    button(
                                        text(if self.is_vi { "Hủy tải" } else { "Cancel" })
                                            .font(UI_MEDIUM)
                                            .size(11.0),
                                    )
                                    .padding(Padding::from([5, 10]))
                                    .style(ghost_btn_style(t, false, 8.0))
                                    .on_press(Message::CancelDownloadUpdate),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            );
                    }
                    "ready" => {
                        box_col = box_col.push(
                            row![
                                text(if self.is_vi {
                                    "Đã xác minh SHA-256 thành công. MinDrop sẽ đóng và cài bản mới tự động."
                                } else {
                                    "SHA-256 verified. MinDrop will close and run silent update automatically."
                                })
                                .font(UI_MEDIUM)
                                .size(11.5)
                                .color(t.ok_text)
                                .width(Length::Fill),
                                button(
                                    text(if self.is_vi {
                                        "Cài đặt & Khởi động lại"
                                    } else {
                                        "Install & Restart"
                                    })
                                    .font(UI_SEMIBOLD)
                                    .size(12.0),
                                )
                                .padding(Padding::from([9, 18]))
                                .style(tactile_white_cta_style(t))
                                .on_press(Message::ApplyDownloadedUpdate),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        );
                    }
                    "error" => {
                        if let Some(err) = &self.update_progress.error {
                            box_col = box_col.push(
                                text(err)
                                    .font(UI_REGULAR)
                                    .size(11.5)
                                    .color(t.danger_text),
                            );
                        }
                        box_col = box_col.push(
                            button(
                                text(if self.is_vi { "Thử tải lại" } else { "Retry Download" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.5),
                            )
                            .padding(Padding::from([8, 16]))
                            .style(tactile_white_cta_style(t))
                            .on_press(Message::StartDownloadUpdate),
                        );
                    }
                    _ => {
                        box_col = box_col.push(
                            button(
                                text(if self.is_vi {
                                    "Tải & Xác minh SHA-256"
                                } else {
                                    "Download & Verify SHA-256"
                                })
                                .font(UI_SEMIBOLD)
                                .size(12.0),
                            )
                            .padding(Padding::from([9, 18]))
                            .style(tactile_white_cta_style(t))
                            .on_press(Message::StartDownloadUpdate),
                        );
                    }
                }

                col = col.push(
                    container(box_col)
                        .width(Length::Fill)
                        .padding(14)
                        .style(inset_box_style(t)),
                );
            } else {
                col = col.push(
                    container(
                        text(if self.is_vi {
                            format!(
                                "Bạn đang sử dụng phiên bản mới nhất (MinDrop v{}).",
                                upd.current_version
                            )
                        } else {
                            format!("You are up to date (MinDrop v{}).", upd.current_version)
                        })
                        .font(UI_MEDIUM)
                        .size(12.0)
                        .color(t.ok_text),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([10, 14]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                );
            }
        }

        container(col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false))
            .into()
    }
}
