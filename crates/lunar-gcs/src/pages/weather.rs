//! Hava ve hava sahası (Weather & Airspace) page: advisory flight weather,
//! geomagnetic Kp, GNSS satellite visibility, and openAIP airspace summary.

use egui::{Color32, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, Ui, vec2};
use lunar_app::airspace::ZoneKind;
use lunar_app::session::{Session, SessionSnapshot};
use lunar_app::settings::{AltUnit, AppSettings};
use lunar_app::wx::{FlightLevel, WxForecast, WxHour, assess, kp_for_timestamp, round_coord_01};

use crate::i18n::{self, Key, Lang};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{
    self, BadgeTone, WxUiState, connected_vehicle_fix, current_unix_secs, format_hhmm_local,
    format_ymd_local, non_neg,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresetChoice {
    Teknofest,
    SmallQuad,
    Custom,
}

impl PresetChoice {
    fn from_setting(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "small_quad" => Self::SmallQuad,
            "custom" => Self::Custom,
            _ => Self::Teknofest,
        }
    }

    fn as_setting(self) -> &'static str {
        match self {
            Self::Teknofest => "teknofest",
            Self::SmallQuad => "small_quad",
            Self::Custom => "custom",
        }
    }
}

pub fn verdict_colors(level: FlightLevel, colors: &ThemeColors) -> (Color32, Color32, BadgeTone) {
    match level {
        FlightLevel::Go => (colors.ok, colors.ok_bg, BadgeTone::Ok),
        FlightLevel::Caution => (colors.warn, colors.warn_bg, BadgeTone::Warn),
        FlightLevel::NoGo => (colors.danger, colors.danger_bg, BadgeTone::Danger),
        FlightLevel::Unknown => (colors.fg_muted, colors.surface2, BadgeTone::Muted),
    }
}

pub fn verdict_label(level: FlightLevel) -> &'static str {
    match level {
        FlightLevel::Go => i18n::t(Key::WxVerdictGo),
        FlightLevel::Caution => i18n::t(Key::WxVerdictCaution),
        FlightLevel::NoGo => i18n::t(Key::WxVerdictNoGo),
        FlightLevel::Unknown => i18n::t(Key::WxVerdictUnknown),
    }
}

pub fn zone_kind_color(kind: ZoneKind, colors: &ThemeColors) -> Color32 {
    match kind {
        ZoneKind::Prohibited => colors.danger,
        ZoneKind::Restricted
        | ZoneKind::Danger
        | ZoneKind::Warning
        | ZoneKind::Alert
        | ZoneKind::Tfr
        | ZoneKind::LowOverflightRestriction => colors.accent,
        ZoneKind::Ctr | ZoneKind::Atz | ZoneKind::Mctr => colors.attitude_sky,
        ZoneKind::Tma | ZoneKind::Cta => {
            theme::lerp_color(colors.attitude_sky, Color32::WHITE, 0.35)
        }
        _ => colors.fg_muted,
    }
}

/// Renders the Weather & Airspace page (1024x600 safe, vertical scroll, no horizontal overflow).
pub fn render_weather_page(
    ui: &mut Ui,
    wx_ui: &mut WxUiState,
    settings: &mut AppSettings,
    session: &Session,
    snapshot: &SessionSnapshot,
    colors: &ThemeColors,
) {
    let avail_w = non_neg(ui.available_width());
    let avail_h = non_neg(ui.available_height());

    if !settings.wx_enabled {
        egui::ScrollArea::vertical()
            .id_salt("weather_opt_in_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(avail_w);
                ui.add_space((avail_h * 0.12).clamp(16.0, 72.0));
                ui.vertical_centered(|ui| {
                    let card_w = avail_w.min(560.0);
                    ui.allocate_ui(vec2(card_w, 0.0), |ui| {
                        shared::card_frame(colors).show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                                    ui.label(
                                        RichText::new(egui_phosphor::regular::CLOUD_SUN)
                                            .size(26.0)
                                            .color(colors.accent),
                                    );
                                    ui.label(
                                        RichText::new(i18n::t(Key::WxOptInTitle))
                                            .font(theme::font_page_title())
                                            .color(colors.fg),
                                    );
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(i18n::t(Key::WxOptInDesc))
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(4.0);
                                if shared::primary_button(ui, colors, i18n::t(Key::WxOptInBtn))
                                    .clicked()
                                {
                                    settings.wx_enabled = true;
                                    settings.airspace_enabled = true;
                                    let _ = settings.save();
                                    wx_ui.trigger_manual_refresh(
                                        settings,
                                        snapshot,
                                        session.runtime_handle(),
                                        ui.ctx(),
                                    );
                                }
                                shared::hairline_divider(ui, colors);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(i18n::t(Key::WxAdvisoryNotice))
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    });
                });
            });
        return;
    }

    let fix = connected_vehicle_fix(snapshot);
    let has_fix = fix.is_some();
    let is_online_ready = has_fix && !wx_ui.offline;

    // Header bar
    ui.horizontal(|ui| {
        ui.set_width(avail_w);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            ui.label(
                RichText::new(i18n::t(Key::WxTitle))
                    .font(theme::font_page_title())
                    .color(colors.fg),
            );
            ui.label(
                RichText::new(i18n::t(Key::WxSubtitle))
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            let refresh_label = if wx_ui.loading_wx {
                i18n::t(Key::WxRefreshing)
            } else {
                i18n::t(Key::WxRefreshBtn)
            };
            let refresh_resp = ui
                .add_enabled_ui(has_fix && !wx_ui.loading_wx, |ui| {
                    shared::secondary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::REFRESH, refresh_label),
                    )
                })
                .inner;
            if refresh_resp.clicked() && has_fix && !wx_ui.loading_wx {
                wx_ui.trigger_manual_refresh(
                    settings,
                    snapshot,
                    session.runtime_handle(),
                    ui.ctx(),
                );
            }

            let coord_text = match fix {
                Some((lat, lon, _)) => {
                    format!("{:.2}, {:.2}", round_coord_01(lat), round_coord_01(lon))
                }
                None => "—".to_string(),
            };
            egui::Frame::NONE
                .fill(colors.surface2)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{} {coord_text}", icons::MAP_PIN))
                            .font(FontId::new(12.0, theme::mono()))
                            .color(if has_fix { colors.fg } else { colors.fg_muted }),
                    );
                });
        });
    });

    ui.add_space(10.0);

    let now_unix = current_unix_secs();
    let assessment_opt = wx_ui.current_assessment(settings);
    let current_hour = assessment_opt.as_ref().map(|(h, _, _, _)| h.clone());
    let current_kp = assessment_opt.as_ref().and_then(|(_, kp, _, _)| *kp);
    let current_sats = assessment_opt.as_ref().and_then(|(_, _, s, _)| *s);
    let current_assess = assessment_opt.as_ref().map(|(_, _, _, a)| a.clone());

    egui::ScrollArea::vertical()
        .id_salt("weather_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let content_w = non_neg(ui.available_width());
            ui.set_width(content_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            if !has_fix {
                shared::callout(
                    ui,
                    colors,
                    BadgeTone::Muted,
                    icons::GPS,
                    i18n::t(Key::WxWaitingVehicleFix),
                );
                ui.add_space(10.0);
            } else if wx_ui.offline {
                let offline_msg = format!(
                    "{} — {}",
                    i18n::t(Key::WxNoInternet),
                    i18n::t(Key::WxNoInternetHint)
                );
                shared::callout(ui, colors, BadgeTone::Warn, icons::WARNING, &offline_msg);
                ui.add_space(10.0);
            }

            // 1. Verdict card + preset/altitude controls
            ui.add_enabled_ui(is_online_ready, |ui| {
                render_verdict_card(
                    ui,
                    wx_ui,
                    settings,
                    current_assess.as_ref(),
                    has_fix,
                    colors,
                );
            });

            // Advisory + SHGM link (always visible under the verdict card)
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::WxAdvisoryNotice))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );
                if has_fix
                    && wx_ui.nearby_countries.iter().any(|c| c == "tr")
                    && shared::ghost_button(
                        ui,
                        colors,
                        egui_phosphor::regular::ARROW_SQUARE_OUT,
                        i18n::t(Key::WxShgmLinkBtn),
                    )
                    .clicked()
                    && let Err(err) = shared::open_external_url("https://iha.shgm.gov.tr")
                {
                    tracing::warn!(error = %err, "Failed to open SHGM URL");
                }
            });
            ui.add_space(12.0);

            // 2. Now tiles
            ui.add_enabled_ui(is_online_ready, |ui| {
                render_now_tiles(
                    ui,
                    settings,
                    wx_ui.forecast.as_ref(),
                    current_hour.as_ref(),
                    current_kp,
                    current_sats,
                    now_unix,
                    colors,
                );
            });

            // 3. Hourly table (48 h)
            ui.add_enabled_ui(is_online_ready, |ui| {
                render_hourly_table(ui, wx_ui, settings, now_unix, colors);
            });

            // 4. Airspace here
            let ground_msl_m = shared::vehicle_ground_msl_m(snapshot);
            ui.add_enabled_ui(
                has_fix && settings.airspace_enabled && !wx_ui.offline,
                |ui| {
                    render_airspace_here_card(ui, wx_ui, settings, fix, ground_msl_m, colors);
                },
            );

            // 5. Footer: data sources + fetch time
            render_footer(ui, wx_ui, colors);
        });
}

fn render_verdict_card(
    ui: &mut Ui,
    wx_ui: &WxUiState,
    settings: &mut AppSettings,
    assessment: Option<&lunar_app::wx::Assessment>,
    has_fix: bool,
    colors: &ThemeColors,
) {
    let level = assessment.map(|a| a.level).unwrap_or(FlightLevel::Unknown);
    let (v_fg, v_bg, _) = verdict_colors(level, colors);
    let v_label = if !has_fix || wx_ui.offline || assessment.is_none() {
        i18n::t(Key::WxVerdictUnknown)
    } else {
        verdict_label(level)
    };

    shared::section_card(ui, colors, None, |ui| {
        ui.set_width(non_neg(ui.available_width()));

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);

            // Big verdict badge
            egui::Frame::NONE
                .fill(v_bg)
                .stroke(Stroke::new(1.0_f32, v_fg.gamma_multiply(0.5)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        let (dot_rect, _) =
                            ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 5.0, v_fg);
                        ui.label(
                            RichText::new(v_label)
                                .font(FontId::new(18.0, theme::semibold()))
                                .color(v_fg),
                        );
                    });
                });

            // Preset selector + flight altitude
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 6.0);

                // Flight altitude input
                egui::Frame::NONE
                    .fill(colors.surface2)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.set_height(30.0);
                        ui.horizontal_centered(|ui| {
                            ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
                            match settings.alt_unit {
                                AltUnit::Meters => {
                                    let mut alt_m = settings.wx_flight_alt_m;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut alt_m)
                                                .range(1.0..=500.0)
                                                .speed(1.0)
                                                .suffix(" m"),
                                        )
                                        .changed()
                                    {
                                        settings.wx_flight_alt_m = alt_m.clamp(1.0, 500.0);
                                        let _ = settings.save();
                                    }
                                }
                                AltUnit::Feet => {
                                    let mut alt_ft = settings.wx_flight_alt_m * 3.28084;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut alt_ft)
                                                .range(3.0..=1640.0)
                                                .speed(5.0)
                                                .suffix(" ft"),
                                        )
                                        .changed()
                                    {
                                        settings.wx_flight_alt_m =
                                            (alt_ft / 3.28084).clamp(1.0, 500.0);
                                        let _ = settings.save();
                                    }
                                }
                            }
                        });
                    });
                ui.label(
                    RichText::new(i18n::t(Key::WxFlightAltLabel))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );

                // Preset selector
                let mut preset = PresetChoice::from_setting(&settings.wx_limits_preset);
                let prev = preset;
                shared::segmented_control(
                    ui,
                    colors,
                    &mut preset,
                    &[
                        (PresetChoice::Teknofest, i18n::t(Key::WxPresetTeknofest)),
                        (PresetChoice::SmallQuad, i18n::t(Key::WxPresetSmallQuad)),
                        (PresetChoice::Custom, i18n::t(Key::WxPresetCustom)),
                    ],
                );
                if preset != prev {
                    if preset == PresetChoice::Custom && settings.wx_limits.is_none() {
                        settings.wx_limits = Some(WxUiState::effective_limits(settings));
                    }
                    settings.wx_limits_preset = preset.as_setting().to_string();
                    let _ = settings.save();
                }
            });
        });

        ui.add_space(10.0);
        shared::hairline_divider(ui, colors);
        ui.add_space(8.0);

        if let Some(a) = assessment {
            if let Some(band) = a.wind_alt_used_m {
                ui.label(
                    RichText::new(i18n::wx_wind_band_note(band))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
                ui.add_space(4.0);
            }
            if a.reasons.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::WxAllLimitsOk))
                        .font(theme::font_body())
                        .color(colors.ok),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    for reason in &a.reasons {
                        let (r_fg, r_bg, _) = verdict_colors(reason.level, colors);
                        let text = i18n::wx_reason_text(
                            reason,
                            settings.wind_unit,
                            settings.temp_unit,
                            a.wind_alt_used_m,
                        );
                        egui::Frame::NONE
                            .fill(r_bg)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.0, r_fg);
                                    ui.label(
                                        RichText::new(text).font(theme::font_meta()).color(r_fg),
                                    );
                                });
                            });
                    }
                });
            }
        } else {
            ui.label(
                RichText::new("—")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_now_tiles(
    ui: &mut Ui,
    settings: &AppSettings,
    forecast: Option<&WxForecast>,
    hour: Option<&WxHour>,
    kp: Option<f32>,
    sats: Option<lunar_app::wx::GnssCounts>,
    now_unix: i64,
    colors: &ThemeColors,
) {
    shared::section_card(ui, colors, Some(i18n::t(Key::WxNowTitle)), |ui| {
        let avail = non_neg(ui.available_width());
        ui.set_width(avail);
        // Responsive tile width: fits 6 columns cleanly at ~1000 px, 4 columns on narrower splits
        let cols = if avail >= 920.0 { 6 } else { 4 };
        let gap = 8.0_f32;
        let tile_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).max(136.0);

        let w10 = format_wind_opt(hour.and_then(|h| h.wind_10m_ms), settings);
        let w80 = format_wind_opt(hour.and_then(|h| h.wind_80m_ms), settings);
        let w120 = format_wind_opt(hour.and_then(|h| h.wind_120m_ms), settings);
        let gust = format_wind_opt(hour.and_then(|h| h.gust_10m_ms), settings);

        let dir_deg = hour.and_then(|h| h.wind_dir_deg);
        let dir_str = match dir_deg {
            Some(d) => format!("{} ({:.0}°)", cardinal_dir(d), d.rem_euclid(360.0)),
            None => "—".to_string(),
        };

        let rain_str = match hour.and_then(|h| h.precip_prob_pct) {
            Some(p) => match hour.and_then(|h| h.precip_mm) {
                Some(mm) if mm > 0.05 => format!("{p:.0}% ({mm:.1} mm)"),
                _ => format!("{p:.0}%"),
            },
            None => "—".to_string(),
        };

        let (temp_v, temp_u) = settings.temp_unit.format_opt(hour.and_then(|h| h.temp_c));
        let temp_str = if temp_v == "—" {
            "—".to_string()
        } else {
            format!("{temp_v} {temp_u}")
        };

        let vis_str = match hour.and_then(|h| h.visibility_m) {
            Some(v) if v >= 1000.0 => format!("{:.1} km", v / 1000.0),
            Some(v) => format!("{v:.0} m"),
            None => "—".to_string(),
        };

        let cloud_str = match hour.and_then(|h| h.cloud_low_pct) {
            Some(c) => format!("{c:.0}%"),
            None => "—".to_string(),
        };

        let kp_str = match kp {
            Some(k) => format!("{k:.1}"),
            None => "—".to_string(),
        };

        let (sats_main, sats_sub) = match sats {
            Some(c) => (
                format!("{}", c.total),
                Some(format!(
                    "GPS:{} GLO:{} GAL:{} BDS:{}",
                    c.gps, c.glonass, c.galileo, c.beidou
                )),
            ),
            None => ("—".to_string(), None),
        };

        let sun_str = match forecast.and_then(|fc| {
            fc.sun_for_timestamp(now_unix)
                .map(|s| (s, fc.utc_offset_secs))
        }) {
            Some((sun, off)) => {
                let sr = sun
                    .sunrise_unix
                    .map(|t| format_hhmm_local(t, off))
                    .unwrap_or_else(|| "—".to_string());
                let ss = sun
                    .sunset_unix
                    .map(|t| format_hhmm_local(t, off))
                    .unwrap_or_else(|| "—".to_string());
                format!("{sr} / {ss}")
            }
            None => "—".to_string(),
        };

        // Explicit rows: egui child frames inside horizontal_wrapped do not wrap
        // (their size is unknown up front), which made the row overflow the window.
        let tiles: [(&str, &str, Option<&str>, Option<f32>); 12] = [
            (i18n::t(Key::WxWind10m), &w10, None, None),
            (i18n::t(Key::WxWind80m), &w80, None, None),
            (i18n::t(Key::WxWind120m), &w120, None, None),
            (i18n::t(Key::WxWindDir), &dir_str, None, dir_deg),
            (i18n::t(Key::WxGust), &gust, None, None),
            (i18n::t(Key::WxRain), &rain_str, None, None),
            (i18n::t(Key::WxTemp), &temp_str, None, None),
            (i18n::t(Key::WxVisibility), &vis_str, None, None),
            (i18n::t(Key::WxLowCloud), &cloud_str, None, None),
            (i18n::t(Key::WxKp), &kp_str, None, None),
            (i18n::t(Key::WxSats), &sats_main, sats_sub.as_deref(), None),
            (i18n::t(Key::WxSunTimes), &sun_str, None, None),
        ];
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                for (label, value, sub, dir) in row {
                    wx_tile(ui, colors, tile_w, label, value, *sub, *dir);
                }
            });
        }
    });
}

fn wx_tile(
    ui: &mut Ui,
    colors: &ThemeColors,
    width: f32,
    label: &str,
    value: &str,
    sub: Option<&str>,
    wind_dir_deg: Option<f32>,
) {
    egui::Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let inner_w = non_neg(width - 22.0);
            ui.set_width(inner_w);
            ui.set_min_height(52.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .truncate(),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    if let Some(deg) = wind_dir_deg {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        if ui.is_rect_visible(r) {
                            paint_wind_arrow(ui.painter(), r.center(), deg, colors.info);
                        }
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(value)
                                .font(FontId::new(14.0, theme::mono()))
                                .color(if value == "—" {
                                    colors.fg_muted
                                } else {
                                    colors.fg
                                }),
                        )
                        .truncate(),
                    );
                });
                if let Some(sub_txt) = sub {
                    ui.add(
                        egui::Label::new(
                            RichText::new(sub_txt)
                                .font(FontId::new(10.5, theme::mono()))
                                .color(colors.fg_muted),
                        )
                        .truncate(),
                    );
                }
            });
        });
}

fn paint_wind_arrow(painter: &egui::Painter, center: Pos2, from_deg: f32, color: Color32) {
    // Meteorological wind direction is where wind blows FROM; draw arrow pointing where it blows TO.
    let to_rad = (from_deg + 180.0).to_radians();
    let dir = vec2(to_rad.sin(), -to_rad.cos());
    let perp = vec2(-dir.y, dir.x);
    let tail = center - dir * 5.5;
    let tip = center + dir * 5.5;
    let left = tip - dir * 3.5 + perp * 3.0;
    let right = tip - dir * 3.5 - perp * 3.0;
    painter.line_segment([tail, tip], Stroke::new(1.5_f32, color));
    painter.line_segment([left, tip], Stroke::new(1.5_f32, color));
    painter.line_segment([right, tip], Stroke::new(1.5_f32, color));
}

fn cardinal_dir(deg: f32) -> &'static str {
    let d = deg.rem_euclid(360.0);
    let idx = (((d + 22.5) / 45.0).floor() as usize) % 8;
    match i18n::current_lang() {
        Lang::Tr => ["K", "KD", "D", "GD", "G", "GB", "B", "KB"][idx],
        Lang::En => ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][idx],
    }
}

fn format_wind_opt(val_ms: Option<f32>, settings: &AppSettings) -> String {
    let (v, u) = settings.wind_unit.format_opt(val_ms);
    if v == "—" {
        "—".to_string()
    } else {
        format!("{v} {u}")
    }
}

fn render_hourly_table(
    ui: &mut Ui,
    wx_ui: &mut WxUiState,
    settings: &AppSettings,
    now_unix: i64,
    colors: &ThemeColors,
) {
    shared::section_card(ui, colors, Some(i18n::t(Key::WxHourlyTitle)), |ui| {
        ui.set_width(non_neg(ui.available_width()));

        let Some(fc) = wx_ui.forecast.clone() else {
            ui.label(
                RichText::new("—")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        };

        let kp_points = wx_ui.kp_points.clone();
        let limits = WxUiState::effective_limits(settings);
        let sat_map = wx_ui.hourly_gnss_counts().clone();

        let upcoming: Vec<&WxHour> = fc
            .hours
            .iter()
            .filter(|h| h.time_unix >= now_unix - 1800)
            .take(48)
            .collect();

        if upcoming.is_empty() {
            ui.label(
                RichText::new("—")
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("wx_hourly_table_scroll")
            .max_height(240.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(non_neg(ui.available_width()));
                egui::Grid::new("wx_hourly_grid")
                    .num_columns(9)
                    .spacing([14.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for col_key in [
                            Key::WxColTime,
                            Key::WxColStatus,
                            Key::WxColWind,
                            Key::WxColGust,
                            Key::WxColRain,
                            Key::WxColTemp,
                            Key::WxColCloud,
                            Key::WxColKp,
                            Key::WxColSats,
                        ] {
                            ui.label(
                                RichText::new(i18n::t(col_key))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                        }
                        ui.end_row();

                        let mut last_day: Option<i64> = None;
                        for hour in upcoming {
                            let kp = kp_for_timestamp(&kp_points, hour.time_unix);
                            let sats = sat_map.get(&hour.time_unix).map(|c| c.total);
                            let a = assess(hour, kp, sats, &limits, settings.wx_flight_alt_m);
                            let (st_fg, st_bg, _) = verdict_colors(a.level, colors);

                            let local_day =
                                (hour.time_unix + i64::from(fc.utc_offset_secs)).div_euclid(86_400);
                            let hhmm = format_hhmm_local(hour.time_unix, fc.utc_offset_secs);
                            let time_txt = if last_day != Some(local_day) {
                                last_day = Some(local_day);
                                let ymd = format_ymd_local(hour.time_unix, fc.utc_offset_secs);
                                let md = ymd.get(5..10).unwrap_or(&ymd);
                                format!("{md} {hhmm}")
                            } else {
                                hhmm
                            };
                            ui.label(
                                RichText::new(time_txt)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );

                            egui::Frame::NONE
                                .fill(st_bg)
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
                                        let (d_rect, _) =
                                            ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                        ui.painter().circle_filled(d_rect.center(), 3.0, st_fg);
                                        ui.label(
                                            RichText::new(verdict_label(a.level))
                                                .font(theme::font_meta())
                                                .color(st_fg),
                                        );
                                    });
                                });

                            let wind_val = match a.wind_alt_used_m {
                                Some(120) => hour.wind_120m_ms.or(hour.wind_10m_ms),
                                Some(80) => hour.wind_80m_ms.or(hour.wind_10m_ms),
                                _ => hour.wind_10m_ms,
                            };
                            ui.label(
                                RichText::new(format_wind_opt(wind_val, settings))
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            ui.label(
                                RichText::new(format_wind_opt(hour.gust_10m_ms, settings))
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            let rain = hour
                                .precip_prob_pct
                                .map(|p| format!("{p:.0}%"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(rain)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            let (tv, tu) = settings.temp_unit.format_opt(hour.temp_c);
                            let temp = if tv == "—" {
                                "—".to_string()
                            } else {
                                format!("{tv} {tu}")
                            };
                            ui.label(
                                RichText::new(temp)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            let cloud = hour
                                .cloud_low_pct
                                .map(|c| format!("{c:.0}%"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(cloud)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            let kp_s = kp
                                .map(|k| format!("{k:.1}"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(kp_s)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            let sat_s = sats
                                .map(|s| format!("{s}"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(sat_s)
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg),
                            );
                            ui.end_row();
                        }
                    });
            });
    });
}

fn is_zone_above_flight_alt(
    zone: &lunar_app::airspace::Zone,
    flight_alt_agl_m: f32,
    ground_msl_m: Option<f64>,
) -> bool {
    let agl = f64::from(flight_alt_agl_m);
    if !agl.is_finite() {
        return false;
    }
    match ground_msl_m {
        Some(g) => zone.is_above_alt_msl(g + agl, g),
        None => {
            zone.lower.datum == lunar_app::airspace::ReferenceDatum::Gnd
                && zone.is_above_alt_msl(agl, 0.0)
        }
    }
}

fn render_airspace_here_card(
    ui: &mut Ui,
    wx_ui: &WxUiState,
    settings: &AppSettings,
    fix: Option<(f64, f64, f32)>,
    ground_msl_m: Option<f64>,
    colors: &ThemeColors,
) {
    shared::section_card(ui, colors, Some(i18n::t(Key::WxAirspaceHereTitle)), |ui| {
        ui.set_width(non_neg(ui.available_width()));

        if !settings.airspace_enabled {
            ui.label(
                RichText::new(i18n::t(Key::WxAirspaceLayerOff))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        }

        let Some((lat, lon, _)) = fix else {
            ui.label(
                RichText::new(i18n::t(Key::WxWaitingVehicleFix))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        };

        if wx_ui.loading_airspace && !wx_ui.has_airspace_data_for_nearby() {
            ui.label(
                RichText::new(i18n::t(Key::WxAirspaceLoading))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        }

        if wx_ui.all_nearby_no_data() {
            ui.label(
                RichText::new(i18n::t(Key::WxAirspaceNoCountryData))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        }

        if !wx_ui.has_airspace_data_for_nearby() {
            let msg = if wx_ui.offline {
                i18n::t(Key::WxNoInternet)
            } else {
                i18n::t(Key::PlanAirspaceNoData)
            };
            ui.label(
                RichText::new(msg)
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
            return;
        }

        let zones = wx_ui.airspace_store.zones_at(lat, lon);
        if zones.is_empty() {
            let date_str = wx_ui
                .nearby_airspace_date()
                .unwrap_or_else(|| "—".to_string());
            ui.label(
                RichText::new(i18n::wx_no_zones_here(&date_str))
                    .font(theme::font_body())
                    .color(colors.fg_muted),
            );
        } else {
            let mut ranked: Vec<(_, bool)> = zones
                .iter()
                .map(|z| {
                    let above = is_zone_above_flight_alt(z, settings.wx_flight_alt_m, ground_msl_m);
                    (z, above)
                })
                .collect();
            ranked.sort_by(|(za, above_a), (zb, above_b)| {
                above_a
                    .cmp(above_b)
                    .then_with(|| za.kind.sort_priority().cmp(&zb.kind.sort_priority()))
                    .then_with(|| za.name.cmp(&zb.name))
            });

            for (idx, (z, above_alt)) in ranked.iter().enumerate() {
                if idx > 0 {
                    shared::hairline_divider(ui, colors);
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    let k_col = if *above_alt {
                        colors.fg_muted
                    } else {
                        zone_kind_color(z.kind, colors)
                    };
                    let name_col = if *above_alt {
                        colors.fg_muted
                    } else {
                        colors.fg
                    };
                    egui::Frame::NONE
                        .fill(k_col.gamma_multiply(if *above_alt { 0.10 } else { 0.16 }))
                        .stroke(Stroke::new(
                            1.0_f32,
                            k_col.gamma_multiply(if *above_alt { 0.35 } else { 0.6 }),
                        ))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(i18n::wx_zone_kind_label(z.kind))
                                    .font(theme::font_meta())
                                    .color(k_col),
                            );
                        });
                    ui.label(
                        RichText::new(&z.name)
                            .font(if *above_alt {
                                theme::font_body()
                            } else {
                                theme::font_body_semibold()
                            })
                            .color(name_col),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} – {}",
                            z.lower.display_string(),
                            z.upper.display_string()
                        ))
                        .font(FontId::new(12.0, theme::mono()))
                        .color(colors.fg_muted),
                    );
                    if *above_alt {
                        ui.label(
                            RichText::new(i18n::t(Key::WxAirspaceAboveFlightAlt))
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    }
                });
                ui.add_space(4.0);
            }
        }
    });
}

fn render_footer(ui: &mut Ui, wx_ui: &WxUiState, colors: &ThemeColors) {
    let offset = wx_ui
        .forecast
        .as_ref()
        .map(|f| f.utc_offset_secs)
        .unwrap_or(0);
    let wx_time = wx_ui
        .forecast
        .as_ref()
        .map(|f| format_hhmm_local(f.fetched_at_unix, offset));
    let kp_time = wx_ui
        .kp_fetched_at_unix
        .map(|t| format_hhmm_local(t, offset));
    let tle_time = wx_ui
        .tle_fetched_at_unix
        .map(|t| format_hhmm_local(t, offset));

    let wx_src = i18n::wx_footer_weather(
        wx_ui.forecast.as_ref().map(|f| f.source),
        wx_time.as_deref(),
    );
    let kp_src = match kp_time {
        Some(t) => format!("{} · {t}", i18n::t(Key::WxFooterKp)),
        None => i18n::t(Key::WxFooterKp).to_string(),
    };
    let tle_src = match tle_time {
        Some(t) => format!("{} · {t}", i18n::t(Key::WxFooterSats)),
        None => i18n::t(Key::WxFooterSats).to_string(),
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
        for item in [
            wx_src,
            kp_src,
            tle_src,
            i18n::t(Key::WxFooterAirspace).to_string(),
        ] {
            ui.label(
                RichText::new(item)
                    .font(theme::font_meta())
                    .color(colors.fg_muted),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunar_app::airspace::{BBox, Limit, LimitUnit, ReferenceDatum, Zone};

    fn test_zone(lower: Limit, upper: Limit) -> Zone {
        Zone {
            name: "TEST".to_string(),
            kind: ZoneKind::Tma,
            icao_class: None,
            country: "TR".to_string(),
            lower,
            upper,
            updated_at: String::new(),
            polygons: Vec::new(),
            holes: Vec::new(),
            bbox: BBox {
                min_lon: 0.0,
                min_lat: 0.0,
                max_lon: 1.0,
                max_lat: 1.0,
            },
        }
    }

    #[test]
    fn test_is_zone_above_flight_alt() {
        let tma = test_zone(
            Limit {
                value: 4500.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
            Limit {
                value: 245.0,
                unit: LimitUnit::FlightLevel,
                datum: ReferenceDatum::Std,
            },
        );
        // 50 m AGL at 900 m ground = 950 m MSL < 1371.6 m -> above flight alt
        assert!(is_zone_above_flight_alt(&tma, 50.0, Some(900.0)));
        // Unknown ground with MSL limit -> conservative false
        assert!(!is_zone_above_flight_alt(&tma, 50.0, None));

        let ctr = test_zone(
            Limit {
                value: 0.0,
                unit: LimitUnit::Meters,
                datum: ReferenceDatum::Gnd,
            },
            Limit {
                value: 4000.0,
                unit: LimitUnit::Feet,
                datum: ReferenceDatum::Msl,
            },
        );
        assert!(!is_zone_above_flight_alt(&ctr, 50.0, Some(900.0)));
    }
}
