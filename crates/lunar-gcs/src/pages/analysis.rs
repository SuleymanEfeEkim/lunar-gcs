//! Analiz (Analysis) page: MAVLink inspector, real-time live plot, and DataFlash log download.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Stroke, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::AppSettings;
use lunar_core::logs::LogEntry;

use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, non_neg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalysisTab {
    #[default]
    Inspector,
    Plot,
    Logs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotField {
    Alt,
    Speed,
    Climb,
    Roll,
    Pitch,
    Battery,
    Loss,
}

impl PlotField {
    pub const ALL: [PlotField; 7] = [
        PlotField::Alt,
        PlotField::Speed,
        PlotField::Climb,
        PlotField::Roll,
        PlotField::Pitch,
        PlotField::Battery,
        PlotField::Loss,
    ];

    pub fn label_tr(&self) -> &'static str {
        match self {
            Self::Alt => "İrtifa (m)",
            Self::Speed => "Yer Hızı (m/s)",
            Self::Climb => "Tırmanma (m/s)",
            Self::Roll => "Roll (°)",
            Self::Pitch => "Pitch (°)",
            Self::Battery => "Batarya (V)",
            Self::Loss => "Paket Kaybı (%)",
        }
    }

    /// Categorical colors that deliberately avoid semantic green/red/amber.
    pub fn color(&self, colors: &ThemeColors) -> Color32 {
        match self {
            Self::Alt => colors.plot_alt,
            Self::Speed => colors.plot_speed,
            Self::Climb => colors.plot_climb,
            Self::Roll => colors.plot_roll,
            Self::Pitch => colors.plot_pitch,
            Self::Battery => colors.plot_battery,
            Self::Loss => colors.plot_loss,
        }
    }

    pub fn extract_value(&self, snapshot: &SessionSnapshot) -> Option<f64> {
        match self {
            Self::Alt => snapshot.telemetry.alt_rel_m.map(|v| v as f64),
            Self::Speed => snapshot.telemetry.groundspeed_ms.map(|v| v as f64),
            Self::Climb => snapshot.telemetry.climb_ms.map(|v| v as f64),
            Self::Roll => snapshot.telemetry.roll_deg.map(|v| v as f64),
            Self::Pitch => snapshot.telemetry.pitch_deg.map(|v| v as f64),
            Self::Battery => snapshot.telemetry.battery_voltage_v.map(|v| v as f64),
            Self::Loss => snapshot.link_stats.as_ref().map(|s| s.loss_percent as f64),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlotSample {
    pub time: Instant,
    pub alt: Option<f64>,
    pub speed: Option<f64>,
    pub climb: Option<f64>,
    pub roll: Option<f64>,
    pub pitch: Option<f64>,
    pub battery: Option<f64>,
    pub loss: Option<f64>,
}

pub struct AnalysisPageState {
    pub active_tab: AnalysisTab,

    // Inspector
    pub inspector_filter: String,
    pub selected_msg_id: Option<u32>,
    pub copy_toast: Option<(String, Instant)>,

    // Live Plot
    pub plot_fields: Vec<PlotField>,
    pub plot_paused: bool,
    pub plot_samples: VecDeque<PlotSample>,
    pub last_plot_sample: Instant,

    // Logs
    pub logs: Vec<LogEntry>,
    pub logs_fetching: bool,
    pub logs_error: Option<String>,
    pub dest_folder: PathBuf,
    pub active_download_id: Option<u16>,
    pub download_error: Option<String>,
    pub logs_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<Vec<LogEntry>, String>>>,
    pub download_rx: Option<tokio::sync::mpsc::UnboundedReceiver<Result<(), String>>>,
}

impl Default for AnalysisPageState {
    fn default() -> Self {
        let dest_folder = directories::UserDirs::new()
            .map(|u| u.home_dir().join(".lunaruav").join("logs"))
            .unwrap_or_else(|| PathBuf::from("./logs"));

        Self {
            active_tab: AnalysisTab::Inspector,
            inspector_filter: String::new(),
            selected_msg_id: None,
            copy_toast: None,
            plot_fields: vec![PlotField::Alt, PlotField::Speed],
            plot_paused: false,
            plot_samples: VecDeque::new(),
            last_plot_sample: Instant::now(),
            logs: Vec::new(),
            logs_fetching: false,
            logs_error: None,
            dest_folder,
            active_download_id: None,
            download_error: None,
            logs_rx: None,
            download_rx: None,
        }
    }
}

pub fn render_analysis_page(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    // Process background log responses
    if let Some(rx) = &mut state.logs_rx {
        while let Ok(res) = rx.try_recv() {
            state.logs_fetching = false;
            match res {
                Ok(entries) => {
                    state.logs = entries;
                    state.logs_error = None;
                }
                Err(err) => {
                    state.logs_error = Some(err);
                }
            }
        }
    }

    if let Some(rx) = &mut state.download_rx {
        while let Ok(res) = rx.try_recv() {
            state.active_download_id = None;
            if let Err(err) = res {
                state.download_error = Some(err);
            } else {
                state.download_error = None;
            }
        }
    }

    // Record plot samples every ~200 ms if connected and not paused
    if !state.plot_paused
        && snapshot.status == SessionStatus::Connected
        && state.last_plot_sample.elapsed().as_millis() >= 200
    {
        state.last_plot_sample = Instant::now();
        let sample = PlotSample {
            time: Instant::now(),
            alt: PlotField::Alt.extract_value(snapshot),
            speed: PlotField::Speed.extract_value(snapshot),
            climb: PlotField::Climb.extract_value(snapshot),
            roll: PlotField::Roll.extract_value(snapshot),
            pitch: PlotField::Pitch.extract_value(snapshot),
            battery: PlotField::Battery.extract_value(snapshot),
            loss: PlotField::Loss.extract_value(snapshot),
        };
        state.plot_samples.push_back(sample);

        // Keep last 60 seconds of samples (max ~300 entries at 5 Hz)
        let cutoff = Instant::now() - std::time::Duration::from_secs(60);
        while let Some(front) = state.plot_samples.front() {
            if front.time < cutoff {
                state.plot_samples.pop_front();
            } else {
                break;
            }
        }
    }

    // Dismiss copy toast after 2.5 seconds
    if let Some((_, at)) = state.copy_toast
        && at.elapsed().as_secs_f32() > 2.5
    {
        state.copy_toast = None;
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

        // 1. Page Header & Tab Bar
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Analiz")
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(
                    "MAVLink mesaj inceleme, canlı telemetri grafikleri ve uçuş kayıtları",
                )
                .font(theme::font_body())
                .color(colors.fg_muted),
            );
        });

        let tabs = [
            (AnalysisTab::Inspector, "MAVLink denetleyici"),
            (AnalysisTab::Plot, "Canlı grafik"),
            (AnalysisTab::Logs, "Uçuş kayıtları (DataFlash)"),
        ];
        shared::tab_bar(ui, colors, &mut state.active_tab, &tabs);

        ui.add_space(2.0);

        // 2. Tab Contents
        match state.active_tab {
            AnalysisTab::Inspector => {
                render_inspector_tab(ui, state, session, colors);
            }
            AnalysisTab::Plot => {
                render_plot_tab(ui, state, settings, colors);
            }
            AnalysisTab::Logs => {
                render_logs_tab(ui, state, session, snapshot, colors);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Tab 1: MAVLink Inspector
// ---------------------------------------------------------------------------

fn render_inspector_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    colors: &ThemeColors,
) {
    let stats = session.inspector_stats();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

        // Search Filter box (surface2 rounded)
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_height(32.0);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    ui.label(
                        RichText::new(icons::SEARCH)
                            .size(14.0)
                            .color(colors.fg_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.inspector_filter)
                            .frame(false)
                            .desired_width(220.0)
                            .hint_text(
                                RichText::new("Mesaj adı veya ID ara...")
                                    .font(theme::font_body())
                                    .color(colors.fg_muted),
                            )
                            .vertical_align(egui::Align::Center),
                    );
                });
            });

        let filtered_count = stats
            .iter()
            .filter(|s| {
                let q = state.inspector_filter.trim().to_lowercase();
                if q.is_empty() {
                    true
                } else {
                    s.name.to_lowercase().contains(&q) || s.message_id.to_string().contains(&q)
                }
            })
            .count();

        ui.label(
            RichText::new(format!("{filtered_count} / {} mesaj tipi", stats.len()))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        if let Some((msg, _)) = &state.copy_toast {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                shared::status_badge(ui, colors, BadgeTone::Ok, msg);
            });
        }
    });

    ui.add_space(6.0);

    // Split layout: table on left, selected message details on right
    let avail_h = ui.available_height();
    let available_width = ui.available_width();
    let has_selection = state.selected_msg_id.is_some();
    let table_width = if has_selection {
        (available_width * 0.56).clamp(440.0, (available_width - 280.0).max(440.0))
    } else {
        available_width
    };

    ui.horizontal(|ui| {
        ui.set_height(avail_h);
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);

        // Left Pane: TableBuilder Messages Table inside card_frame
        ui.allocate_ui_with_layout(
            vec2(table_width, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(table_width);
                ui.set_height(avail_h);

                shared::card_frame(colors).show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    ui.set_height(non_neg(ui.available_height()));

                    let q = state.inspector_filter.trim().to_lowercase();
                    let filtered_stats: Vec<_> = stats
                        .iter()
                        .filter(|s| {
                            if q.is_empty() {
                                true
                            } else {
                                s.name.to_lowercase().contains(&q)
                                    || s.message_id.to_string().contains(&q)
                            }
                        })
                        .collect();

                    if filtered_stats.is_empty() {
                        shared::empty_state(
                            ui,
                            colors,
                            Some(icons::SEARCH),
                            "Aramayla eşleşen mesaj bulunamadı",
                            None,
                            None,
                        );
                        return;
                    }

                    TableBuilder::new(ui)
                        .id_salt("mavlink_inspector_table")
                        .striped(false)
                        .auto_shrink([false, false])
                        .cell_layout(Layout::left_to_right(Align::Center))
                        .column(Column::exact(60.0))
                        .column(Column::remainder().at_least(100.0))
                        .column(Column::exact(90.0))
                        .column(Column::exact(90.0))
                        .column(Column::exact(100.0))
                        .header(32.0, |mut header| {
                            header.col(|ui| {
                                ui.label(
                                    RichText::new("ID")
                                        .font(FontId::new(12.0, theme::semibold()))
                                        .color(colors.fg_muted),
                                );
                            });
                            header.col(|ui| {
                                ui.label(
                                    RichText::new("Mesaj adı")
                                        .font(FontId::new(12.0, theme::semibold()))
                                        .color(colors.fg_muted),
                                );
                            });
                            header.col(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("Oran (Hz)")
                                            .font(FontId::new(12.0, theme::semibold()))
                                            .color(colors.fg_muted),
                                    );
                                });
                            });
                            header.col(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("Toplam")
                                            .font(FontId::new(12.0, theme::semibold()))
                                            .color(colors.fg_muted),
                                    );
                                });
                            });
                            header.col(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("Son alınan")
                                            .font(FontId::new(12.0, theme::semibold()))
                                            .color(colors.fg_muted),
                                    );
                                });
                            });
                        })
                        .body(|body| {
                            body.rows(32.0, filtered_stats.len(), |mut row| {
                                let Some(&s) = filtered_stats.get(row.index()) else {
                                    return;
                                };
                                let is_selected = state.selected_msg_id == Some(s.message_id);
                                row.set_selected(is_selected);

                                row.col(|ui| {
                                    let cell_rect = ui.available_rect_before_wrap();
                                    if ui
                                        .interact(
                                            cell_rect,
                                            ui.id().with("cell_id").with(s.message_id),
                                            egui::Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        state.selected_msg_id = if is_selected {
                                            None
                                        } else {
                                            Some(s.message_id)
                                        };
                                    }
                                    ui.label(
                                        RichText::new(s.message_id.to_string())
                                            .font(theme::font_value_small())
                                            .color(if is_selected {
                                                colors.accent
                                            } else {
                                                colors.fg_muted
                                            }),
                                    );
                                });

                                let name_text = if s.name.is_empty() {
                                    format!("MSG_{}", s.message_id)
                                } else {
                                    s.name.clone()
                                };

                                row.col(|ui| {
                                    let cell_rect = ui.available_rect_before_wrap();
                                    if ui
                                        .interact(
                                            cell_rect,
                                            ui.id().with("cell_name").with(s.message_id),
                                            egui::Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        state.selected_msg_id = if is_selected {
                                            None
                                        } else {
                                            Some(s.message_id)
                                        };
                                    }
                                    ui.label(
                                        RichText::new(&name_text)
                                            .font(theme::font_body_semibold())
                                            .color(if is_selected {
                                                colors.accent
                                            } else {
                                                colors.fg
                                            }),
                                    );
                                });

                                row.col(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let rate_str = format!("{:.1}", s.rate_hz);
                                        ui.label(
                                            RichText::new(rate_str)
                                                .font(theme::font_value_small())
                                                .color(if s.rate_hz > 0.0 {
                                                    colors.fg
                                                } else {
                                                    colors.fg_muted
                                                }),
                                        );
                                    });
                                });

                                row.col(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(s.count.to_string())
                                                .font(theme::font_value_small())
                                                .color(colors.fg),
                                        );
                                    });
                                });

                                row.col(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let age_str = format_age(s.last_received_ms_ago);
                                        ui.label(
                                            RichText::new(age_str)
                                                .font(theme::font_value_small())
                                                .color(colors.fg_muted),
                                        );
                                    });
                                });
                            });
                        });
                });
            },
        );

        // Right Pane: Selected Message Detail View with Copy JSON button
        if let Some(sel_id) = state.selected_msg_id
            && let Some(msg) = stats.iter().find(|s| s.message_id == sel_id)
        {
            let right_width = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(right_width, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_width);
                    ui.set_height(avail_h);

                    shared::card_frame(colors).show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.set_height(non_neg(ui.available_height()));

                        let pretty_json = if msg.last_json.trim().is_empty() {
                            String::new()
                        } else {
                            match serde_json::from_str::<serde_json::Value>(&msg.last_json) {
                                Ok(v) => serde_json::to_string_pretty(&v)
                                    .unwrap_or_else(|_| msg.last_json.clone()),
                                Err(_) => msg.last_json.clone(),
                            }
                        };

                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&msg.name)
                                        .font(FontId::new(14.0, theme::semibold()))
                                        .color(colors.fg),
                                );
                                ui.label(
                                    RichText::new(format!("(ID {})", msg.message_id))
                                        .font(FontId::new(11.5, theme::mono()))
                                        .color(colors.fg_muted),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if shared::icon_button(ui, colors, icons::CLOSE).clicked() {
                                            state.selected_msg_id = None;
                                        }

                                        if shared::secondary_button(
                                            ui,
                                            colors,
                                            format!("{} Kopyala", icons::COPY),
                                        )
                                        .clicked()
                                        {
                                            ui.ctx().copy_text(pretty_json.clone());
                                            state.copy_toast = Some((
                                                format!("'{}' JSON panoya kopyalandı", msg.name),
                                                Instant::now(),
                                            ));
                                        }
                                    },
                                );
                            });

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(6.0);

                            ui.label(
                                RichText::new("Son alınan mesaj içeriği:")
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            ui.add_space(4.0);

                            egui::ScrollArea::vertical()
                                .id_salt("inspector_json_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    Frame::NONE
                                        .fill(colors.surface2)
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::same(10))
                                        .show(ui, |ui| {
                                            ui.set_width(non_neg(ui.available_width()));
                                            if pretty_json.is_empty() {
                                                ui.label(
                                                    RichText::new("Henüz veri kaydedilmedi")
                                                        .font(theme::font_body())
                                                        .color(colors.fg_muted),
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new(&pretty_json)
                                                        .font(FontId::new(12.0, theme::mono()))
                                                        .color(colors.fg),
                                                );
                                            }
                                        });
                                });
                        });
                    });
                },
            );
        }
    });
}

fn format_age(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1_000.0)
    } else {
        format!("{} m", ms / 60_000)
    }
}

// ---------------------------------------------------------------------------
// Tab 2: Live Plot
// ---------------------------------------------------------------------------

fn render_plot_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    settings: &AppSettings,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        ui.label(
            RichText::new("Grafik Serileri (en fazla 4):")
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Clear button
            if shared::secondary_button(ui, colors, "Temizle").clicked() {
                state.plot_samples.clear();
            }

            // Pause / Resume button
            let pause_label = if state.plot_paused {
                format!("{} Devam et", icons::PLAY)
            } else {
                format!("{} Duraklat", icons::PAUSE)
            };
            if shared::secondary_button(ui, colors, pause_label).clicked() {
                state.plot_paused = !state.plot_paused;
            }
        });
    });

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

        // Toggle pill buttons for series
        for &field in &PlotField::ALL {
            let is_selected = state.plot_fields.contains(&field);
            let btn_color = if is_selected {
                field.color(colors)
            } else {
                colors.fg_muted
            };
            let btn_stroke = if is_selected {
                Stroke::new(1.5_f32, field.color(colors))
            } else {
                Stroke::new(1.0_f32, colors.border)
            };

            let field_label = match field {
                PlotField::Alt => format!("İrtifa ({})", settings.alt_unit.as_str()),
                PlotField::Speed => format!("Hız ({})", settings.speed_unit.as_str()),
                _ => field.label_tr().to_string(),
            };

            let btn = egui::Button::new(
                RichText::new(field_label)
                    .font(if is_selected {
                        theme::font_body_semibold()
                    } else {
                        theme::font_meta()
                    })
                    .color(btn_color),
            )
            .fill(if is_selected {
                colors.surface2
            } else {
                Color32::TRANSPARENT
            })
            .stroke(btn_stroke)
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 28.0));

            if ui.add(btn).clicked() {
                if is_selected {
                    if state.plot_fields.len() > 1 {
                        state.plot_fields.retain(|&f| f != field);
                    }
                } else if state.plot_fields.len() < 4 {
                    state.plot_fields.push(field);
                }
            }
        }
    });

    ui.add_space(6.0);

    // Plot View using egui_plot inside card_frame
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        let now = Instant::now();
        let plot = Plot::new("analysis_live_plot")
            .legend(Legend::default())
            .x_axis_label("Son 60 saniye (s)")
            .show_x(true)
            .show_y(true)
            .include_y(0.0)
            .auto_bounds([true, true]);

        plot.show(ui, |plot_ui| {
            for &field in &state.plot_fields {
                let mut pts = Vec::with_capacity(state.plot_samples.len());
                for sample in &state.plot_samples {
                    let t_offset = -(now.saturating_duration_since(sample.time).as_secs_f64());
                    let val_opt = match field {
                        PlotField::Alt => sample.alt.map(|v| match settings.alt_unit {
                            lunar_app::settings::AltUnit::Meters => v,
                            lunar_app::settings::AltUnit::Feet => v * 3.28084,
                        }),
                        PlotField::Speed => sample.speed.map(|v| match settings.speed_unit {
                            lunar_app::settings::SpeedUnit::MetersPerSecond => v,
                            lunar_app::settings::SpeedUnit::KilometersPerHour => v * 3.6,
                        }),
                        PlotField::Climb => sample.climb,
                        PlotField::Roll => sample.roll,
                        PlotField::Pitch => sample.pitch,
                        PlotField::Battery => sample.battery,
                        PlotField::Loss => sample.loss,
                    };

                    if let Some(v) = val_opt {
                        pts.push([t_offset, v]);
                    }
                }

                let label = match field {
                    PlotField::Alt => format!("İrtifa ({})", settings.alt_unit.as_str()),
                    PlotField::Speed => format!("Hız ({})", settings.speed_unit.as_str()),
                    _ => field.label_tr().to_string(),
                };

                let line = Line::new(label, PlotPoints::new(pts))
                    .color(field.color(colors))
                    .width(2.0_f32);
                plot_ui.line(line);
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Tab 3: DataFlash Log Download
// ---------------------------------------------------------------------------

fn render_logs_tab(
    ui: &mut Ui,
    state: &mut AnalysisPageState,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);

        // Fetch logs list button
        let is_connected = snapshot.status == SessionStatus::Connected;
        let btn_label = if state.logs_fetching {
            "Listeleniyor..."
        } else {
            "Log listesini al"
        };
        let fetch_clicked = if is_connected && !state.logs_fetching {
            shared::primary_button(ui, colors, btn_label).clicked()
        } else {
            ui.add_enabled(
                false,
                egui::Button::new(
                    RichText::new(btn_label)
                        .font(theme::font_body_semibold())
                        .color(colors.fg_muted.gamma_multiply(0.55)),
                )
                .fill(colors.surface2.gamma_multiply(0.60))
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(0.0, 32.0)),
            )
            .clicked()
        };

        if fetch_clicked {
            state.logs_fetching = true;
            state.logs_error = None;
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            state.logs_rx = Some(rx);

            if let Some(rt) = session.rt_handle() {
                let log_client = session.log_client();
                rt.spawn(async move {
                    let res = if let Some(c) = log_client {
                        c.list_logs()
                            .await
                            .map_err(|e| format!("Log listesi alınamadı: {e}"))
                    } else {
                        Err("Bağlı araç yok".to_string())
                    };
                    let _ = tx.send(res);
                });
            } else {
                state.logs_fetching = false;
                state.logs_error = Some("Tokio runtime bulunamadı".to_string());
            }
        }

        // Folder selection picker
        ui.label(
            RichText::new("Kayıt Klasörü:")
                .font(theme::font_meta())
                .color(colors.fg_muted),
        );
        let folder_str = state.dest_folder.to_string_lossy().to_string();
        Frame::NONE
            .fill(colors.surface2)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_height(32.0);
                ui.horizontal_centered(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut folder_str.clone())
                            .frame(false)
                            .desired_width(220.0)
                            .interactive(false)
                            .vertical_align(egui::Align::Center),
                    );
                });
            });

        if shared::secondary_button(ui, colors, "Klasör Seç...").clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_directory(&state.dest_folder)
                .pick_folder()
        {
            state.dest_folder = folder;
        }
    });

    if let Some(err) = &state.logs_error {
        ui.add_space(4.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(8.0);

    // Active download progress bar if downloading
    let progress_opt = session.logs_progress();
    if let Some(prog) = progress_opt {
        shared::card_frame(colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Log #{} İndiriliyor: {:.1}%", prog.id, prog.pct))
                        .font(theme::font_body_semibold())
                        .color(colors.accent),
                );

                let recv_kb = prog.received_bytes / 1024;
                let total_kb = prog.total_bytes / 1024;
                ui.label(
                    RichText::new(format!("({recv_kb} KB / {total_kb} KB)"))
                        .font(FontId::new(11.5, theme::mono()))
                        .color(colors.fg_muted),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if shared::danger_button(ui, colors, "İptal Et").clicked()
                        && let Some(rt) = session.rt_handle()
                    {
                        let log_client = session.log_client();
                        rt.spawn(async move {
                            if let Some(c) = log_client {
                                c.cancel_download().await;
                            }
                        });
                    }
                });
            });

            ui.add_space(6.0);
            ui.add(egui::ProgressBar::new(prog.pct / 100.0).show_percentage());
        });

        ui.add_space(8.0);
    }

    if let Some(err) = &state.download_error {
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
        ui.add_space(4.0);
    }

    // Logs Table inside card_frame
    shared::card_frame(colors).show(ui, |ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.set_height(non_neg(ui.available_height()));

        egui::ScrollArea::vertical()
            .id_salt("analysis_logs_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Log ID")
                            .font(FontId::new(12.0, theme::semibold()))
                            .color(colors.fg_muted),
                    );
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new("Boyut")
                            .font(FontId::new(12.0, theme::semibold()))
                            .color(colors.fg_muted),
                    );
                    ui.add_space(40.0);
                    ui.label(
                        RichText::new("Zaman damgası")
                            .font(FontId::new(12.0, theme::semibold()))
                            .color(colors.fg_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("İşlem")
                                .font(FontId::new(12.0, theme::semibold()))
                                .color(colors.fg_muted),
                        );
                    });
                });
                ui.add_space(4.0);
                ui.separator();

                if state.logs.is_empty() {
                    let msg = if snapshot.status != SessionStatus::Connected {
                        "Araç bağlı değil. Log listesi için araca bağlanın."
                    } else if state.logs_fetching {
                        "Log listesi araçtan çekiliyor..."
                    } else {
                        "Henüz log listesi çekilmedi veya araçta log yok. 'Log Listesini Al' butonuna tıklayın."
                    };
                    shared::empty_state(ui, colors, Some(icons::FOLDER), msg, None, None);
                } else {
                    for log in &state.logs {
                        let is_downloading = state.active_download_id == Some(log.id);

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("#{}", log.id))
                                    .font(theme::font_value_small())
                                    .color(colors.fg),
                            );
                            ui.add_space(30.0);

                            let size_str = format_bytes(log.size);
                            ui.label(
                                RichText::new(size_str)
                                    .font(theme::font_value_small())
                                    .color(colors.fg),
                            );
                            ui.add_space(30.0);

                            let time_str = if log.time_utc > 0 {
                                format!("UTC: {}", log.time_utc)
                            } else {
                                "—".to_string()
                            };
                            ui.label(
                                RichText::new(time_str)
                                    .font(theme::font_value_small())
                                    .color(colors.fg_muted),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_text = if is_downloading {
                                    "İndiriliyor..."
                                } else {
                                    "İndir"
                                };
                                let btn_clicked = if is_downloading {
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new(
                                            RichText::new(btn_text)
                                                .font(theme::font_body())
                                                .color(colors.fg_muted.gamma_multiply(0.55)),
                                        )
                                        .fill(colors.surface2.gamma_multiply(0.60))
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(vec2(0.0, 32.0)),
                                    )
                                    .clicked()
                                } else {
                                    shared::secondary_button(ui, colors, btn_text).clicked()
                                };

                                if btn_clicked {
                                    state.active_download_id = Some(log.id);
                                    state.download_error = None;
                                    let log_id = log.id;
                                    let log_size = log.size;
                                    let dest_file =
                                        state.dest_folder.join(format!("log_{log_id}.bin"));

                                    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                                    state.download_rx = Some(rx);

                                    if let Some(rt) = session.rt_handle() {
                                        let log_client = session.log_client();
                                        rt.spawn(async move {
                                            let res = if let Some(c) = log_client {
                                                c.start_download(log_id, log_size, dest_file)
                                                    .await
                                                    .map_err(|e| format!("İndirme hatası: {e}"))
                                            } else {
                                                Err("Bağlı araç yok".to_string())
                                            };
                                            let _ = tx.send(res);
                                        });
                                    }
                                }
                            });
                        });
                        ui.separator();
                    }
                }
            });
    });
}

fn format_bytes(bytes: u32) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
