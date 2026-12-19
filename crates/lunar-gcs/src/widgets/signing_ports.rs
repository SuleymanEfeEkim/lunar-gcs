//! Vehicle-side MAVLink signing policy card (`MAVn_OPTIONS` and `MAV_GCS_SYSID`).

use std::sync::{Arc, Mutex};

use egui::{CornerRadius, FontId, Frame, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::params::{ParamPullStatus, map_param_error};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::signing_ports::{
    MAV_OPT_ACCEPT_UNSIGNED, clear_accept_unsigned, gcs_id_policy, gcs_id_range,
    port_signing_report, would_lock_out,
};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::ConfirmDialogState;
use crate::widgets::shared::{self, BadgeTone, non_neg};

/// Confirm dialog action identifier for clearing `MAVn_OPTIONS` bit 0.
pub const ACTION_CLEAR_UNSIGNED: &str = "signing_port_clear_unsigned";

/// MAVLink system ID used by this ground control station.
const OUR_GCS_SYSID: u8 = lunar_core::identity::GCS_SYSTEM_ID;

type WriteResultSlot = Arc<Mutex<Option<(u8, Result<u32, String>)>>>;

/// UI state for the vehicle-side signing ports card on Settings → İmza anahtarları.
pub struct SigningPortsUiState {
    /// Pending confirm target: `(channel, param_name, new_options_value)`.
    pub pending_disable: Option<(u8, String, u32)>,
    /// Channel currently awaiting a `PARAM_VALUE` echo from the vehicle.
    pub write_in_flight: Option<u8>,
    /// Result produced by the background `ParamClient::set` task.
    pub write_result: WriteResultSlot,
    /// Last completed write result `(is_error, message)` — success only after `PARAM_VALUE`.
    pub last_status: Option<(bool, String)>,
    /// Set to `true` after a verified `PARAM_VALUE` echo clears bit 0.
    pub reboot_needed: bool,
}

impl Default for SigningPortsUiState {
    fn default() -> Self {
        Self {
            pending_disable: None,
            write_in_flight: None,
            write_result: Arc::new(Mutex::new(None)),
            last_status: None,
            reboot_needed: false,
        }
    }
}

impl SigningPortsUiState {
    /// Starts the async parameter write to clear bit 0 after the user confirms.
    pub fn execute_pending_write(&mut self, session: &Session, ctx: &egui::Context) {
        let Some((channel, param_name, new_value)) = self.pending_disable.take() else {
            return;
        };
        let Some(pc) = session.param_client() else {
            self.last_status = Some((true, i18n::t(Key::FlyPermissionDenied).to_string()));
            return;
        };

        let Some(rt) = session.runtime_handle() else {
            self.last_status = Some((true, i18n::t(Key::AnalysisRuntimeUnavailable).to_string()));
            return;
        };

        self.write_in_flight = Some(channel);
        self.last_status = None;
        let slot = self.write_result.clone();
        let ctx_clone = ctx.clone();

        rt.spawn(async move {
            let outcome = match pc.set(&param_name, f64::from(new_value), false).await {
                Ok(echo) => {
                    let echoed = echo.value.round().max(0.0) as u32;
                    if (echoed & MAV_OPT_ACCEPT_UNSIGNED) != 0 {
                        Err(format!("{param_name} echo still has bit 0 set ({echoed})"))
                    } else {
                        Ok(echoed)
                    }
                }
                Err(err) => Err(map_param_error(&err)),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((channel, outcome));
            }
            ctx_clone.request_repaint();
        });
    }

    fn drain_write_result(&mut self) {
        let taken = self.write_result.lock().ok().and_then(|mut g| g.take());
        if let Some((channel, result)) = taken {
            self.write_in_flight = None;
            match result {
                Ok(echoed) => {
                    self.last_status = Some((false, i18n::signing_ports_write_ok(channel, echoed)));
                    self.reboot_needed = true;
                }
                Err(err) => {
                    self.last_status = Some((true, i18n::signing_ports_write_err(channel, &err)));
                }
            }
        }
    }
}

/// Renders the "Araç tarafı" / "Vehicle side" card below the signing key list.
pub fn render_signing_ports_card(
    ui: &mut Ui,
    state: &mut SigningPortsUiState,
    confirm_dialog: &mut ConfirmDialogState,
    session: &Session,
    snapshot: &SessionSnapshot,
    can_write_params: bool,
    colors: &ThemeColors,
) {
    state.drain_write_result();

    let is_connected = snapshot.status == SessionStatus::Connected;
    let params_loaded = !snapshot.params.is_empty();

    shared::section_card(
        ui,
        colors,
        Some(i18n::t(Key::SigningPortsCardTitle)),
        |ui| {
            ui.set_width(non_neg(ui.available_width()));

            if !is_connected || !params_loaded {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.label(
                        RichText::new(i18n::t(Key::SigningPortsConnectPrompt))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    );
                    if is_connected {
                        let is_pulling =
                            matches!(snapshot.param_pull_status, ParamPullStatus::Pulling { .. });
                        if shared::ghost_button_enabled(
                            ui,
                            colors,
                            icons::DOWNLOAD,
                            i18n::t(Key::ParamsRefreshBtn),
                            !is_pulling,
                        )
                        .clicked()
                        {
                            session.pull_params();
                        }
                    }
                });
                return;
            }

            // 1. Current GCS link signing state
            let (conn_tone, conn_icon, conn_text) = if snapshot.is_signing {
                (
                    BadgeTone::Ok,
                    icons::LOCK,
                    i18n::t(Key::SigningPortsConnSigned),
                )
            } else {
                (
                    BadgeTone::Warn,
                    icons::WARNING,
                    i18n::t(Key::SigningPortsConnUnsigned),
                )
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                shared::status_badge(ui, colors, conn_tone, &format!("{conn_icon} {conn_text}"));
            });
            ui.add_space(10.0);

            // Lookup closure over the vehicle's loaded parameters
            let lookup = |name: &str| {
                snapshot
                    .params
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
                    .map(|p| p.value)
            };

            // 2. Per-port MAVn_OPTIONS table
            let ports = port_signing_report(&lookup);
            if ports.is_empty() {
                ui.label(
                    RichText::new(i18n::t(Key::SigningPortsEmpty))
                        .font(theme::font_meta())
                        .color(colors.fg_muted),
                );
            } else {
                for (idx, port) in ports.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(6.0);
                    }
                    let is_danger = port.accepts_unsigned == Some(true);
                    let row_bg = if is_danger {
                        colors.danger_bg
                    } else {
                        colors.surface2
                    };
                    let row_stroke = if is_danger {
                        Stroke::new(1.0_f32, colors.danger.gamma_multiply(0.55))
                    } else {
                        Stroke::new(1.0_f32, colors.border)
                    };

                    Frame::NONE
                        .fill(row_bg)
                        .stroke(row_stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                                        ui.label(
                                            RichText::new(i18n::signing_ports_channel_label(
                                                port.channel,
                                                port.serial,
                                            ))
                                            .font(FontId::new(12.5, theme::mono()))
                                            .color(colors.fg),
                                        );
                                        let accepts_color = match port.accepts_unsigned {
                                            Some(true) => colors.danger,
                                            Some(false) => colors.ok,
                                            None => colors.fg_muted,
                                        };
                                        ui.label(
                                            RichText::new(i18n::signing_ports_accepts_label(
                                                port.accepts_unsigned,
                                            ))
                                            .font(theme::font_body_semibold())
                                            .color(accepts_color),
                                        );
                                        if port.unicast {
                                            shared::status_badge(
                                                ui,
                                                colors,
                                                BadgeTone::Info,
                                                i18n::t(Key::SigningPortsTagUnicast),
                                            );
                                        }
                                        if port.no_forward {
                                            shared::status_badge(
                                                ui,
                                                colors,
                                                BadgeTone::Muted,
                                                i18n::t(Key::SigningPortsTagNoForward),
                                            );
                                        }
                                    });

                                    if port.channel == 1 {
                                        // ArduPilot always accepts unsigned packets on the first
                                        // MAVLink channel (usually USB), whatever MAV1_OPTIONS says.
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(i18n::t(
                                                    Key::SigningPortsChannel0Note,
                                                ))
                                                .font(theme::font_meta())
                                                .color(colors.warn),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if is_danger {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(i18n::t(
                                                    Key::SigningPortsAcceptsUnsignedDanger,
                                                ))
                                                .font(theme::font_meta())
                                                .color(colors.danger),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });

                                if is_danger && can_write_params {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let is_busy = state.write_in_flight.is_some();
                                            // Closing the unsigned door over an unsigned link could lock
                                            // this station out after the reboot: require a signed link first.
                                            let link_signed = snapshot.is_signing;
                                            let btn_label =
                                                if state.write_in_flight == Some(port.channel) {
                                                    i18n::t(Key::SigningPortsWriting)
                                                } else {
                                                    i18n::t(Key::SigningPortsCloseBtn)
                                                };
                                            if let Some(opts) = port.options {
                                                let resp = ui.add_enabled_ui(
                                                    !is_busy && link_signed,
                                                    |ui| {
                                                        shared::danger_button(ui, colors, btn_label)
                                                    },
                                                );
                                                let resp = egui::InnerResponse::new(
                                                    resp.inner.on_disabled_hover_text(i18n::t(
                                                        Key::SigningPortsNeedSignedLink,
                                                    )),
                                                    resp.response,
                                                );
                                                if resp.inner.clicked() {
                                                    let param_name =
                                                        format!("MAV{}_OPTIONS", port.channel);
                                                    let new_val = clear_accept_unsigned(opts);
                                                    state.pending_disable = Some((
                                                        port.channel,
                                                        param_name.clone(),
                                                        new_val,
                                                    ));
                                                    confirm_dialog.open(
                                                        ACTION_CLEAR_UNSIGNED,
                                                        i18n::t(Key::SigningPortsConfirmTitle),
                                                        i18n::signing_ports_confirm_desc(
                                                            &param_name,
                                                            opts,
                                                            new_val,
                                                        ),
                                                        false,
                                                    );
                                                }
                                            }
                                        },
                                    );
                                }
                            });
                        });
                }
            }

            // Last PARAM_VALUE write result (success shown ONLY after echo)
            if let Some((is_err, msg)) = &state.last_status {
                ui.add_space(8.0);
                let tone = if *is_err {
                    BadgeTone::Danger
                } else {
                    BadgeTone::Ok
                };
                let icon = if *is_err {
                    icons::WARNING
                } else {
                    icons::CHECK
                };
                shared::callout(ui, colors, tone, icon, msg);
            }

            if state.reboot_needed || snapshot.reboot_required.is_some() {
                ui.add_space(6.0);
                shared::callout(
                    ui,
                    colors,
                    BadgeTone::Warn,
                    icons::WARNING,
                    i18n::t(Key::SigningPortsRebootBanner),
                );
            }

            ui.add_space(12.0);
            shared::hairline_divider(ui, colors);
            ui.add_space(10.0);

            // 3. GCS sysid policy block (read-only)
            let policy = gcs_id_policy(&lookup);
            let range = gcs_id_range(&policy);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                ui.label(
                    RichText::new(i18n::signing_ports_gcs_id_line(range))
                        .font(theme::font_body_semibold())
                        .color(colors.fg),
                );
                ui.label(
                    RichText::new(i18n::signing_ports_only_gcs_line(policy.only_gcs_ids))
                        .font(theme::font_body())
                        .color(colors.fg_muted),
                );
                if would_lock_out(&policy, OUR_GCS_SYSID) {
                    ui.add_space(4.0);
                    shared::callout(
                        ui,
                        colors,
                        BadgeTone::Danger,
                        icons::WARNING,
                        &i18n::signing_ports_lockout_warning(OUR_GCS_SYSID),
                    );
                }
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::SigningPortsMultiGcsHelp))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );
            });

            ui.add_space(10.0);

            // 4. Reboot notice line
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new(icons::INFO).size(13.0).color(colors.info));
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::SigningPortsRebootNotice))
                            .font(theme::font_meta())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );
            });
        },
    );
}
