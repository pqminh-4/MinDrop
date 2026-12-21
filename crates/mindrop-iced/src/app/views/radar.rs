use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{
    button, column, container, image, row, stack, svg, text, text_input, Canvas, Space,
};
use iced::{window, Alignment, Border, Color, Element, Length, Padding, Point, Radians, Rectangle, Renderer, Theme};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, inset_box_style, primary_btn_style,
    tactile_slab_style, tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::widgets::section_heading;

use crate::app::format::{
    format_bytes, format_countdown_ms, format_timestamp_ms, integrity_algo_label, is_http_url,
    transport_badge, truncate_middle,
};
use crate::app::state::{Message, MinDropApp, NavTab};

#[derive(Debug, Clone)]
struct RadarPeerBlip {
    selected: bool,
    trusted: bool,
    is_lan: bool,
}

#[derive(Debug, Clone)]
struct RadarCanvasProgram {
    theme: StudioTheme,
    peers: Vec<RadarPeerBlip>,
    sweep_angle: f32,
    is_hovering: bool,
    has_staged: bool,
}

impl<Message> canvas::Program<Message> for RadarCanvasProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let max_r = (bounds.width.min(bounds.height) * 0.45).max(36.0);
        let t = self.theme;

        // Ambient Warp Sky-Teal radial glow discs
        if !t.is_lite {
            let outer_glow = Path::circle(center, max_r * 0.96);
            frame.fill(
                &outer_glow,
                Color {
                    a: if self.is_hovering { 0.14 } else if t.is_dark { 0.06 } else { 0.05 },
                    ..t.accent_from
                },
            );
            let inner_glow = Path::circle(center, max_r * 0.58);
            frame.fill(
                &inner_glow,
                Color {
                    a: if self.is_hovering { 0.16 } else if t.is_dark { 0.08 } else { 0.06 },
                    ..t.accent_to
                },
            );
        }

        // Translucent radar sweep wedge (3 layered arcs for smooth luminous trail)
        if !t.is_lite {
            let sweep_layers = [
                (0.72_f32, if t.is_dark { 0.07 } else { 0.06 }),
                (0.42_f32, if t.is_dark { 0.10 } else { 0.08 }),
                (0.18_f32, if t.is_dark { 0.14 } else { 0.11 }),
            ];
            for (span, alpha) in sweep_layers {
                let wedge = Path::new(|b| {
                    b.move_to(center);
                    b.arc(canvas::path::Arc {
                        center,
                        radius: max_r * 0.94,
                        start_angle: Radians(self.sweep_angle - span),
                        end_angle: Radians(self.sweep_angle),
                    });
                    b.close();
                });
                frame.fill(
                    &wedge,
                    Color {
                        a: alpha,
                        ..t.accent_from
                    },
                );
            }
            let beam_end = Point::new(
                center.x + self.sweep_angle.cos() * max_r * 0.94,
                center.y + self.sweep_angle.sin() * max_r * 0.94,
            );
            let beam = Path::line(center, beam_end);
            frame.stroke(
                &beam,
                Stroke::default()
                    .with_color(Color {
                        a: if t.is_dark { 0.42 } else { 0.34 },
                        ..t.accent_from
                    })
                    .with_width(1.25),
            );
        }

        // Subtle radar crosshairs
        let h_line = Path::line(
            Point::new(center.x - max_r * 0.94, center.y),
            Point::new(center.x + max_r * 0.94, center.y),
        );
        let v_line = Path::line(
            Point::new(center.x, center.y - max_r * 0.94),
            Point::new(center.x, center.y + max_r * 0.94),
        );
        let cross_color = Color {
            a: if t.is_dark { 0.10 } else { 0.12 },
            ..t.text_secondary
        };
        frame.stroke(&h_line, Stroke::default().with_color(cross_color).with_width(1.0));
        frame.stroke(&v_line, Stroke::default().with_color(cross_color).with_width(1.0));

        // Dashed outer orbit ring (48 segments)
        let dash_count = 48usize;
        for i in 0..dash_count {
            let a0 = (i as f32 / dash_count as f32) * std::f32::consts::TAU;
            let a1 = a0 + (std::f32::consts::TAU / dash_count as f32) * 0.52;
            let seg = Path::new(|b| {
                b.arc(canvas::path::Arc {
                    center,
                    radius: max_r,
                    start_angle: Radians(a0),
                    end_angle: Radians(a1),
                });
            });
            frame.stroke(
                &seg,
                Stroke::default()
                    .with_color(Color {
                        a: if self.is_hovering { 0.68 } else if t.is_dark { 0.34 } else { 0.32 },
                        ..t.accent_from
                    })
                    .with_width(if self.is_hovering { 1.6 } else { 1.15 }),
            );
        }

        // Luminous concentric Warp Sky-Teal rings
        let rings = [
            (0.72_f32, t.accent_to, if t.is_dark { 0.42 } else { 0.36 }, 1.15_f32),
            (0.42_f32, t.accent_from, if t.is_dark { 0.56 } else { 0.46 }, 1.35_f32),
        ];
        for (ratio, col, alpha, width) in rings {
            let ring = Path::circle(center, max_r * ratio);
            frame.stroke(
                &ring,
                Stroke::default()
                    .with_color(Color { a: alpha, ..col })
                    .with_width(width),
            );
        }

        // Orbit slots for live discovered peers (balanced around radar like Tactile Aurora demo)
        const SLOTS: [(f32, f32); 6] = [
            (-0.62, 0.56), // upper-right
            (2.74, 0.68),  // lower-left
            (1.36, 0.62),  // lower-right
            (-2.36, 0.60), // upper-left
            (0.24, 0.80),  // mid-right
            (-1.54, 0.78), // top
        ];

        for (idx, blip) in self.peers.iter().take(SLOTS.len()).enumerate() {
            let (angle, rad_ratio) = SLOTS[idx];
            let pt = Point::new(
                center.x + angle.cos() * max_r * rad_ratio,
                center.y + angle.sin() * max_r * rad_ratio,
            );
            let node_col = if blip.trusted || blip.selected {
                t.ok
            } else if blip.is_lan {
                t.accent_from
            } else {
                t.accent_to
            };

            if blip.selected {
                let tether = Path::line(center, pt);
                frame.stroke(
                    &tether,
                    Stroke::default()
                        .with_color(Color { a: 0.44, ..node_col })
                        .with_width(1.3),
                );
            }

            if !t.is_lite {
                let halo = Path::circle(pt, if blip.selected { 14.0 } else { 10.5 });
                frame.fill(
                    &halo,
                    Color {
                        a: if blip.selected { 0.34 } else { 0.24 },
                        ..node_col
                    },
                );
            }

            let core = Path::circle(pt, if blip.selected { 6.2 } else { 5.2 });
            frame.fill(&core, node_col);
            frame.stroke(
                &core,
                Stroke::default()
                    .with_color(Color::WHITE)
                    .with_width(1.8),
            );
        }

        // Center local emitter node with luminous Aurora bloom
        if !t.is_lite {
            let center_halo = Path::circle(
                center,
                if self.is_hovering || self.has_staged { 22.0 } else { 18.0 },
            );
            frame.fill(
                &center_halo,
                Color {
                    a: if self.is_hovering { 0.42 } else { 0.26 },
                    ..t.accent_from
                },
            );
        }
        let center_core = Path::circle(center, 10.5);
        frame.fill(&center_core, t.accent_from);
        frame.stroke(
            &center_core,
            Stroke::default()
                .with_color(Color::WHITE)
                .with_width(2.2),
        );

        vec![frame.into_geometry()]
    }
}

#[derive(Debug, Clone)]
struct BeamOrbCanvasProgram {
    theme: StudioTheme,
    progress: f32,
    active: bool,
}

impl<Message> canvas::Program<Message> for BeamOrbCanvasProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let r = (bounds.width.min(bounds.height) * 0.40).max(24.0);
        let t = self.theme;

        if !t.is_lite {
            let aura = Path::circle(center, r + 9.0);
            frame.fill(
                &aura,
                Color {
                    a: if self.active { 0.26 } else { 0.14 },
                    ..t.accent_to
                },
            );
        }

        let disc = Path::circle(center, r - 3.0);
        frame.fill(
            &disc,
            Color {
                a: if self.active {
                    if t.is_dark { 0.36 } else { 0.24 }
                } else if t.is_dark {
                    0.18
                } else {
                    0.14
                },
                ..t.accent_to
            },
        );

        let track = Path::circle(center, r);
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(Color {
                    a: if t.is_dark { 0.24 } else { 0.20 },
                    ..t.text_secondary
                })
                .with_width(4.5),
        );

        let frac = if self.active {
            self.progress.clamp(0.03, 1.0)
        } else {
            0.28
        };
        let arc = Path::new(|b| {
            b.arc(canvas::path::Arc {
                center,
                radius: r,
                start_angle: Radians(-std::f32::consts::FRAC_PI_2),
                end_angle: Radians(-std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_color(if self.active { t.ok } else { t.accent_from })
                .with_width(5.0)
                .with_line_cap(canvas::LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

impl MinDropApp {
    pub fn view_drop_radar(&self, win_id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let is_hovering = self.drag_hover_window == Some(win_id);
        let total_staged: u64 = self.staged.iter().map(|s| s.size_bytes).sum();
        let total_str = format_bytes(total_staged);
        let peer_count = self.peers.len();
        let active_count = self
            .active_transfers
            .values()
            .filter(|tr| matches!(tr.status.as_str(), "active" | "pending" | "paused"))
            .count();

        // Resolve smart target for the iconic glowing white primary CTA pill
        let selected_peer = self
            .peers
            .iter()
            .find(|p| p.endpoint_id == self.target_input.trim())
            .or_else(|| {
                if self.target_input.trim().is_empty() {
                    self.peers.first()
                } else {
                    None
                }
            });

        // 1. Centerpiece 3D Sculptural Radar Discovery Slab (Option 4 — Tactile Aurora Glass)
        let status_pill_text = if peer_count > 0 {
            if self.is_vi {
                format!("{peer_count} MÁY ĐÃ KHÓA · ZERO CLOUD")
            } else {
                format!("{peer_count} PEERS LOCKED · ZERO CLOUD")
            }
        } else if self.is_vi {
            "ĐANG QUÉT LAN · ZERO CLOUD".to_string()
        } else {
            "SCANNING LAN · ZERO CLOUD".to_string()
        };

        let status_capsule = row![
            container(
                text(status_pill_text)
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(if peer_count > 0 { t.ok_text } else { t.accent_text }),
            )
            .padding(Padding::from([4, 12]))
            .style(if peer_count > 0 {
                badge_pill_style(t.ok_bg, t.ok, t.ok_text)
            } else {
                badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)
            }),
            container(
                text(if self.settings.lan_only {
                    "LAN ONLY · BLAKE3"
                } else {
                    "LAN QUIC · BLAKE3"
                })
                .font(MONO_MEDIUM)
                .size(9.5)
                .color(t.accent_text),
            )
            .padding(Padding::from([4, 10]))
            .style(badge_pill_style(
                t.accent_soft,
                t.accent_border,
                t.accent_text,
            )),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let radar_blips: Vec<RadarPeerBlip> = self
            .peers
            .iter()
            .take(6)
            .map(|p| RadarPeerBlip {
                selected: self.target_input == p.endpoint_id,
                trusted: p.trusted,
                is_lan: p.source == "lan",
            })
            .collect();

        let sweep_angle =
            -0.35 + (self.started_at.elapsed().as_secs_f32() * 0.45) % std::f32::consts::TAU;

        let radar_canvas = Canvas::new(RadarCanvasProgram {
            theme: t,
            peers: radar_blips,
            sweep_angle,
            is_hovering,
            has_staged: !self.staged.is_empty(),
        })
        .width(Length::Fill)
        .height(Length::Fixed(166.0));

        let radar_stage = container(
            column![
                radar_canvas,
                text(if is_hovering {
                    if self.is_vi {
                        "Thả tệp hoặc thư mục vào Radar ngay!"
                    } else {
                        "Release files or folders onto Radar now!"
                    }
                } else if !self.staged.is_empty() {
                    if self.is_vi {
                        "Kéo thêm tệp bất kỳ lúc nào · Xác minh Zero-Copy BLAKE3"
                    } else {
                        "Drop more files anytime · Zero-Copy BLAKE3 verified"
                    }
                } else if self.is_vi {
                    "Kéo thả tệp 10–50 GB vào đây · Truyền trực tiếp P2P QUIC"
                } else {
                    "Drop 10–50 GB files anywhere here · Direct P2P QUIC beam"
                })
                .font(UI_MEDIUM)
                .size(11.5)
                .color(if is_hovering {
                    t.accent_text
                } else {
                    t.text_secondary
                }),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([6, 10]))
        .style(move |th| {
            let mut st = inset_box_style(t)(th);
            st.border.radius = 18.0.into();
            if is_hovering {
                st.border.color = t.accent_from;
                st.border.width = 1.8;
            }
            st
        });

        // Floating Tactile Peer Device Capsules
        let mut peer_capsules = column![].spacing(7).width(Length::Fill);
        if self.peers.is_empty() {
            peer_capsules = peer_capsules.push(
                container(
                    text(if self.is_vi {
                        "Chưa thấy PC nào khác trong LAN. Quét MinDrop Pass bên phải bằng điện thoại hoặc dán mã Ticket P2P bên dưới."
                    } else {
                        "No other LAN PCs discovered yet. Scan the MinDrop Pass on the right with your phone or paste a P2P Ticket below."
                    })
                    .font(UI_REGULAR)
                    .size(11.5)
                    .color(t.text_muted),
                )
                .width(Length::Fill)
                .padding(Padding::from([10, 12]))
                .style(inset_box_style(t)),
            );
        } else {
            for peer in &self.peers {
                let selected = self.target_input == peer.endpoint_id;
                let is_lan = peer.source == "lan";
                let transport_lbl = if is_lan { "LAN QUIC" } else { "WAN RELAY" };

                let status_dot = container(Space::new().width(8).height(8)).style(move |_| {
                    container::Style {
                        background: Some(iced::Background::Color(if peer.trusted {
                            t.ok
                        } else {
                            t.accent_from
                        })),
                        border: Border {
                            color: Color::WHITE,
                            width: 1.0,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }
                });

                let mut peer_row = row![
                    status_dot,
                    column![
                        row![
                            text(truncate_middle(&peer.alias, 22))
                                .font(UI_SEMIBOLD)
                                .size(13.0)
                                .color(t.text_primary),
                            text(&peer.emoji_code).size(12.5),
                            container(
                                text(transport_lbl)
                                    .font(MONO_BOLD)
                                    .size(9.0)
                                    .color(if is_lan { t.accent_text } else { t.warn_text }),
                            )
                            .padding(Padding::from([2, 7]))
                            .style(if is_lan {
                                badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)
                            } else {
                                badge_pill_style(t.warn_bg, t.warn, t.warn_text)
                            }),
                            container(
                                text(if peer.trusted { "TRUSTED" } else { "BLAKE3" })
                                    .font(MONO_BOLD)
                                    .size(9.0)
                                    .color(t.ok_text),
                            )
                            .padding(Padding::from([2, 7]))
                            .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text(format!("{} · {}", peer.os_name, peer.fingerprint))
                            .font(MONO_MEDIUM)
                            .size(10.0)
                            .color(t.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if !self.staged.is_empty() {
                    peer_row = peer_row.push(
                        button(
                            text(if self.is_vi { "Bắn" } else { "Beam" })
                                .font(UI_SEMIBOLD)
                                .size(11.0),
                        )
                        .padding(Padding::from([6, 11]))
                        .style(primary_btn_style(t))
                        .on_press(Message::SendStagedToPeer(peer.endpoint_id.clone())),
                    );
                }

                peer_row = peer_row.push(
                    button(
                        text(if selected {
                            if self.is_vi { "Đã chọn" } else { "Locked" }
                        } else if self.is_vi {
                            "Chọn"
                        } else {
                            "Lock"
                        })
                        .font(UI_MEDIUM)
                        .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, selected, 999.0))
                    .on_press(Message::SelectPeerTarget(peer.endpoint_id.clone())),
                );

                if !peer.trusted {
                    peer_row = peer_row.push(
                        button(
                            text(if self.is_vi { "Tin cậy" } else { "Trust" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([6, 9]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::TrustPeer(peer.clone())),
                    );
                }

                peer_capsules = peer_capsules.push(
                    container(peer_row)
                        .width(Length::Fill)
                        .padding(Padding::from([9, 12]))
                        .style(move |th| {
                            let mut st = inset_box_style(t)(th);
                            st.border.radius = 16.0.into();
                            if selected {
                                st.border.color = t.accent_from;
                                st.border.width = 1.25;
                            }
                            st
                        }),
                );
            }
        }

        // Compact staged tray inside the Radar Slab when files are staged
        let mut radar_col = column![
            container(status_capsule)
                .width(Length::Fill)
                .center_x(Length::Fill),
            radar_stage,
            peer_capsules,
        ]
        .spacing(12)
        .width(Length::Fill);

        if !self.staged.is_empty() {
            let mut staged_col = column![
                row![
                    text(if self.is_vi {
                        format!("SẴN SÀNG · {} MỤC · {}", self.staged.len(), total_str)
                    } else {
                        format!("STAGED · {} ITEM(S) · {}", self.staged.len(), total_str)
                    })
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(t.accent_text),
                    Space::new().width(Length::Fill),
                    button(
                        text(if self.is_vi { "+ Tệp" } else { "+ Files" })
                            .font(UI_SEMIBOLD)
                            .size(10.5),
                    )
                    .padding(Padding::from([4, 9]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::PickFiles),
                    button(
                        text(if self.is_vi { "Đẩy QR" } else { "Sync QR" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .padding(Padding::from([4, 9]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press_maybe((!self.web_busy).then_some(Message::SyncWebShareFiles)),
                    button(
                        text(if self.is_vi { "Xóa hết" } else { "Clear" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .padding(Padding::from([4, 9]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::ClearStaged),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            for (idx, item) in self.staged.iter().take(5).enumerate() {
                staged_col = staged_col.push(
                    row![
                        text(truncate_middle(&item.name, 36))
                            .font(UI_SEMIBOLD)
                            .size(11.5)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        text(format!(
                            "{} · {} {}",
                            format_bytes(item.size_bytes),
                            item.file_count,
                            if self.is_vi { "tệp" } else { "f" }
                        ))
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.text_muted),
                        button(text("✕").size(10.0))
                            .padding(Padding::from([2, 6]))
                            .style(ghost_btn_style(t, false, 999.0))
                            .on_press(Message::RemoveStaged(idx)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
            if self.staged.len() > 5 {
                staged_col = staged_col.push(
                    text(if self.is_vi {
                        format!("+{} mục nữa trong khay xếp", self.staged.len() - 5)
                    } else {
                        format!("+{} more item(s) staged", self.staged.len() - 5)
                    })
                    .font(MONO_MEDIUM)
                    .size(10.0)
                    .color(t.text_muted),
                );
            }

            radar_col = radar_col.push(
                container(staged_col)
                    .width(Length::Fill)
                    .padding(Padding::from([10, 12]))
                    .style(inset_box_style(t)),
            );
        }

        // Iconic Glowing Solid-White Primary CTA Pill (`tactile_white_cta_style`)
        let (cta_label, cta_msg) = if !self.staged.is_empty() {
            if let Some(peer) = selected_peer {
                let alias = truncate_middle(&peer.alias, 18);
                (
                    if self.is_vi {
                        format!("▸ Bắn {total_str} tới {alias}")
                    } else {
                        format!("▸ Beam {total_str} to {alias}")
                    },
                    Message::SendStagedToPeer(peer.endpoint_id.clone()),
                )
            } else if !self.target_input.trim().is_empty() {
                (
                    if self.is_vi {
                        format!("▸ Bắn {total_str} qua Ticket P2P")
                    } else {
                        format!("▸ Beam {total_str} via Ticket")
                    },
                    Message::SendStagedFiles,
                )
            } else if self.webshare.as_ref().is_some_and(|w| w.active) {
                (
                    if self.is_vi {
                        format!("▸ Đẩy {total_str} lên QR Pass")
                    } else {
                        format!("▸ Sync {total_str} to QR Pass")
                    },
                    Message::SyncWebShareFiles,
                )
            } else {
                (
                    if self.is_vi {
                        format!("▸ Bật QR Pass ({total_str})")
                    } else {
                        format!("▸ Drop {total_str} via QR Pass")
                    },
                    Message::StartWebShare,
                )
            }
        } else {
            (
                if self.is_vi {
                    "▸ Chọn tệp · Bắn tức thì".to_string()
                } else {
                    "▸ Send Files · Drop to Peer".to_string()
                },
                Message::PickFiles,
            )
        };

        let cta_row = row![
            button(
                container(text(cta_label).font(UI_SEMIBOLD).size(13.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .padding(Padding::from([11, 22]))
            .style(tactile_white_cta_style(t))
            .on_press(cta_msg),
            button(
                text(if self.is_vi { "+ Thư mục" } else { "+ Folder" })
                    .font(UI_MEDIUM)
                    .size(12.0),
            )
            .padding(Padding::from([10, 14]))
            .style(ghost_btn_style(t, false, 999.0))
            .on_press(Message::PickFolder),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        radar_col = radar_col.push(
            container(cta_row)
                .width(Length::Fill)
                .center_x(Length::Fill),
        );

        let radar_slab = container(radar_col)
            .width(Length::FillPortion(5))
            .padding(20)
            .style(tactile_slab_style(t, true));

        // 2. Center-Right Detached Sculptural Slab: MinDrop Ticket Pass QR
        let pass_slab = container(self.view_stacked_mindrop_pass(t))
            .width(Length::FillPortion(4));

        // 3. Far-Right Detached Sculptural Slab: Edge Shelf & Live Beam Orb
        let edge_beam_slab = self.view_edge_beam_slab(t, &total_str, peer_count, active_count);

        let hero_trio = row![radar_slab, pass_slab, edge_beam_slab]
            .spacing(16)
            .align_y(Alignment::Start)
            .width(Length::Fill);

        // 4. Lower Detached Sculptural Slabs: Ed25519 NAT Ticket Pass + Text/Clipboard Drop
        let ticket_slab = container(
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
                        .size(15.0)
                        .color(t.text_primary),
                    ]
                    .spacing(2),
                    Space::new().width(Length::Fill),
                    if let Some(info) = &self.local_info {
                        Element::from(
                            container(
                                text(format!("{}  {}", info.emoji_code, info.fingerprint))
                                    .font(MONO_MEDIUM)
                                    .size(10.5)
                                    .color(t.accent_text),
                            )
                            .padding(Padding::from([4, 9]))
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
                        text(if self.is_vi { "Mã QR" } else { "QR" })
                            .font(UI_MEDIUM)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 10]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::OpenTicketQrModal),
                    button(
                        text(if self.is_vi { "Chép mã" } else { "Copy Ticket" })
                            .font(UI_SEMIBOLD)
                            .size(11.0),
                    )
                    .padding(Padding::from([6, 11]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::CopyTicket),
                ]
                .spacing(6)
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
        .width(Length::FillPortion(5))
        .padding(18)
        .style(tactile_slab_style(t, false));

        let text_drops_slab = container(self.view_text_drops_card(t, true))
            .width(Length::FillPortion(5));

        let lower_slabs = row![ticket_slab, text_drops_slab]
            .spacing(16)
            .align_y(Alignment::Start)
            .width(Length::Fill);

        column![hero_trio, lower_slabs]
            .spacing(16)
            .width(Length::Fill)
            .into()
    }

    fn view_edge_beam_slab(
        &self,
        t: StudioTheme,
        total_str: &str,
        peer_count: usize,
        active_count: usize,
    ) -> Element<'_, Message> {
        let active_tr = self.primary_active_transfer();
        let (orb_progress, orb_active, orb_center_text) = if let Some(tr) = active_tr {
            let p = if tr.total_bytes > 0 {
                (tr.transferred_bytes as f32 / tr.total_bytes as f32).clamp(0.0, 1.0)
            } else if tr.status == "completed" {
                1.0
            } else {
                0.08
            };
            (p, true, format!("{:.0}%", p * 100.0))
        } else if !self.staged.is_empty() {
            (0.65, false, format!("{}", self.staged.len()))
        } else {
            (0.28, false, if peer_count > 0 { format!("{peer_count}") } else { "QUIC".into() })
        };

        let orb_widget = stack![
            Canvas::new(BeamOrbCanvasProgram {
                theme: t,
                progress: orb_progress,
                active: orb_active,
            })
            .width(Length::Fixed(96.0))
            .height(Length::Fixed(96.0)),
            container(
                text(orb_center_text)
                    .font(MONO_BOLD)
                    .size(if orb_active { 17.0 } else { 15.0 })
                    .color(t.text_primary),
            )
            .width(Length::Fixed(96.0))
            .height(Length::Fixed(96.0))
            .center_x(Length::Fixed(96.0))
            .center_y(Length::Fixed(96.0)),
        ];

        let mut col = column![
            row![
                text(if self.is_vi { "KHAY KÍNH" } else { "EDGE SHELF" })
                    .font(MONO_BOLD)
                    .size(10.0)
                    .color(t.text_secondary),
                if self.shelf_id.is_some() {
                    Element::from(
                        container(Space::new().width(6).height(6)).style(move |_| {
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
                    Element::from(Space::new().width(0))
                },
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            orb_widget,
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .width(Length::Fill);

        if let Some(tr) = active_tr {
            col = col
                .push(
                    text(truncate_middle(&tr.current_file, 18))
                        .font(UI_SEMIBOLD)
                        .size(12.0)
                        .color(t.text_primary),
                )
                .push(
                    text(format!("{}/s", format_bytes(tr.speed_bps)))
                        .font(MONO_BOLD)
                        .size(12.5)
                        .color(t.ok_text),
                )
                .push(
                    container(
                        text(format!(
                            "{} · {}",
                            transport_badge(&tr.transport),
                            integrity_algo_label(&tr.transport)
                        ))
                        .font(MONO_MEDIUM)
                        .size(9.0)
                        .color(t.accent_text),
                    )
                    .padding(Padding::from([3, 8]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                    )),
                )
                .push(
                    button(
                        text(if self.is_vi { "Xem luồng →" } else { "Streams →" })
                            .font(UI_MEDIUM)
                            .size(10.5),
                    )
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::SelectTab(NavTab::Transfers)),
                );
        } else {
            let stats_box = container(
                column![
                    row![
                        text(if self.is_vi { "Khay xếp" } else { "Staged" })
                            .font(UI_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted),
                        Space::new().width(Length::Fill),
                        text(total_str.to_string())
                            .font(MONO_BOLD)
                            .size(10.5)
                            .color(t.accent_text),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text(if self.is_vi { "Máy LAN" } else { "Peers" })
                            .font(UI_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted),
                        Space::new().width(Length::Fill),
                        text(peer_count.to_string())
                            .font(MONO_BOLD)
                            .size(10.5)
                            .color(t.ok_text),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text(if self.is_vi { "Luồng" } else { "Streams" })
                            .font(UI_MEDIUM)
                            .size(10.5)
                            .color(t.text_muted),
                        Space::new().width(Length::Fill),
                        text(active_count.to_string())
                            .font(MONO_BOLD)
                            .size(10.5)
                            .color(t.text_primary),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding(Padding::from([10, 10]))
            .style(inset_box_style(t));

            col = col.push(stats_box);
        }

        col = col.push(
            button(
                text(if self.shelf_id.is_some() {
                    if self.is_vi { "Ẩn · Alt+Shift+D" } else { "Hide · Alt+Shift+D" }
                } else {
                    "Alt+Shift+D"
                })
                .font(MONO_BOLD)
                .size(10.0),
            )
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(t, self.shelf_id.is_some(), 999.0))
            .on_press(Message::ToggleEdgeShelf),
        );

        container(col)
            .width(Length::FillPortion(2))
            .padding(18)
            .style(tactile_slab_style(t, false))
            .into()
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
            image(self.logo_handle.clone()).width(24).height(24),
            column![
                text(if self.is_vi {
                    "MINDROP TICKET PASS · QUÉT ĐIỆN THOẠI"
                } else {
                    "MINDROP TICKET PASS · SCAN ON PHONE"
                })
                .font(MONO_BOLD)
                .size(9.5)
                .color(t.accent_text),
                text("MinDrop Pass")
                    .font(DISPLAY_BOLD)
                    .size(15.0)
                    .color(t.text_primary),
            ]
            .spacing(1),
            Space::new().width(Length::Fill),
            button(text("Studio →").font(UI_SEMIBOLD).size(10.5))
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, false, 999.0))
                .on_press(Message::SelectTab(NavTab::WebPortal)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let pass_body: Element<'_, Message> = if let Some(info) = ws.filter(|_| is_active) {
            let qr_box: Element<'_, Message> = if let Some(handle) = &self.webshare_qr_handle {
                container(
                    svg(handle.clone())
                        .width(Length::Fixed(178.0))
                        .height(Length::Fixed(178.0)),
                )
                .padding(12)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::WHITE)),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.92),
                        width: 1.5,
                        radius: 20.0.into(),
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
                        .size(10.0)
                        .color(t.accent_text),
                )
                .padding(Padding::from([3, 10]))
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
                    .size(10.0)
                    .color(t.ok_text),
                )
                .padding(Padding::from([3, 10]))
                .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text))
            };

            let ttl_badge: Element<'_, Message> = if let Some(exp) = info.expires_at_ms {
                let rem = exp - self.now_ms;
                container(
                    text(format!("TTL {}", format_countdown_ms(rem)))
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.warn_text),
                )
                .padding(Padding::from([3, 9]))
                .style(badge_pill_style(t.warn_bg, t.warn, t.warn_text))
                .into()
            } else {
                Space::new().width(0).into()
            };

            column![
                qr_box,
                text(truncate_middle(&info.active_url, 34))
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text),
                if let Some(pin) = &info.pin_code {
                    Element::from(
                        container(
                            text(format!(
                                "{}  {pin}",
                                if self.is_vi { "Mã PIN:" } else { "PIN:" }
                            ))
                            .font(MONO_BOLD)
                            .size(12.5)
                            .color(t.warn_text),
                        )
                        .padding(Padding::from([4, 12]))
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
                    .size(10.5)
                    .color(t.text_muted),
                row![
                    button(
                        text(if self.is_vi { "Chép link" } else { "Copy Link" })
                            .font(UI_SEMIBOLD)
                            .size(11.5)
                            .align_x(iced::alignment::Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([9, 10]))
                    .style(primary_btn_style(t))
                    .on_press(Message::CopyWebUrl),
                    button(
                        text(if self.is_vi {
                            "Đóng phiên"
                        } else {
                            "Stop Pass"
                        })
                        .font(UI_MEDIUM)
                        .size(11.5)
                        .align_x(iced::alignment::Horizontal::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([9, 10]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press_maybe((!self.web_busy).then_some(Message::StopWebShare)),
                ]
                .spacing(8),
            ]
            .spacing(10)
            .align_x(Alignment::Center)
            .into()
        } else {
            column![
                container(
                    column![
                        minstudio_logo(40.0),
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
                .padding(Padding::from([10, 16]))
                .style(tactile_white_cta_style(t))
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

        container(column![pass_header, pass_body].spacing(12))
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, true))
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
                .style(ghost_btn_style(t, false, 999.0))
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
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::PasteClipboardToText),
                    button(
                        text(if self.is_vi { "Gửi chữ" } else { "Send" })
                            .font(UI_SEMIBOLD)
                            .size(11.5),
                    )
                    .padding(Padding::from([9, 14]))
                    .style(ghost_btn_style(t, true, 999.0))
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
                        .style(ghost_btn_style(t, true, 999.0))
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
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::CopyTextContent(item.content.clone())),
                    )
                    .push(
                        button(text("✕").size(10.5))
                            .padding(Padding::from([4, 7]))
                            .style(ghost_btn_style(t, false, 999.0))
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
            .style(tactile_slab_style(t, false))
            .into()
    }
}
