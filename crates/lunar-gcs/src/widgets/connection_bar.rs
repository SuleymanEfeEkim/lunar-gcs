//! Connection bar widget for the top bar (Mission-Planner style).
//!
//! Provides port selection (automatic, detected serial ports with friendly USB labels,
//! UDP listen/send, TCP client, saved connection profiles), baud selection for serial,
//! address input for network links, signing key toggle, and connect / disconnect controls
//! with failsafe confirmation dialogs.

use egui::{Color32, CornerRadius, Frame, Id, Margin, RichText, Stroke, Ui, vec2};
use lunar_app::keys::{KeyInfo, list_signing_keys};
use lunar_app::session::{Session, SessionSnapshot, SessionStatus};
use lunar_app::settings::{AppSettings, LastConnectionSetting};
use lunar_core::link::usb_ids::{self, PortClassification, SerialPortDescriptor};

use crate::i18n::{self, Key};
use crate::icons;
use crate::theme::{self, ThemeColors};
use crate::widgets::confirm_dialog::{ConfirmDialogState, DialogResult, render_confirm_dialog};
use crate::widgets::shared;
use crate::widgets::top_bar::BarDensity;

pub const SERIAL_BAUDS: &[u32] = &[
    115_200, 57_600, 921_600, 460_800, 230_400, 38_400, 19_200, 9_600,
];

pub struct ConnectionBarState {
    pub selected_port_key: String,
    pub baud: u32,
    pub network_address: String,
    pub signing_enabled: bool,
    pub ports: Vec<SerialPortDescriptor>,
    /// Android only: USB diagnostics lines, refreshed with the port list when it is empty.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub usb_diag: Vec<String>,
    /// Last automatic port refresh (Android re-scans while disconnected; no hotplug events reach us).
    pub last_auto_refresh: Option<std::time::Instant>,
    pub keys: Vec<KeyInfo>,
    pub disconnect_dialog: ConfirmDialogState,
    pub initialized: bool,
    pub last_error: Option<String>,
}

impl Default for ConnectionBarState {
    fn default() -> Self {
        Self {
            selected_port_key: "auto".to_string(),
            baud: 115_200,
            network_address: "0.0.0.0:14550".to_string(),
            signing_enabled: false,
            ports: Vec::new(),
            usb_diag: Vec::new(),
            last_auto_refresh: None,
            keys: Vec::new(),
            disconnect_dialog: ConfirmDialogState::default(),
            initialized: false,
            last_error: None,
        }
    }
}

impl ConnectionBarState {
    pub fn refresh_ports(&mut self) {
        self.ports = usb_ids::list_serial_ports();
        #[cfg(target_os = "android")]
        {
            // Always collected on Android so a pilot can report what the USB stack sees.
            self.usb_diag = crate::android_bridge::usb_diagnostics();
        }
    }

    /// Re-scans ports every 2 s while disconnected on Android, where a board plugged in after
    /// start-up otherwise only shows after opening the menu. No-op on desktop.
    pub fn auto_refresh_ports(&mut self, connected: bool) {
        if !cfg!(target_os = "android") || connected {
            return;
        }
        let now = std::time::Instant::now();
        if self
            .last_auto_refresh
            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_secs(2))
        {
            self.last_auto_refresh = Some(now);
            self.refresh_ports();
        }
    }

    pub fn refresh_keys(&mut self) {
        self.keys = list_signing_keys().unwrap_or_default();
        if self.keys.is_empty() {
            self.signing_enabled = false;
        }
    }

    pub fn initialize_from_settings(&mut self, settings: &AppSettings) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.refresh_ports();
        self.refresh_keys();

        if let Some(last) = &settings.last_connection {
            self.selected_port_key = last.port_key.clone();
            if let Ok(b) = last.baud.parse::<u32>() {
                self.baud = b;
            }
            self.network_address = last.network_address.clone();
            self.signing_enabled = last.signing_enabled && !self.keys.is_empty();
        }
    }

    pub fn is_network_port(&self) -> bool {
        self.selected_port_key == "udp"
            || self.selected_port_key == "udpout"
            || self.selected_port_key == "tcp"
            || self.selected_port_key.starts_with("profile:")
    }

    pub fn is_serial_port(&self) -> bool {
        !self.is_network_port()
    }
}

pub fn render_connection_bar(
    ui: &mut Ui,
    state: &mut ConnectionBarState,
    session: &Session,
    snapshot: &SessionSnapshot,
    settings: &mut AppSettings,
    colors: &ThemeColors,
    density: BarDensity,
) {
    state.initialize_from_settings(settings);

    let is_active = matches!(
        snapshot.status,
        SessionStatus::Connected | SessionStatus::Waiting | SessionStatus::Connecting
    );

    state.auto_refresh_ports(is_active);

    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

    if is_active {
        let disconnect_tooltip = if density == BarDensity::Tight {
            i18n::t(Key::ConnDisconnect)
        } else {
            i18n::t(Key::ConnDisconnectTooltip)
        };

        let disconnect_resp = if density != BarDensity::Tight {
            shared::pill_button(
                ui,
                i18n::t(Key::ConnDisconnect),
                colors.danger_bg,
                theme::lerp_color(colors.danger_bg, colors.danger, 0.10),
                Stroke::new(1.0_f32, colors.border),
                colors.danger,
                theme::font_body_semibold(),
            )
        } else {
            shared::round_icon_button(
                ui,
                colors,
                icons::DISCONNECT,
                colors.danger,
                colors.danger_bg,
                32.0,
            )
        };
        if disconnect_resp.on_hover_text(disconnect_tooltip).clicked() {
            let armed = snapshot.telemetry.armed == Some(true);
            let consequence = if armed {
                i18n::t(Key::ConnDisconnectArmedConsequence)
            } else {
                i18n::t(Key::ConnDisconnectDisarmedConsequence)
            };
            state.disconnect_dialog.open(
                "disconnect",
                i18n::t(Key::ConnDisconnectDialogTitle),
                consequence,
                false,
            );
        }

        // Active connection display (second in right_to_left layout, so it appears on the left)
        let active_link_text = if state.selected_port_key == "auto" {
            i18n::t(Key::ConnAutoConnection).to_string()
        } else if state.selected_port_key == "udp" {
            format!("UDP: {}", state.network_address)
        } else if state.selected_port_key == "udpout" {
            format!("UDP Out: {}", state.network_address)
        } else if state.selected_port_key == "tcp" {
            format!("TCP: {}", state.network_address)
        } else if let Some(stripped) = state.selected_port_key.strip_prefix("profile:") {
            let prof_name = settings
                .connection_profiles
                .iter()
                .find(|p| p.id == stripped)
                .map(|p| p.name.as_str())
                .unwrap_or_else(|| i18n::t(Key::ConnProfileFallback));
            format!("{prof_name}: {}", state.network_address)
        } else {
            format!("{}:{}", state.selected_port_key, state.baud)
        };

        if density != BarDensity::Full {
            // Compact: a 32x32 circle like the other header icon buttons (info only).
            shared::round_icon_button(
                ui,
                colors,
                icons::CONNECT,
                colors.fg_muted,
                colors.surface,
                32.0,
            )
            .on_hover_text(&active_link_text);
        } else {
            let link_label_text = active_link_text.as_str();

            let frame_resp = Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(255))
                .inner_margin(Margin::symmetric(12, 0))
                .show(ui, |ui| {
                    ui.set_height(30.0);
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            RichText::new(link_label_text)
                                .font(theme::font_meta())
                                .color(colors.fg_muted),
                        );
                    });
                });

            frame_resp.response.on_hover_text(&active_link_text);
        }
    } else {
        // Idle / Disconnected controls in reversed order for right_to_left layout:
        // 1. Connect button (first in right_to_left, so appears on the right)
        if shared::pill_button(
            ui,
            i18n::t(Key::ConnConnect),
            colors.accent,
            theme::lerp_color(colors.accent, Color32::WHITE, 0.08),
            Stroke::NONE,
            colors.accent_fg,
            theme::font_body_semibold(),
        )
        .clicked()
        {
            state.last_error = None;
            let target_link = resolve_target_link(state, settings);
            match target_link {
                Ok(link) => {
                    let signing_key_name = if state.signing_enabled {
                        state.keys.first().map(|k| k.name.clone())
                    } else {
                        None
                    };

                    // Remember last connection in settings
                    settings.last_connection = Some(LastConnectionSetting {
                        port_key: state.selected_port_key.clone(),
                        baud: state.baud.to_string(),
                        network_address: state.network_address.clone(),
                        signing_enabled: state.signing_enabled,
                        signing_key_name: signing_key_name.clone(),
                    });
                    let _ = settings.save();

                    session.set_tlog_enabled(settings.tlog_enabled);
                    session.connect(&link, signing_key_name.as_deref());
                }
                Err(err) => {
                    state.last_error = Some(err);
                }
            }
        }

        // 2. Signing key toggle (visible only when signing keys exist)
        if let Some(first_key) = state.keys.first() {
            let key_name = &first_key.name;
            let (btn_icon, tooltip, btn_color, btn_bg) = if state.signing_enabled {
                (
                    icons::SHIELD_CHECK,
                    i18n::conn_signing_active_tooltip(key_name),
                    colors.ok,
                    colors.ok_bg,
                )
            } else {
                (
                    icons::SHIELD,
                    i18n::t(Key::ConnSigningDisabled).to_string(),
                    colors.fg_muted,
                    colors.surface,
                )
            };

            let lock_resp =
                shared::round_icon_button(ui, colors, btn_icon, btn_color, btn_bg, 32.0);

            if lock_resp.on_hover_text(tooltip).clicked() {
                state.signing_enabled = !state.signing_enabled;
            }
        }

        // 3. Baud dropdown for serial / auto OR Address input for network
        if state.is_serial_port() {
            ui.scope(|ui| {
                apply_pill_widget_style(ui, colors);
                egui::ComboBox::from_id_salt("top_connection_baud_combo")
                    .width(76.0)
                    .selected_text(
                        RichText::new(state.baud.to_string())
                            .font(theme::font_meta())
                            .color(colors.fg),
                    )
                    .show_ui(ui, |ui| {
                        shared::animate_combo_open(
                            ui,
                            Id::new("top_connection_baud_combo_anim"),
                            |ui| {
                                ui.set_min_width(110.0);
                                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                for &b in SERIAL_BAUDS {
                                    if shared::popup_menu_item(
                                        ui,
                                        colors,
                                        &b.to_string(),
                                        state.baud == b,
                                    )
                                    .clicked()
                                    {
                                        state.baud = b;
                                        ui.close();
                                    }
                                }
                            },
                        );
                    });
            });
        } else {
            let input_w = if density == BarDensity::Tight {
                96.0
            } else {
                124.0
            };
            Frame::NONE
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .corner_radius(CornerRadius::same(255))
                .inner_margin(Margin::symmetric(12, 0))
                .show(ui, |ui| {
                    ui.set_height(30.0);
                    ui.horizontal_centered(|ui| {
                        let edit = egui::TextEdit::singleline(&mut state.network_address)
                            .desired_width(input_w)
                            .frame(false)
                            .font(theme::font_meta())
                            .hint_text("host:port");
                        ui.add(edit);
                    });
                });
        }

        // 4. Port selector ComboBox
        let current_port_label = if state.selected_port_key == "auto" {
            i18n::t(Key::ConnAuto).to_string()
        } else if state.selected_port_key == "udp" {
            i18n::t(Key::ConnUdpListen).to_string()
        } else if state.selected_port_key == "udpout" {
            i18n::t(Key::ConnUdpSend).to_string()
        } else if state.selected_port_key == "tcp" {
            i18n::t(Key::ConnTcpClient).to_string()
        } else if let Some(stripped) = state.selected_port_key.strip_prefix("profile:") {
            settings
                .connection_profiles
                .iter()
                .find(|p| p.id == stripped)
                .map(|p| i18n::conn_profile_label(&p.name))
                .unwrap_or_else(|| i18n::t(Key::ConnUnknownProfile).to_string())
        } else if let Some(p) = state
            .ports
            .iter()
            .find(|p| p.name == state.selected_port_key)
        {
            format_port_item_label(p)
        } else {
            state.selected_port_key.clone()
        };

        let port_combo_text = if density == BarDensity::Full {
            RichText::new(&current_port_label)
                .font(theme::font_meta())
                .color(colors.fg)
        } else {
            RichText::new(icons::CONNECT).size(14.0).color(colors.fg)
        };

        let response = ui
            .scope(|ui| {
                apply_pill_widget_style(ui, colors);
                let mut port_combo = egui::ComboBox::from_id_salt("top_connection_port_combo");
                if density == BarDensity::Full {
                    port_combo = port_combo.width(160.0);
                } else {
                    port_combo = port_combo.width(44.0);
                }
                port_combo.selected_text(port_combo_text).show_ui(ui, |ui| {
                    shared::animate_combo_open(
                        ui,
                        Id::new("top_connection_port_combo_anim"),
                        |ui| {
                            ui.set_min_width(240.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);

                            // Auto option
                            if shared::popup_menu_item(
                                ui,
                                colors,
                                i18n::t(Key::ConnAuto),
                                state.selected_port_key == "auto",
                            )
                            .clicked()
                            {
                                state.selected_port_key = "auto".to_string();
                                ui.close();
                            }

                            ui.separator();
                            ui.label(
                                RichText::new(i18n::t(Key::ConnSerialPorts))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );
                            // Android: always show what the USB stack sees so a pilot can report it.
                            #[cfg(target_os = "android")]
                            {
                                ui.label(
                                    RichText::new(lunar_core::lang::pick(
                                        "USB tanılama:",
                                        "USB diagnostics:",
                                    ))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                                );
                                for line in &state.usb_diag {
                                    ui.label(
                                        RichText::new(line)
                                            .font(theme::font_meta())
                                            .color(colors.fg_muted),
                                    );
                                }
                            }

                            if state.ports.is_empty() {
                                ui.label(
                                    RichText::new(i18n::t(Key::ConnNoPortsFound))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                            } else {
                                for p in &state.ports {
                                    let is_sel = state.selected_port_key == p.name;
                                    let label = format_port_item_label(p);
                                    if shared::popup_menu_item(ui, colors, &label, is_sel).clicked()
                                    {
                                        state.selected_port_key = p.name.clone();
                                        if p.kind == PortClassification::Radio {
                                            state.baud = 57_600;
                                        }
                                        ui.close();
                                    }
                                }
                            }

                            ui.separator();
                            ui.label(
                                RichText::new(i18n::t(Key::ConnNetworkLinks))
                                    .font(theme::font_meta())
                                    .color(colors.fg_muted),
                            );

                            if shared::popup_menu_item(
                                ui,
                                colors,
                                i18n::t(Key::ConnUdpListenOption),
                                state.selected_port_key == "udp",
                            )
                            .clicked()
                            {
                                state.selected_port_key = "udp".to_string();
                                if state.network_address.is_empty()
                                    || state.network_address == "192.168.4.1:14550"
                                    || state.network_address == "127.0.0.1:5760"
                                {
                                    state.network_address = "0.0.0.0:14550".to_string();
                                }
                                ui.close();
                            }

                            if shared::popup_menu_item(
                                ui,
                                colors,
                                i18n::t(Key::ConnUdpSendOption),
                                state.selected_port_key == "udpout",
                            )
                            .clicked()
                            {
                                state.selected_port_key = "udpout".to_string();
                                if state.network_address.is_empty()
                                    || state.network_address == "0.0.0.0:14550"
                                    || state.network_address == "127.0.0.1:5760"
                                {
                                    state.network_address = "192.168.4.1:14550".to_string();
                                }
                                ui.close();
                            }

                            if shared::popup_menu_item(
                                ui,
                                colors,
                                i18n::t(Key::ConnTcpClientOption),
                                state.selected_port_key == "tcp",
                            )
                            .clicked()
                            {
                                state.selected_port_key = "tcp".to_string();
                                if state.network_address.is_empty()
                                    || state.network_address == "0.0.0.0:14550"
                                    || state.network_address == "192.168.4.1:14550"
                                {
                                    state.network_address = "127.0.0.1:5760".to_string();
                                }
                                ui.close();
                            }

                            if !settings.connection_profiles.is_empty() {
                                ui.separator();
                                ui.label(
                                    RichText::new(i18n::t(Key::ConnSavedProfiles))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );
                                for prof in &settings.connection_profiles {
                                    let prof_key = format!("profile:{}", prof.id);
                                    let is_sel = state.selected_port_key == prof_key;
                                    let prof_label =
                                        format!("{} ({}:{})", prof.name, prof.kind, prof.address);
                                    if shared::popup_menu_item(ui, colors, &prof_label, is_sel)
                                        .clicked()
                                    {
                                        state.selected_port_key = prof_key;
                                        state.network_address = prof.address.clone();
                                        if let Some(b) = prof.baud {
                                            state.baud = b;
                                        }
                                        ui.close();
                                    }
                                }
                            }
                        },
                    );
                })
            })
            .inner;

        // When dropdown opens / is clicked, refresh serial ports and keys
        if response.response.clicked() {
            state.refresh_ports();
            state.refresh_keys();
        }

        let port_tooltip = if state.selected_port_key == "auto" {
            i18n::t(Key::ConnAutoConnection)
        } else {
            &current_port_label
        };
        if density != BarDensity::Full {
            response.response.on_hover_text(port_tooltip);
        } else {
            response
                .response
                .on_hover_text(i18n::t(Key::ConnSelectPortTooltip));
        }

        // 5. Show last connection error if any (last in right_to_left, so appears on the left)
        // Capped width + truncation: a long OS error must not squeeze the page navigation; the
        // full text stays available on hover.
        if let Some(err) = state.last_error.as_ref().or(snapshot.last_error.as_ref()) {
            // Room left of the controls after keeping space for the brand mark and the full page
            // navigation pill (8 tabs).
            const NAV_RESERVE: f32 = 520.0;
            let cap = if density == BarDensity::Full {
                240.0
            } else {
                140.0
            };
            let max_w = (ui.available_width() - NAV_RESERVE).min(cap);
            if max_w >= 80.0 {
                ui.scope(|ui| {
                    ui.set_max_width(max_w);
                    ui.add(
                        egui::Label::new(RichText::new(err).size(11.0).color(colors.danger))
                            .truncate(),
                    )
                    .on_hover_text(err);
                });
            } else {
                ui.label(
                    RichText::new(icons::WARNING)
                        .size(14.0)
                        .color(colors.danger),
                )
                .on_hover_text(err);
            }
        }
    }

    // Render Disconnect confirmation dialog if triggered
    if let DialogResult::Confirmed {
        action_id: "disconnect",
        ..
    } = render_confirm_dialog(ui.ctx(), &mut state.disconnect_dialog, colors)
    {
        session.disconnect();
    }
}

fn apply_pill_widget_style(ui: &mut Ui, colors: &ThemeColors) {
    let pill = CornerRadius::same(255);
    let border = Stroke::new(1.0_f32, colors.border);
    let style = ui.style_mut();
    style.spacing.interact_size.y = 32.0;

    style.visuals.widgets.inactive.corner_radius = pill;
    style.visuals.widgets.inactive.bg_fill = colors.surface;
    style.visuals.widgets.inactive.weak_bg_fill = colors.surface;
    style.visuals.widgets.inactive.bg_stroke = border;

    style.visuals.widgets.hovered.corner_radius = pill;
    style.visuals.widgets.hovered.bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.weak_bg_fill = colors.surface_hover;
    style.visuals.widgets.hovered.bg_stroke = border;

    style.visuals.widgets.open.corner_radius = pill;
    style.visuals.widgets.open.bg_fill = colors.surface_hover;
    style.visuals.widgets.open.weak_bg_fill = colors.surface_hover;
    style.visuals.widgets.open.bg_stroke = border;
}

fn format_port_item_label(p: &SerialPortDescriptor) -> String {
    let kind_label = match p.kind {
        PortClassification::Autopilot => i18n::t(Key::ConnPortAutopilot),
        PortClassification::Radio => i18n::t(Key::ConnPortRadio),
        PortClassification::Bluetooth => "Bluetooth",
        PortClassification::Other => i18n::t(Key::ConnPortSerial),
    };
    if let Some(ap) = p.autopilot {
        format!("{} ({})", p.name, ap)
    } else if let Some(prod) = &p.product {
        format!("{} ({})", p.name, prod)
    } else {
        format!("{} ({})", p.name, kind_label)
    }
}

fn resolve_target_link(
    state: &mut ConnectionBarState,
    settings: &AppSettings,
) -> Result<String, String> {
    if state.selected_port_key == "auto" {
        state.refresh_ports();
        let autopilot = state.ports.iter().find(|p| {
            p.kind == PortClassification::Autopilot
                || p.autopilot
                    .map(|a| !a.to_lowercase().contains("bootloader"))
                    .unwrap_or(false)
        });
        let radio = state
            .ports
            .iter()
            .find(|p| p.kind == PortClassification::Radio);
        let chosen = autopilot.or(radio);

        if let Some(port) = chosen {
            let baud = if port.kind == PortClassification::Radio && state.baud == 115_200 {
                57_600
            } else {
                state.baud
            };
            Ok(format!("serial:{}:{}", port.name, baud))
        } else {
            Err(i18n::t(Key::ConnErrNoPort).to_string())
        }
    } else if state.selected_port_key == "udp" {
        let addr = state.network_address.trim();
        validate_host_port(addr)?;
        Ok(format!("udp:{addr}"))
    } else if state.selected_port_key == "udpout" {
        let addr = state.network_address.trim();
        validate_host_port(addr)?;
        Ok(format!("udpout:{addr}"))
    } else if state.selected_port_key == "tcp" {
        let addr = state.network_address.trim();
        validate_host_port(addr)?;
        Ok(format!("tcp:{addr}"))
    } else if let Some(stripped) = state.selected_port_key.strip_prefix("profile:") {
        let prof = settings
            .connection_profiles
            .iter()
            .find(|p| p.id == stripped)
            .ok_or_else(|| i18n::t(Key::ConnErrProfileNotFound).to_string())?;

        let kind = prof.kind.to_lowercase();
        if kind == "serial" {
            let baud = prof.baud.unwrap_or(state.baud);
            Ok(format!("serial:{}:{}", prof.address, baud))
        } else {
            validate_host_port(&prof.address)?;
            Ok(format!("{}:{}", kind, prof.address))
        }
    } else {
        // Specific serial port name selected
        Ok(format!("serial:{}:{}", state.selected_port_key, state.baud))
    }
}

fn validate_host_port(addr: &str) -> Result<(), String> {
    if addr.is_empty() {
        return Err(i18n::t(Key::ConnErrEmptyAddress).to_string());
    }
    let parts: Vec<&str> = addr.split(':').collect();
    if parts.len() != 2 {
        return Err(i18n::t(Key::ConnErrInvalidHostPort).to_string());
    }
    let port_num: u16 = parts[1]
        .parse()
        .map_err(|_| i18n::t(Key::ConnErrInvalidPortRange).to_string())?;
    if port_num == 0 {
        return Err(i18n::t(Key::ConnErrPortZero).to_string());
    }
    Ok(())
}
