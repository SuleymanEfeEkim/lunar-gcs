//! Compile-time checked internationalization (Türkçe / English).

pub mod en;
pub mod tr;

use std::sync::atomic::{AtomicU8, Ordering};

use lunar_app::auth::Role;
use lunar_app::session::SessionStatus;
use lunar_app::settings::Language;

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

impl From<Language> for Lang {
    fn from(value: Language) -> Self {
        match value {
            Language::Tr => Self::Tr,
            Language::En => Self::En,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the active UI language globally.
pub fn set_lang(lang: Lang) {
    let code = match lang {
        Lang::Tr => 0,
        Lang::En => 1,
    };
    CURRENT.store(code, Ordering::Relaxed);
}

/// Returns the currently active UI language.
pub fn current_lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Tr,
    }
}

/// Looks up the static translation for `key` in the current language.
pub fn t(key: Key) -> &'static str {
    t_for(key, current_lang())
}

/// Looks up the static translation for `key` in a specific language.
pub fn t_for(key: Key, lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => tr::text(key),
        Lang::En => en::text(key),
    }
}

macro_rules! define_keys {
    ($($variant:ident),* $(,)?) => {
        /// Compile-time checked UI translation keys.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Key {
            $($variant,)*
        }

        impl Key {
            /// Slice of all translation keys, used to verify full coverage in tests.
            #[cfg(test)]
            pub const ALL: &'static [Key] = &[
                $(Key::$variant,)*
            ];
        }
    };
}

define_keys!(
    // Common
    Close,
    Cancel,
    ConfirmCancel,
    Save,
    Delete,
    Edit,
    Confirm,
    NoData,
    // Top bar & App shell
    SignOut,
    MessagesAndAlerts,
    SwitchToLightTheme,
    SwitchToDarkTheme,
    FlyLayoutTitle,
    LayoutDefault,
    LayoutTestFlight,
    WindowRestore,
    WindowMaximize,
    WindowMinimize,
    CloseGuardTitle,
    CloseGuardConsequence,
    Disconnected,
    // Connection badge
    ConnSignedText,
    ConnSignedHint,
    ConnUnsignedText,
    ConnUnsignedHint,
    ConnLostText,
    ConnLostHint,
    ConnConnectingText,
    ConnConnectingHint,
    ConnWaitingText,
    ConnWaitingHint,
    ConnIdleHint,
    // KPI strip & popups
    GpsNoFix,
    KpiFlightMode,
    KpiModeHint,
    KpiArmedText,
    KpiArmedHint,
    KpiDisarmedText,
    KpiDisarmedHint,
    KpiBattery,
    KpiBatteryHint,
    KpiGpsHint,
    KpiEkfNormal,
    KpiEkfAboveThreshold,
    KpiEkfHint,
    KpiLinkLost,
    KpiLinkConnLost,
    KpiLinkConnecting,
    KpiLinkWaiting,
    KpiLinkHint,
    KpiAltSpeed,
    KpiAltSpeedHint,
    PopupNormal,
    PopupBattLow,
    PopupBattCrit,
    PopupBattVoltage,
    PopupBattCurrent,
    PopupBattRemaining,
    PopupBattWarnThreshold,
    PopupBattWarnThresholdVal,
    PopupBattCritThreshold,
    PopupBattCritThresholdVal,
    PopupGpsGood,
    PopupGpsWarn,
    PopupPosUnreliable,
    PopupGpsFixStatus,
    PopupGpsSatellites,
    PopupGpsCriteria,
    PopupEkfGood,
    PopupEkfWarn,
    PopupEkfTitle,
    PopupEkfWorstVariance,
    PopupEkfCriteria,
    PopupLinkGood,
    PopupLinkWarn,
    PopupLinkCrit,
    PopupLinkTitle,
    PopupLinkPacketLoss,
    PopupLinkRxPackets,
    PopupLinkTxPackets,
    PopupLinkLostPackets,
    PopupLinkDataRate,
    PopupLinkNoStats,
    // Connection bar
    ConnDisconnect,
    ConnDisconnectTooltip,
    ConnDisconnectDialogTitle,
    ConnDisconnectArmedConsequence,
    ConnDisconnectDisarmedConsequence,
    ConnAutoConnection,
    ConnProfileFallback,
    ConnConnect,
    ConnSigningDisabled,
    ConnAuto,
    ConnUdpListen,
    ConnUdpSend,
    ConnTcpClient,
    ConnUnknownProfile,
    ConnSerialPorts,
    ConnNoPortsFound,
    ConnNetworkLinks,
    ConnUdpListenOption,
    ConnUdpSendOption,
    ConnTcpClientOption,
    ConnSavedProfiles,
    ConnSelectPortTooltip,
    ConnPortAutopilot,
    ConnPortRadio,
    ConnPortSerial,
    ConnErrNoPort,
    ConnErrProfileNotFound,
    ConnErrEmptyAddress,
    ConnErrInvalidHostPort,
    ConnErrInvalidPortRange,
    ConnErrPortZero,
    // Confirm dialog
    ActionDisconnect,
    ActionResetLayout,
    ActionDisablePlugin,
    ActionLand,
    ActionPause,
    PropellerWarning,
    TargetAltitudeLabel,
    TargetAltitudeUnitHint,
    ArmBlockersHeader,
    ArmBlockersFooter,
    VehicleRejectedHeader,
    SlideBlocked,
    SlideToConfirm,
    SlideKeyboardHint,
    // Messages drawer
    MessagesClearAll,
    MessagesDismissAlert,
    MessagesFilterAll,
    MessagesFilterCrit,
    MessagesFilterWarn,
    MessagesFilterInfo,
    MessagesEmpty,
    MessagesEmptyFiltered,
    MessagesSearchHint,
    MessagesResume,
    MessagesFreeze,
    MessagesResumeTooltip,
    MessagesFreezeTooltip,
    MessagesCopied,
    MessagesCopy,
    MessagesCopyTooltip,
    MessagesSaveTooltip,
    MessagesFileFilterText,
    MessagesDefaultFilename,
    MessagesFileSaved,
    MessagesSourceVehicle,
    MessagesLevelDebug,
    // Mode menu
    ModeMenuTitle,
    ModeMenuPrimary,
    ModeMenuOther,
    ModeHintGuided,
    ModeHintLoiter,
    ModeHintPoshold,
    ModeHintAltHold,
    ModeHintAuto,
    ModeHintRtl,
    ModeHintSmartRtl,
    ModeHintLand,
    ModeHintBrake,
    ModeHintStabilize,
    ModeHintAcro,
    ModeHintCircle,
    ModeHintDrift,
    ModeHintSport,
    ModeHintFlip,
    ModeHintAutotune,
    ModeHintThrow,
    ModeHintGuidedNogps,
    ModeHintFlowhold,
    ModeHintFollow,
    ModeHintZigzag,
    ModeHintSystemid,
    ModeHintAutorotate,
    ModeHintAutoRtl,
    ModeHintTurtle,
    // Login screen
    LoginHidePassword,
    LoginShowPassword,
    LoginBrandSubtitle,
    LoginCreateAdminTitle,
    LoginSignInTitle,
    LoginCreateAdminSubtitle,
    LoginSignInSubtitle,
    LoginUsername,
    LoginPassword,
    LoginPasswordConfirm,
    LoginCheckUsername,
    LoginCheckPassword,
    LoginCheckMatch,
    LoginCreateAndSignIn,
    LoginSignInButton,
    LoginForgotPassword,
    LoginPasswordsMismatch,
    // Roles
    RoleAdmin,
    RoleModerator,
    RoleViewer,
    // Settings
    SettingsTitle,
    SettingsTabChangePassword,
    SettingsTabAbout,
    SettingsTabGeneral,
    SettingsTabProfiles,
    SettingsTabKeys,
    SettingsTabMap,
    SettingsTabVideo,
    SettingsTabUsers,
    SettingsGeneralTitle,
    SettingsGeneralSubtitle,
    SettingsGroupAppearance,
    SettingsThemeLabel,
    SettingsThemeDesc,
    SettingsThemeLight,
    SettingsThemeDark,
    SettingsLangLabel,
    SettingsLangDesc,
    SettingsGroupUnits,
    SettingsAltUnitLabel,
    SettingsAltUnitDesc,
    SettingsAltUnitMeters,
    SettingsAltUnitFeet,
    SettingsSpeedUnitLabel,
    SettingsSpeedUnitDesc,
    SettingsGroupAudio,
    SettingsVolumeLabel,
    SettingsVolumeDesc,
    SettingsVolumeTest,
    SettingsProfilesSubtitle,
    SettingsProfilesAddBtn,
    SettingsProfilesNewDefault,
    SettingsProfilesEditTitle,
    SettingsProfilesCreateTitle,
    SettingsProfilesNameLabel,
    SettingsProfilesKindLabel,
    SettingsProfilesKindUdp,
    SettingsProfilesKindUdpOut,
    SettingsProfilesKindTcp,
    SettingsProfilesKindSerial,
    SettingsProfilesPortLabel,
    SettingsProfilesAddrLabel,
    SettingsProfilesBaudLabel,
    SettingsProfilesSavedGroup,
    SettingsProfilesEmpty,
    SettingsProfilesDeleteDesc,
    SettingsKeysSubtitle,
    SettingsKeysAddBtn,
    SettingsKeysSecurityNotice,
    SettingsKeysCreateTitle,
    SettingsKeysNameLabel,
    SettingsKeysNameHint,
    SettingsKeysPassphraseLabel,
    SettingsKeysPassphraseHint,
    SettingsKeysCreateSave,
    SettingsKeysEmptyNameErr,
    SettingsKeysSavedGroup,
    SettingsKeysEmpty,
    SettingsKeysDeleteDesc,
    SettingsMapTitle,
    SettingsMapSubtitle,
    SettingsMapGroupDisplay,
    SettingsMapDefaultLayerLabel,
    SettingsMapDefaultLayerDesc,
    SettingsMapLayerSatellite,
    SettingsMapLayerStreet,
    SettingsMapLayerTerrain,
    SettingsMapAutoFollowLabel,
    SettingsMapAutoFollowDesc,
    SettingsMapGroupCache,
    SettingsMapTileCacheLabel,
    SettingsMapTileCacheDesc,
    SettingsMapClearCache,
    SettingsMapCacheCleared,
    SettingsVideoSubtitle,
    SettingsVideoGroupStream,
    SettingsVideoEnableLabel,
    SettingsVideoEnableDesc,
    SettingsVideoUrlLabel,
    SettingsVideoUrlDesc,
    SettingsVideoStatusLabel,
    SettingsVideoStatusDesc,
    SettingsVideoOff,
    SettingsVideoWaiting,
    SettingsVideoStalled,
    SettingsAboutSubtitle,
    SettingsAboutGroupApp,
    SettingsAboutAppDesc,
    SettingsAboutGroupComponents,
    SettingsAboutRustStd,
    SettingsAboutWalkers,
    SettingsAboutEguiPlot,
    SettingsAboutMavlink,
    SettingsAboutPhosphor,
    SettingsAboutMitLicense,
    SettingsAboutGroupMapSources,
    SettingsAboutOsmAttr,
    SettingsAboutEsriAttr,
    SettingsAboutOpenTopoAttr,
    SettingsUsersSubtitle,
    SettingsUsersAddBtn,
    SettingsUsersGroupSecurity,
    SettingsUsersRequireAuthLabel,
    SettingsUsersRequireAuthDesc,
    SettingsUsersAddFormTitle,
    SettingsUsersUsernameLabel,
    SettingsUsersRoleLabel,
    SettingsUsersPasswordLabel,
    SettingsUsersPasswordConfirmLabel,
    SettingsUsersRegisteredGroup,
    SettingsUsersEmpty,
    SettingsUsersDeleteDesc,
    SettingsUsersResetPassword,
    SettingsUsersNewPasswordLabel,
    SettingsUsersRepeatLabel,
    SettingsUsersUpdatePassword,
    SettingsChangePwSubtitle,
    SettingsChangePwFallbackUser,
    SettingsChangePwNewLabel,
    SettingsChangePwNewDesc,
    SettingsChangePwConfirmLabel,
    SettingsChangePwConfirmDesc,
    SettingsChangePwSuccess,
);

/// Localized label for a user role.
pub fn role_label(role: Role) -> &'static str {
    match role {
        Role::Admin => t(Key::RoleAdmin),
        Role::Moderator => t(Key::RoleModerator),
        Role::Viewer => t(Key::RoleViewer),
    }
}

/// Top alert strip text when link is lost.
pub fn alert_link_lost(secs: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Bağlantı koptu ({secs:.0} sn sessiz)"),
        Lang::En => format!("Connection lost ({secs:.0} s silent)"),
    }
}

/// Tooltip for the messages bell when danger alerts exist.
pub fn critical_alerts_tooltip(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} kritik güvenlik uyarısı!"),
        Lang::En => {
            if count == 1 {
                "1 critical security alert!".to_string()
            } else {
                format!("{count} critical security alerts!")
            }
        }
    }
}

/// Tooltip for the fly layout selector when collapsed.
pub fn fly_layout_tooltip(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Uçuş ekranı düzeni: {name}"),
        Lang::En => format!("Fly screen layout: {name}"),
    }
}

/// Link KPI sub-label showing lost packets.
pub fn kpi_link_lost_packets(lost: u64) -> String {
    match current_lang() {
        Lang::Tr => format!("{lost} kayıp"),
        Lang::En => format!("{lost} lost"),
    }
}

/// Header link label for automatic connection.
pub fn header_link_auto(baud: u32) -> String {
    match current_lang() {
        Lang::Tr => format!("Otomatik · {baud} · MAVLink2"),
        Lang::En => format!("Auto · {baud} · MAVLink2"),
    }
}

/// Localized connection status badge `(text, hint)`.
pub fn connection_badge(
    status: SessionStatus,
    signing: bool,
    lost_silent_for_s: Option<f32>,
) -> (String, &'static str) {
    match status {
        SessionStatus::Connected => {
            if signing {
                (t(Key::ConnSignedText).to_string(), t(Key::ConnSignedHint))
            } else {
                (
                    t(Key::ConnUnsignedText).to_string(),
                    t(Key::ConnUnsignedHint),
                )
            }
        }
        SessionStatus::Lost => {
            let text = match lost_silent_for_s {
                Some(s) => match current_lang() {
                    Lang::Tr => format!("Bağlantı koptu ({s:.0} s)"),
                    Lang::En => format!("Connection lost ({s:.0} s)"),
                },
                None => t(Key::ConnLostText).to_string(),
            };
            (text, t(Key::ConnLostHint))
        }
        SessionStatus::Connecting => (
            t(Key::ConnConnectingText).to_string(),
            t(Key::ConnConnectingHint),
        ),
        SessionStatus::Waiting => (t(Key::ConnWaitingText).to_string(), t(Key::ConnWaitingHint)),
        SessionStatus::Idle => (t(Key::Disconnected).to_string(), t(Key::ConnIdleHint)),
    }
}

/// Profile label in connection bar.
pub fn conn_profile_label(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Profil: {name}"),
        Lang::En => format!("Profile: {name}"),
    }
}

/// Signing key active tooltip in connection bar.
pub fn conn_signing_active_tooltip(key_name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("MAVLink İmzalama: Aktif ({key_name})"),
        Lang::En => format!("MAVLink Signing: Active ({key_name})"),
    }
}

/// Security alerts header in messages drawer.
pub fn messages_alerts_header(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Güvenlik Uyarıları ({count})"),
        Lang::En => format!("Security Alerts ({count})"),
    }
}

/// Save error status text in messages drawer.
pub fn messages_save_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Kaydedilemedi: {err}"),
        Lang::En => format!("Failed to save: {err}"),
    }
}

/// Login screen footer text.
pub fn login_footer(version: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Sürüm {version} · Her giriş denetim kaydına yazılır."),
        Lang::En => format!("Version {version} · Every sign-in is recorded in the audit log."),
    }
}

/// Formats a button label prefixed with the `+` icon.
pub fn plus_label(key: Key) -> String {
    format!("{} {}", crate::icons::PLUS, t(key))
}

/// Delete profile confirmation title.
pub fn settings_profile_delete_title(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("'{name}' Profili Silinsin mi?"),
        Lang::En => format!("Delete profile '{name}'?"),
    }
}

/// Signing key fingerprint line.
pub fn settings_key_fingerprint(fp: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Parmak izi: {fp}"),
        Lang::En => format!("Fingerprint: {fp}"),
    }
}

/// Delete signing key confirmation title.
pub fn settings_key_delete_title(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("'{name}' Anahtarı Silinsin mi?"),
        Lang::En => format!("Delete key '{name}'?"),
    }
}

/// Live video status badge text.
pub fn settings_video_live(fps: f32, width: u32, height: u32) -> String {
    match current_lang() {
        Lang::Tr => format!("Canlı · {fps:.0} fps · {width}x{height}"),
        Lang::En => format!("Live · {fps:.0} fps · {width}x{height}"),
    }
}

/// Video error badge text.
pub fn settings_video_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Hata: {err}"),
        Lang::En => format!("Error: {err}"),
    }
}

/// User created date subtitle.
pub fn settings_user_created(date: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Oluşturulma: {date}"),
        Lang::En => format!("Created: {date}"),
    }
}

/// Delete user confirmation title.
pub fn settings_user_delete_title(username: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{username} silinsin mi?"),
        Lang::En => format!("Delete {username}?"),
    }
}

/// Account section label on change-password tab.
pub fn settings_account_header(username: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Hesap · {username}"),
        Lang::En => format!("Account · {username}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_keys_non_empty_in_both_languages() {
        for &key in Key::ALL {
            let tr_val = t_for(key, Lang::Tr);
            let en_val = t_for(key, Lang::En);
            assert!(
                !tr_val.trim().is_empty(),
                "Turkish translation is empty for key {key:?}"
            );
            assert!(
                !en_val.trim().is_empty(),
                "English translation is empty for key {key:?}"
            );
        }
    }

    #[test]
    fn test_language_switch_applies_immediately() {
        set_lang(Lang::Tr);
        assert_eq!(current_lang(), Lang::Tr);
        assert_eq!(t(Key::Close), "Kapat");

        set_lang(Lang::En);
        assert_eq!(current_lang(), Lang::En);
        assert_eq!(t(Key::Close), "Close");

        set_lang(Lang::Tr);
        assert_eq!(current_lang(), Lang::Tr);
    }
}
