use std::path::PathBuf;
use std::time::Duration;

use chrono::Utc;
use iced::widget::svg;
use iced::{window, Task};
use mindrop_core::core::types::{
    TransferProgress, TunnelProgressInfo, UpdateDownloadProgress, WebShareSessionInfo,
};
use mindrop_kit::ThemeMode;

use crate::app::format::{
    next_theme_mode, theme_mode_from_str, theme_mode_to_str, ttl_minutes_from_index,
};
use crate::app::state::{Message, MinDropApp, NavTab, WindowKind};
use crate::app::{build_main_window_settings, build_shelf_window_settings};
use crate::engine::{EngineEvent, MinDropHandle};
use crate::platform::{self, compute_shelf_snap_geometry, shared_platform, PlatformCommand};

impl MinDropApp {
    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::WindowOpened(kind, id) => {
                self.windows.insert(id, kind);
                let guard = platform::install_win11_frameless_guard(id, self.theme_mode.is_light())
                    .discard();
                match kind {
                    WindowKind::Main => {
                        self.main_id = Some(id);
                        guard
                    }
                    WindowKind::EdgeShelf => {
                        self.shelf_id = Some(id);
                        Task::batch([
                            guard,
                            window::scale_factor(id).map(Message::ShelfScaleKnown),
                            self.snap_shelf_task(),
                        ])
                    }
                }
            }
            Message::WindowCloseRequested(id) => {
                if self.quitting {
                    return window::close(id);
                }
                match self.windows.get(&id).copied() {
                    Some(WindowKind::Main) => {
                        self.main_visible = false;
                        window::set_mode(id, window::Mode::Hidden)
                    }
                    Some(WindowKind::EdgeShelf) => {
                        self.shelf_expanded = false;
                        self.shelf_pinned = false;
                        self.shelf_inline_qr = false;
                        self.snap_shelf_task()
                    }
                    None => window::close(id),
                }
            }
            Message::WindowClosed(id) => {
                let kind = self.windows.remove(&id);
                if kind == Some(WindowKind::EdgeShelf) {
                    self.shelf_id = None;
                }
                if kind == Some(WindowKind::Main) {
                    self.main_id = None;
                    self.main_visible = false;
                }
                if self.quitting && self.windows.is_empty() {
                    platform::shutdown_platform_runtime();
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximize(id) => window::toggle_maximize(id),
            Message::CloseWindow(id) => self.update(Message::WindowCloseRequested(id)),

            Message::PlatformEvent(cmd) => match cmd {
                PlatformCommand::ShowMain => self.show_main_window(),
                PlatformCommand::ToggleEdgeShelf => self.toggle_edge_shelf_expanded(),
                PlatformCommand::WakeEdgeShelf => self.wake_edge_shelf_from_drag(),
                PlatformCommand::QuitApp => self.begin_graceful_quit(),
            },
            Message::ShutdownComplete => {
                platform::shutdown_platform_runtime();
                let mut tasks: Vec<Task<Message>> = self
                    .windows
                    .keys()
                    .copied()
                    .map(window::close)
                    .collect();
                tasks.push(iced::exit());
                Task::batch(tasks)
            }
            Message::TtlTick => {
                self.now_ms = Utc::now().timestamp_millis();
                if let Some(ws) = &self.webshare {
                    if ws.active && ws.expires_at_ms.is_some_and(|exp| self.now_ms >= exp) {
                        if let Some(handle) = self.engine.clone() {
                            return Task::perform(
                                async move { handle.stop_webshare().await },
                                Message::WebShareRefreshed,
                            );
                        }
                    }
                }
                Task::none()
            }

            // Edge Shelf lifecycle & auto-snap
            Message::ToggleEdgeShelf => {
                if let Some(sid) = self.shelf_id {
                    self.shelf_id = None;
                    self.shelf_expanded = false;
                    self.shelf_pinned = false;
                    self.shelf_inline_qr = false;
                    window::close(sid)
                } else {
                    self.open_edge_shelf(true)
                }
            }
            Message::ShelfScaleKnown(scale) => {
                self.shelf_scale = Some(scale);
                self.snap_shelf_task()
            }
            Message::ShelfExpand => {
                self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
                if self.shelf_id.is_none() {
                    return self.open_edge_shelf(true);
                }
                if !self.shelf_expanded {
                    self.shelf_expanded = true;
                    return self.snap_shelf_task();
                }
                Task::none()
            }
            Message::ShelfCollapse => {
                self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
                self.shelf_pinned = false;
                self.shelf_inline_qr = false;
                self.shelf_expanded = false;
                self.snap_shelf_task()
            }
            Message::ShelfPodEntered => {
                self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
                Task::none()
            }
            Message::ShelfPodExited => {
                if !self.shelf_expanded
                    || self.shelf_pinned
                    || self.shelf_inline_qr
                    || !self.staged.is_empty()
                {
                    return Task::none();
                }
                self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
                let seq = self.shelf_collapse_seq;
                Task::perform(
                    async move {
                        tokio::time::sleep(Duration::from_millis(700)).await;
                        seq
                    },
                    Message::ShelfAutoCollapse,
                )
            }
            Message::ShelfAutoCollapse(seq) => {
                if seq == self.shelf_collapse_seq
                    && self.shelf_expanded
                    && !self.shelf_pinned
                    && !self.shelf_inline_qr
                    && self.staged.is_empty()
                {
                    self.shelf_expanded = false;
                    return self.snap_shelf_task();
                }
                Task::none()
            }
            Message::ShelfTogglePin => {
                self.shelf_pinned = !self.shelf_pinned;
                Task::none()
            }
            Message::ShelfOpenInlineQr => {
                self.shelf_inline_qr = true;
                let active = self.webshare.as_ref().is_some_and(|w| w.active);
                if !active {
                    self.start_webshare_task()
                } else {
                    // Live-sync staged files into existing QR session without changing QR URL!
                    self.sync_webshare_files_task()
                }
            }
            Message::ShelfCloseInlineQr => {
                self.shelf_inline_qr = false;
                Task::none()
            }
            Message::ShelfOpenDashboard => self.show_main_window(),
            Message::BlastClipboardQuick => {
                let clip_text = arboard::Clipboard::new()
                    .ok()
                    .and_then(|mut cb| cb.get_text().ok())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if clip_text.is_empty() {
                    return self.show_toast(
                        if self.is_vi {
                            "Clipboard đang trống."
                        } else {
                            "Clipboard is empty."
                        },
                        true,
                    );
                }
                self.text_draft = clip_text;
                self.send_text_drop_or_webshare()
            }

            // Theme & Language Controls
            Message::CycleThemeMode => {
                let next = next_theme_mode(self.theme_mode);
                self.apply_and_persist_theme(next)
            }
            Message::SetThemeMode(mode) => self.apply_and_persist_theme(mode),
            Message::ToggleLanguage => self.apply_and_persist_language(!self.is_vi),
            Message::SetLanguage(vi) => self.apply_and_persist_language(vi),
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                Task::none()
            }

            // Engine events
            Message::EngineBooted(Ok(ev)) => self.apply_engine_event(ev),
            Message::EngineBooted(Err(err)) => {
                self.boot_error = Some(err.clone());
                self.show_toast(err, true)
            }
            Message::EngineEventReceived(ev) => self.apply_engine_event(ev),
            Message::HistoryRefreshed(rows) => {
                self.history = rows;
                Task::none()
            }
            Message::WebShareRefreshed(info) => {
                self.apply_webshare_info(info);
                Task::none()
            }

            // Staging & File Drop
            Message::PickFiles => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_files()
                        .await
                        .map(|list| list.into_iter().map(|h| h.path().to_path_buf()).collect())
                        .unwrap_or_default()
                },
                Message::FilesPicked,
            ),
            Message::PickFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| vec![h.path().to_path_buf()])
                        .unwrap_or_default()
                },
                Message::FilesPicked,
            ),
            Message::FileHovered(win_id) => {
                self.drag_hover_window = Some(win_id);
                if Some(win_id) == self.shelf_id && !self.shelf_expanded {
                    self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
                    self.shelf_expanded = true;
                    return self.snap_shelf_task();
                }
                Task::none()
            }
            Message::FilesHoveredLeft(_win_id) => {
                self.drag_hover_window = None;
                Task::none()
            }
            Message::FileDropped(_win_id, path) => {
                self.drag_hover_window = None;
                self.inspect_new_paths(vec![path])
            }
            Message::FilesPicked(paths) => {
                if paths.is_empty() {
                    Task::none()
                } else {
                    self.inspect_new_paths(paths)
                }
            }
            Message::PathsInspected(Ok(items)) => {
                for item in items {
                    if !self.staged.iter().any(|s| s.path == item.path) {
                        self.staged.push(item);
                    }
                }
                let msg = if self.is_vi {
                    format!("Đã xếp {} mục vào khay truyền.", self.staged.len())
                } else {
                    format!("Staged {} item(s) for warp drop.", self.staged.len())
                };
                let toast_task = self.show_toast(msg, false);
                if self.webshare.as_ref().is_some_and(|w| w.active) && !self.web_busy {
                    Task::batch([toast_task, self.sync_webshare_files_task()])
                } else {
                    toast_task
                }
            }
            Message::PathsInspected(Err(err)) => self.show_toast(err, true),
            Message::RemoveStaged(idx) => {
                if idx < self.staged.len() {
                    self.staged.remove(idx);
                    if self.webshare.as_ref().is_some_and(|w| w.active) && !self.web_busy {
                        return self.sync_webshare_files_task();
                    }
                }
                Task::none()
            }
            Message::ClearStaged => {
                self.staged.clear();
                if self.webshare.as_ref().is_some_and(|w| w.active) && !self.web_busy {
                    return self.sync_webshare_files_task();
                }
                Task::none()
            }

            // P2P Send, Ticket & Text Drops
            Message::CopyTicket => {
                if let Some(info) = &self.local_info {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(info.p2p_ticket.clone());
                        return self.show_toast(
                            if self.is_vi {
                                "Đã sao chép MinDrop Ticket Pass (Ed25519)."
                            } else {
                                "Copied MinDrop Ed25519 Ticket Pass."
                            },
                            false,
                        );
                    }
                }
                Task::none()
            }
            Message::OpenTicketQrModal => {
                if let Some(info) = &self.local_info {
                    if self.ticket_qr_handle.is_none() && !info.p2p_ticket.is_empty() {
                        let svg_str = MinDropHandle::qr_svg_for(&info.p2p_ticket);
                        if !svg_str.is_empty() {
                            self.ticket_qr_handle =
                                Some(svg::Handle::from_memory(svg_str.into_bytes()));
                        }
                    }
                    self.show_ticket_qr_modal = true;
                }
                Task::none()
            }
            Message::CloseTicketQrModal => {
                self.show_ticket_qr_modal = false;
                Task::none()
            }
            Message::TargetInputChanged(v) => {
                self.target_input = v;
                Task::none()
            }
            Message::SelectPeerTarget(id) => {
                self.target_input = id;
                self.show_toast(
                    if self.is_vi {
                        "Đã chọn thiết bị đích P2P."
                    } else {
                        "Selected P2P target peer."
                    },
                    false,
                )
            }
            Message::SendStagedToPeer(endpoint_id) => {
                self.target_input = endpoint_id.clone();
                self.send_staged_to_target(endpoint_id)
            }
            Message::SendStagedFiles => {
                let target = self.target_input.trim().to_string();
                self.send_staged_to_target(target)
            }
            Message::RetrySendTransfer(tid) => {
                let Some((target, paths)) = self.last_send_jobs.get(&tid).cloned() else {
                    return self.show_toast(
                        if self.is_vi {
                            "Không tìm thấy thông tin luồng gửi để thử lại."
                        } else {
                            "Original send job metadata not found for retry."
                        },
                        true,
                    );
                };
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        handle
                            .send_files(target.clone(), paths.clone())
                            .await
                            .map(|new_tid| (new_tid, target, paths))
                    },
                    Message::SendFilesDone,
                )
            }
            Message::SendFilesDone(Ok((tid, target, paths))) => {
                self.last_send_jobs.insert(tid.clone(), (target, paths));
                self.staged.clear();
                self.active_tab = NavTab::Transfers;
                let msg = if self.is_vi {
                    format!("Đã khởi chạy luồng QUIC #{}.", &tid[..tid.len().min(8)])
                } else {
                    format!("Started QUIC transfer #{}.", &tid[..tid.len().min(8)])
                };
                self.show_toast(msg, false)
            }
            Message::SendFilesDone(Err(err)) => self.show_toast(err, true),

            Message::TextDraftChanged(v) => {
                self.text_draft = v;
                Task::none()
            }
            Message::PasteClipboardToText => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    if let Ok(clip) = cb.get_text() {
                        if !clip.trim().is_empty() {
                            self.text_draft = clip;
                        }
                    }
                }
                Task::none()
            }
            Message::SendTextDrop => self.send_text_drop_or_webshare(),
            Message::SendTextDone(Ok(item)) => {
                self.text_draft.clear();
                self.text_drops.insert(0, item);
                self.show_toast(
                    if self.is_vi {
                        "Đã gửi văn bản P2P tức thì."
                    } else {
                        "Instant P2P text drop sent."
                    },
                    false,
                )
            }
            Message::SendTextDone(Err(err)) => self.show_toast(err, true),
            Message::CopyTextContent(content) => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(content);
                    return self.show_toast(
                        if self.is_vi {
                            "Đã sao chép văn bản vào Clipboard."
                        } else {
                            "Copied text to clipboard."
                        },
                        false,
                    );
                }
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                platform::open_url_in_browser(&url);
                Task::none()
            }
            Message::DeleteTextDrop(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.delete_text_drop(id).await },
                    Message::TextDropsUpdated,
                )
            }
            Message::ClearTextDrops => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.clear_text_drops().await },
                    Message::TextDropsCleared,
                )
            }
            Message::TextDropsUpdated(Ok(list)) => {
                self.text_drops = list;
                Task::none()
            }
            Message::TextDropsUpdated(Err(err)) => self.show_toast(err, true),
            Message::TextDropsCleared(Ok(())) => {
                self.text_drops.clear();
                self.show_toast(
                    if self.is_vi {
                        "Đã xóa toàn bộ lịch sử văn bản."
                    } else {
                        "Cleared all text drops."
                    },
                    false,
                )
            }
            Message::TextDropsCleared(Err(err)) => self.show_toast(err, true),

            // Incoming offers & transfers
            Message::RespondOffer {
                transfer_id,
                accept,
                trust,
            } => {
                self.pending_offer = self.offer_queue.pop_front();
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.respond_offer(transfer_id, accept, trust).await },
                    Message::OfferResponded,
                )
            }
            Message::OfferResponded(Ok(maybe_trusted)) => {
                if let Some(list) = maybe_trusted {
                    self.trusted = list;
                }
                Task::none()
            }
            Message::OfferResponded(Err(err)) => self.show_toast(err, true),

            Message::PauseTransfer(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.pause_transfer(id).await },
                    Message::TransferControlDone,
                )
            }
            Message::ResumeTransfer(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.resume_transfer(id).await },
                    Message::TransferControlDone,
                )
            }
            Message::CancelTransfer(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.cancel_transfer(id).await },
                    Message::TransferControlDone,
                )
            }
            Message::DismissCompletedTransfers => {
                self.active_transfers
                    .retain(|_, tr| matches!(tr.status.as_str(), "pending" | "active" | "paused"));
                if let Some(handle) = self.engine.clone() {
                    return Task::perform(
                        async move {
                            handle.dismiss_completed_transfers().await;
                            Ok(())
                        },
                        Message::TransferControlDone,
                    );
                }
                Task::none()
            }
            Message::TransferControlDone(Err(err)) => self.show_toast(err, true),
            Message::TransferControlDone(Ok(())) => Task::none(),
            Message::OpenFolder(path) => {
                platform::open_in_explorer(&path);
                Task::none()
            }
            Message::HistorySearchChanged(q) => {
                self.history_query = q;
                Task::none()
            }
            Message::DeleteHistoryItem(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.delete_history_item(id).await },
                    Message::HistoryItemDeleted,
                )
            }
            Message::HistoryItemDeleted(Ok(rows)) => {
                self.history = rows;
                Task::none()
            }
            Message::HistoryItemDeleted(Err(err)) => self.show_toast(err, true),
            Message::ClearHistory => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.clear_history().await },
                    Message::HistoryCleared,
                )
            }
            Message::HistoryCleared(Ok(())) => {
                self.history.clear();
                self.show_toast(
                    if self.is_vi {
                        "Đã xóa lịch sử truyền tệp."
                    } else {
                        "Cleared transfer history."
                    },
                    false,
                )
            }
            Message::HistoryCleared(Err(err)) => self.show_toast(err, true),

            // Web Share Portal (LAN Adapter + 4G/5G Quick Tunnel + TTL + Live Sync)
            Message::SetWebModeWan(wan) => {
                if wan && self.settings.lan_only {
                    self.web_mode_wan = false;
                    return self.show_toast(
                        if self.is_vi {
                            "Hãy tắt chế độ 'Chỉ mạng LAN' trước khi bật 4G/5G HTTPS!"
                        } else {
                            "Disable 'LAN Only' mode first to enable 4G/5G HTTPS!"
                        },
                        true,
                    );
                }
                self.web_mode_wan = wan;
                if wan {
                    self.web_pin_required = true;
                }
                Task::none()
            }
            Message::SelectLanInterface(ip) => {
                self.selected_interface_ip = Some(ip.clone());
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { Ok(handle.set_webshare_interface(ip).await) },
                    Message::WebShareUpdated,
                )
            }
            Message::SetWebTtl(idx) => {
                self.web_ttl_index = idx.min(2);
                Task::none()
            }
            Message::ToggleWebPin => {
                self.web_pin_required = !self.web_pin_required;
                Task::none()
            }
            Message::ToggleWebUpload => {
                self.web_allow_upload = !self.web_allow_upload;
                Task::none()
            }
            Message::ToggleWebBurn => {
                self.web_burn_after_read = !self.web_burn_after_read;
                Task::none()
            }
            Message::StartWebShare => {
                if self.web_busy {
                    return Task::none();
                }
                self.start_webshare_task()
            }
            Message::SyncWebShareFiles => {
                if self.web_busy {
                    return Task::none();
                }
                if self.webshare.as_ref().is_some_and(|w| w.active) {
                    self.sync_webshare_files_task()
                } else {
                    self.start_webshare_task()
                }
            }
            Message::StopWebShare => {
                if self.web_busy {
                    return Task::none();
                }
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                self.web_busy = true;
                Task::perform(
                    async move { Ok(handle.stop_webshare().await) },
                    Message::WebShareUpdated,
                )
            }
            Message::WebShareUpdated(Ok(info)) => {
                self.web_busy = false;
                let tunnel_err = info.tunnel_error.clone();
                let tunnel_status = info.tunnel_status.clone();
                if tunnel_status == "connected" {
                    self.tunnel_binary_installed = true;
                }
                self.apply_webshare_info(info);
                if tunnel_status == "error" {
                    if let Some(err) = tunnel_err {
                        return self.show_toast(err, true);
                    }
                }
                Task::none()
            }
            Message::WebShareUpdated(Err(err)) => {
                self.web_busy = false;
                self.show_toast(err, true)
            }
            Message::CopyWebUrl => {
                if let Some(ws) = &self.webshare {
                    if !ws.active_url.is_empty() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(ws.active_url.clone());
                            return self.show_toast(
                                if self.is_vi {
                                    "Đã sao chép liên kết cổng Web Share."
                                } else {
                                    "Copied Web Share portal URL."
                                },
                                false,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::WebPushDraftChanged(v) => {
                self.web_push_draft = v;
                Task::none()
            }
            Message::PushWebText => {
                let content = self.web_push_draft.trim().to_string();
                if content.is_empty() {
                    return Task::none();
                }
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.push_webshare_text(content).await },
                    Message::WebTextPushed,
                )
            }
            Message::WebTextPushed(Ok(record)) => {
                self.web_push_draft.clear();
                self.text_draft.clear();
                self.text_drops.insert(0, record);
                self.show_toast(
                    if self.is_vi {
                        "Đã đẩy văn bản sang trình duyệt điện thoại!"
                    } else {
                        "Pushed live text to phone browser!"
                    },
                    false,
                )
            }
            Message::WebTextPushed(Err(err)) => self.show_toast(err, true),

            // Trusted Devices
            Message::TrustPeer(peer) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        handle
                            .trust_peer(peer.endpoint_id, peer.alias, peer.os_name)
                            .await
                    },
                    Message::TrustedUpdated,
                )
            }
            Message::SelectTrustedTarget(endpoint_id) => {
                self.target_input = endpoint_id;
                self.active_tab = NavTab::DropRadar;
                self.show_toast(
                    if self.is_vi {
                        "Đã chọn thiết bị tin cậy làm đích gửi P2P."
                    } else {
                        "Selected trusted device as P2P target."
                    },
                    false,
                )
            }
            Message::SendStagedToTrusted(endpoint_id) => {
                self.target_input = endpoint_id.clone();
                self.send_staged_to_target(endpoint_id)
            }
            Message::ToggleTrustedAutoAccept(endpoint_id) => {
                let Some(dev) = self.trusted.iter().find(|d| d.endpoint_id == endpoint_id) else {
                    return Task::none();
                };
                let next_files = !dev.auto_accept_files;
                let clip = dev.auto_copy_clipboard;
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        handle
                            .update_trusted_permissions(endpoint_id, next_files, clip)
                            .await
                    },
                    Message::TrustedUpdated,
                )
            }
            Message::ToggleTrustedAutoCopy(endpoint_id) => {
                let Some(dev) = self.trusted.iter().find(|d| d.endpoint_id == endpoint_id) else {
                    return Task::none();
                };
                let files = dev.auto_accept_files;
                let next_clip = !dev.auto_copy_clipboard;
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        handle
                            .update_trusted_permissions(endpoint_id, files, next_clip)
                            .await
                    },
                    Message::TrustedUpdated,
                )
            }
            Message::RemoveTrusted(id) => {
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move { handle.remove_trusted(id).await },
                    Message::TrustedUpdated,
                )
            }
            Message::TrustedUpdated(Ok(list)) => {
                self.trusted = list;
                Task::none()
            }
            Message::TrustedUpdated(Err(err)) => self.show_toast(err, true),

            // Settings & Windows Startup
            Message::DeviceNameChanged(v) => {
                self.device_name_draft = v;
                Task::none()
            }
            Message::BandwidthDraftChanged(v) => {
                self.bandwidth_draft = v;
                Task::none()
            }
            Message::PickDownloadDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::DownloadDirPicked,
            ),
            Message::DownloadDirPicked(Some(dir)) => {
                self.settings.download_dir = dir.to_string_lossy().into_owned();
                self.persist_current_settings()
            }
            Message::DownloadDirPicked(None) => Task::none(),
            Message::ToggleLanOnly => {
                self.settings.lan_only = !self.settings.lan_only;
                if self.settings.lan_only {
                    self.web_mode_wan = false;
                }
                self.persist_current_settings()
            }
            Message::ToggleAutoAccept => {
                self.settings.auto_accept_trusted = !self.settings.auto_accept_trusted;
                self.persist_current_settings()
            }
            Message::ToggleAutoCopyClipboard => {
                self.settings.auto_copy_trusted_clipboard =
                    !self.settings.auto_copy_trusted_clipboard;
                self.persist_current_settings()
            }
            Message::ToggleAutoCheckUpdates => {
                self.settings.auto_check_updates = !self.settings.auto_check_updates;
                self.persist_current_settings()
            }
            Message::ToggleShelfEnabled => {
                self.settings.shelf_enabled = !self.settings.shelf_enabled;
                self.sync_platform_settings();
                let shelf_task = self.sync_shelf_window_with_settings();
                let save_task = self.persist_current_settings();
                Task::batch([shelf_task, save_task])
            }
            Message::ToggleShelfAutoWake => {
                self.settings.shelf_auto_wake = !self.settings.shelf_auto_wake;
                self.sync_platform_settings();
                self.persist_current_settings()
            }
            Message::SetShelfSide(side) => {
                self.settings.shelf_side = if side == "left" {
                    "left".into()
                } else {
                    "right".into()
                };
                self.sync_platform_settings();
                let snap = self.snap_shelf_task();
                let save = self.persist_current_settings();
                Task::batch([snap, save])
            }
            Message::SetParallelStreams(n) => {
                self.settings.parallel_streams = n.clamp(1, 4);
                self.persist_current_settings()
            }
            Message::ToggleStartupWithWindows => {
                let target = !self.startup_enabled;
                match platform::set_startup_enabled(target) {
                    Ok(actual) => {
                        self.startup_enabled = actual;
                        self.show_toast(
                            if actual {
                                if self.is_vi {
                                    "Đã bật Khởi động cùng Windows (chạy ẩn vào khay hệ thống)."
                                } else {
                                    "Enabled Launch with Windows (starts minimized to System Tray)."
                                }
                            } else if self.is_vi {
                                "Đã tắt Khởi động cùng Windows."
                            } else {
                                "Disabled Launch with Windows."
                            },
                            false,
                        )
                    }
                    Err(err) => self.show_toast(err, true),
                }
            }
            Message::SaveSettings => {
                let bw_trimmed = self.bandwidth_draft.trim();
                let parsed_bw = if bw_trimmed.is_empty() {
                    0u32
                } else {
                    match bw_trimmed.parse::<u32>() {
                        Ok(v) => v,
                        Err(_) => {
                            return self.show_toast(
                                if self.is_vi {
                                    "Giới hạn băng thông phải là số nguyên không âm (Mbps)."
                                } else {
                                    "Bandwidth cap must be a non-negative integer (Mbps)."
                                },
                                true,
                            );
                        }
                    }
                };
                if !self.device_name_draft.trim().is_empty() {
                    self.settings.device_name = self.device_name_draft.trim().to_string();
                }
                self.settings.bandwidth_limit_mbps = parsed_bw;
                self.bandwidth_draft = parsed_bw.to_string();
                self.persist_current_settings()
            }
            Message::SettingsSaved(Ok((saved, maybe_info))) => {
                self.settings = saved;
                if let Some(info) = maybe_info {
                    self.local_info = Some(info);
                    self.ticket_qr_handle = None; // refresh ticket QR if device name or mode changed
                }
                self.sync_platform_settings();
                self.show_toast(
                    if self.is_vi {
                        "Đã lưu cấu hình MinDrop."
                    } else {
                        "Saved MinDrop settings."
                    },
                    false,
                )
            }
            Message::SettingsSaved(Err(err)) => self.show_toast(err, true),

            // In-App Auto-Updater
            Message::CheckForUpdates(silent) => {
                if self.update_checking {
                    return Task::none();
                }
                if self.settings.lan_only {
                    if silent {
                        return Task::none();
                    }
                    return self.show_toast(
                        if self.is_vi {
                            "Đang bật 'Chỉ mạng LAN' — tắt chế độ này để kiểm tra cập nhật."
                        } else {
                            "LAN Only is enabled — disable it to check for updates."
                        },
                        true,
                    );
                }
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                self.update_checking = true;
                Task::perform(
                    async move {
                        if silent {
                            tokio::time::sleep(Duration::from_secs(3)).await;
                        }
                        handle.check_for_updates().await
                    },
                    move |res| Message::UpdateCheckDone(silent, res),
                )
            }
            Message::UpdateCheckDone(silent, Ok(res)) => {
                self.update_checking = false;
                let has_update = res.update_available;
                let latest = res.latest_version.clone();
                self.update_check = Some(res);
                if has_update {
                    self.update_banner_dismissed = false;
                    self.show_toast(
                        if self.is_vi {
                            format!("Đã có MinDrop v{latest} mới!")
                        } else {
                            format!("MinDrop v{latest} is available!")
                        },
                        false,
                    )
                } else if !silent {
                    self.show_toast(
                        if self.is_vi {
                            format!("Bạn đang dùng phiên bản mới nhất (v{}).", env!("CARGO_PKG_VERSION"))
                        } else {
                            format!("You are up to date (v{}).", env!("CARGO_PKG_VERSION"))
                        },
                        false,
                    )
                } else {
                    Task::none()
                }
            }
            Message::UpdateCheckDone(silent, Err(err)) => {
                self.update_checking = false;
                if silent {
                    Task::none()
                } else {
                    self.show_toast(err, true)
                }
            }
            Message::StartDownloadUpdate => {
                if matches!(
                    self.update_progress.status.as_str(),
                    "downloading" | "verifying"
                ) {
                    return Task::none();
                }
                let Some((version, min_supported, asset)) = self
                    .update_check
                    .as_ref()
                    .and_then(|c| {
                        c.asset.clone().map(|a| {
                            (c.latest_version.clone(), c.min_supported_version.clone(), a)
                        })
                    })
                else {
                    return self.show_toast(
                        if self.is_vi {
                            "Không tìm thấy gói cài đặt Windows x64 trong bản phát hành."
                        } else {
                            "No Windows x64 installer asset found in manifest."
                        },
                        true,
                    );
                };
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                self.update_progress = UpdateDownloadProgress {
                    status: "downloading".into(),
                    downloaded_bytes: 0,
                    total_bytes: Some(asset.size_bytes),
                    percent: Some(0.0),
                    installer_path: None,
                    error: None,
                };
                Task::perform(
                    async move { handle.download_update(version, min_supported, asset).await },
                    Message::UpdateDownloadFinished,
                )
            }
            Message::CancelDownloadUpdate => {
                self.update_progress = UpdateDownloadProgress::idle();
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        handle.cancel_update_download().await;
                        Ok(())
                    },
                    Message::TransferControlDone,
                )
            }
            Message::UpdateDownloadFinished(Ok(path)) => {
                self.update_progress.status = "ready".into();
                self.update_progress.percent = Some(100.0);
                self.update_progress.installer_path = Some(path.to_string_lossy().to_string());
                self.show_toast(
                    if self.is_vi {
                        "Đã xác minh Ed25519 + SHA-256 thành công! Nhấn 'Cài đặt bản mới' để cập nhật."
                    } else {
                        "Installer Ed25519 + SHA-256 verified! Click 'Install Update' to apply."
                    },
                    false,
                )
            }
            Message::UpdateDownloadFinished(Err(err)) => {
                self.update_progress.status = "error".into();
                self.update_progress.error = Some(err.clone());
                self.show_toast(err, true)
            }
            Message::ApplyDownloadedUpdate => {
                let Some(path_str) = self.update_progress.installer_path.clone() else {
                    return Task::none();
                };
                let Some(handle) = self.engine.clone() else {
                    return Task::none();
                };
                match handle.apply_downloaded_update(&PathBuf::from(&path_str)) {
                    Ok(()) => self.begin_graceful_quit(),
                    Err(err) => self.show_toast(err, true),
                }
            }
            Message::DismissUpdateBanner => {
                self.update_banner_dismissed = true;
                Task::none()
            }

            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::AutoDismissToast(seq) => {
                if seq == self.toast_seq {
                    self.toast = None;
                }
                Task::none()
            }
            Message::QaTriggerCapture => {
                if let Some(id) = self.main_id {
                    window::screenshot(id).map(Message::QaScreenshotCaptured)
                } else {
                    iced::exit()
                }
            }
            Message::QaScreenshotCaptured(shot) => {
                if let Some(path) = self.qa_capture_path.take() {
                    let w = shot.size.width;
                    let h = shot.size.height;
                    if let Some(img) =
                        ::image::RgbaImage::from_raw(w, h, shot.rgba.to_vec())
                    {
                        let _ = img.save(&path);
                    }
                }
                iced::exit()
            }
        }
    }

    fn apply_engine_event(&mut self, ev: EngineEvent) -> Task<Message> {
        match ev {
            EngineEvent::Ready(payload) => {
                let p = *payload;
                self.boot_error = None;
                if self.qa_capture_path.is_some() {
                    self.theme_mode = if self.qa_light {
                        ThemeMode::WarmPorcelain
                    } else {
                        ThemeMode::SequoiaDark
                    };
                } else {
                    self.theme_mode = theme_mode_from_str(&p.settings.theme);
                }
                self.is_vi = p.settings.language != "en";
                self.device_name_draft = p.settings.device_name.clone();
                self.bandwidth_draft = p.settings.bandwidth_limit_mbps.to_string();
                self.local_info = Some(p.local_info);
                self.settings = p.settings;
                self.peers = p.peers;
                self.history = p.history;
                self.text_drops = p.text_drops;
                self.trusted = p.trusted;
                self.tunnel_binary_installed = p.tunnel_binary_installed;
                self.apply_webshare_info(p.webshare);
                self.sync_platform_settings();

                let mut tasks = Vec::new();
                tasks.push(self.sync_frameless_window_guards());
                if self.settings.shelf_enabled
                    && self.shelf_id.is_none()
                    && self.qa_capture_path.is_none()
                {
                    tasks.push(self.open_edge_shelf(false));
                }
                if !self.webshare.as_ref().is_some_and(|w| w.active) {
                    tasks.push(self.start_webshare_task());
                }
                if self.settings.auto_check_updates && !self.settings.lan_only {
                    tasks.push(Task::done(Message::CheckForUpdates(true)));
                }
                Task::batch(tasks)
            }
            EngineEvent::BootError(err) => {
                self.boot_error = Some(err.clone());
                self.show_toast(err, true)
            }
            EngineEvent::PeersChanged(peers) => {
                self.peers = peers;
                Task::none()
            }
            EngineEvent::TransferProgress(prog_box) => {
                let prog = *prog_box;
                let is_terminal =
                    matches!(prog.status.as_str(), "completed" | "cancelled" | "failed");
                let completed_recv =
                    prog.status == "completed" && prog.direction == "receive";
                let completed_file = prog.current_file.clone();

                if prog.status == "active" {
                    let norm = ((prog.speed_bps as f64) / (250.0 * 1024.0 * 1024.0))
                        .clamp(0.04, 0.98) as f32;
                    self.speed_history.push(norm);
                    if self.speed_history.len() > 28 {
                        self.speed_history.remove(0);
                    }
                }
                self.active_transfers.insert(prog.id.clone(), prog);

                let mut tasks = Vec::new();
                if is_terminal {
                    if let Some(handle) = self.engine.clone() {
                        tasks.push(Task::perform(
                            async move { handle.refresh_history().await },
                            Message::HistoryRefreshed,
                        ));
                    }
                    if completed_recv {
                        let msg = if self.is_vi {
                            format!("Đã nhận xong: {completed_file}")
                        } else {
                            format!("Received: {completed_file}")
                        };
                        tasks.push(self.show_toast(msg, false));
                    }
                }
                Task::batch(tasks)
            }
            EngineEvent::IncomingOffer(offer_box) => {
                let offer = *offer_box;
                if self.pending_offer.is_none() {
                    self.pending_offer = Some(offer);
                } else {
                    self.offer_queue.push_back(offer);
                }
                self.show_main_window()
            }
            EngineEvent::TextReceived(item) => {
                let peer = item.peer_name.clone();
                let auto_copied = item.auto_copied;
                if auto_copied {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(item.content.clone());
                    }
                }
                self.text_drops.insert(0, item);
                let msg = if auto_copied {
                    if self.is_vi {
                        format!("Đã nhận & tự chép văn bản từ {peer}")
                    } else {
                        format!("Received & copied text from {peer}")
                    }
                } else if self.is_vi {
                    format!("Nhận văn bản mới từ {peer}")
                } else {
                    format!("New text drop from {peer}")
                };
                self.show_toast(msg, false)
            }
            EngineEvent::TunnelProgress(tp) => {
                if tp.status == "connected" {
                    self.tunnel_binary_installed = true;
                }
                self.tunnel_progress = tp;
                Task::none()
            }
            EngineEvent::WebShareChanged(info_box) => {
                self.apply_webshare_info(*info_box);
                Task::none()
            }
            EngineEvent::UpdateProgress(up) => {
                self.update_progress = up;
                Task::none()
            }
        }
    }

    pub fn apply_webshare_info(&mut self, info: WebShareSessionInfo) {
        self.now_ms = Utc::now().timestamp_millis();
        if !info.selected_interface.is_empty() {
            self.selected_interface_ip = Some(info.selected_interface.clone());
        }
        if info.active && !info.qr_svg.is_empty() {
            if self.webshare_qr_cached_url != info.active_url || self.webshare_qr_handle.is_none() {
                self.webshare_qr_cached_url = info.active_url.clone();
                self.webshare_qr_handle =
                    Some(svg::Handle::from_memory(info.qr_svg.as_bytes().to_vec()));
            }
        } else {
            self.webshare_qr_cached_url.clear();
            self.webshare_qr_handle = None;
        }
        if info.tunnel_status != "downloading_binary" && info.tunnel_status != "starting" {
            self.tunnel_progress = TunnelProgressInfo {
                status: info.tunnel_status.clone(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: if info.tunnel_status == "connected" {
                    Some(100.0)
                } else {
                    None
                },
                public_url: info.wan_url.clone(),
                error: info.tunnel_error.clone(),
            };
        }
        self.webshare = Some(info);
    }

    fn sync_platform_settings(&self) {
        if let Some(shared) = shared_platform() {
            shared.set_shelf_config(
                self.settings.shelf_enabled,
                self.settings.shelf_auto_wake,
                &self.settings.shelf_side,
            );
            shared.set_language(self.is_vi);
        }
    }

    fn sync_shelf_window_with_settings(&mut self) -> Task<Message> {
        if self.settings.shelf_enabled {
            if self.shelf_id.is_none() {
                self.open_edge_shelf(false)
            } else {
                self.snap_shelf_task()
            }
        } else if let Some(sid) = self.shelf_id.take() {
            self.shelf_expanded = false;
            self.shelf_pinned = false;
            self.shelf_inline_qr = false;
            window::close(sid)
        } else {
            Task::none()
        }
    }

    fn show_main_window(&mut self) -> Task<Message> {
        if let Some(id) = self.main_id {
            self.main_visible = true;
            Task::batch([
                window::set_mode(id, window::Mode::Windowed),
                window::minimize(id, false),
                window::gain_focus(id),
            ])
        } else {
            let (id, open_task) = window::open(build_main_window_settings(true));
            self.windows.insert(id, WindowKind::Main);
            self.main_id = Some(id);
            self.main_visible = true;
            open_task.map(|id| Message::WindowOpened(WindowKind::Main, id))
        }
    }

    fn open_edge_shelf(&mut self, expanded: bool) -> Task<Message> {
        self.shelf_expanded = expanded;
        let (pos, sz) =
            compute_shelf_snap_geometry(&self.settings.shelf_side, expanded, self.shelf_scale);
        let settings = build_shelf_window_settings(pos, sz);
        let (id, open_task) = window::open(settings);
        self.windows.insert(id, WindowKind::EdgeShelf);
        self.shelf_id = Some(id);
        open_task.map(|id| Message::WindowOpened(WindowKind::EdgeShelf, id))
    }

    fn snap_shelf_task(&self) -> Task<Message> {
        let Some(id) = self.shelf_id else {
            return Task::none();
        };
        let (pos, sz) = compute_shelf_snap_geometry(
            &self.settings.shelf_side,
            self.shelf_expanded,
            self.shelf_scale,
        );
        Task::batch([
            window::resize(id, sz),
            window::move_to(id, pos),
            window::set_level(id, window::Level::AlwaysOnTop),
        ])
    }

    fn toggle_edge_shelf_expanded(&mut self) -> Task<Message> {
        self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
        if self.shelf_id.is_none() {
            return self.open_edge_shelf(true);
        }
        if self.shelf_expanded && self.shelf_pinned {
            self.shelf_pinned = false;
        }
        self.shelf_expanded = !self.shelf_expanded;
        if !self.shelf_expanded {
            self.shelf_inline_qr = false;
        }
        self.snap_shelf_task()
    }

    fn wake_edge_shelf_from_drag(&mut self) -> Task<Message> {
        self.shelf_collapse_seq = self.shelf_collapse_seq.wrapping_add(1);
        if self.shelf_id.is_none() {
            return self.open_edge_shelf(true);
        }
        if !self.shelf_expanded {
            self.shelf_expanded = true;
            return self.snap_shelf_task();
        }
        Task::none()
    }

    fn begin_graceful_quit(&mut self) -> Task<Message> {
        if self.quitting {
            return Task::none();
        }
        self.quitting = true;
        if let Some(handle) = self.engine.clone() {
            Task::perform(
                async move {
                    let _ = tokio::time::timeout(Duration::from_secs(2), handle.shutdown()).await;
                },
                |()| Message::ShutdownComplete,
            )
        } else {
            Task::done(Message::ShutdownComplete)
        }
    }

    fn sync_frameless_window_guards(&self) -> Task<Message> {
        let is_light = self.theme_mode.is_light();
        let tasks: Vec<Task<Message>> = self
            .windows
            .keys()
            .copied()
            .map(|id| platform::install_win11_frameless_guard(id, is_light).discard())
            .collect();
        Task::batch(tasks)
    }

    fn apply_and_persist_theme(&mut self, mode: ThemeMode) -> Task<Message> {
        self.theme_mode = mode;
        self.settings.theme = theme_mode_to_str(mode).into();
        Task::batch([
            self.sync_frameless_window_guards(),
            self.persist_current_settings(),
        ])
    }

    fn apply_and_persist_language(&mut self, is_vi: bool) -> Task<Message> {
        self.is_vi = is_vi;
        self.settings.language = if is_vi { "vi".into() } else { "en".into() };
        self.sync_platform_settings();
        self.persist_current_settings()
    }

    fn persist_current_settings(&self) -> Task<Message> {
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };
        let updated = self.settings.clone();
        Task::perform(
            async move { handle.save_settings(updated).await },
            Message::SettingsSaved,
        )
    }

    fn inspect_new_paths(&self, paths: Vec<PathBuf>) -> Task<Message> {
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { handle.inspect_paths(paths).await },
            Message::PathsInspected,
        )
    }

    fn send_staged_to_target(&mut self, target: String) -> Task<Message> {
        if target.is_empty() || self.staged.is_empty() {
            return self.show_toast(
                if self.is_vi {
                    "Cần chọn thiết bị đích / dán Ticket và xếp ít nhất 1 tệp."
                } else {
                    "Select a peer or paste a ticket and stage at least 1 file."
                },
                true,
            );
        }
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };
        let paths: Vec<PathBuf> = self.staged.iter().map(|s| PathBuf::from(&s.path)).collect();
        Task::perform(
            async move {
                handle
                    .send_files(target.clone(), paths.clone())
                    .await
                    .map(|tid| (tid, target, paths))
            },
            Message::SendFilesDone,
        )
    }

    fn send_text_drop_or_webshare(&mut self) -> Task<Message> {
        let content = self.text_draft.trim().to_string();
        if content.is_empty() {
            return Task::none();
        }
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };

        let target = if !self.target_input.trim().is_empty() {
            Some(self.target_input.trim().to_string())
        } else {
            self.peers.first().map(|p| p.endpoint_id.clone())
        };

        if let Some(target_id) = target {
            Task::perform(
                async move { handle.send_text(target_id, content).await },
                Message::SendTextDone,
            )
        } else if self.webshare.as_ref().is_some_and(|w| w.active) {
            Task::perform(
                async move { handle.push_webshare_text(content).await },
                Message::WebTextPushed,
            )
        } else {
            self.show_toast(
                if self.is_vi {
                    "Chưa có thiết bị đích — hãy bật MinDrop Pass QR hoặc dán mã Ticket P2P."
                } else {
                    "No target peer — activate QR Pass or paste a P2P Ticket."
                },
                true,
            )
        }
    }

    fn start_webshare_task(&mut self) -> Task<Message> {
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };
        self.web_busy = true;
        let paths: Vec<PathBuf> = self.staged.iter().map(|s| PathBuf::from(&s.path)).collect();
        let mode = if self.web_mode_wan { "wan" } else { "lan" }.to_string();
        let pin = self.web_pin_required;
        let upload = self.web_allow_upload;
        let burn = self.web_burn_after_read;
        let ttl = ttl_minutes_from_index(self.web_ttl_index);
        let iface = self.selected_interface_ip.clone();
        if self.web_mode_wan {
            self.tunnel_progress = TunnelProgressInfo {
                status: if self.tunnel_binary_installed {
                    "starting".into()
                } else {
                    "downloading_binary".into()
                },
                downloaded_bytes: 0,
                total_bytes: None,
                percent: if self.tunnel_binary_installed {
                    None
                } else {
                    Some(0.0)
                },
                public_url: None,
                error: None,
            };
        }
        Task::perform(
            async move {
                handle
                    .start_webshare(paths, mode, pin, upload, burn, ttl, iface)
                    .await
            },
            Message::WebShareUpdated,
        )
    }

    fn sync_webshare_files_task(&mut self) -> Task<Message> {
        let Some(handle) = self.engine.clone() else {
            return Task::none();
        };
        let paths: Vec<PathBuf> = self.staged.iter().map(|s| PathBuf::from(&s.path)).collect();
        Task::perform(
            async move { handle.update_webshare_files(paths).await },
            Message::WebShareUpdated,
        )
    }

    pub fn show_toast(&mut self, msg: impl Into<String>, is_err: bool) -> Task<Message> {
        self.toast = Some((msg.into(), is_err));
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(3600)).await;
                seq
            },
            Message::AutoDismissToast,
        )
    }

    pub fn primary_active_transfer(&self) -> Option<&TransferProgress> {
        self.active_transfers
            .values()
            .find(|tr| tr.status == "active" || tr.status == "pending")
            .or_else(|| self.active_transfers.values().find(|tr| tr.status == "paused"))
    }
}
