use std::path::PathBuf;

use eframe::egui::{
    self, Align, CornerRadius, FontId, Frame, Id, Layout, Margin, Pos2, RichText, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use lunar_app::ftp::{
    Entry, EntryKind, FtpCancelToken, FtpTransferKind, FtpUploadResult, join_ftp_path,
    normalize_ftp_path, parent_ftp_path,
};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, ModalResult, ModalSpec, ModalTone};

const LUA_SCRIPTS_DIR: &str = "/APM/scripts";

#[derive(Debug, Clone)]
struct PendingDelete {
    remote_path: String,
    is_dir: bool,
}

#[derive(Debug, Clone)]
struct PendingLuaUpload {
    local_path: PathBuf,
    file_name: String,
    remote_path: String,
}

/// UI state for the MAVFTP Files & Lua Scripts tab inside Analysis.
pub struct FilesPageState {
    pub current_path: String,
    pub path_input: String,
    pub entries: Vec<Entry>,
    pub listing: bool,
    pub loaded_once: bool,
    pub error: Option<String>,
    pub info_banner: Option<(bool, String)>,
    pub last_upload: Option<FtpUploadResult>,

    list_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<Vec<Entry>, String>>>,
    download_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<usize, String>>>,
    download_target: Option<String>,
    upload_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<FtpUploadResult, String>>>,
    action_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<(), String>>>,
    pending_refresh_after_action: bool,
    active_cancel: Option<FtpCancelToken>,
    navigating_to_scripts: bool,

    // Modals
    show_new_folder_modal: bool,
    new_folder_name: String,
    pending_delete: Option<PendingDelete>,
    show_create_scripts_modal: bool,
    pending_lua_upload: Option<PendingLuaUpload>,
}

impl Default for FilesPageState {
    fn default() -> Self {
        Self {
            current_path: "/".to_string(),
            path_input: "/".to_string(),
            entries: Vec::new(),
            listing: false,
            loaded_once: false,
            error: None,
            info_banner: None,
            last_upload: None,
            list_rx: None,
            download_rx: None,
            download_target: None,
            upload_rx: None,
            action_rx: None,
            pending_refresh_after_action: false,
            active_cancel: None,
            navigating_to_scripts: false,
            show_new_folder_modal: false,
            new_folder_name: String::new(),
            pending_delete: None,
            show_create_scripts_modal: false,
            pending_lua_upload: None,
        }
    }
}

fn find_scr_enable_value(snapshot: &SessionSnapshot) -> Option<f64> {
    snapshot
        .params
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("SCR_ENABLE"))
        .map(|p| p.value)
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn lua_script_remote_path(file_name: &str) -> String {
    join_ftp_path(LUA_SCRIPTS_DIR, file_name)
}

fn is_not_found_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("bulunamad") || lower.contains("not found") || lower.contains("no entry")
}

fn start_list(
    state: &mut FilesPageState,
    session: &Session,
    path: String,
    is_scripts_shortcut: bool,
) {
    let norm = normalize_ftp_path(&path);
    state.current_path = norm.clone();
    state.path_input = norm.clone();
    state.listing = true;
    state.loaded_once = true;
    state.error = None;
    state.navigating_to_scripts = is_scripts_shortcut;
    state.list_rx = Some(session.spawn_ftp_list(norm));
}

fn poll_async_results(state: &mut FilesPageState, session: &Session) {
    if let Some(rx) = &mut state.list_rx
        && let Ok(res) = rx.try_recv()
    {
        state.listing = false;
        state.list_rx = None;
        let was_scripts = state.navigating_to_scripts;
        state.navigating_to_scripts = false;
        match res {
            Ok(entries) => {
                state.entries = entries;
                state.error = None;
            }
            Err(err) => {
                if was_scripts && is_not_found_error(&err) {
                    state.entries.clear();
                    state.error = None;
                    state.show_create_scripts_modal = true;
                } else {
                    state.error = Some(err);
                }
            }
        }
    }

    if let Some(rx) = &mut state.download_rx
        && let Ok(res) = rx.try_recv()
    {
        state.download_rx = None;
        state.active_cancel = None;
        let target = state.download_target.take().unwrap_or_default();
        match res {
            Ok(bytes) => {
                state.error = None;
                state.last_upload = None;
                state.info_banner = Some((true, i18n::files_download_complete(&target, bytes)));
            }
            Err(err) => {
                state.error = Some(err);
            }
        }
    }

    if let Some(rx) = &mut state.upload_rx
        && let Ok(res) = rx.try_recv()
    {
        state.upload_rx = None;
        state.active_cancel = None;
        match res {
            Ok(upload_res) => {
                state.error = None;
                state.info_banner = None;
                state.last_upload = Some(upload_res);
                let cur = state.current_path.clone();
                start_list(state, session, cur, false);
            }
            Err(err) => {
                state.error = Some(err);
            }
        }
    }

    if let Some(rx) = &mut state.action_rx
        && let Ok(res) = rx.try_recv()
    {
        state.action_rx = None;
        let should_refresh = state.pending_refresh_after_action;
        state.pending_refresh_after_action = false;
        match res {
            Ok(()) => {
                state.error = None;
                if should_refresh {
                    let cur = state.current_path.clone();
                    start_list(state, session, cur, false);
                }
            }
            Err(err) => {
                state.error = Some(err);
            }
        }
    }
}

/// Renders the MAVFTP Files and Lua scripts browser tab inside Analysis.
pub fn render_files_tab(
    ui: &mut Ui,
    state: &mut FilesPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let is_connected = snapshot.status == SessionStatus::Connected;
    let is_armed = snapshot.telemetry.armed == Some(true);
    let can_write = session.can_ftp_write();
    let transfer_active =
        state.download_rx.is_some() || state.upload_rx.is_some() || state.action_rx.is_some();

    if !is_connected {
        state.loaded_once = false;
        state.listing = false;
        state.list_rx = None;
        state.entries.clear();
        state.show_new_folder_modal = false;
        state.pending_delete = None;
        state.show_create_scripts_modal = false;
        state.pending_lua_upload = None;
    } else if !state.loaded_once && !state.listing {
        let cur = state.current_path.clone();
        start_list(state, session, cur, false);
    }

    poll_async_results(state, session);

    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

    // 1. Path & navigation toolbar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

        let up_enabled = is_connected && !state.listing && state.current_path != "/";
        if ui
            .add_enabled_ui(up_enabled, |ui| {
                shared::secondary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::ARROW_UP, i18n::t(Key::FilesUpBtn)),
                )
            })
            .inner
            .clicked()
        {
            let parent = parent_ftp_path(&state.current_path);
            start_list(state, session, parent, false);
        }

        let refresh_enabled = is_connected && !state.listing;
        if ui
            .add_enabled_ui(refresh_enabled, |ui| {
                shared::secondary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::REFRESH, i18n::t(Key::FilesRefreshBtn)),
                )
            })
            .inner
            .clicked()
        {
            let cur = state.current_path.clone();
            start_list(state, session, cur, false);
        }

        ui.label(
            RichText::new(i18n::t(Key::FilesPathLabel))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        let go_width = 72.0;
        let lua_btn_est = 148.0;
        let edit_w = (ui.available_width() - go_width - lua_btn_est - 20.0).max(160.0);
        let path_resp = Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.set_height(30.0);
                ui.horizontal_centered(|ui| {
                    ui.add_enabled(
                        is_connected,
                        egui::TextEdit::singleline(&mut state.path_input)
                            .frame(false)
                            .font(FontId::new(12.0, theme::mono()))
                            .desired_width(edit_w)
                            .vertical_align(Align::Center),
                    )
                })
                .inner
            })
            .inner;

        let enter_go = path_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let go_clicked = ui
            .add_enabled_ui(is_connected && !state.listing, |ui| {
                shared::secondary_button(ui, colors, i18n::t(Key::FilesGoBtn))
            })
            .inner
            .clicked();
        if (enter_go || go_clicked) && is_connected {
            let next = state.path_input.clone();
            start_list(state, session, next, false);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled_ui(is_connected && !state.listing, |ui| {
                    shared::secondary_button(
                        ui,
                        colors,
                        format!(
                            "{} {}",
                            icons::FOLDER_OPEN,
                            i18n::t(Key::FilesLuaShortcutBtn)
                        ),
                    )
                })
                .inner
                .clicked()
            {
                start_list(state, session, LUA_SCRIPTS_DIR.to_string(), true);
            }
        });
    });

    // 2. Write actions bar (Upload, Upload Script, New folder)
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

        let write_enabled = is_connected && can_write && !transfer_active && !state.listing;
        if ui
            .add_enabled_ui(write_enabled, |ui| {
                shared::primary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::UPLOAD, i18n::t(Key::FilesUploadBtn)),
                )
            })
            .inner
            .clicked()
            && let Some(src) =
                crate::widgets::file_dialog::pick_file(i18n::t(Key::FilesUploadBtn), &[])
        {
            let file_name = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "upload.bin".to_string());
            let remote = join_ftp_path(&state.current_path, &file_name);
            let cancel = FtpCancelToken::new();
            state.active_cancel = Some(cancel.clone());
            state.error = None;
            state.last_upload = None;
            state.info_banner = None;
            state.upload_rx = Some(session.spawn_ftp_upload(src, remote, cancel));
        }

        if ui
            .add_enabled_ui(write_enabled, |ui| {
                shared::secondary_button(
                    ui,
                    colors,
                    format!(
                        "{} {}",
                        icons::FILE_TEXT,
                        i18n::t(Key::FilesUploadScriptBtn)
                    ),
                )
            })
            .inner
            .clicked()
            && let Some(src) = crate::widgets::file_dialog::pick_file(
                i18n::t(Key::FilesUploadScriptBtn),
                &[("Lua Script", &["lua"])],
            )
        {
            let file_name = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "script.lua".to_string());
            let remote = lua_script_remote_path(&file_name);
            state.pending_lua_upload = Some(PendingLuaUpload {
                local_path: src,
                file_name,
                remote_path: remote,
            });
        }

        if ui
            .add_enabled_ui(write_enabled, |ui| {
                shared::secondary_button(
                    ui,
                    colors,
                    format!("{} {}", icons::PLUS, i18n::t(Key::FilesNewFolderBtn)),
                )
            })
            .inner
            .clicked()
        {
            state.new_folder_name.clear();
            state.show_new_folder_modal = true;
        }

        if is_connected && !can_write {
            let reason = if is_armed {
                i18n::t(Key::FilesArmedWriteDisabled)
            } else {
                i18n::t(Key::FilesNoWritePerm)
            };
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} {reason}", icons::LOCK))
                    .font(theme::font_meta())
                    .color(colors.warn),
            );
        }
    });

    // 3. Progress bar with cancel
    if let Some(prog) = session.ftp_progress() {
        shared::card_frame(colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                let is_upload = prog.kind == FtpTransferKind::Upload;
                let pct = prog.pct();
                ui.label(
                    RichText::new(i18n::files_transfer_progress(
                        is_upload,
                        &prog.remote_path,
                        pct,
                    ))
                    .font(theme::font_body_semibold())
                    .color(colors.accent),
                );
                let size_text = match prog.total_bytes {
                    Some(total) => format!("({} / {})", prog.done_bytes, total),
                    None => format!("({} B)", prog.done_bytes),
                };
                ui.label(
                    RichText::new(size_text)
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if shared::danger_button(ui, colors, i18n::t(Key::FilesCancelBtn)).clicked()
                        && let Some(cancel) = &state.active_cancel
                    {
                        cancel.cancel();
                    }
                });
            });
            ui.add_space(4.0);
            let frac = prog.pct().map_or(0.0, |p| (p / 100.0).clamp(0.0, 1.0));
            ui.add(egui::ProgressBar::new(frac).show_percentage());
        });
    }

    // 4. Error / CRC verification / download result banners
    if let Some(err) = &state.error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    if let Some(upload) = &state.last_upload {
        let status_text = i18n::files_upload_status(
            &upload.remote_path,
            upload.bytes_written,
            upload.local_crc32,
            upload.remote_crc32,
        );
        if upload.crc_verified {
            shared::callout(
                ui,
                colors,
                BadgeTone::Ok,
                icons::CHECK,
                &format!("{} — {status_text}", i18n::t(Key::FilesCrcVerified)),
            );
        } else if upload.remote_crc32.is_some() {
            shared::callout(
                ui,
                colors,
                BadgeTone::Danger,
                icons::WARNING,
                &format!("{} — {status_text}", i18n::t(Key::FilesCrcMismatch)),
            );
        } else {
            shared::callout(
                ui,
                colors,
                BadgeTone::Warn,
                icons::INFO,
                &format!("{} — {status_text}", i18n::t(Key::FilesCrcUnavailable)),
            );
        }
    } else if let Some((_, msg)) = &state.info_banner {
        shared::callout(ui, colors, BadgeTone::Info, icons::INFO, msg);
    }

    // 5. Directory listing table
    let mut open_dir: Option<String> = None;

    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(shared::non_neg(ui.available_width()));
        ui.set_height(shared::non_neg(ui.available_height()));

        if !is_connected {
            shared::empty_state(
                ui,
                colors,
                Some(icons::DISCONNECT),
                i18n::t(Key::FilesDisconnected),
                None,
                None,
            );
            return;
        }

        if state.listing && state.entries.is_empty() {
            shared::empty_state(
                ui,
                colors,
                Some(icons::FOLDER_OPEN),
                i18n::t(Key::FilesLoading),
                None,
                None,
            );
            return;
        }

        if state.entries.is_empty() {
            shared::empty_state(
                ui,
                colors,
                Some(icons::FOLDER),
                i18n::t(Key::FilesEmptyFolder),
                None,
                Some(i18n::t(Key::FilesRefreshBtn)),
            )
            .inspect(|r| {
                if r.clicked() {
                    let cur = state.current_path.clone();
                    start_list(state, session, cur, false);
                }
            });
            return;
        }

        let header_font = FontId::new(11.5, theme::semibold());
        let total_rows = state.entries.len();
        let table_rect = ui.available_rect_before_wrap();
        let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos());

        TableBuilder::new(ui)
            .id_salt("analysis_ftp_files_table")
            .striped(false)
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::remainder().at_least(180.0))
            .column(Column::exact(90.0))
            .column(Column::exact(110.0))
            .column(Column::exact(195.0))
            .header(30.0, |mut header| {
                let draw_border = |ui: &mut Ui| {
                    let rect = ui.max_rect();
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.min.x, rect.max.y),
                            Pos2::new(rect.max.x, rect.max.y),
                        ],
                        Stroke::new(1.0_f32, colors.border),
                    );
                };

                header.col(|ui| {
                    draw_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::FilesColName))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.label(
                        RichText::new(i18n::t(Key::FilesColType))
                            .font(header_font.clone())
                            .color(colors.fg_muted),
                    );
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(i18n::t(Key::FilesColSize))
                                .font(header_font.clone())
                                .color(colors.fg_muted),
                        );
                    });
                });
                header.col(|ui| {
                    draw_border(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(i18n::t(Key::FilesColActions))
                                .font(header_font.clone())
                                .color(colors.fg_muted),
                        );
                    });
                });
            })
            .body(|body| {
                body.rows(34.0, total_rows, |mut row| {
                    let Some(entry) = state.entries.get(row.index()).cloned() else {
                        return;
                    };
                    let is_dir = entry.kind == EntryKind::Dir;
                    let full_path = join_ftp_path(&state.current_path, &entry.name);

                    let paint_hover = |ui: &mut Ui| {
                        let cell_rect = ui.max_rect();
                        if pointer_pos.is_some_and(|p| {
                            p.x >= table_rect.min.x
                                && p.x <= table_rect.max.x
                                && p.y >= cell_rect.min.y
                                && p.y <= cell_rect.max.y
                        }) {
                            ui.painter().rect_filled(
                                cell_rect,
                                CornerRadius::ZERO,
                                colors.surface_hover,
                            );
                        }
                    };

                    row.col(|ui| {
                        paint_hover(ui);
                        let icon = if is_dir {
                            icons::FOLDER
                        } else {
                            icons::FILE_TEXT
                        };
                        let label_color = if is_dir { colors.accent } else { colors.fg };
                        let resp = ui
                            .horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                ui.label(RichText::new(icon).size(14.0).color(label_color));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.name)
                                            .font(theme::font_body())
                                            .color(label_color),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                            })
                            .inner;
                        if is_dir && resp.double_clicked() {
                            open_dir = Some(full_path.clone());
                        }
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        let kind_label = if is_dir {
                            i18n::t(Key::FilesTypeDir)
                        } else {
                            i18n::t(Key::FilesTypeFile)
                        };
                        ui.label(
                            RichText::new(kind_label)
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(10.0);
                            let size_label = if is_dir {
                                "—".to_string()
                            } else {
                                format_file_size(entry.size)
                            };
                            ui.label(
                                RichText::new(size_label)
                                    .font(theme::font_value_small())
                                    .color(colors.fg_muted),
                            );
                        });
                    });

                    row.col(|ui| {
                        paint_hover(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            // @ROMFS, @SYS, @PARAM… are read-only virtual folders on ArduPilot.
                            let virtual_path = full_path.split('/').any(|p| p.starts_with('@'));
                            let del_enabled = can_write && !transfer_active && !virtual_path;
                            if ui
                                .add_enabled_ui(del_enabled, |ui| {
                                    shared::secondary_button(
                                        ui,
                                        colors,
                                        format!(
                                            "{} {}",
                                            icons::TRASH,
                                            i18n::t(Key::FilesDeleteBtn)
                                        ),
                                    )
                                })
                                .inner
                                .clicked()
                            {
                                state.pending_delete = Some(PendingDelete {
                                    remote_path: full_path.clone(),
                                    is_dir,
                                });
                            }

                            if !is_dir
                                && ui
                                    .add_enabled_ui(!transfer_active, |ui| {
                                        shared::secondary_button(
                                            ui,
                                            colors,
                                            format!(
                                                "{} {}",
                                                icons::DOWNLOAD,
                                                i18n::t(Key::FilesDownloadBtn)
                                            ),
                                        )
                                    })
                                    .inner
                                    .clicked()
                                && let Some(dest) = crate::widgets::file_dialog::save_file(
                                    i18n::t(Key::FilesDownloadBtn),
                                    &entry.name,
                                    &[],
                                )
                            {
                                let cancel = FtpCancelToken::new();
                                state.active_cancel = Some(cancel.clone());
                                state.error = None;
                                state.info_banner = None;
                                state.last_upload = None;
                                state.download_target = Some(full_path.clone());
                                state.download_rx = Some(session.spawn_ftp_download(
                                    full_path.clone(),
                                    dest,
                                    cancel,
                                ));
                            }
                        });
                    });
                });
            });
    });

    if let Some(next_dir) = open_dir {
        start_list(state, session, next_dir, false);
    }

    // 6. Modals
    render_new_folder_modal(ui.ctx(), state, session, colors);
    render_delete_confirm_modal(ui.ctx(), state, session, colors);
    render_create_scripts_modal(ui.ctx(), state, session, colors);
    render_lua_upload_confirm_modal(ui.ctx(), state, session, snapshot, colors);
}

fn render_new_folder_modal(
    ctx: &egui::Context,
    state: &mut FilesPageState,
    session: &Session,
    colors: &ThemeColors,
) {
    if !state.show_new_folder_modal {
        return;
    }
    let clean_name = state.new_folder_name.trim().trim_matches('/').to_string();
    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("ftp_new_folder_modal"),
            title: i18n::t(Key::FilesNewFolderTitle),
            width: 380.0,
            tone: ModalTone::Neutral,
            action_label: Some(i18n::t(Key::FilesNewFolderConfirm)),
            action_enabled: !clean_name.is_empty(),
            allow_enter_confirm: true,
        },
        |ui| {
            ui.label(
                RichText::new(i18n::t(Key::FilesNewFolderLabel))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.new_folder_name)
                    .hint_text(i18n::t(Key::FilesNewFolderPlaceholder))
                    .desired_width(ui.available_width()),
            );
        },
    );
    match res {
        ModalResult::Confirmed if !clean_name.is_empty() => {
            let target = join_ftp_path(&state.current_path, &clean_name);
            state.show_new_folder_modal = false;
            state.pending_refresh_after_action = true;
            state.error = None;
            state.action_rx = Some(session.spawn_ftp_mkdir(target));
        }
        ModalResult::Cancelled => {
            state.show_new_folder_modal = false;
        }
        _ => {}
    }
}

fn render_delete_confirm_modal(
    ctx: &egui::Context,
    state: &mut FilesPageState,
    session: &Session,
    colors: &ThemeColors,
) {
    let Some(target) = state.pending_delete.clone() else {
        return;
    };
    let desc = i18n::files_delete_confirm_desc(&target.remote_path, target.is_dir);
    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("ftp_delete_confirm_modal"),
            title: i18n::t(Key::FilesDeleteConfirmTitle),
            width: 420.0,
            tone: ModalTone::Danger,
            action_label: Some(i18n::t(Key::FilesDeleteConfirmBtn)),
            action_enabled: true,
            allow_enter_confirm: false,
        },
        |ui| {
            ui.label(
                RichText::new(desc)
                    .font(theme::font_body())
                    .color(colors.fg),
            );
        },
    );
    match res {
        ModalResult::Confirmed => {
            state.pending_delete = None;
            state.pending_refresh_after_action = true;
            state.error = None;
            state.action_rx = Some(session.spawn_ftp_delete(target.remote_path, target.is_dir));
        }
        ModalResult::Cancelled => {
            state.pending_delete = None;
        }
        ModalResult::Open => {}
    }
}

fn render_create_scripts_modal(
    ctx: &egui::Context,
    state: &mut FilesPageState,
    session: &Session,
    colors: &ThemeColors,
) {
    if !state.show_create_scripts_modal {
        return;
    }
    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("ftp_create_scripts_modal"),
            title: i18n::t(Key::FilesScriptsMissingTitle),
            width: 420.0,
            tone: ModalTone::Neutral,
            action_label: Some(i18n::t(Key::FilesScriptsCreateBtn)),
            action_enabled: session.can_ftp_write(),
            allow_enter_confirm: true,
        },
        |ui| {
            ui.label(
                RichText::new(i18n::t(Key::FilesScriptsMissingDesc))
                    .font(theme::font_body())
                    .color(colors.fg),
            );
        },
    );
    match res {
        ModalResult::Confirmed => {
            state.show_create_scripts_modal = false;
            state.current_path = LUA_SCRIPTS_DIR.to_string();
            state.path_input = LUA_SCRIPTS_DIR.to_string();
            state.pending_refresh_after_action = true;
            state.error = None;
            state.action_rx = Some(session.spawn_ftp_mkdir(LUA_SCRIPTS_DIR.to_string()));
        }
        ModalResult::Cancelled => {
            state.show_create_scripts_modal = false;
        }
        ModalResult::Open => {}
    }
}

fn render_lua_upload_confirm_modal(
    ctx: &egui::Context,
    state: &mut FilesPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let Some(pending) = state.pending_lua_upload.clone() else {
        return;
    };
    let scr_val = find_scr_enable_value(snapshot);
    let scr_status = i18n::files_scr_enable_status(scr_val);
    let target_desc = i18n::files_script_target_desc(&pending.file_name, &pending.remote_path);

    let res = shared::modal_with(
        ctx,
        colors,
        &ModalSpec {
            id: Id::new("ftp_lua_upload_confirm_modal"),
            title: i18n::t(Key::FilesScriptConfirmTitle),
            width: 460.0,
            tone: ModalTone::Neutral,
            action_label: Some(i18n::t(Key::FilesScriptUploadConfirmBtn)),
            action_enabled: session.can_ftp_write(),
            allow_enter_confirm: false,
        },
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
            shared::callout(
                ui,
                colors,
                BadgeTone::Warn,
                icons::WARNING,
                i18n::t(Key::FilesScriptConfirmWarning),
            );
            ui.label(
                RichText::new(target_desc)
                    .font(FontId::new(12.0, theme::mono()))
                    .color(colors.fg),
            );
            shared::callout(
                ui,
                colors,
                BadgeTone::Info,
                icons::INFO,
                &format!("{}\n{scr_status}", i18n::t(Key::FilesScriptScrEnableNote)),
            );
        },
    );
    match res {
        ModalResult::Confirmed => {
            state.pending_lua_upload = None;
            state.current_path = LUA_SCRIPTS_DIR.to_string();
            state.path_input = LUA_SCRIPTS_DIR.to_string();
            let cancel = FtpCancelToken::new();
            state.active_cancel = Some(cancel.clone());
            state.error = None;
            state.last_upload = None;
            state.info_banner = None;
            state.upload_rx =
                Some(session.spawn_ftp_upload(pending.local_path, pending.remote_path, cancel));
        }
        ModalResult::Cancelled => {
            state.pending_lua_upload = None;
        }
        ModalResult::Open => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_app::params::UiParam;

    #[test]
    fn format_file_size_scales() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2.0 KB");
        assert_eq!(format_file_size(2 * 1024 * 1024), "2.0 MB");
    }

    #[test]
    fn lua_script_path_targets_apm_scripts() {
        assert_eq!(
            lua_script_remote_path("hello.lua"),
            "/APM/scripts/hello.lua"
        );
    }

    #[test]
    fn find_scr_enable_reads_without_fake_fallback() {
        let mut snap = SessionSnapshot::default();
        assert_eq!(find_scr_enable_value(&snap), None);
        snap.params.push(UiParam {
            name: "SCR_ENABLE".to_string(),
            value: 1.0,
            raw_f32: 1.0,
            param_type: 9,
            index: 0,
            is_protected: false,
            metadata: None,
        });
        assert_eq!(find_scr_enable_value(&snap), Some(1.0));
    }
}
