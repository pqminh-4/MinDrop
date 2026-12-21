use iced::widget::{button, column, container, progress_bar, row, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};
use minstudio_ui::fonts::{
    DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_progress_style, inset_box_style,
    tactile_slab_style, tactile_white_cta_style, StudioTheme,
};
use minstudio_ui::widgets::{section_heading, sparkline};

use crate::app::format::{
    format_bytes, format_date_time_ms, format_eta, integrity_algo_label, transport_badge,
    truncate_middle,
};
use crate::app::state::{Message, MinDropApp};

impl MinDropApp {
    pub fn view_transfers(&self, t: StudioTheme) -> Element<'_, Message> {
        let active_bps: u64 = self
            .active_transfers
            .values()
            .filter(|tr| tr.status == "active")
            .map(|tr| tr.speed_bps)
            .sum();
        let active_count = self
            .active_transfers
            .values()
            .filter(|tr| matches!(tr.status.as_str(), "active" | "pending" | "paused"))
            .count();
        let has_terminal_active = self
            .active_transfers
            .values()
            .any(|tr| matches!(tr.status.as_str(), "completed" | "cancelled" | "failed"));

        let spark_values = if self.speed_history.len() >= 2 {
            self.speed_history.clone()
        } else {
            vec![0.05, 0.05, 0.05, 0.05]
        };

        let slab_metric = |value: String, label: &'static str, highlight: bool| {
            container(
                column![
                    text(value)
                        .font(MONO_BOLD)
                        .size(19.0)
                        .color(if highlight { t.ok_text } else { t.accent_text }),
                    text(label)
                        .font(UI_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                ]
                .spacing(3),
            )
            .width(Length::Fill)
            .padding(Padding::from([12, 16]))
            .style(tactile_slab_style(t, false))
        };

        // 1. Live Throughput Telemetry Slab
        let telemetry_card = container(
            column![
                row![
                    section_heading(
                        t,
                        if self.is_vi {
                            "BIỂU ĐỒ TỐC ĐỘ QUIC / WEB THỜI GIAN THỰC"
                        } else {
                            "LIVE QUIC / WEB THROUGHPUT TELEMETRY"
                        },
                    ),
                    Space::new().width(Length::Fill),
                    container(
                        text(format!("{}/s", format_bytes(active_bps)))
                            .font(MONO_BOLD)
                            .size(12.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([4, 12]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                ]
                .align_y(Alignment::Center),
                row![
                    slab_metric(
                        format!("{}/s", format_bytes(active_bps)),
                        if self.is_vi { "Tốc độ tức thời" } else { "Live Speed" },
                        active_bps > 0,
                    ),
                    slab_metric(
                        active_count.to_string(),
                        if self.is_vi { "Đang hoạt động" } else { "Active Streams" },
                        active_count > 0,
                    ),
                    slab_metric(
                        self.history.len().to_string(),
                        if self.is_vi { "Lịch sử đã lưu" } else { "Saved History" },
                        false,
                    ),
                ]
                .spacing(12),
                container(sparkline(t, spark_values, 60.0))
                    .width(Length::Fill)
                    .padding(Padding::from([10, 12]))
                    .style(inset_box_style(t)),
            ]
            .spacing(14),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, true));

        // 2. Active & Recent Session Transfers Card
        let mut active_header = row![
            section_heading(
                t,
                if self.is_vi {
                    "LUỒNG TRUYỀN TRONG PHIÊN"
                } else {
                    "ACTIVE & SESSION TRANSFERS"
                },
            ),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if has_terminal_active {
            active_header = active_header.push(
                button(
                    text(if self.is_vi {
                        "Dọn luồng đã xong"
                    } else {
                        "Clear Completed"
                    })
                    .font(UI_MEDIUM)
                    .size(11.0),
                )
                .padding(Padding::from([5, 11]))
                .style(ghost_btn_style(t, false, 9.0))
                .on_press(Message::DismissCompletedTransfers),
            );
        }

        let mut active_col = column![active_header].spacing(10);

        if self.active_transfers.is_empty() {
            active_col = active_col.push(
                text(if self.is_vi {
                    "Chưa có luồng truyền nào trong phiên này. Kéo thả tệp ở Radar P2P hoặc quét mã QR Web để bắt đầu."
                } else {
                    "No transfers in this session yet. Drop files in P2P Radar or scan the Web Portal QR to start."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            for tr in self.active_transfers.values().rev() {
                let is_send = tr.direction == "send";
                let dir_badge = if is_send {
                    container(
                        text(if self.is_vi { "↗ GỬI" } else { "↗ SEND" })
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
                } else {
                    container(
                        text(if self.is_vi { "↙ NHẬN" } else { "↙ RECV" })
                            .font(MONO_BOLD)
                            .size(9.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text))
                };

                let (st_bg, st_border, st_fg, st_label) = match tr.status.as_str() {
                    "active" => (
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text,
                        if self.is_vi { "ĐANG TRUYỀN" } else { "ACTIVE" },
                    ),
                    "paused" => (
                        t.warn_bg,
                        t.warn,
                        t.warn_text,
                        if self.is_vi { "TẠM DỪNG" } else { "PAUSED" },
                    ),
                    "completed" => (
                        t.ok_bg,
                        t.ok,
                        t.ok_text,
                        if self.is_vi { "HOÀN TẤT" } else { "COMPLETED" },
                    ),
                    "failed" => (
                        t.danger_bg,
                        t.danger,
                        t.danger_text,
                        if self.is_vi { "THẤT BẠI" } else { "FAILED" },
                    ),
                    "cancelled" => (
                        t.warn_bg,
                        t.warn,
                        t.warn_text,
                        if self.is_vi { "ĐÃ HỦY" } else { "CANCELLED" },
                    ),
                    _ => (
                        t.surface_inset,
                        t.border_hairline,
                        t.text_secondary,
                        if self.is_vi { "CHỜ XÁC NHẬN" } else { "PENDING" },
                    ),
                };

                let pct = if tr.total_bytes > 0 {
                    ((tr.transferred_bytes as f64 / tr.total_bytes as f64) * 100.0)
                        .clamp(0.0, 100.0) as f32
                } else if tr.status == "completed" {
                    100.0
                } else {
                    0.0
                };

                let mut controls = row![].spacing(6).align_y(Alignment::Center);
                match tr.status.as_str() {
                    "active" => {
                        controls = controls
                            .push(
                                button(
                                    text(if self.is_vi { "Tạm dừng" } else { "Pause" })
                                        .font(UI_MEDIUM)
                                        .size(11.0),
                                )
                                .padding(Padding::from([5, 10]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::PauseTransfer(tr.id.clone())),
                            )
                            .push(
                                button(
                                    text(if self.is_vi { "Hủy" } else { "Cancel" })
                                        .font(UI_MEDIUM)
                                        .size(11.0),
                                )
                                .padding(Padding::from([5, 10]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::CancelTransfer(tr.id.clone())),
                            );
                    }
                    "paused" => {
                        controls = controls
                            .push(
                                button(
                                    text(if self.is_vi { "Tiếp tục" } else { "Resume" })
                                        .font(UI_SEMIBOLD)
                                        .size(11.0),
                                )
                                .padding(Padding::from([6, 13]))
                                .style(tactile_white_cta_style(t))
                                .on_press(Message::ResumeTransfer(tr.id.clone())),
                            )
                            .push(
                                button(
                                    text(if self.is_vi { "Hủy" } else { "Cancel" })
                                        .font(UI_MEDIUM)
                                        .size(11.0),
                                )
                                .padding(Padding::from([5, 10]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::CancelTransfer(tr.id.clone())),
                            );
                    }
                    "pending" => {
                        controls = controls.push(
                            button(
                                text(if self.is_vi { "Hủy" } else { "Cancel" })
                                    .font(UI_MEDIUM)
                                    .size(11.0),
                            )
                            .padding(Padding::from([5, 10]))
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::CancelTransfer(tr.id.clone())),
                        );
                    }
                    "failed" | "cancelled"
                        if is_send && self.last_send_jobs.contains_key(&tr.id) =>
                    {
                        controls = controls.push(
                            button(
                                text(if self.is_vi { "Thử lại" } else { "Retry" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.0),
                            )
                            .padding(Padding::from([6, 13]))
                            .style(tactile_white_cta_style(t))
                            .on_press(Message::RetrySendTransfer(tr.id.clone())),
                        );
                    }
                    _ => {}
                }

                if let Some(save_path) = &tr.save_path {
                    controls = controls.push(
                        button(
                            text(if self.is_vi { "Mở thư mục" } else { "Open Folder" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([5, 10]))
                        .style(ghost_btn_style(t, true, 8.0))
                        .on_press(Message::OpenFolder(save_path.clone())),
                    );
                }

                let mut item_col = column![
                    row![
                        dir_badge,
                        container(
                            text(transport_badge(&tr.transport))
                                .font(MONO_MEDIUM)
                                .size(9.5)
                                .color(t.text_secondary),
                        )
                        .padding(Padding::from([2, 7]))
                        .style(badge_pill_style(
                            t.surface_inset,
                            t.border_hairline,
                            t.text_secondary,
                        )),
                        container(
                            text(integrity_algo_label(&tr.transport))
                                .font(MONO_MEDIUM)
                                .size(9.5)
                                .color(t.accent_text),
                        )
                        .padding(Padding::from([2, 7]))
                        .style(badge_pill_style(
                            t.accent_soft,
                            t.accent_border,
                            t.accent_text,
                        )),
                        container(text(st_label).font(MONO_BOLD).size(9.5).color(st_fg))
                            .padding(Padding::from([2, 7]))
                            .style(badge_pill_style(st_bg, st_border, st_fg)),
                        Space::new().width(Length::Fill),
                        controls,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    row![
                        text(truncate_middle(&tr.current_file, 56))
                            .font(UI_SEMIBOLD)
                            .size(13.0)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        text(&tr.peer_name)
                            .font(UI_MEDIUM)
                            .size(11.5)
                            .color(t.text_secondary),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    progress_bar(0.0..=100.0, pct)
                        .girth(Length::Fixed(7.0))
                        .style(glass_progress_style(t)),
                    row![
                        text(format!(
                            "{} / {} ({:.1}%)",
                            format_bytes(tr.transferred_bytes),
                            format_bytes(tr.total_bytes),
                            pct,
                        ))
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_secondary),
                        Space::new().width(Length::Fill),
                        text(format!(
                            "{}/{} {} · {}/{} chunks · {}/s · ETA {}",
                            tr.completed_files,
                            tr.file_count,
                            if self.is_vi { "tệp" } else { "files" },
                            tr.verified_chunks,
                            tr.total_chunks,
                            format_bytes(tr.speed_bps),
                            format_eta(tr.eta_seconds),
                        ))
                        .font(MONO_MEDIUM)
                        .size(10.5)
                        .color(t.text_muted),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(8);

                if let Some(err) = &tr.error {
                    item_col = item_col.push(
                        container(
                            text(err)
                                .font(UI_REGULAR)
                                .size(11.5)
                                .color(t.danger_text),
                        )
                        .width(Length::Fill)
                        .padding(Padding::from([6, 10]))
                        .style(badge_pill_style(t.danger_bg, t.danger, t.danger_text)),
                    );
                }

                active_col = active_col.push(
                    container(item_col)
                        .width(Length::Fill)
                        .padding(14)
                        .style(inset_box_style(t)),
                );
            }
        }

        let active_card = container(active_col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, true));

        // 3. Persistent SQLite Transfer History Card (with search & per-row delete)
        let q = self.history_query.trim().to_ascii_lowercase();
        let filtered_history: Vec<_> = self
            .history
            .iter()
            .filter(|row| {
                if q.is_empty() {
                    return true;
                }
                row.peer_name.to_ascii_lowercase().contains(&q)
                    || row.summary.to_ascii_lowercase().contains(&q)
                    || row.status.to_ascii_lowercase().contains(&q)
                    || row.transport.to_ascii_lowercase().contains(&q)
            })
            .collect();

        let mut history_header = row![
            section_heading(
                t,
                if self.is_vi {
                    "LỊCH SỬ TRUYỀN TỆP (SQLITE)"
                } else {
                    "TRANSFER HISTORY (SQLITE)"
                },
            ),
            Space::new().width(Length::Fill),
            text(format!("{}/{}", filtered_history.len(), self.history.len()))
                .font(MONO_MEDIUM)
                .size(10.5)
                .color(t.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if !self.history.is_empty() {
            history_header = history_header.push(
                button(
                    text(if self.is_vi { "Xóa tất cả" } else { "Clear All" })
                        .font(UI_MEDIUM)
                        .size(11.0),
                )
                .padding(Padding::from([5, 10]))
                .style(ghost_btn_style(t, false, 8.0))
                .on_press(Message::ClearHistory),
            );
        }

        let mut history_col = column![
            history_header,
            text_input(
                if self.is_vi {
                    "Tìm theo tên tệp, thiết bị, giao thức hoặc trạng thái..."
                } else {
                    "Search by filename, device, transport, or status..."
                },
                &self.history_query,
            )
            .on_input(Message::HistorySearchChanged)
            .padding(Padding::from([8, 12]))
            .style(glass_input_style(t)),
        ]
        .spacing(10);

        if filtered_history.is_empty() {
            history_col = history_col.push(
                text(if self.history.is_empty() {
                    if self.is_vi {
                        "Chưa có bản ghi lịch sử nào."
                    } else {
                        "No transfer history recorded yet."
                    }
                } else if self.is_vi {
                    "Không tìm thấy mục lịch sử phù hợp bộ lọc."
                } else {
                    "No history entries match your search filter."
                })
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_muted),
            );
        } else {
            for item in filtered_history.into_iter().take(60) {
                let is_ok = item.status == "completed";
                let (st_bg, st_border, st_fg) = if is_ok {
                    (t.ok_bg, t.ok, t.ok_text)
                } else if item.status == "failed" {
                    (t.danger_bg, t.danger, t.danger_text)
                } else {
                    (t.warn_bg, t.warn, t.warn_text)
                };

                let mut actions = row![].spacing(6).align_y(Alignment::Center);
                if let Some(path) = &item.save_path {
                    actions = actions.push(
                        button(
                            text(if self.is_vi { "Mở" } else { "Open" })
                                .font(UI_MEDIUM)
                                .size(11.0),
                        )
                        .padding(Padding::from([4, 9]))
                        .style(ghost_btn_style(t, true, 8.0))
                        .on_press(Message::OpenFolder(path.clone())),
                    );
                }
                actions = actions.push(
                    button(text("✕").size(10.5))
                        .padding(Padding::from([4, 8]))
                        .style(ghost_btn_style(t, false, 8.0))
                        .on_press(Message::DeleteHistoryItem(item.id.clone())),
                );

                history_col = history_col.push(
                    container(
                        row![
                            column![
                                row![
                                    text(if item.direction == "send" { "↗" } else { "↙" })
                                        .font(DISPLAY_SEMIBOLD)
                                        .size(13.0)
                                        .color(if item.direction == "send" {
                                            t.accent_text
                                        } else {
                                            t.ok_text
                                        }),
                                    text(truncate_middle(&item.summary, 48))
                                        .font(UI_SEMIBOLD)
                                        .size(12.5)
                                        .color(t.text_primary),
                                    container(
                                        text(transport_badge(&item.transport))
                                            .font(MONO_MEDIUM)
                                            .size(9.5)
                                            .color(t.text_secondary),
                                    )
                                    .padding(Padding::from([2, 6]))
                                    .style(badge_pill_style(
                                        t.surface_inset,
                                        t.border_hairline,
                                        t.text_secondary,
                                    )),
                                    container(
                                        text(item.status.to_ascii_uppercase())
                                            .font(MONO_BOLD)
                                            .size(9.0)
                                            .color(st_fg),
                                    )
                                    .padding(Padding::from([2, 6]))
                                    .style(badge_pill_style(st_bg, st_border, st_fg)),
                                ]
                                .spacing(7)
                                .align_y(Alignment::Center),
                                text(format!(
                                    "{} · {} ({} {}) · {}/s · {}",
                                    item.peer_name,
                                    format_bytes(item.total_bytes.max(0) as u64),
                                    item.item_count,
                                    if self.is_vi { "tệp" } else { "files" },
                                    format_bytes(item.avg_speed_bps.max(0) as u64),
                                    format_date_time_ms(item.finished_at.unwrap_or(item.started_at)),
                                ))
                                .font(MONO_MEDIUM)
                                .size(10.5)
                                .color(t.text_muted),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            actions,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([10, 12]))
                    .style(inset_box_style(t)),
                );
            }
        }

        let history_card = container(history_col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false));

        column![telemetry_card, active_card, history_card]
            .spacing(16)
            .width(Length::Fill)
            .into()
    }
}
