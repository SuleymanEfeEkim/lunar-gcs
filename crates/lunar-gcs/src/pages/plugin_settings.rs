//! In-app settings & alert-rules editors for plugins (088).
//!
//! - `uyari-kurallari` gets a structured form editor for `kurallar.toml` (add, delete, edit,
//!   reorder, reset to defaults) with a raw TOML fallback if the file fails to parse.
//! - Any plugin declaring `[settings].files` gets a monospace TOML editor per file with live
//!   syntax validation, atomic save, and save + restart.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, RichText, Stroke, Ui, vec2,
};
use lunar_app::plugins::{
    PluginDetail, PluginManager, PluginState, TomlSyntaxError, validate_toml_syntax,
};
use lunar_app::session::Session;
use lunar_plugins_official::alert_rules::{
    AlertRule, RuleField, RuleLevel, RuleOp, default_rules_toml, parse_rules_toml, rules_to_toml,
};
use lunar_plugins_official::recorder::default_settings_toml;

use crate::i18n::{self, Key, Lang};
use crate::icons;
use crate::pages::plugins::resolve_plugin_state_info;
use crate::theme::{self, ThemeColors};
use crate::widgets::shared::{self, BadgeTone, ModalResult, ModalSpec, ModalTone, non_neg};

pub const ALERT_RULES_PLUGIN_ID: &str = "uyari-kurallari";
pub const ALERT_RULES_FILENAME: &str = "kurallar.toml";
pub const RECORDER_PLUGIN_ID: &str = "telemetri-kaydedici";
pub const RECORDER_SETTINGS_FILENAME: &str = "ayarlar.toml";

static TEMP_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Returns the plugin's real default TOML text when `(plugin_id, filename)` is a known
/// built-in settings file, or `None` otherwise (never fabricates fake defaults).
pub fn default_toml_for_plugin_file(plugin_id: &str, filename: &str, en: bool) -> Option<String> {
    match (plugin_id, filename) {
        (ALERT_RULES_PLUGIN_ID, ALERT_RULES_FILENAME) => Some(default_rules_toml(en)),
        (RECORDER_PLUGIN_ID, RECORDER_SETTINGS_FILENAME) => Some(default_settings_toml(en)),
        _ => None,
    }
}

/// Atomically writes `content` to `path` via a same-directory temporary file and rename.
pub fn atomic_write_file(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let seq = TEMP_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("settings.toml");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));

    std::fs::write(&tmp_path, content.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    if let Err(first_err) = std::fs::rename(&tmp_path, path) {
        // On Windows `std::fs::rename` can fail when replacing an existing file in some contexts.
        let _ = std::fs::remove_file(path);
        if let Err(second_err) = std::fs::rename(&tmp_path, path) {
            // The old file may already be gone: keep the new content in the temp file so the
            // user's edit is never lost, and tell them where it is.
            return Err(format!(
                "{first_err} / {second_err} ({})",
                tmp_path.display()
            ));
        }
    }

    Ok(())
}

/// Localized label and unit for a [`RuleField`].
pub fn rule_field_label(field: RuleField) -> &'static str {
    match field {
        RuleField::Alt => i18n::t(Key::PluginRulesFieldAlt),
        RuleField::AltMsl => i18n::t(Key::PluginRulesFieldAltMsl),
        RuleField::DistHomeM => i18n::t(Key::PluginRulesFieldDistHome),
        RuleField::Groundspeed => i18n::t(Key::PluginRulesFieldGroundspeed),
        RuleField::Climb => i18n::t(Key::PluginRulesFieldClimb),
        RuleField::Satellites => i18n::t(Key::PluginRulesFieldSatellites),
        RuleField::Hdop => i18n::t(Key::PluginRulesFieldHdop),
        RuleField::BatteryPercent => i18n::t(Key::PluginRulesFieldBatteryPct),
        RuleField::BatteryVoltage => i18n::t(Key::PluginRulesFieldBatteryVolt),
        RuleField::BatteryCurrent => i18n::t(Key::PluginRulesFieldBatteryCurr),
        RuleField::EkfVarianceMax => i18n::t(Key::PluginRulesFieldEkf),
    }
}

/// Display symbol for a [`RuleOp`].
pub fn rule_op_label(op: RuleOp) -> &'static str {
    match op {
        RuleOp::Gt => ">",
        RuleOp::Ge => "≥",
        RuleOp::Lt => "<",
        RuleOp::Le => "≤",
    }
}

/// Localized label for a [`RuleLevel`].
pub fn rule_level_label(level: RuleLevel) -> &'static str {
    match level {
        RuleLevel::Info => i18n::t(Key::PluginRulesLevelInfo),
        RuleLevel::Warning => i18n::t(Key::PluginRulesLevelWarning),
        RuleLevel::Error => i18n::t(Key::PluginRulesLevelError),
    }
}

/// Semantic color for a [`RuleLevel`] (blue / amber / red) with high contrast for active theme.
pub fn rule_level_color(level: RuleLevel, colors: &ThemeColors) -> Color32 {
    let is_dark = colors.bg.r() < 128;
    match level {
        RuleLevel::Info => {
            if is_dark {
                Color32::from_rgb(0x60, 0xA5, 0xFA)
            } else {
                Color32::from_rgb(0x1D, 0x4E, 0xD8)
            }
        }
        RuleLevel::Warning => colors.warn,
        RuleLevel::Error => colors.danger,
    }
}

/// Sensible default rule added by "+ Kural ekle".
pub fn new_default_rule() -> AlertRule {
    AlertRule {
        alan: RuleField::Alt,
        kosul: RuleOp::Gt,
        deger: 100.0,
        seviye: RuleLevel::Warning,
        mesaj: i18n::t(Key::PluginRulesNewDefaultMsg).to_string(),
        sadece_havada: true,
        tekrar_sn: 60,
    }
}

#[derive(Debug, Clone)]
pub struct FileEditorState {
    pub loaded_from: PathBuf,
    pub exists: bool,
    pub disk_content: String,
    pub draft_content: String,
    pub toml_check: Result<(), TomlSyntaxError>,
    pub io_error: Option<String>,
    pub saved_flash: Option<Instant>,
}

impl FileEditorState {
    pub fn load_new(path: &Path, filename: &str) -> Self {
        let mut st = Self {
            loaded_from: path.to_path_buf(),
            exists: false,
            disk_content: String::new(),
            draft_content: String::new(),
            toml_check: Ok(()),
            io_error: None,
            saved_flash: None,
        };
        st.load_from_disk(path, filename);
        st
    }

    pub fn load_from_disk(&mut self, path: &Path, filename: &str) {
        self.loaded_from = path.to_path_buf();
        match std::fs::read_to_string(path) {
            Ok(content) => {
                self.exists = true;
                self.io_error = None;
                self.toml_check = validate_toml_syntax(&content);
                self.disk_content = content.clone();
                self.draft_content = content;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.exists = false;
                self.io_error = None;
                self.disk_content.clear();
                self.draft_content.clear();
                self.toml_check = Ok(());
            }
            Err(e) => {
                self.exists = true;
                self.io_error = Some(i18n::plugin_settings_read_error(filename, &e.to_string()));
            }
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.exists && self.draft_content != self.disk_content
    }

    pub fn is_valid(&self) -> bool {
        self.exists && self.toml_check.is_ok()
    }

    pub fn save_to_disk(&mut self, path: &Path, filename: &str) -> Result<(), String> {
        if let Err(err) = validate_toml_syntax(&self.draft_content) {
            self.toml_check = Err(err.clone());
            return Err(i18n::plugin_settings_toml_error(
                err.line,
                err.column,
                &err.message,
            ));
        }
        atomic_write_file(path, &self.draft_content).map_err(|e| {
            let msg = i18n::plugin_settings_write_error(filename, &e);
            self.io_error = Some(msg.clone());
            msg
        })?;
        self.exists = true;
        self.io_error = None;
        self.disk_content = self.draft_content.clone();
        self.saved_flash = Some(Instant::now());
        Ok(())
    }

    pub fn create_default(
        &mut self,
        path: &Path,
        filename: &str,
        default_content: &str,
    ) -> Result<(), String> {
        atomic_write_file(path, default_content).map_err(|e| {
            let msg = i18n::plugin_settings_write_error(filename, &e);
            self.io_error = Some(msg.clone());
            msg
        })?;
        self.load_from_disk(path, filename);
        self.saved_flash = Some(Instant::now());
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct RulesEditorState {
    pub loaded_from: PathBuf,
    pub exists: bool,
    pub saved_rules: Vec<AlertRule>,
    pub draft_rules: Vec<AlertRule>,
    pub parse_error: Option<String>,
    pub io_error: Option<String>,
    pub saved_flash: Option<Instant>,
    pub confirm_reset_open: bool,
}

impl RulesEditorState {
    pub fn load_new(path: &Path, en: bool) -> Self {
        let mut st = Self {
            loaded_from: path.to_path_buf(),
            exists: false,
            saved_rules: Vec::new(),
            draft_rules: Vec::new(),
            parse_error: None,
            io_error: None,
            saved_flash: None,
            confirm_reset_open: false,
        };
        st.load_from_disk(path, en);
        st
    }

    pub fn load_from_disk(&mut self, path: &Path, en: bool) {
        self.loaded_from = path.to_path_buf();
        match std::fs::read_to_string(path) {
            Ok(content) => {
                self.exists = true;
                self.io_error = None;
                match parse_rules_toml(&content, en) {
                    Ok(parsed) if parsed.rule_errors.is_empty() => {
                        self.saved_rules = parsed.rules.clone();
                        self.draft_rules = parsed.rules;
                        self.parse_error = None;
                    }
                    Ok(parsed) => {
                        self.parse_error = Some(parsed.rule_errors.join("\n"));
                    }
                    Err(err) => {
                        self.parse_error = Some(err);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.exists = false;
                self.io_error = None;
                self.parse_error = None;
                self.saved_rules.clear();
                self.draft_rules.clear();
            }
            Err(e) => {
                self.exists = true;
                self.io_error = Some(i18n::plugin_settings_read_error(
                    ALERT_RULES_FILENAME,
                    &e.to_string(),
                ));
            }
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.exists && self.parse_error.is_none() && self.draft_rules != self.saved_rules
    }

    pub fn save_to_disk(&mut self, path: &Path, en: bool) -> Result<(), String> {
        let toml_text = rules_to_toml(&self.draft_rules, en);
        atomic_write_file(path, &toml_text).map_err(|e| {
            let msg = i18n::plugin_settings_write_error(ALERT_RULES_FILENAME, &e);
            self.io_error = Some(msg.clone());
            msg
        })?;
        self.exists = true;
        self.io_error = None;
        self.saved_rules = self.draft_rules.clone();
        self.saved_flash = Some(Instant::now());
        Ok(())
    }

    pub fn reset_to_defaults(&mut self, path: &Path, en: bool) -> Result<(), String> {
        let default_toml = default_rules_toml(en);
        atomic_write_file(path, &default_toml).map_err(|e| {
            let msg = i18n::plugin_settings_write_error(ALERT_RULES_FILENAME, &e);
            self.io_error = Some(msg.clone());
            msg
        })?;
        self.load_from_disk(path, en);
        self.saved_flash = Some(Instant::now());
        Ok(())
    }
}

/// Persistent UI state for plugin rules and settings editors (kept across tab and page switches).
#[derive(Default)]
pub struct PluginSettingsState {
    pub rules_editors: HashMap<String, RulesEditorState>,
    pub file_editors: HashMap<(String, String), FileEditorState>,
    pub selected_file: HashMap<String, String>,
}

impl PluginSettingsState {
    fn ensure_file_editor(&mut self, plugin_id: &str, filename: &str, path: &Path) {
        let key = (plugin_id.to_string(), filename.to_string());
        match self.file_editors.get_mut(&key) {
            Some(existing) if existing.loaded_from == path => {}
            Some(existing) => existing.load_from_disk(path, filename),
            None => {
                self.file_editors
                    .insert(key, FileEditorState::load_new(path, filename));
            }
        }
    }

    fn ensure_rules_editor(&mut self, plugin_id: &str, path: &Path, en: bool) {
        match self.rules_editors.get_mut(plugin_id) {
            Some(existing) if existing.loaded_from == path => {}
            Some(existing) => existing.load_from_disk(path, en),
            None => {
                self.rules_editors
                    .insert(plugin_id.to_string(), RulesEditorState::load_new(path, en));
            }
        }
    }

    fn sync_after_file_save(&mut self, plugin_id: &str, filename: &str, path: &Path, en: bool) {
        if plugin_id == ALERT_RULES_PLUGIN_ID
            && filename == ALERT_RULES_FILENAME
            && let Some(rules_ed) = self.rules_editors.get_mut(plugin_id)
        {
            rules_ed.load_from_disk(path, en);
        }
    }

    fn sync_after_rules_save(&mut self, plugin_id: &str, path: &Path) {
        let key = (plugin_id.to_string(), ALERT_RULES_FILENAME.to_string());
        if let Some(file_ed) = self.file_editors.get_mut(&key) {
            file_ed.load_from_disk(path, ALERT_RULES_FILENAME);
        }
    }
}

/// Renders the structured alert-rules form editor (or raw TOML fallback on parse error)
/// for the `uyari-kurallari` plugin.
#[allow(clippy::too_many_arguments)]
pub fn render_rules_tab(
    ui: &mut Ui,
    settings_state: &mut PluginSettingsState,
    action_errors: &mut HashMap<String, String>,
    states: &mut HashMap<String, PluginState>,
    last_states_refresh: &mut Option<Instant>,
    plugin: &PluginDetail,
    manager: &PluginManager,
    session: &Arc<Session>,
    colors: &ThemeColors,
) {
    let en = i18n::current_lang() == Lang::En;
    let data_dir = manager.data_dir(&plugin.id);
    let rules_path = data_dir.join(ALERT_RULES_FILENAME);

    settings_state.ensure_rules_editor(&plugin.id, &rules_path, en);

    let (missing_file, parse_error_opt) = match settings_state.rules_editors.get(&plugin.id) {
        Some(st) => (!st.exists, st.parse_error.clone()),
        None => (true, None),
    };

    if missing_file {
        let io_err = settings_state
            .rules_editors
            .get(&plugin.id)
            .and_then(|s| s.io_error.clone());
        match render_missing_file_panel(
            ui,
            colors,
            ALERT_RULES_FILENAME,
            &rules_path,
            default_toml_for_plugin_file(&plugin.id, ALERT_RULES_FILENAME, en),
            io_err.as_deref(),
        ) {
            MissingFileAction::Reload => {
                if let Some(st) = settings_state.rules_editors.get_mut(&plugin.id) {
                    st.load_from_disk(&rules_path, en);
                }
            }
            MissingFileAction::CreateDefault(default_content) => {
                let res = atomic_write_file(&rules_path, &default_content)
                    .map_err(|e| i18n::plugin_settings_write_error(ALERT_RULES_FILENAME, &e));
                match res {
                    Ok(()) => {
                        if let Some(st) = settings_state.rules_editors.get_mut(&plugin.id) {
                            st.load_from_disk(&rules_path, en);
                            st.saved_flash = Some(Instant::now());
                        }
                        settings_state.sync_after_rules_save(&plugin.id, &rules_path);
                    }
                    Err(err) => {
                        if let Some(st) = settings_state.rules_editors.get_mut(&plugin.id) {
                            st.io_error = Some(err);
                        }
                    }
                }
            }
            MissingFileAction::None => {}
        }
        return;
    }

    if let Some(parse_err) = parse_error_opt {
        shared::callout(
            ui,
            colors,
            BadgeTone::Danger,
            icons::WARNING,
            &format!(
                "{}\n{parse_err}",
                i18n::t(Key::PluginRulesParseFallbackHint)
            ),
        );
        ui.add_space(8.0);
        let saved_ok = render_single_file_editor(
            ui,
            settings_state,
            action_errors,
            states,
            last_states_refresh,
            plugin,
            ALERT_RULES_FILENAME,
            &rules_path,
            manager,
            session,
            colors,
        );
        if saved_ok && let Some(st) = settings_state.rules_editors.get_mut(&plugin.id) {
            st.load_from_disk(&rules_path, en);
        }
        return;
    }

    let Some(rules_state) = settings_state.rules_editors.get_mut(&plugin.id) else {
        return;
    };

    if let Some(at) = rules_state.saved_flash
        && at.elapsed().as_secs_f32() >= 3.0
    {
        rules_state.saved_flash = None;
    }

    let is_dirty = rules_state.is_dirty();
    let mut click_add = false;
    let mut click_save = false;
    let mut click_reload = false;
    let mut click_reset = false;

    // Header bar: status / unsaved indicator on left, actions on right
    // Hint on its own line: in the button row it collided with the right-aligned buttons at 1024 px.
    ui.add(
        egui::Label::new(
            RichText::new(i18n::t(Key::PluginRulesAutoReloadHint))
                .font(theme::font_meta())
                .color(colors.fg_muted),
        )
        .wrap(),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

        if is_dirty {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Warn,
                i18n::t(Key::PluginSettingsUnsaved),
            );
        } else if rules_state.saved_flash.is_some() {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Ok,
                i18n::t(Key::PluginSettingsSavedNote),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

            if ui
                .add_enabled_ui(is_dirty, |ui| {
                    shared::primary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::SAVE, i18n::t(Key::Save)),
                    )
                })
                .inner
                .clicked()
            {
                click_save = true;
            }

            if shared::secondary_button(
                ui,
                colors,
                format!("{} {}", icons::UNDO, i18n::t(Key::PluginRulesResetBtn)),
            )
            .clicked()
            {
                click_reset = true;
            }

            if shared::ghost_button(
                ui,
                colors,
                icons::REFRESH,
                i18n::t(Key::PluginSettingsReloadBtn),
            )
            .clicked()
            {
                click_reload = true;
            }

            if shared::secondary_button(ui, colors, i18n::t(Key::PluginRulesAddBtn)).clicked() {
                click_add = true;
            }
        });
    });

    if let Some(err) = &rules_state.io_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(8.0);
    shared::hairline_divider(ui, colors);
    ui.add_space(8.0);

    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;

    let repeat_suffix = if en { " s" } else { " sn" };

    egui::ScrollArea::vertical()
        .id_salt(("plugin_rules_scroll", &plugin.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

            if rules_state.draft_rules.is_empty() {
                shared::empty_state(
                    ui,
                    colors,
                    Some(icons::BELL),
                    i18n::t(Key::PluginRulesEmpty),
                    None,
                    None,
                );
                return;
            }

            let total = rules_state.draft_rules.len();
            for (idx, rule) in rules_state.draft_rules.iter_mut().enumerate() {
                Frame::NONE
                    .fill(colors.surface2)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(non_neg(ui.available_width()));
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

                        // Row 1: #idx, field, operator, threshold value, level, reorder/delete
                        ui.horizontal(|ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

                            ui.label(
                                RichText::new(format!("#{}", idx + 1))
                                    .font(FontId::new(12.0, theme::mono()))
                                    .color(colors.fg_muted),
                            );

                            egui::ComboBox::from_id_salt(("rule_field", idx))
                                .width(152.0)
                                .selected_text(rule_field_label(rule.alan))
                                .show_ui(ui, |ui| {
                                    for field in RuleField::ALL {
                                        ui.selectable_value(
                                            &mut rule.alan,
                                            field,
                                            rule_field_label(field),
                                        );
                                    }
                                });

                            egui::ComboBox::from_id_salt(("rule_op", idx))
                                .width(46.0)
                                .selected_text(rule_op_label(rule.kosul))
                                .show_ui(ui, |ui| {
                                    for op in RuleOp::ALL {
                                        ui.selectable_value(&mut rule.kosul, op, rule_op_label(op));
                                    }
                                });

                            ui.add(
                                egui::DragValue::new(&mut rule.deger)
                                    .speed(0.5)
                                    .max_decimals(2),
                            );
                            if !rule.deger.is_finite() {
                                rule.deger = 0.0;
                            }

                            let lvl_color = rule_level_color(rule.seviye, colors);
                            egui::ComboBox::from_id_salt(("rule_level", idx))
                                .width(78.0)
                                .selected_text(
                                    RichText::new(rule_level_label(rule.seviye)).color(lvl_color),
                                )
                                .show_ui(ui, |ui| {
                                    for level in RuleLevel::ALL {
                                        let col = rule_level_color(level, colors);
                                        ui.selectable_value(
                                            &mut rule.seviye,
                                            level,
                                            RichText::new(rule_level_label(level)).color(col),
                                        );
                                    }
                                });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);

                                if shared::icon_button(ui, colors, icons::TRASH)
                                    .on_hover_text(i18n::t(Key::PluginRulesDeleteTip))
                                    .clicked()
                                {
                                    delete_idx = Some(idx);
                                }

                                let down_resp = ui
                                    .add_enabled_ui(idx + 1 < total, |ui| {
                                        shared::icon_button(ui, colors, icons::ARROW_DOWN)
                                    })
                                    .inner
                                    .on_hover_text(i18n::t(Key::PluginRulesMoveDownTip));
                                if down_resp.clicked() {
                                    move_down = Some(idx);
                                }

                                let up_resp = ui
                                    .add_enabled_ui(idx > 0, |ui| {
                                        shared::icon_button(ui, colors, icons::ARROW_UP)
                                    })
                                    .inner
                                    .on_hover_text(i18n::t(Key::PluginRulesMoveUpTip));
                                if up_resp.clicked() {
                                    move_up = Some(idx);
                                }
                            });
                        });

                        // Row 2: message text, armed-only checkbox, repeat seconds
                        ui.horizontal(|ui| {
                            ui.set_width(non_neg(ui.available_width()));
                            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                            let right_controls_w = 228.0;
                            let msg_w = (ui.available_width() - right_controls_w).max(140.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut rule.mesaj)
                                    .desired_width(msg_w)
                                    .hint_text(
                                        RichText::new(i18n::t(Key::PluginRulesMessageHint))
                                            .font(theme::font_body())
                                            .color(colors.fg_muted),
                                    ),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

                                ui.add(
                                    egui::DragValue::new(&mut rule.tekrar_sn)
                                        .range(0..=86_400)
                                        .speed(1.0)
                                        .suffix(repeat_suffix),
                                );
                                ui.label(
                                    RichText::new(i18n::t(Key::PluginRulesRepeatLabel))
                                        .font(theme::font_meta())
                                        .color(colors.fg_muted),
                                );

                                ui.checkbox(
                                    &mut rule.sadece_havada,
                                    i18n::t(Key::PluginRulesArmedOnly),
                                );
                            });
                        });
                    });
            }
        });

    if let Some(i) = move_up
        && i > 0
        && i < rules_state.draft_rules.len()
    {
        rules_state.draft_rules.swap(i, i - 1);
    }
    if let Some(i) = move_down
        && i + 1 < rules_state.draft_rules.len()
    {
        rules_state.draft_rules.swap(i, i + 1);
    }
    if let Some(i) = delete_idx
        && i < rules_state.draft_rules.len()
    {
        rules_state.draft_rules.remove(i);
    }

    if click_add {
        rules_state.draft_rules.push(new_default_rule());
    }
    if click_reload {
        rules_state.load_from_disk(&rules_path, en);
    }
    if click_reset {
        rules_state.confirm_reset_open = true;
    }
    let mut need_sync = false;
    if click_save && rules_state.save_to_disk(&rules_path, en).is_ok() {
        need_sync = true;
    }

    if rules_state.confirm_reset_open {
        let modal_res = shared::modal_with(
            ui.ctx(),
            colors,
            &ModalSpec {
                id: Id::new("confirm_reset_plugin_rules"),
                title: i18n::t(Key::PluginRulesResetConfirmTitle),
                width: 360.0,
                tone: ModalTone::Danger,
                action_label: Some(i18n::t(Key::PluginRulesResetBtn)),
                action_enabled: true,
                allow_enter_confirm: false,
            },
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t(Key::PluginRulesResetConfirmDesc))
                            .font(theme::font_body())
                            .color(colors.fg_muted),
                    )
                    .wrap(),
                );
            },
        );
        match modal_res {
            ModalResult::Confirmed => {
                rules_state.confirm_reset_open = false;
                if rules_state.reset_to_defaults(&rules_path, en).is_ok() {
                    need_sync = true;
                }
            }
            ModalResult::Cancelled => {
                rules_state.confirm_reset_open = false;
            }
            ModalResult::Open => {}
        }
    }

    if need_sync {
        settings_state.sync_after_rules_save(&plugin.id, &rules_path);
    }
}

/// Renders the generic TOML settings editor tab for any plugin declaring `[settings].files`.
#[allow(clippy::too_many_arguments)]
pub fn render_settings_tab(
    ui: &mut Ui,
    settings_state: &mut PluginSettingsState,
    action_errors: &mut HashMap<String, String>,
    states: &mut HashMap<String, PluginState>,
    last_states_refresh: &mut Option<Instant>,
    plugin: &PluginDetail,
    files: &[String],
    manager: &PluginManager,
    session: &Arc<Session>,
    colors: &ThemeColors,
) {
    if files.is_empty() {
        return;
    }

    let selected_file = {
        let entry = settings_state
            .selected_file
            .entry(plugin.id.clone())
            .or_insert_with(|| files[0].clone());
        if !files.contains(entry) {
            *entry = files[0].clone();
        }
        entry.clone()
    };

    if files.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            for file in files {
                let is_sel = file == &selected_file;
                let dirty = settings_state
                    .file_editors
                    .get(&(plugin.id.clone(), file.clone()))
                    .is_some_and(FileEditorState::is_dirty);
                let label = if dirty {
                    format!("{file} *")
                } else {
                    file.clone()
                };
                let resp = if is_sel {
                    shared::primary_button(ui, colors, label)
                } else {
                    shared::secondary_button(ui, colors, label)
                };
                if resp.clicked() {
                    settings_state
                        .selected_file
                        .insert(plugin.id.clone(), file.clone());
                }
            }
        });
        ui.add_space(8.0);
    }

    let data_dir = manager.data_dir(&plugin.id);
    let file_path = data_dir.join(&selected_file);

    render_single_file_editor(
        ui,
        settings_state,
        action_errors,
        states,
        last_states_refresh,
        plugin,
        &selected_file,
        &file_path,
        manager,
        session,
        colors,
    );
}

enum MissingFileAction {
    None,
    Reload,
    CreateDefault(String),
}

fn render_missing_file_panel(
    ui: &mut Ui,
    colors: &ThemeColors,
    filename: &str,
    path: &Path,
    default_content_opt: Option<String>,
    io_error: Option<&str>,
) -> MissingFileAction {
    let mut action = MissingFileAction::None;
    shared::callout(
        ui,
        colors,
        BadgeTone::Info,
        icons::INFO,
        i18n::t(Key::PluginSettingsMissingFile),
    );
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(format!("{filename} — {}", path.display()))
                .font(FontId::new(11.5, theme::mono()))
                .color(colors.fg_muted),
        )
        .wrap(),
    );
    if let Some(err) = io_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if shared::secondary_button(
            ui,
            colors,
            format!(
                "{} {}",
                icons::REFRESH,
                i18n::t(Key::PluginSettingsReloadBtn)
            ),
        )
        .clicked()
        {
            action = MissingFileAction::Reload;
        }
        if let Some(default_content) = default_content_opt
            && shared::primary_button(
                ui,
                colors,
                format!(
                    "{} {}",
                    icons::PLUS,
                    i18n::t(Key::PluginSettingsCreateDefaultBtn)
                ),
            )
            .clicked()
        {
            action = MissingFileAction::CreateDefault(default_content);
        }
    });
    action
}

/// Renders a single TOML file editor with live syntax check, Save, and Save & restart.
/// Returns `true` if the file was saved during this frame.
#[allow(clippy::too_many_arguments)]
fn render_single_file_editor(
    ui: &mut Ui,
    settings_state: &mut PluginSettingsState,
    action_errors: &mut HashMap<String, String>,
    states: &mut HashMap<String, PluginState>,
    last_states_refresh: &mut Option<Instant>,
    plugin: &PluginDetail,
    filename: &str,
    file_path: &Path,
    manager: &PluginManager,
    session: &Arc<Session>,
    colors: &ThemeColors,
) -> bool {
    let en = i18n::current_lang() == Lang::En;
    settings_state.ensure_file_editor(&plugin.id, filename, file_path);

    let key = (plugin.id.clone(), filename.to_string());
    let Some(file_state) = settings_state.file_editors.get_mut(&key) else {
        return false;
    };

    if let Some(at) = file_state.saved_flash
        && at.elapsed().as_secs_f32() >= 3.0
    {
        file_state.saved_flash = None;
    }

    if !file_state.exists {
        let default_opt = default_toml_for_plugin_file(&plugin.id, filename, en);
        let io_err = file_state.io_error.clone();
        match render_missing_file_panel(
            ui,
            colors,
            filename,
            file_path,
            default_opt,
            io_err.as_deref(),
        ) {
            MissingFileAction::Reload => {
                file_state.load_from_disk(file_path, filename);
            }
            MissingFileAction::CreateDefault(default_content) => {
                if file_state
                    .create_default(file_path, filename, &default_content)
                    .is_ok()
                {
                    settings_state.sync_after_file_save(&plugin.id, filename, file_path, en);
                    return true;
                }
            }
            MissingFileAction::None => {}
        }
        return false;
    }

    let is_dirty = file_state.is_dirty();
    let mut reload_clicked = false;

    // Header row: filename, unsaved indicator, Reload button
    ui.horizontal(|ui| {
        ui.set_width(non_neg(ui.available_width()));
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

        ui.label(
            RichText::new(filename)
                .font(FontId::new(12.5, theme::mono()))
                .color(colors.fg),
        )
        .on_hover_text(file_path.display().to_string());

        if is_dirty {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Warn,
                i18n::t(Key::PluginSettingsUnsaved),
            );
        } else if file_state.saved_flash.is_some() {
            shared::status_badge(
                ui,
                colors,
                BadgeTone::Ok,
                i18n::t(Key::PluginSettingsSavedNote),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if shared::ghost_button(
                ui,
                colors,
                icons::REFRESH,
                i18n::t(Key::PluginSettingsReloadBtn),
            )
            .clicked()
            {
                reload_clicked = true;
            }
        });
    });

    if reload_clicked {
        file_state.load_from_disk(file_path, filename);
    }

    if let Some(err) = &file_state.io_error {
        ui.add_space(6.0);
        shared::callout(ui, colors, BadgeTone::Danger, icons::WARNING, err);
    }

    ui.add_space(6.0);

    // Multiline monospace editor with explicit bounded height so validation & buttons stay visible at 1024x600.
    let footer_reserve = 74.0;
    let editor_h = (ui.available_height() - footer_reserve).max(96.0);

    Frame::NONE
        .fill(colors.surface2)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(non_neg(ui.available_width()));
            ui.set_height(editor_h);

            egui::ScrollArea::vertical()
                .id_salt(("plugin_settings_editor_scroll", &plugin.id, filename))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(non_neg(ui.available_width()));
                    let te = egui::TextEdit::multiline(&mut file_state.draft_content)
                        .font(FontId::new(12.5, theme::mono()))
                        .code_editor()
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .desired_rows(8);
                    if ui.add(te).changed() {
                        file_state.toml_check = validate_toml_syntax(&file_state.draft_content);
                    }
                });
        });

    ui.add_space(6.0);

    // Live TOML syntax check status
    match &file_state.toml_check {
        Ok(()) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new(icons::CHECK).size(13.0).color(colors.ok));
                ui.label(
                    RichText::new(i18n::t(Key::PluginSettingsValidToml))
                        .font(theme::font_meta())
                        .color(colors.ok),
                );
            });
        }
        Err(err) => {
            let err_text = i18n::plugin_settings_toml_error(err.line, err.column, &err.message);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(
                    RichText::new(icons::WARNING)
                        .size(13.0)
                        .color(colors.danger),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(err_text)
                            .font(theme::font_meta())
                            .color(colors.danger),
                    )
                    .wrap(),
                );
            });
        }
    }
    let is_valid = file_state.is_valid();

    ui.add_space(6.0);

    let current_state = states.get(&plugin.id).unwrap_or(&plugin.state).clone();
    if matches!(current_state, PluginState::Starting) {
        ui.ctx().request_repaint_after(Duration::from_millis(150));
    }
    let state_info = resolve_plugin_state_info(Some(&current_state), plugin.enabled);

    let can_restart = is_valid
        && !cfg!(target_os = "android")
        && plugin.enabled
        && !matches!(current_state, PluginState::MissingDeps(_));

    let mut save_clicked = false;
    let mut save_restart_clicked = false;

    ui.horizontal(|ui| {
        ui.set_width(non_neg(ui.available_width()));

        // Real live plugin state badge
        shared::status_badge(ui, colors, state_info.tone, state_info.badge_text);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

            let restart_resp = ui
                .add_enabled_ui(can_restart, |ui| {
                    shared::primary_button(
                        ui,
                        colors,
                        format!(
                            "{} {}",
                            icons::REFRESH,
                            i18n::t(Key::PluginSettingsSaveAndRestartBtn)
                        ),
                    )
                })
                .inner;
            if !can_restart && is_valid {
                let reason = if cfg!(target_os = "android") {
                    i18n::t(Key::PluginSettingsAndroidNoRestart)
                } else if !plugin.enabled {
                    i18n::t(Key::PluginsDisabledReason)
                } else {
                    i18n::t(Key::PluginsMissingDepsReason)
                };
                restart_resp.clone().on_hover_text(reason);
            }
            if restart_resp.clicked() && can_restart {
                save_restart_clicked = true;
            }

            if ui
                .add_enabled_ui(is_valid, |ui| {
                    shared::secondary_button(
                        ui,
                        colors,
                        format!("{} {}", icons::SAVE, i18n::t(Key::Save)),
                    )
                })
                .inner
                .clicked()
            {
                save_clicked = true;
            }
        });
    });

    if save_clicked {
        if file_state.save_to_disk(file_path, filename).is_ok() {
            action_errors.remove(&plugin.id);
            settings_state.sync_after_file_save(&plugin.id, filename, file_path, en);
            return true;
        }
    } else if save_restart_clicked && file_state.save_to_disk(file_path, filename).is_ok() {
        settings_state.sync_after_file_save(&plugin.id, filename, file_path, en);
        match manager.restart(session, &plugin.id) {
            Ok(()) => {
                action_errors.remove(&plugin.id);
                *states = manager.states();
                *last_states_refresh = Some(Instant::now());
            }
            Err(err) => {
                action_errors.insert(plugin.id.clone(), err);
            }
        }
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "lunar_plugin_settings_test_{name}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn test_atomic_write_and_file_editor_state() {
        let dir = temp_dir("atomic");
        let path = dir.join("ayarlar.toml");

        let mut ed = FileEditorState::load_new(&path, "ayarlar.toml");
        assert!(!ed.exists);
        assert!(!ed.is_dirty());

        let def =
            default_toml_for_plugin_file(RECORDER_PLUGIN_ID, RECORDER_SETTINGS_FILENAME, false)
                .expect("recorder default");
        ed.create_default(&path, "ayarlar.toml", &def)
            .expect("create default");
        assert!(ed.exists);
        assert!(!ed.is_dirty());
        assert!(ed.is_valid());

        ed.draft_content.push_str("\n# edited\n");
        assert!(ed.is_dirty());
        ed.toml_check = validate_toml_syntax(&ed.draft_content);
        assert!(ed.is_valid());

        ed.save_to_disk(&path, "ayarlar.toml").expect("save");
        assert!(!ed.is_dirty());
        let on_disk = std::fs::read_to_string(&path).expect("read");
        assert!(on_disk.contains("# edited"));

        // Invalid TOML blocks save_to_disk and keeps disk untouched
        ed.draft_content = "broken = [".to_string();
        ed.toml_check = validate_toml_syntax(&ed.draft_content);
        assert!(!ed.is_valid());
        assert!(ed.save_to_disk(&path, "ayarlar.toml").is_err());
        assert!(
            std::fs::read_to_string(&path)
                .expect("read")
                .contains("# edited")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_rules_editor_state_parse_error_and_reset() {
        let dir = temp_dir("rules");
        let path = dir.join("kurallar.toml");

        // Missing initially
        let mut st = RulesEditorState::load_new(&path, false);
        assert!(!st.exists);
        assert!(st.parse_error.is_none());

        // Write invalid rule field -> parse_error set so raw fallback activates
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            "[[kural]]\nalan = \"invalid_field\"\nkosul = \">\"\ndeger = 10.0\nseviye = \"info\"\nmesaj = \"x\"\n",
        )
        .unwrap();
        st.load_from_disk(&path, false);
        assert!(st.exists);
        assert!(st.parse_error.is_some());

        // Reset to defaults -> clears parse_error and loads 5 default rules
        st.reset_to_defaults(&path, false).expect("reset");
        assert!(st.parse_error.is_none());
        assert_eq!(st.draft_rules.len(), 5);
        assert!(!st.is_dirty());

        // Modify a rule -> dirty, save -> clean
        st.draft_rules[0].deger = 15.0;
        assert!(st.is_dirty());
        st.save_to_disk(&path, false).expect("save rules");
        assert!(!st.is_dirty());

        let reloaded = RulesEditorState::load_new(&path, false);
        assert!((reloaded.draft_rules[0].deger - 15.0).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_default_toml_only_for_known_plugin_files() {
        assert!(
            default_toml_for_plugin_file(ALERT_RULES_PLUGIN_ID, ALERT_RULES_FILENAME, false)
                .is_some()
        );
        assert!(
            default_toml_for_plugin_file(RECORDER_PLUGIN_ID, RECORDER_SETTINGS_FILENAME, true)
                .is_some()
        );
        assert!(default_toml_for_plugin_file("unknown-plugin", "ayarlar.toml", false).is_none());
    }
}
