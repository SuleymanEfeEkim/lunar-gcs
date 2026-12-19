//! Compile-time checked internationalization (Türkçe / English).

pub mod en;
pub mod tr;

use std::sync::atomic::{AtomicU8, Ordering};

use lunar_app::auth::Role;
use lunar_app::layout::{KpiKind, WidgetKind};
use lunar_app::session::SessionStatus;
use lunar_app::settings::Language;
use lunar_app::sim::{SimChannel, SimFrame, SimVehicleType};
use lunar_app::{FlashStage, SetupStep};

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
    // Backend messages (link errors, command results...) follow the UI language.
    lunar_core::lang::set_english(code == 1);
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
    AlarmSoundsOnTooltip,
    AlarmSoundsMutedTooltip,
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
    RebootNowBtn,
    RebootDisarmFirst,
    RebootConfirmTitle,
    RebootConfirmDesc,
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
    SettingsTabJoystick,
    SettingsTabRtk,
    SettingsTabShare,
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
    SettingsPanelOpacityLabel,
    SettingsPanelOpacityDesc,
    SettingsReduceMotionLabel,
    SettingsReduceMotionDesc,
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
    SettingsPluginAlertToastsLabel,
    SettingsPluginAlertToastsDesc,
    SettingsPluginAlertVoiceLabel,
    SettingsPluginAlertVoiceDesc,
    SettingsGroupRecording,
    SettingsTlogLabel,
    SettingsTlogDesc,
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
    SettingsMapShowTrafficLabel,
    SettingsMapShowTrafficDesc,
    SettingsMapGroupCache,
    SettingsMapTileCacheLabel,
    SettingsMapTileCacheDesc,
    SettingsMapClearCache,
    SettingsMapCacheCleared,
    SettingsMapGroupOffline,
    SettingsMapOfflinePolicyNotice,
    SettingsMapOfflineAreaLabel,
    SettingsMapOfflineAreaNoBounds,
    SettingsMapOfflineZoomRangeLabel,
    SettingsMapOfflineZoomRangeDesc,
    SettingsMapOfflineZoomMin,
    SettingsMapOfflineZoomMax,
    SettingsMapOfflineDownloadBtn,
    SettingsMapOfflineTooManyTiles,
    SettingsMapOfflineRuntimeUnavailable,
    SettingsMapOfflineStoredLabel,
    SettingsMapOfflineStoredDesc,
    SettingsMapOfflineDeleteBtn,
    SettingsMapOfflineDeleteTitle,
    SettingsMapOfflineDeleteDesc,
    SettingsMapOfflineDeletedBadge,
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
    // RTK
    RtkSubtitle,
    RtkSourceLabel,
    RtkSourceDesc,
    RtkSourceNtrip,
    RtkSourceSerial,
    RtkNtripGroup,
    RtkHostLabel,
    RtkHostDesc,
    RtkPortLabel,
    RtkPortDesc,
    RtkMountpointLabel,
    RtkMountpointDesc,
    RtkMountpointListBtn,
    RtkMountpointFetching,
    RtkMountpointEmpty,
    RtkUsernameLabel,
    RtkPasswordLabel,
    RtkRememberPasswordLabel,
    RtkSendGgaLabel,
    RtkSendGgaDesc,
    RtkSerialGroup,
    RtkSerialPortLabel,
    RtkSerialPortDesc,
    RtkSerialPortSelect,
    RtkSerialBaudLabel,
    RtkSerialBaudDesc,
    RtkStartBtn,
    RtkStopBtn,
    RtkDisabledNoVehicle,
    RtkDisabledNoPermission,
    RtkStatusCardTitle,
    RtkStateLabel,
    RtkStateStopped,
    RtkStateConnecting,
    RtkStateStreaming,
    RtkStateError,
    RtkDataRateLabel,
    RtkTotalBytesLabel,
    RtkDroppedLabel,
    RtkRtcmTypesLabel,
    RtkVehicleFixLabel,
    RtkFixNoRtk,
    RtkFixFloat,
    RtkFixFixed,
    // Navigation
    NavFly,
    NavFlyHint,
    NavPlan,
    NavPlanHint,
    NavSetup,
    NavSetupHint,
    NavParams,
    NavParamsHint,
    NavAnalysis,
    NavAnalysisHint,
    NavSimulation,
    NavSimulationHint,
    NavPlugins,
    NavPluginsHint,
    NavSettingsHint,
    // Map view
    MapZoomOut,
    MapZoomIn,
    MapCenter,
    MapCenterTooltip,
    MapNoVehiclePos,
    // ADS-B traffic
    TrafficCallsign,
    TrafficIcao,
    TrafficAltitude,
    TrafficSpeed,
    TrafficDistance,
    TrafficSquawk,
    TrafficThreatWarn,
    TrafficThreatDanger,
    FlyTrafficTitle,
    FlyTrafficCloseTooltip,
    FlyTrafficCenterTooltip,
    // Fly page & widgets
    FlyModeFallback,
    FlyConnectFirst,
    FlySendingCommand,
    FlyNotArmed,
    FlyVehicleTitle,
    FlyExpand,
    FlyCollapse,
    FlyStatusLabel,
    FlyPositionLabel,
    FlyArm,
    FlyDisarm,
    FlyTakeoff,
    FlyMission,
    FlySelectModeTooltip,
    FlyToolsArmBtn,
    FlyToolsArmHint,
    FlyToolsTakeoffHint,
    FlyToolsLandHint,
    FlyToolsRtlHint,
    FlyToolsMissionHint,
    FlyToolsPauseHint,
    FlyToolsModeHint,
    FlyToolsN2Tooltip,
    FlyArmedLayoutSaved,
    FlyStartMissionTitle,
    FlyArmVehicleTitle,
    FlyArmVehicleConsequence,
    FlyLayoutSaved,
    FlyDisarmAirTitle,
    FlyDisarmAirConsequence,
    FlyDisarmConsequence,
    FlyTakeoffTitle,
    FlyTakeoffConsequence,
    FlyLandConsequence,
    FlyRtlTitle,
    FlyRtlConsequence,
    FlyMissionCheckCmd,
    FlyCheckingMissionToast,
    FlyPermissionDenied,
    FlyNoVehicleConnected,
    FlyPauseTitle,
    FlyPauseConsequence,
    FlyModeCmd,
    FlyGotoRequiresGuided,
    FlyGotoTitle,
    FlyGotoRoiHere,
    FlyClearRoi,
    FlyMapNoVehicle,
    FlyMapPermissionDenied,
    FlyDiffMissionTitle,
    FlyDiffMissionDesc,
    FlyDiffOnVehicle,
    FlyDiffInDraft,
    FlyDiffWhichPrompt,
    FlyDiffUploadAndStart,
    FlyDiffStartVehicle,
    FlyStartMissionCmd,
    FlyVehicleMissionUnknown,
    FlyDraftNotUploaded,
    FlyCannotEditArmed,
    FlyEditScreenTooltip,
    // Instrument panel
    InstAttitudeTitle,
    InstCompassTitle,
    InstFlightDisplayTitle,
    InstRelAltitude,
    InstGroundspeed,
    InstHomeDistance,
    InstFlightTime,
    InstClimbRate,
    InstSystemHealthTitle,
    InstStatusWarn,
    InstStatusCrit,
    InstMessagesTitle,
    InstOpenMessagesTooltip,
    InstNoMessages,
    InstCompassNorth,
    InstCompassEast,
    InstCompassSouth,
    InstCompassWest,
    // Dashboard & Editor
    DashVideoDisabledHint,
    DashTeknofestHint,
    DashTestFlightHint,
    DashVideoOff,
    DashVideoShrink,
    DashVideoExpand,
    DashTeknofestTitle,
    DashTargetWaypoint,
    DashRemainingDist,
    DashNoMissionUploaded,
    DashTestTelemetryTitle,
    DashEkfVibration,
    DashEkfNormal,
    DashEkfWarning,
    DashGpsStatus,
    DashLinkStats,
    DashPower,
    DashEventLogTitle,
    DashLogFilterAll,
    DashNoEvents,
    WidgetMap,
    WidgetVehicle,
    WidgetAttitude,
    WidgetCompass,
    WidgetFlightValues,
    WidgetSystemHealth,
    WidgetMessages,
    WidgetVideo,
    WidgetCamera,
    WidgetTeknofestMission,
    WidgetTestFlightTelemetry,
    WidgetTestFlightLog,
    DashCameraTitle,
    DashCameraTakePhoto,
    DashCameraPhotoCount,
    DashCameraTriggerDistLabel,
    DashCameraTriggerOn,
    DashCameraTriggerOff,
    DashCameraGimbalAttitude,
    DashCameraPitchLabel,
    DashCameraYawLabel,
    DashCameraGimbalNeutral,
    DashCameraGimbalRc,
    DashCameraGimbalApply,
    DashCameraDisabledNoVehicle,
    DashCameraDisabledNoPerm,
    KpiLabelMode,
    KpiLabelBattery,
    KpiLabelGps,
    KpiLabelEkf,
    KpiLabelLink,
    KpiLabelAltSpeed,
    EditorTitle,
    EditorResetTitle,
    EditorResetConsequence,
    EditorDone,
    EditorDefaultRestored,
    EditorViewNew,
    EditorViewDuplicate,
    EditorViewRename,
    EditorMinOneView,
    EditorDeleteViewTitle,
    EditorExport,
    EditorDefaultExportFile,
    EditorJsonFilter,
    EditorImport,
    EditorViewImported,
    EditorMinOneKpi,
    EditorMoveDown,
    EditorMoveUp,
    EditorSectionView,
    EditorSectionViewHelp,
    EditorViewNewTip,
    EditorViewDuplicateTip,
    EditorViewRenameTip,
    EditorViewDeleteTip,
    EditorViewExportTip,
    EditorViewImportTip,
    EditorSectionPanels,
    EditorSectionPanelsHelp,
    EditorHidePanel,
    EditorShowPanel,
    EditorRemovePanel,
    EditorPanelRequiredTooltip,
    EditorSectionAddPanel,
    EditorSectionAddPanelHelp,
    EditorSectionKpi,
    EditorSectionKpiHelp,
    EditorCanvasHint,
    // Analysis
    AnalysisTitle,
    AnalysisSubtitle,
    AnalysisTabInspector,
    AnalysisTabPlot,
    AnalysisTabLogCharts,
    AnalysisTabReplay,
    AnalysisTabLogs,
    AnalysisTabFiles,
    AnalysisTabLogbook,
    // Analysis - Logbook
    LogbookStatFlights,
    LogbookStatTotalTime,
    LogbookStatLongest,
    LogbookStatMaxAlt,
    LogbookStatMaxDist,
    LogbookStatTotalPath,
    LogbookStatTotalMah,
    LogbookFilterAll,
    LogbookFilter7d,
    LogbookFilter30d,
    LogbookFilterAllSysids,
    LogbookFilterSysidLabel,
    LogbookExportBtn,
    LogbookCsvFilter,
    LogbookDefaultExportFile,
    LogbookExportedBadge,
    LogbookRefreshBtn,
    LogbookColNo,
    LogbookColDate,
    LogbookColDuration,
    LogbookColMaxAlt,
    LogbookColMaxDist,
    LogbookColPath,
    LogbookColMaxSpeed,
    LogbookColBattery,
    LogbookColMinVolt,
    LogbookColMah,
    LogbookColModes,
    LogbookColNote,
    LogbookNoteConnLost,
    LogbookEmptyNoPluginTitle,
    LogbookEmptyNoPluginDesc,
    LogbookEmptyNoFlightsTitle,
    LogbookEmptyNoMatchTitle,
    LogbookResetFiltersBtn,
    AnalysisSearchPlaceholder,
    AnalysisClearSearch,
    AnalysisSortName,
    AnalysisInspectorDisconnected,
    AnalysisInspectorEmpty,
    AnalysisInspectorNoMatch,
    AnalysisInspectorSelectPrompt,
    AnalysisSilentBadge,
    AnalysisRateLabel,
    AnalysisTotalLabel,
    AnalysisLastReceivedLabel,
    AnalysisRateHistoryTitle,
    AnalysisNoDecodedFields,
    AnalysisLatestFieldsTitle,
    AnalysisPlotAltShort,
    AnalysisPlotSpeedShort,
    AnalysisPlotClimbShort,
    AnalysisPlotRollShort,
    AnalysisPlotPitchShort,
    AnalysisPlotBatteryShort,
    AnalysisPlotLossShort,
    AnalysisPlotAltLabel,
    AnalysisPlotSpeedLabel,
    AnalysisPlotClimbLabel,
    AnalysisPlotRollLabel,
    AnalysisPlotPitchLabel,
    AnalysisPlotBatteryLabel,
    AnalysisPlotLossLabel,
    AnalysisPlotClear,
    AnalysisPlotResume,
    AnalysisPlotPause,
    AnalysisPlotPausedEmpty,
    AnalysisPlotDisconnectedEmpty,
    AnalysisPlotWaitingEmpty,
    AnalysisPlotXAxis,
    AnalysisRuntimeUnavailable,
    AnalysisLogsListing,
    AnalysisLogsFetchBtn,
    AnalysisLogsSaveFolder,
    AnalysisLogsPickFolder,
    AnalysisLogsCancelDownload,
    AnalysisLogsDisconnected,
    AnalysisLogsFetching,
    AnalysisLogsEmptyPrompt,
    AnalysisLogsColId,
    AnalysisLogsColSize,
    AnalysisLogsColTimestamp,
    AnalysisLogsColAction,
    AnalysisLogsDownloading,
    AnalysisLogsDownload,
    AnalysisLogsMethodFtp,
    AnalysisLogsMethodClassic,
    AnalysisLogsFtpFallbackNote,
    AnalysisLogsFtpNotSupported,
    AnalysisLogsFtpNotFound,
    AnalysisLogsFtpCancelled,
    AnalysisBinOpenBtn,
    AnalysisBinFileFilter,
    AnalysisBinRecentPlaceholder,
    AnalysisBinNoSavedFiles,
    AnalysisBinRefreshTooltip,
    AnalysisBinOpenInCharts,
    AnalysisBinEmptyTitle,
    AnalysisBinEmptyDesc,
    AnalysisBinSearchPlaceholder,
    AnalysisBinPresetVibration,
    AnalysisBinPresetBattery,
    AnalysisBinPresetGps,
    AnalysisBinPresetEkf,
    AnalysisBinPresetAltitude,
    AnalysisBinPresetAttitude,
    AnalysisBinClearSeries,
    AnalysisBinMaxSeriesTooltip,
    AnalysisBinSummaryDuration,
    AnalysisBinSummaryMessages,
    AnalysisBinSummaryMaxVibe,
    AnalysisBinSummaryMinVolt,
    AnalysisBinSummaryErrs,
    AnalysisBinMessagesToggle,
    AnalysisBinNoMessagesText,
    AnalysisBinSelectSeriesHint,
    AnalysisBinXAxis,
    AnalysisBinNoMatchingMsgs,
    AnalysisBinInstanceLabel,
    AnalysisReplayOpenBtn,
    AnalysisReplayFileFilter,
    AnalysisReplayRecentPlaceholder,
    AnalysisReplayNoSavedFiles,
    AnalysisReplayRefreshTooltip,
    AnalysisReplayBadge,
    AnalysisReplayEmptyTitle,
    AnalysisReplayEmptyDesc,
    AnalysisReplayNoValidPackets,
    AnalysisReplayFitTrack,
    AnalysisReplayNoTrack,
    AnalysisReplayPlay,
    AnalysisReplayPause,
    AnalysisReplayValuesTitle,
    AnalysisReplayModeLabel,
    AnalysisReplayAltLabel,
    AnalysisReplaySpeedLabel,
    AnalysisReplayClimbLabel,
    AnalysisReplayHeadingLabel,
    AnalysisReplayBatteryLabel,
    AnalysisReplayGpsLabel,
    AnalysisReplayMessagesTitle,
    AnalysisReplayNoMessages,
    EventsTitle,
    EventsEmpty,
    EventModeChange,
    EventArmed,
    EventDisarmed,
    EventVibration,
    EventVoltageDrop,
    EventEkfLaneSwitch,
    EventEkfVariance,
    EventLinkLoss,
    EventFailsafe,
    // Simulation
    SimErrLatNan,
    SimErrLonNan,
    SimErrAltNan,
    SimErrHeadingNan,
    SimErrPortRange,
    SimErrLatRange,
    SimErrLonRange,
    SimErrAltRange,
    SimErrHeadingInvalid,
    SimTitle,
    SimSubtitle,
    SimSetupTitle,
    SimVehicleTypeLabel,
    SimFrameLabel,
    SimChannelLabel,
    SimChannelStable,
    SimChannelDev,
    SimLockedWhileRunning,
    SimReadyCached,
    SimDownloadOnLaunch,
    SimStartLocationLabel,
    SimLatLabel,
    SimLonLabel,
    SimAltLabel,
    SimHeadingLabel,
    SimPickFromMap,
    SimPresetTeknofest,
    SimPresetMapCenter,
    SimSpeedupLabel,
    SimLanShareLabel,
    SimUdpPortLabel,
    SimEnableLanShareFirst,
    SimLanFirewallNotice,
    SimStartBtn,
    SimStoppingBtn,
    SimStoppingTooltip,
    SimStopBtn,
    SimResetBtn,
    SimStopFirstTooltip,
    SimNoEepromTooltip,
    SimResetEepromTooltip,
    SimEepromResetNotice,
    SimCopterOnlyTooltip,
    SimStatusError,
    SimStatusErrorDetail,
    SimStatusReady,
    SimStatusIdleDetail,
    SimStatusDownloading,
    SimStatusStarting,
    SimStatusStartingDetail,
    SimStatusUnknownVersion,
    SimStatusRunning,
    SimStatusStopping,
    SimStatusStoppingDetail,
    SimStatusCardTitle,
    SimConnAddressesLabel,
    SimLinkThisGcs,
    SimLinkSitlTcp,
    SimNoLanIpFound,
    SimLinkLan,
    SimLogTitle,
    SimLogEmptyTooltip,
    SimLogEmptyHint,
    SimPickerModalTitle,
    SimPickerConfirmBtn,
    SimPickerInstructions,
    // Plugins & Remote Access
    RiskLow,
    RiskMedium,
    RiskHigh,
    PermTelemetryRead,
    PermParamRead,
    PermVehicleCommand,
    PermParamWrite,
    PluginStateRunning,
    PluginStateStarting,
    PluginStateReady,
    PluginStateCrashed,
    PluginStateError,
    PluginStateDisabled,
    PluginStateMissingDeps,
    PluginsTitle,
    PluginsSubtitle,
    PluginsSearchHint,
    PluginsFilterRunning,
    PluginsFilterError,
    PluginsFilterStopped,
    PluginsGroupBuiltIn,
    PluginsGroupInstalled,
    PluginsNoneInstalled,
    PluginsDevGuide,
    PluginsSearchPaths,
    PluginsNoMatch,
    PluginsNoneSelected,
    PluginsSelectPrompt,
    PluginsTabPermissions,
    PluginsTabDependencies,
    PluginsTabLogs,
    PluginsTabRules,
    PluginsTabSettings,
    PluginSettingsUnsaved,
    PluginSettingsReloadBtn,
    PluginSettingsCreateDefaultBtn,
    PluginSettingsMissingFile,
    PluginSettingsValidToml,
    PluginSettingsSaveAndRestartBtn,
    PluginSettingsSavedNote,
    PluginSettingsAndroidNoRestart,
    PluginRulesAddBtn,
    PluginRulesResetBtn,
    PluginRulesResetConfirmTitle,
    PluginRulesResetConfirmDesc,
    PluginRulesAutoReloadHint,
    PluginRulesEmpty,
    PluginRulesParseFallbackHint,
    PluginRulesArmedOnly,
    PluginRulesRepeatLabel,
    PluginRulesMessageHint,
    PluginRulesNewDefaultMsg,
    PluginRulesMoveUpTip,
    PluginRulesMoveDownTip,
    PluginRulesDeleteTip,
    PluginRulesLevelInfo,
    PluginRulesLevelWarning,
    PluginRulesLevelError,
    PluginRulesFieldAlt,
    PluginRulesFieldAltMsl,
    PluginRulesFieldDistHome,
    PluginRulesFieldGroundspeed,
    PluginRulesFieldClimb,
    PluginRulesFieldSatellites,
    PluginRulesFieldHdop,
    PluginRulesFieldBatteryPct,
    PluginRulesFieldBatteryVolt,
    PluginRulesFieldBatteryCurr,
    PluginRulesFieldEkf,
    PluginsStopBtn,
    PluginsStartBtn,
    PluginsDisabledReason,
    PluginsMissingDepsReason,
    PluginsDevNotSpecified,
    PluginsFieldDeveloper,
    PluginsFieldId,
    PluginsFieldLocation,
    PluginsFieldEnabled,
    PluginsFieldCapabilities,
    PluginsNoCapabilities,
    PluginsNoPermissions,
    PluginsDepsNeeds,
    PluginsDepsNoNeeds,
    PluginsDepsDependents,
    PluginsDepsNoDependents,
    PluginsLogsHeader,
    PluginsLogsAutoScroll,
    PluginsLogsEmpty,
    PluginsDepNotFound,
    RemoteStarting,
    RemoteOn,
    RemoteOff,
    RemoteTitle,
    RemoteShortDesc,
    RemoteDetailDesc,
    RemoteTurnOff,
    RemoteTurnOn,
    RemoteAdminOnly,
    RemoteCreateAdminNotice,
    RemoteAccessAddresses,
    RemoteNoAddressFound,
    RemoteServerStoppedHint,
    RemoteNoClients,
    RemoteFirewallNotice,
    RemoteHotspot,
    RemoteLocalNetwork,
    RemoteAdminRequired,
    RemoteNoRuntime,
    RemoteStoppedAuthDisabled,
    RemoteServerTaskClosed,
    // Drone (Lunar Agent)
    PluginsSectionGcs,
    PluginsSectionDroneAgent,
    AgentAddressLabel,
    AgentAddressPlaceholder,
    AgentPasswordLabel,
    AgentConnectBtn,
    AgentReconnectBtn,
    AgentConnectingBtn,
    AgentStatusConnected,
    AgentStatusDisconnected,
    AgentRefreshBtn,
    AgentFieldVersion,
    AgentFieldUptime,
    AgentFieldVehicle,
    AgentFieldPluginsDir,
    AgentDisconnectedTitle,
    AgentDisconnectedHint,
    AgentColName,
    AgentColVersion,
    AgentColState,
    AgentColActions,
    AgentCompanionTag,
    AgentModAdminOnly,
    AgentReadOnlyBadge,
    AgentPermissionDenied,
    AgentLoading,
    AgentPluginStarted,
    AgentPluginStopped,
    AgentPluginEnabled,
    AgentPluginDisabled,
    AgentActionRejected,
    // Plan
    PlanCmdWaypoint,
    PlanCmdTakeoff,
    PlanCmdLand,
    PlanCmdRtl,
    PlanCmdLoiterTime,
    PlanCmdChangeSpeed,
    PlanCmdSetRoi,
    PlanCmdCamTriggDist,
    PlanCmdTakePhoto,
    PlanCmdMountControl,
    PlanCmdJump,
    PlanCmdOther,
    PlanAddItemMenuBtn,
    PlanAddItemTakePhoto,
    PlanAddItemTriggerDist,
    PlanAddItemGimbalAngle,
    PlanAddItemRoi,
    PlanTriggerDistLabel,
    PlanTriggerOffHint,
    PlanGimbalPitchLabel,
    PlanGimbalYawLabel,
    PlanRoiAltLabel,
    PlanLatLabel,
    PlanLonLabel,
    PlanSpeedLabel,
    PlanHoldTimeLabel,
    PlanDoCmdNoPosNote,
    PlanBadgePhoto,
    PlanBadgeTriggerOff,
    PlanBadgeGimbal,
    PlanBadgeRoi,
    PlanRoiMapHint,
    PlanTabMission,
    PlanTabFence,
    PlanTabRally,
    PlanTabSurvey,
    PlanDefaultAltLabel,
    PlanOpenBtn,
    PlanFileLoaded,
    PlanSaveBtn,
    PlanFileSaved,
    PlanDownloadBtn,
    PlanReadingToast,
    PlanUploadBtn,
    PlanUploadingToast,
    PlanClearBtn,
    PlanReadingStatus,
    PlanReadAgainBtn,
    PlanUnknown,
    PlanDraftLabel,
    PlanDraftEmpty,
    PlanMatchesVehicle,
    PlanNotUploaded,
    PlanOpenVehicleMission,
    PlanUploading,
    PlanDownloading,
    PlanSummaryTitle,
    PlanDistanceLabel,
    PlanEstTimeLabel,
    PlanWaypointListTitle,
    PlanNoWaypointsTitle,
    PlanNoWaypointsHint,
    PlanCommandLabel,
    PlanAltitudeLabel,
    PlanFenceToolsTitle,
    PlanFencePolygon,
    PlanFenceCircle,
    PlanFenceInclusion,
    PlanFenceExclusion,
    PlanFencePolyHint,
    PlanFenceCircleHint,
    PlanFenceDefinedTitle,
    PlanFenceTagIncl,
    PlanFenceTagExcl,
    PlanFenceClearAll,
    PlanRallyTitle,
    PlanRallyHint,
    PlanRallyDefinedTitle,
    PlanRallyClearAll,
    PlanDangerDialogTitle,
    PlanDangerDialogDesc,
    PlanWarnDialogTitle,
    PlanWarnDialogDesc,
    PlanClearDialogTitle,
    PlanClearDialogDesc,
    PlanClearingToast,
    PlanSurveyTitle,
    PlanSurveyDrawHint,
    PlanSurveyEditHint,
    PlanSurveyClosePolyBtn,
    PlanSurveyClearPolyBtn,
    PlanSurveyAltitudeLabel,
    PlanSurveyAngleLabel,
    PlanSurveyFitLongestBtn,
    PlanSurveyModeManual,
    PlanSurveyModeCamera,
    PlanSurveySpacingLabel,
    PlanSurveyTriggerEnable,
    PlanSurveyCameraLabel,
    PlanSurveyFrontOverlapLabel,
    PlanSurveySideOverlapLabel,
    PlanSurveyOvershootLabel,
    PlanSurveySpeedEnable,
    PlanSurveyStatsTitle,
    PlanSurveyStatLines,
    PlanSurveyStatLength,
    PlanSurveyStatTime,
    PlanSurveyStatPhotos,
    PlanSurveyStatGsd,
    PlanSurveyAddBtn,
    PlanSurveyDerivedSpacing,
    PlanSurveyDerivedTrigger,
    // Parameters
    ParamsTitle,
    ParamsSubtitle,
    ParamsFailsafeDisconnected,
    ParamsFailsafeIncomplete,
    ParamsFailsafeOk,
    ParamsFailsafeShow,
    ParamsFailsafeHide,
    ParamsGotoParam,
    ParamsRefreshBtn,
    ParamsRefreshTooltip,
    ParamsLoadBtn,
    ParamsLoadTooltip,
    ParamsDownloadFirstToast,
    ParamsFileFilter,
    ParamsFileNoDiffToast,
    ParamsSaveBtn,
    ParamsSaveTooltip,
    ParamsNoneToExportToast,
    ParamsCompareBtn,
    ParamsCompareTooltip,
    ParamsSearchHint,
    ParamsGroupChanged,
    ParamsGroupFavorites,
    ParamsGroupProtected,
    ParamsWriteBtn,
    ParamsWritingBtn,
    ParamsReviewBtn,
    ParamsEmptyDisconnected,
    ParamsEmptyNoParams,
    ParamsEmptyNoMatch,
    ParamsColValue,
    ParamsColUnits,
    ParamsColRange,
    ParamsColDesc,
    ParamsUnfavTooltip,
    ParamsFavTooltip,
    ParamsProtectedTooltip,
    ParamsRevertTooltip,
    ParamsWriteOkTooltip,
    ParamsWriteTimeoutTooltip,
    ParamsSentToast,
    ParamsReviewModalTitle,
    ParamsRevertDraftTooltip,
    ParamsCritWindowTitle,
    ParamsCritHeading,
    ParamsCritDesc,
    ParamsCritConfirmWrite,
    ParamsDiffSelectAll,
    ParamsDiffClearSel,
    ParamsDiffMissingValue,
    ParamsDiffConfirmCritical,
    ParamsDiffAppliedToast,
    ParamsTabList,
    ParamsTabTuning,
    // PID Tuning
    TuningEmptyNoParams,
    TuningNoSupportedParams,
    TuningCardRollPitch,
    TuningLinkRollPitch,
    TuningCardYaw,
    TuningCardAngle,
    TuningCardFeel,
    TuningCardReadOnly,
    TuningReadOnlyNote,
    TuningCardAutoTune,
    TuningAutoTuneStep1,
    TuningAutoTuneStep2,
    TuningAutoTuneStep3,
    TuningAutoTuneStep4,
    TuningAutoTuneStep5,
    TuningAutoTuneAxesLabel,
    TuningAutoTuneAxisRoll,
    TuningAutoTuneAxisPitch,
    TuningAutoTuneAxisYaw,
    TuningAutoTuneAxisYawD,
    TuningAutoTuneAggrLabel,
    TuningAutoTuneLogsTitle,
    TuningAutoTuneNoLogs,
    TuningParamInputTc,
    TuningParamAccelR,
    TuningParamAccelP,
    TuningParamAccelY,
    TuningUnitCdegS2,
    TuningGainP,
    TuningGainI,
    TuningGainD,
    TuningGainFf,
    TuningRollLabel,
    TuningPitchLabel,
    TuningYawLabel,
    TuningRevertBtn,
    TuningRestoreBackupBtn,
    TuningDisarmFirst,
    TuningArmedWarning,
    TuningStatusPending,
    TuningStatusWritten,
    TuningConfirmTitle,
    TuningLargeChangeBadge,
    TuningLargeChangeNote,
    TuningProtectedRefused,
    TuningBackupModalTitle,
    TuningBackupEmpty,
    TuningBackupHint,
    TuningBackupLoadBtn,
    TuningBackupLoadedToast,
    TuningWriteStartedToast,
    TuningWriteAllOkToast,
    // Setup & Illustrations
    SetupStepTitleFirmware,
    SetupStepTitleFrame,
    SetupStepTitleAccel,
    SetupStepTitleLevel,
    SetupStepTitleCompass,
    SetupStepTitleRc,
    SetupStepTitleFlightModes,
    SetupStepTitleBattery,
    SetupStepTitleServoOutputs,
    SetupStepTitleFailsafe,
    SetupStepTitleMotorTest,
    SetupStepTitleEsc,
    SetupStepDescFirmware,
    SetupStepDescFrame,
    SetupStepDescAccel,
    SetupStepDescLevel,
    SetupStepDescCompass,
    SetupStepDescRc,
    SetupStepDescFlightModes,
    SetupStepDescBattery,
    SetupStepDescServoOutputs,
    SetupStepDescFailsafe,
    SetupStepDescMotorTest,
    SetupStepDescEsc,
    SetupFlashDetecting,
    SetupFlashErasing,
    SetupFlashProgramming,
    SetupFlashVerifying,
    SetupFlashRebooting,
    SetupFlashDone,
    SetupFlashFailed,
    SetupDisconnectedNotice,
    SetupSidebarTitle,
    SetupStatusCompleted,
    SetupStatusWaitingHardware,
    SetupStatusPending,
    SetupNavBack,
    SetupNavNext,
    SetupPropellerBanner,
    SetupCustom,
    SetupUnknownMode,
    SetupSecondsUnit,
    SetupFwExperimentalNotice,
    SetupFwInstr1,
    SetupFwInstr2,
    SetupFwInstr3,
    SetupFwInstr4,
    SetupFwDetectedBoard,
    SetupFwCurrentLink,
    SetupFwNoBoard,
    SetupFwRefresh,
    SetupFwReleaseTitle,
    SetupFwOptOfficial,
    SetupFwOptBeta,
    SetupFwOptDev,
    SetupFwOptCustom,
    SetupFwFilePath,
    SetupFwFileHint,
    SetupFwUsbOnlyWarn,
    SetupFwFlashBtn,
    SetupFwFlashConfirmDesc,
    SetupFwErrNoBoard,
    SetupFrameInstr1,
    SetupFrameInstr2,
    SetupFrameInstr3,
    SetupFrameClassLabel,
    SetupFrameTypeLabel,
    SetupFrameQuad,
    SetupFrameHexa,
    SetupFrameOcta,
    SetupFrameOctaQuad,
    SetupFrameY6,
    SetupFrameSaveBtn,
    SetupFrameSavedFeedback,
    SetupAccelInstr1,
    SetupAccelInstr2,
    SetupAccelInstr3,
    SetupAccelInstr4,
    SetupAccelStartBtn,
    SetupLevelInstr1,
    SetupLevelInstr2,
    SetupLevelInstr3,
    SetupLevelTitle,
    SetupLevelDesc,
    SetupLevelBtn,
    SetupGyroTitle,
    SetupGyroDesc,
    SetupGyroBtn,
    SetupBaroTitle,
    SetupBaroDesc,
    SetupBaroBtn,
    SetupCompassInstr1,
    SetupCompassInstr2,
    SetupCompassInstr3,
    SetupCompassInstr4,
    SetupCompassProgressTitle,
    SetupCompassRebootDesc,
    SetupCompassRebootBtn,
    SetupCompassStartBtn,
    SetupCompassRunningMsg,
    SetupCompassAcceptBtn,
    SetupCompassAcceptTitle,
    SetupCompassAcceptDesc,
    SetupCompassSuccessMsg,
    SetupCompassMotTitle,
    SetupCompassMotDesc,
    SetupCompassMotChkSecured,
    SetupCompassMotChkProps,
    SetupCompassMotChkRc,
    SetupCompassMotStartBtn,
    SetupCompassMotConfirmTitle,
    SetupCompassMotConfirmDesc,
    SetupCompassMotStartingMsg,
    SetupCompassMotRunInstr,
    SetupCompassMotWaitingData,
    SetupCompassMotStaleWarn,
    SetupCompassMotThrottleLabel,
    SetupCompassMotCurrentLabel,
    SetupCompassMotInterferenceLabel,
    SetupCompassMotCompLabel,
    SetupCompassMotStopBtn,
    SetupCompassMotStopHint,
    SetupCompassMotFinishSending,
    SetupCompassMotFinishFailed,
    SetupCompassMotReadingParams,
    SetupCompassMotResultTitle,
    SetupCompassMotCancelledMsg,
    SetupCompassMotNoParamsMsg,
    SetupCompassMotSavedParamsTitle,
    SetupCompassMotVehicleMsgsTitle,
    SetupCompassMotDisconnectedErr,
    SetupCompassMotArmedByOther,
    SetupCompassMotResetBtn,
    SetupCompassMotRefreshParamsBtn,
    SetupCompassMotCheckAllHint,
    SetupCompassMotTierGood,
    SetupCompassMotTierWarn,
    SetupCompassMotTierHigh,
    SetupRcInstr1,
    SetupRcInstr2,
    SetupRcInstr3,
    SetupRcInstr4,
    SetupRcCh3Throttle,
    SetupRcReversed,
    SetupRcStartCalBtn,
    SetupRcSaveTrimBtn,
    SetupRcFinishCalBtn,
    SetupRcMapTitle,
    SetupRcSaveBtn,
    SetupRcSaveConfirmDesc,
    SetupFmInstr1,
    SetupFmInstr2,
    SetupFmInstr3,
    SetupFmChannelLabel,
    SetupFmSlotActive,
    SetupFmSaveBtn,
    SetupFmSavedFeedback,
    SetupBattInstr1,
    SetupBattInstr2,
    SetupBattInstr3,
    SetupBattInstr4,
    SetupBattMonitorLabel,
    SetupBattDisabled,
    SetupBattVoltOnly,
    SetupBattVoltCurr,
    SetupBattCapacityLabel,
    SetupBattVoltMultLabel,
    SetupBattAmpPerVltLabel,
    SetupBattMeasuredLabel,
    SetupBattMeasuredHint,
    SetupBattCalcBtn,
    SetupBattSaveBtn,
    SetupBattSavedFeedback,
    SetupFsActionRtlLand,
    SetupFsInstr1,
    SetupFsInstr2,
    SetupFsInstr3,
    SetupFsThrEnableLabel,
    SetupFsEnabledRtl,
    SetupFsEnabled1,
    SetupFsThrValLabel,
    SetupFsGcsEnableLabel,
    SetupFsLowVoltLabel,
    SetupFsCritVoltLabel,
    SetupFsFenceEnableLabel,
    SetupFsMaxAltLabel,
    SetupFsSaveBtn,
    SetupFsSavedFeedback,
    SetupMotorInstr1,
    SetupMotorInstr2,
    SetupMotorInstr3,
    SetupMotorInstr4,
    SetupMotorArmedErr,
    SetupMotorSelectLabel,
    SetupMotorFrameDetected,
    SetupMotorFrameWaiting,
    SetupMotorFrameUnsupported,
    SetupMotorTestOrderHint,
    SetupIllNoDiagram,
    SetupMotorThrottleLabel,
    SetupMotorDurationLabel,
    SetupEscInstr1,
    SetupServoArmedWarning,
    SetupServoMotorConfirmTitle,
    SetupServoMotorConfirmDesc,
    SetupServoNoParams,
    SetupServoPullingParams,
    SetupServoColOutput,
    SetupServoColPwm,
    SetupServoColFunction,
    SetupServoColMin,
    SetupServoColTrim,
    SetupServoColMax,
    SetupServoColRev,
    SetupServoColTest,
    SetupServoColStatus,
    SetupServoMotorLockedTooltip,
    SetupServoTestBtn,
    SetupServoTestSend,
    SetupServoTestClose,
    SetupServoTestPwmLabel,
    SetupServoSaveBtn,
    SetupServoSavingBtn,
    SetupServoRevertBtn,
    SetupServoUnsavedNotice,
    SetupServoSaveSuccess,
    SetupServoSaveFailed,
    SetupServoValidationOrder,
    SetupServoRelaysTitle,
    SetupServoRelaysEmpty,
    SetupServoRelayOn,
    SetupServoRelayOff,
    SetupServoRelayPinPrefix,
    SetupServoPwmStreamHint,
    SetupEscInstr2,
    SetupEscInstr3,
    SetupEscInstr4,
    SetupEscInstr5,
    SetupEscExperimentalNotice,
    SetupEscArmedErr,
    SetupEscStartBtn,
    SetupEscConfirmTitle,
    SetupEscConfirmDesc,
    SetupIllFront,
    SetupIllPoseLevelTitle,
    SetupIllPoseLevelHint,
    SetupIllPoseLeftTitle,
    SetupIllPoseLeftHint,
    SetupIllPoseRightTitle,
    SetupIllPoseRightHint,
    SetupIllPoseNoseDownTitle,
    SetupIllPoseNoseDownHint,
    SetupIllPoseNoseUpTitle,
    SetupIllPoseNoseUpHint,
    SetupIllPoseBackTitle,
    SetupIllPoseBackHint,
    SetupIllPoseFallbackTitle,
    SetupIllCalibDone,
    SetupIllThrottleYaw,
    SetupIllLevel,
    SetupIllPowerModule,
    SetupIllFsRcLoss,
    SetupIllFsGcsLoss,
    SetupIllFsGeofence,
    SetupIllFsOff,
    SetupIllFsActionLand,
    SetupIllBattPack,
    SetupIllRoll,
    SetupIllPitch,
    SetupIllBootloaderConnected,
    SetupIllUsbReady,
    SetupIllConnectUsb,
    SetupIllWaitingSwitch,
    SetupIllEscHigh,
    SetupIllEscLow,
    SetupIllEscStageMax,
    SetupIllEscStagePower,
    SetupIllEscStageMin,
    SetupIllNoProps,
    // Startup splash
    SplashSettingsLoaded,
    SplashPreparingMap,
    SplashConnectingVehicle,
    SplashReady,
    // Joystick
    JoystickSubtitle,
    JoystickNotSupported,
    JoystickControlTitle,
    JoystickControlDesc,
    JoystickControlActive,
    JoystickEnableTooltip,
    JoystickDisableTooltip,
    JoystickActiveBadgeTooltip,
    JoystickDevicesGroup,
    JoystickNoDevices,
    JoystickDeviceConnected,
    JoystickDeviceDisconnected,
    JoystickMappingGroup,
    JoystickSelectDeviceHint,
    JoystickApplyMode2,
    JoystickClearMapping,
    JoystickAxisNotMapped,
    JoystickRoll,
    JoystickPitch,
    JoystickThrottle,
    JoystickYaw,
    JoystickInvertLabel,
    JoystickDeadbandLabel,
    JoystickLiveMonitorGroup,
    JoystickLiveAxesLabel,
    JoystickLiveButtonsLabel,
    JoystickButtonsReadOnlyNote,
    JoystickGateNoDevice,
    JoystickGateNotMapped,
    JoystickGateThrottleNotCentered,
    JoystickToastEnabled,
    JoystickToastDisabled,
    JoystickToastDeviceDisconnected,
    JoystickToastLinkLost,
    JoystickToastVehicleDisconnected,
    JoystickToastVehicleChanged,
    JoystickToastAxesStale,
    JoystickToastSendFailed,
    // Parameters pull method
    ParamsDownloadedViaMavlink,
    // Analysis - Files (MAVFTP)
    FilesPathLabel,
    FilesUpBtn,
    FilesRefreshBtn,
    FilesGoBtn,
    FilesUploadBtn,
    FilesNewFolderBtn,
    FilesLuaShortcutBtn,
    FilesUploadScriptBtn,
    FilesColName,
    FilesColType,
    FilesColSize,
    FilesColActions,
    FilesTypeDir,
    FilesTypeFile,
    FilesDownloadBtn,
    FilesDeleteBtn,
    FilesCancelBtn,
    FilesDisconnected,
    FilesLoading,
    FilesEmptyFolder,
    FilesArmedWriteDisabled,
    FilesNoWritePerm,
    FilesNewFolderTitle,
    FilesNewFolderLabel,
    FilesNewFolderPlaceholder,
    FilesNewFolderConfirm,
    FilesDeleteConfirmTitle,
    FilesDeleteConfirmBtn,
    FilesScriptsMissingTitle,
    FilesScriptsMissingDesc,
    FilesScriptsCreateBtn,
    FilesScriptConfirmTitle,
    FilesScriptConfirmWarning,
    FilesScriptScrEnableNote,
    FilesScriptUploadConfirmBtn,
    FilesCrcVerified,
    FilesCrcMismatch,
    FilesCrcUnavailable,
    // Updates
    SettingsGroupUpdates,
    SettingsUpdateCheckLabel,
    SettingsUpdateCheckDesc,
    SettingsUpdatePrereleaseLabel,
    SettingsUpdatePrereleaseDesc,
    SettingsUpdateNowLabel,
    SettingsUpdateCheckNowBtn,
    SettingsUpdateChecking,
    SettingsUpdateViewBtn,
    UpdateOpenReleasePage,
    UpdateSkipVersion,
    UpdateNoNotes,
    UpdateQueuedArmedToast,
    // Multi-vehicle
    MultiVehicleHeader,
    MultiVehicleChipTooltip,
    // MAVLink sharing
    ShareSubtitle,
    ShareGroupConfig,
    ShareEnableLabel,
    ShareEnableDesc,
    SharePortLabel,
    SharePortDesc,
    ShareGcsSysidLabel,
    ShareGcsSysidDesc,
    SharePortInvalid,
    ShareModeLabel,
    ShareModeDesc,
    ShareModeReadOnly,
    ShareModeFullControl,
    ShareModeArmedTooltip,
    ShareModeNoPermTooltip,
    ShareFullControlConfirmTitle,
    ShareFullControlConfirmDesc,
    ShareReadOnlySysidNotice,
    ShareSigningNotice,
    ShareWaitingConnectNotice,
    ShareGroupAddresses,
    ShareLanIpsLabel,
    ShareNoLanIp,
    ShareHelpText,
    ShareGroupTargets,
    ShareTargetHint,
    ShareTargetAddBtn,
    ShareTargetRemoveBtn,
    ShareTargetEmpty,
    ShareGroupClients,
    ShareClientsColAddr,
    ShareClientsColSysid,
    ShareClientsColInOut,
    ShareClientsColDropped,
    ShareClientsColLastSeen,
    ShareClientsColAction,
    ShareKickBtn,
    ShareClientsEmpty,
    ShareClientsDisabled,
    // Weather & Airspace
    NavWeather,
    NavWeatherHint,
    WxTitle,
    WxSubtitle,
    WxOptInTitle,
    WxOptInDesc,
    WxOptInBtn,
    WxDisabledNotice,
    WxWaitingVehicleFix,
    WxNoInternet,
    WxNoInternetHint,
    WxRefreshBtn,
    WxRefreshing,
    WxAdvisoryNotice,
    WxShgmLinkBtn,
    WxVerdictGo,
    WxVerdictCaution,
    WxVerdictNoGo,
    WxVerdictUnknown,
    WxPresetLabel,
    WxPresetTeknofest,
    WxPresetSmallQuad,
    WxPresetCustom,
    WxFlightAltLabel,
    WxAllLimitsOk,
    WxNowTitle,
    WxWind10m,
    WxWind80m,
    WxWind120m,
    WxWindDir,
    WxGust,
    WxRain,
    WxTemp,
    WxVisibility,
    WxLowCloud,
    WxKp,
    WxSats,
    WxSunTimes,
    WxHourlyTitle,
    WxColTime,
    WxColStatus,
    WxColWind,
    WxColGust,
    WxColRain,
    WxColTemp,
    WxColCloud,
    WxColKp,
    WxColSats,
    WxAirspaceHereTitle,
    WxAirspaceLayerOff,
    WxAirspaceLoading,
    WxAirspaceNoCountryData,
    WxAirspaceAboveFlightAlt,
    AirspaceToggleLabel,
    PlanAirspaceCheckTitle,
    PlanAirspaceNoIssues,
    PlanAirspaceNoMission,
    PlanAirspaceNoData,
    PlanAirspaceUnknownAltNote,
    PlanAirspaceCollapseBtn,
    WxFooterKp,
    WxFooterSats,
    WxFooterAirspace,
    SettingsTabWeather,
    SettingsWeatherSubtitle,
    SettingsWeatherGroupAccess,
    SettingsWeatherEnableLabel,
    SettingsWeatherEnableDesc,
    SettingsWeatherAirspaceLabel,
    SettingsWeatherAirspaceDesc,
    SettingsWeatherAutoDlLabel,
    SettingsWeatherAutoDlDesc,
    SettingsWeatherGroupUnits,
    SettingsWeatherWindUnitLabel,
    SettingsWeatherWindUnitDesc,
    SettingsWeatherTempUnitLabel,
    SettingsWeatherTempUnitDesc,
    SettingsWeatherFlightAltDesc,
    SettingsWeatherGroupLimits,
    SettingsWeatherLimitMaxWind,
    SettingsWeatherLimitMaxGust,
    SettingsWeatherLimitMaxRain,
    SettingsWeatherLimitMinTemp,
    SettingsWeatherLimitMaxTemp,
    SettingsWeatherLimitMinVis,
    SettingsWeatherLimitMaxKp,
    SettingsWeatherLimitMinSats,
    SettingsWeatherGroupSources,
    // GNSS integrity indicator
    GnssIntegrityLabel,
    GnssLevelNormal,
    GnssLevelSuspicious,
    GnssLevelHigh,
    GnssDisclaimer,
    GnssNoReasons,
    // Vehicle-side signing ports
    SigningPortsCardTitle,
    SigningPortsConnectPrompt,
    SigningPortsConnSigned,
    SigningPortsConnUnsigned,
    SigningPortsEmpty,
    SigningPortsAcceptsUnsignedYes,
    SigningPortsAcceptsUnsignedNo,
    SigningPortsAcceptsUnsignedUnknown,
    SigningPortsAcceptsUnsignedDanger,
    SigningPortsCloseBtn,
    SigningPortsTagUnicast,
    SigningPortsTagNoForward,
    SigningPortsOnlyGcsOn,
    SigningPortsOnlyGcsOff,
    SigningPortsOnlyGcsUnknown,
    SigningPortsSysidUnknown,
    SigningPortsMultiGcsHelp,
    SigningPortsRebootNotice,
    SigningPortsConfirmTitle,
    SigningPortsRebootBanner,
    SigningPortsWriting,
    SigningPortsNeedSignedLink,
    SigningPortsChannel0Note,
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

/// App-wide reboot-required banner text with the reason reported by the vehicle.
pub fn reboot_required_banner(reason: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Araç yeniden başlatılmalı: {reason}"),
        Lang::En => format!("Vehicle reboot required: {reason}"),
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

/// Startup splash version caption.
pub fn splash_version(ver: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Sürüm {ver}"),
        Lang::En => format!("Version {ver}"),
    }
}

/// Toast text when a vehicle or mission command is accepted.
pub fn command_accepted(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{name} · kabul edildi"),
        Lang::En => format!("{name} · accepted"),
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

/// Short notice for features only available on desktop builds.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_desktop_only_notice() -> &'static str {
    match current_lang() {
        Lang::Tr => "Android'de yok / masaüstünde kullanın",
        Lang::En => "Not available on Android / use on desktop",
    }
}

/// Simulation page notice on macOS, where ArduPilot ships no ready-made SITL binary.
pub fn macos_no_sitl_notice() -> &'static str {
    match current_lang() {
        Lang::Tr => {
            "macOS için hazır ArduPilot SITL yok. SITL'i kendin derleyip (docs/SITL.md) \
             üst çubuktan tcp:127.0.0.1:5760 adresine bağlan."
        }
        Lang::En => {
            "ArduPilot ships no ready-made SITL for macOS. Build SITL yourself (docs/SITL.md) \
             and connect to tcp:127.0.0.1:5760 from the top bar."
        }
    }
}

/// Toast notice shown when attempting to open an external browser on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_browser_unsupported() -> &'static str {
    match current_lang() {
        Lang::Tr => "Tarayıcı açma Android'de desteklenmiyor",
        Lang::En => "Opening a browser is not supported on Android",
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

/// Localized label for a dashboard `WidgetKind`.
pub fn widget_kind_label(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Map => t(Key::WidgetMap),
        WidgetKind::Vehicle => t(Key::WidgetVehicle),
        WidgetKind::Attitude => t(Key::WidgetAttitude),
        WidgetKind::Compass => t(Key::WidgetCompass),
        WidgetKind::FlightValues => t(Key::WidgetFlightValues),
        WidgetKind::SystemHealth => t(Key::WidgetSystemHealth),
        WidgetKind::Messages => t(Key::WidgetMessages),
        WidgetKind::Video => t(Key::WidgetVideo),
        WidgetKind::Camera => t(Key::WidgetCamera),
        WidgetKind::TeknofestMission => t(Key::WidgetTeknofestMission),
        WidgetKind::TestFlightTelemetry => t(Key::WidgetTestFlightTelemetry),
        WidgetKind::TestFlightLog => t(Key::WidgetTestFlightLog),
    }
}

/// Localized label for a top-strip `KpiKind`.
pub fn kpi_kind_label(kind: KpiKind) -> &'static str {
    match kind {
        KpiKind::Mode => t(Key::KpiLabelMode),
        KpiKind::Battery => t(Key::KpiLabelBattery),
        KpiKind::Gps => t(Key::KpiLabelGps),
        KpiKind::Ekf => t(Key::KpiLabelEkf),
        KpiKind::Link => t(Key::KpiLabelLink),
        KpiKind::AltSpeed => t(Key::KpiLabelAltSpeed),
    }
}

/// Localized label for a `SimChannel`.
pub fn sim_channel_label(channel: SimChannel) -> &'static str {
    match channel {
        SimChannel::Stable => t(Key::SimChannelStable),
        SimChannel::Dev => t(Key::SimChannelDev),
    }
}

/// Localized label for a `SimVehicleType`.
pub fn sim_vehicle_label(kind: SimVehicleType) -> &'static str {
    match kind {
        SimVehicleType::Copter => "Copter",
        SimVehicleType::Plane => "Plane",
        SimVehicleType::Rover => "Rover",
    }
}

/// Localized label for a `SimFrame`.
pub fn sim_frame_label(frame: SimFrame) -> &'static str {
    match frame {
        SimFrame::QuadPlus => "Quad +",
        SimFrame::QuadX => "Quad X",
        SimFrame::Hexa => "Hexa X",
        SimFrame::Octa => "Octa +",
        SimFrame::Heli => "Heli",
    }
}

/// Fly screen mission start confirmation body.
pub fn fly_start_mission_consequence(vehicle_count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "Araçta kayıtlı {vehicle_count} noktalı görev başlatılır. Araç otonom olarak rotayı takip edecek."
        ),
        Lang::En => format!(
            "Starts the {vehicle_count}-waypoint mission stored on the vehicle. The vehicle will follow the route autonomously."
        ),
    }
}

/// Fly screen right-click "Go here" button label.
pub fn fly_goto_btn_label(alt_m: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Buraya git (irtifa {alt_m:.0} m)"),
        Lang::En => format!("Go here (alt {alt_m:.0} m)"),
    }
}

/// Fly screen "Go here" confirmation consequence.
pub fn fly_goto_consequence(lat: f64, lon: f64, alt_m: f32) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "Araç belirlenen konuma gidecek: Enlem {lat:.6}, Boylam {lon:.6}, İrtifa {alt_m:.0} m"
        ),
        Lang::En => format!(
            "Vehicle will fly to target location: Lat {lat:.6}, Lon {lon:.6}, Alt {alt_m:.0} m"
        ),
    }
}

/// Waypoint count string for mission mismatch dialog.
pub fn fly_waypoint_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} nokta"),
        Lang::En => {
            if count == 1 {
                "1 waypoint".to_string()
            } else {
                format!("{count} waypoints")
            }
        }
    }
}

/// Satellite count fallback string in instrument panel.
pub fn inst_sats_count(sats: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("{sats} uydu"),
        Lang::En => format!("{sats} sats"),
    }
}

/// Video error message in dashboard overlay.
pub fn dash_video_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Video hatası: {err}"),
        Lang::En => format!("Video error: {err}"),
    }
}

/// EKF variance label in test flight telemetry widget.
pub fn dash_ekf_variance(var: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Varyans: {var:.2}"),
        Lang::En => format!("Variance: {var:.2}"),
    }
}

/// GPS status summary in test flight telemetry widget.
pub fn dash_gps_status_line(fix: &str, sats: &str, hdop_str: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Fix: {fix} · Uydu: {sats}{hdop_str}"),
        Lang::En => format!("Fix: {fix} · Sats: {sats}{hdop_str}"),
    }
}

/// Packet loss percentage label in test flight telemetry widget.
pub fn dash_loss_pct(loss_pct: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Kayıp: {loss_pct:.1}%"),
        Lang::En => format!("Loss: {loss_pct:.1}%"),
    }
}

/// Default name when creating a new dashboard view.
pub fn editor_new_view_name(index: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Görünüm {index}"),
        Lang::En => format!("View {index}"),
    }
}

/// Confirmation message when deleting a dashboard view.
pub fn editor_delete_view_consequence(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("\"{name}\" görünümü silinecek."),
        Lang::En => format!("View \"{name}\" will be deleted."),
    }
}

/// Toast when a dashboard view is exported.
pub fn editor_view_exported(path: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Görünüm dışa aktarıldı: {path}"),
        Lang::En => format!("View exported: {path}"),
    }
}

/// Toast when exporting a dashboard view fails.
pub fn editor_export_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Dışa aktarma hatası: {err}"),
        Lang::En => format!("Export error: {err}"),
    }
}

/// Error when reading an imported view JSON file fails.
pub fn editor_file_read_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Dosya okunamadı: {err}"),
        Lang::En => format!("Failed to read file: {err}"),
    }
}

/// Message count summary in Analysis inspector.
pub fn analysis_msg_count(filtered: usize, total: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{filtered} / {total} mesaj"),
        Lang::En => format!("{filtered} / {total} messages"),
    }
}

/// Toast when a MAVLink message payload is copied.
pub fn analysis_copied_to_clipboard(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("'{name}' panoya kopyalandı"),
        Lang::En => format!("Copied '{name}' to clipboard"),
    }
}

/// Peak Hz readout in Analysis inspector.
pub fn analysis_peak_hz(peak: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Tepe: {peak:.1} Hz"),
        Lang::En => format!("Peak: {peak:.1} Hz"),
    }
}

/// Age in minutes in Analysis inspector.
pub fn analysis_age_min(mins: u64) -> String {
    match current_lang() {
        Lang::Tr => format!("{mins} dk"),
        Lang::En => format!("{mins} min"),
    }
}

/// Plot altitude label with unit.
pub fn analysis_alt_with_unit(unit: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("İrtifa ({unit})"),
        Lang::En => format!("Altitude ({unit})"),
    }
}

/// Plot groundspeed tooltip with unit.
pub fn analysis_groundspeed_with_unit(unit: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Yer hızı ({unit})"),
        Lang::En => format!("Groundspeed ({unit})"),
    }
}

/// Plot speed legend label with unit.
pub fn analysis_speed_with_unit(unit: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Hız ({unit})"),
        Lang::En => format!("Speed ({unit})"),
    }
}

/// Plot chip tooltip with series limit.
pub fn analysis_plot_series_tip(tip: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{tip} (en fazla 4 seri)"),
        Lang::En => format!("{tip} (max 4 series)"),
    }
}

/// Log list fetch error in Analysis logs tab.
pub fn analysis_log_list_error(err: &str, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("Log listesi alınamadı: {err}"),
        Lang::En => format!("Failed to fetch log list: {err}"),
    }
}

/// Log download progress header in Analysis logs tab.
pub fn analysis_log_downloading(id: u16, pct: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("Log #{id} indiriliyor: {pct:.1}%"),
        Lang::En => format!("Downloading log #{id}: {pct:.1}%"),
    }
}

/// Log download error in Analysis logs tab.
pub fn analysis_download_error(err: &str, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("İndirme hatası: {err}"),
        Lang::En => format!("Download error: {err}"),
    }
}

/// Completed MAVFTP log download banner in Analysis logs tab.
pub fn analysis_logs_ftp_done(file: &str, size: &str, secs: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("İndirildi: {file} ({size}, {secs:.1} s, FTP)"),
        Lang::En => format!("Downloaded: {file} ({size}, {secs:.1} s, FTP)"),
    }
}

/// Localized error text for a [`lunar_app::LogFtpError`].
pub fn analysis_log_ftp_error(err: &lunar_app::LogFtpError, lang: Lang) -> String {
    match err {
        lunar_app::LogFtpError::NotSupported => {
            t_for(Key::AnalysisLogsFtpNotSupported, lang).to_string()
        }
        lunar_app::LogFtpError::NotFound => t_for(Key::AnalysisLogsFtpNotFound, lang).to_string(),
        lunar_app::LogFtpError::Cancelled => t_for(Key::AnalysisLogsFtpCancelled, lang).to_string(),
        lunar_app::LogFtpError::Transfer(msg) => msg.clone(),
        lunar_app::LogFtpError::SizeMismatch { got, want } => match lang {
            Lang::Tr => format!("Boyut uyuşmuyor (alınan {got} B, beklenen {want} B)"),
            Lang::En => format!("Size mismatch (got {got} B, expected {want} B)"),
        },
    }
}

/// Parsing status message while reading a DataFlash `.bin` log.
pub fn analysis_bin_parsing(file_name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Ayrıştırılıyor: {file_name}…"),
        Lang::En => format!("Parsing: {file_name}…"),
    }
}

/// Selected series count label in `.bin` log charts sidebar.
pub fn analysis_bin_selected_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} / 6 seri"),
        Lang::En => format!("{count} / 6 series"),
    }
}

/// File read error in `.bin` log loader thread.
pub fn analysis_bin_file_read_err(err: &str, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("Dosya okunamadı: {err}"),
        Lang::En => format!("Failed to read file: {err}"),
    }
}

/// Vehicle messages header in `.bin` log charts drawer.
pub fn analysis_bin_messages_header(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Araç mesajları ({count})"),
        Lang::En => format!("Vehicle messages ({count})"),
    }
}

/// Vibration threshold guide line label in `.bin` log charts.
pub fn analysis_bin_vibe_limit(limit: f64) -> String {
    match current_lang() {
        Lang::Tr => format!("Titreşim sınırı ({limit:.0} m/s²)"),
        Lang::En => format!("Vibration limit ({limit:.0} m/s²)"),
    }
}

/// Parsing status message while reading a `.tlog` file for replay.
pub fn analysis_replay_parsing(file_name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Yükleniyor: {file_name}…"),
        Lang::En => format!("Loading: {file_name}…"),
    }
}

/// File read error in `.tlog` replay loader thread.
pub fn analysis_replay_file_read_err(err: &str, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("Dosya okunamadı: {err}"),
        Lang::En => format!("Failed to read file: {err}"),
    }
}

/// Warning badge text when malformed rows were skipped while reading the logbook CSV.
pub fn logbook_bad_rows(count: usize) -> String {
    logbook_bad_rows_for(count, current_lang())
}

/// Language-explicit variant of [`logbook_bad_rows`].
pub fn logbook_bad_rows_for(count: usize, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("{count} satır okunamadı"),
        Lang::En => {
            if count == 1 {
                "1 row could not be read".to_string()
            } else {
                format!("{count} rows could not be read")
            }
        }
    }
}

/// Sub-label on the Total mAh stat tile showing how many flights had current data.
pub fn logbook_mah_flight_count(with_mah: usize, total: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{with_mah} / {total} uçuş"),
        Lang::En => format!("{with_mah} / {total} flights"),
    }
}

/// Vehicle system ID label in the Logbook vehicle filter dropdown.
pub fn logbook_sysid_label(sysid: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Araç #{sysid}"),
        Lang::En => format!("Vehicle #{sysid}"),
    }
}

/// Error message when reading `ucus-defteri.csv` fails.
pub fn logbook_read_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Uçuş defteri okunamadı: {err}"),
        Lang::En => format!("Failed to read flight logbook: {err}"),
    }
}

/// Error message when exporting filtered logbook rows to CSV fails.
pub fn logbook_export_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("CSV dışa aktarılamadı: {err}"),
        Lang::En => format!("Failed to export CSV: {err}"),
    }
}

/// Cached SITL version badge text.
pub fn sim_ready_version(ver: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Hazır · {ver}"),
        Lang::En => format!("Ready · {ver}"),
    }
}

/// Unsupported vehicle selector label.
pub fn sim_vehicle_coming_soon(kind: SimVehicleType) -> String {
    let name = sim_vehicle_label(kind);
    match current_lang() {
        Lang::Tr => format!("{name} (yakında)"),
        Lang::En => format!("{name} (soon)"),
    }
}

/// Downloaded MB text when total size is unknown.
pub fn sim_mb_downloaded(mb: f64) -> String {
    match current_lang() {
        Lang::Tr => format!("{mb:.1} MB indirildi"),
        Lang::En => format!("{mb:.1} MB downloaded"),
    }
}

/// Running simulation status line.
pub fn sim_running_detail(
    ver: &str,
    h: u64,
    m: u64,
    s: u64,
    tcp_port: u16,
    udp_port: Option<u16>,
    lan_clients: usize,
) -> String {
    match current_lang() {
        Lang::Tr => {
            let share_info = match udp_port {
                Some(p) => format!(" · UDP:{p} ({lan_clients} istemci)"),
                None => format!(" · TCP:{tcp_port}"),
            };
            format!("Çalışıyor · {ver} · {h:02}:{m:02}:{s:02}{share_info}")
        }
        Lang::En => {
            let share_info = match udp_port {
                Some(p) => {
                    let noun = if lan_clients == 1 {
                        "client"
                    } else {
                        "clients"
                    };
                    format!(" · UDP:{p} ({lan_clients} {noun})")
                }
                None => format!(" · TCP:{tcp_port}"),
            };
            format!("Running · {ver} · {h:02}:{m:02}:{s:02}{share_info}")
        }
    }
}

/// Selected coordinates readout in Simulation map picker modal.
pub fn sim_picked_coords(lat: f64, lon: f64) -> String {
    match current_lang() {
        Lang::Tr => format!("Seçilen: {lat:.6}, {lon:.6}"),
        Lang::En => format!("Selected: {lat:.6}, {lon:.6}"),
    }
}

/// Waiting dependencies detail for a plugin.
pub fn plugin_waiting_deps(deps: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Beklenen bağımlılıklar: {deps}"),
        Lang::En => format!("Waiting for dependencies: {deps}"),
    }
}

/// Missing dependencies detail for a plugin.
pub fn plugin_missing_deps(deps: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Eksik bağımlılıklar: {deps}"),
        Lang::En => format!("Missing dependencies: {deps}"),
    }
}

/// Connected clients group header in Remote Access detail.
pub fn remote_connected_clients(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Bağlı kullanıcılar ({count}/8)"),
        Lang::En => format!("Connected clients ({count}/8)"),
    }
}

/// Connected duration string for a Remote Access client.
pub fn remote_connected_duration(secs: u64) -> String {
    match current_lang() {
        Lang::Tr => {
            if secs < 60 {
                format!("{secs} sn'dir bağlı")
            } else if secs < 3600 {
                format!("{} dk'dır bağlı", secs / 60)
            } else {
                format!("{} sa {} dk'dır bağlı", secs / 3600, (secs / 60) % 60)
            }
        }
        Lang::En => {
            if secs < 60 {
                format!("Connected {secs}s")
            } else if secs < 3600 {
                format!("Connected {}m", secs / 60)
            } else {
                format!("Connected {}h {}m", secs / 3600, (secs / 60) % 60)
            }
        }
    }
}

/// Error message when Remote Access fails to start.
pub fn remote_start_failed(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Uzaktan erişim başlatılamadı: {err}"),
        Lang::En => format!("Failed to start remote access: {err}"),
    }
}

/// Formats Lunar Agent uptime in seconds cleanly.
pub fn agent_uptime(secs: u64) -> String {
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let rem_s = secs % 60;
    match current_lang() {
        Lang::Tr => {
            if hours > 0 {
                format!("{hours} sa {mins} dk")
            } else if mins > 0 {
                format!("{mins} dk {rem_s} sn")
            } else {
                format!("{rem_s} sn")
            }
        }
        Lang::En => {
            if hours > 0 {
                format!("{hours}h {mins}m")
            } else if mins > 0 {
                format!("{mins}m {rem_s}s")
            } else {
                format!("{rem_s} s")
            }
        }
    }
}

/// Formats agent logs panel title with plugin ID.
pub fn agent_logs_title(plugin_id: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Günlük · {plugin_id} (son 200 satır)"),
        Lang::En => format!("Logs · {plugin_id} (last 200 lines)"),
    }
}

/// Formats agent plugin action confirmation toast.
pub fn agent_action_ok(plugin_id: &str, verb: &str) -> String {
    format!("{plugin_id}: {verb}")
}

/// Formats agent plugin enable/disable result toast including affected dependents if any.
pub fn agent_enable_result(plugin_id: &str, enabled: bool, dependents: &[String]) -> String {
    let verb = if enabled {
        t(Key::AgentPluginEnabled)
    } else {
        t(Key::AgentPluginDisabled)
    };
    if dependents.is_empty() {
        format!("{plugin_id}: {verb}")
    } else {
        let joined = dependents.join(", ");
        match current_lang() {
            Lang::Tr => format!("{plugin_id}: {verb} (etkilenenler: {joined})"),
            Lang::En => format!("{plugin_id}: {verb} (affected: {joined})"),
        }
    }
}

/// Formats estimated mission flight time on the Plan page.
pub fn plan_flight_time(time_s: f64) -> String {
    match current_lang() {
        Lang::Tr => {
            if time_s < 60.0 {
                format!("{time_s:.0} sn")
            } else {
                let mins = (time_s / 60.0).floor() as u64;
                let secs = (time_s % 60.0).round() as u64;
                format!("{mins} dk {secs} sn")
            }
        }
        Lang::En => {
            if time_s < 60.0 {
                format!("{time_s:.0} s")
            } else {
                let mins = (time_s / 60.0).floor() as u64;
                let secs = (time_s % 60.0).round() as u64;
                format!("{mins} min {secs} s")
            }
        }
    }
}

/// Error toast when parsing a `.plan` mission file fails.
pub fn plan_file_parse_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Görev dosyası okunamadı: {err}"),
        Lang::En => format!("Failed to parse mission file: {err}"),
    }
}

/// Error toast when opening a file fails on the Plan page.
pub fn plan_file_open_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Dosya açılamadı: {err}"),
        Lang::En => format!("Failed to open file: {err}"),
    }
}

/// Error toast when saving a `.plan` file fails.
pub fn plan_file_save_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Kayıt başarısız: {err}"),
        Lang::En => format!("Failed to save: {err}"),
    }
}

/// Error toast when serializing a mission plan fails.
pub fn plan_build_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Plan oluşturulamadı: {err}"),
        Lang::En => format!("Failed to build plan: {err}"),
    }
}

/// Status text when reading the vehicle's mission fails.
pub fn plan_read_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Araçtaki görev okunamadı: {err}"),
        Lang::En => format!("Failed to read vehicle mission: {err}"),
    }
}

/// Waypoint/rally point count string on the Plan page (`"{count} nokta"` / `"{count} pt(s)"`).
pub fn plan_point_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} nokta"),
        Lang::En => {
            if count == 1 {
                "1 point".to_string()
            } else {
                format!("{count} points")
            }
        }
    }
}

/// Total mission item count badge in Plan summary.
pub fn plan_item_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} öğe"),
        Lang::En => {
            if count == 1 {
                "1 item".to_string()
            } else {
                format!("{count} items")
            }
        }
    }
}

/// Selected waypoint details header in Plan page.
pub fn plan_point_details(seq: u16) -> String {
    match current_lang() {
        Lang::Tr => format!("#{seq} nokta detayları"),
        Lang::En => format!("Waypoint #{seq} details"),
    }
}

/// Defined geofence count label in Plan page.
pub fn plan_fence_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} sınır"),
        Lang::En => {
            if count == 1 {
                "1 boundary".to_string()
            } else {
                format!("{count} boundaries")
            }
        }
    }
}

/// Fence polygon row label in Plan page.
pub fn plan_fence_poly_item(pts: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Çokgen ({pts} köşe)"),
        Lang::En => format!("Polygon ({pts} vertices)"),
    }
}

/// Fence circle row label in Plan page.
pub fn plan_fence_circle_item(radius: f64) -> String {
    match current_lang() {
        Lang::Tr => format!("Çember (R={radius:.0}m)"),
        Lang::En => format!("Circle (R={radius:.0}m)"),
    }
}

/// Survey vertex counter while drawing polygon on the Plan page.
pub fn plan_survey_vertices(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} köşe"),
        Lang::En => {
            if count == 1 {
                "1 vertex".to_string()
            } else {
                format!("{count} vertices")
            }
        }
    }
}

/// Toast when generated survey waypoints are appended to the mission draft.
pub fn plan_survey_added_toast(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Alan tarama göreve eklendi ({count} nokta)"),
        Lang::En => format!("Survey added to mission ({count} waypoints)"),
    }
}

/// Localized error description for `SurveyError`.
pub fn plan_survey_error(err: &lunar_app::survey::SurveyError) -> String {
    use lunar_app::survey::SurveyError;
    match (current_lang(), err) {
        (Lang::Tr, SurveyError::TooFewPoints) => "En az 3 köşe noktası gereklidir.".to_string(),
        (Lang::En, SurveyError::TooFewPoints) => {
            "At least 3 polygon vertices are required.".to_string()
        }
        (Lang::Tr, SurveyError::InvalidCoordinates) => "Geçersiz koordinatlar.".to_string(),
        (Lang::En, SurveyError::InvalidCoordinates) => "Invalid coordinates.".to_string(),
        (Lang::Tr, SurveyError::DegeneratePolygon) => {
            "Alan çok küçük veya tekrarlayan köşeler var.".to_string()
        }
        (Lang::En, SurveyError::DegeneratePolygon) => {
            "Polygon area is zero or has duplicate vertices.".to_string()
        }
        (Lang::Tr, SurveyError::SelfIntersectingPolygon) => {
            "Poligon kenarları kendiyle kesişiyor.".to_string()
        }
        (Lang::En, SurveyError::SelfIntersectingPolygon) => {
            "Polygon edges are self-intersecting.".to_string()
        }
        (Lang::Tr, SurveyError::InvalidAltitude) => "İrtifa 0'dan büyük olmalıdır.".to_string(),
        (Lang::En, SurveyError::InvalidAltitude) => "Altitude must be greater than 0.".to_string(),
        (Lang::Tr, SurveyError::InvalidSpacing) => "Hat aralığı 0'dan büyük olmalıdır.".to_string(),
        (Lang::En, SurveyError::InvalidSpacing) => {
            "Line spacing must be greater than 0.".to_string()
        }
        (Lang::Tr, SurveyError::InvalidOverlap) => {
            "Bindirme oranı %0 ile %95 arasında olmalıdır.".to_string()
        }
        (Lang::En, SurveyError::InvalidOverlap) => {
            "Overlap must be between 0% and 95%.".to_string()
        }
        (Lang::Tr, SurveyError::InvalidCamera) => "Geçersiz kamera parametreleri.".to_string(),
        (Lang::En, SurveyError::InvalidCamera) => "Invalid camera specification.".to_string(),
        (Lang::Tr, SurveyError::InvalidTriggerDistance) => {
            "Tetikleme mesafesi 0'dan büyük olmalıdır.".to_string()
        }
        (Lang::En, SurveyError::InvalidTriggerDistance) => {
            "Trigger distance must be greater than 0.".to_string()
        }
        (Lang::Tr, SurveyError::InvalidSpeed) => "Uçuş hızı 0'dan büyük olmalıdır.".to_string(),
        (Lang::En, SurveyError::InvalidSpeed) => "Speed must be greater than 0.".to_string(),
        (Lang::Tr, SurveyError::InvalidOvershoot) => "Taşma mesafesi negatif olamaz.".to_string(),
        (Lang::En, SurveyError::InvalidOvershoot) => "Overshoot cannot be negative.".to_string(),
        (Lang::Tr, SurveyError::InvalidAngle) => "Geçersiz hat yönü açısı.".to_string(),
        (Lang::En, SurveyError::InvalidAngle) => "Invalid line angle.".to_string(),
        (Lang::Tr, SurveyError::TooManyWaypoints { count, max }) => {
            format!("Çok fazla nokta üretildi ({count}, sınır {max}). Hat aralığını artırın.")
        }
        (Lang::En, SurveyError::TooManyWaypoints { count, max }) => {
            format!("Too many waypoints generated ({count}, limit {max}). Increase line spacing.")
        }
        (Lang::Tr, SurveyError::NoLinesGenerated) => {
            "Bu alan için tarama hattı üretilemedi.".to_string()
        }
        (Lang::En, SurveyError::NoLinesGenerated) => {
            "No survey lines could be generated for this polygon.".to_string()
        }
    }
}

/// Failsafe summary banner text on the Parameters page.
pub fn params_failsafe_summary(danger: usize, warn: usize, total: usize) -> String {
    match current_lang() {
        Lang::Tr => match (danger, warn) {
            (d, w) if d > 0 && w > 0 => format!("Failsafe: {d} kritik, {w} dikkat"),
            (d, 0) if d > 0 => format!("Failsafe: {d} kritik"),
            (0, w) if w > 0 => format!("Failsafe: {w} dikkat"),
            _ => format!("Failsafe: {total} bildirim"),
        },
        Lang::En => match (danger, warn) {
            (d, w) if d > 0 && w > 0 => format!("Failsafe: {d} critical, {w} caution"),
            (d, 0) if d > 0 => format!("Failsafe: {d} critical"),
            (0, w) if w > 0 => format!("Failsafe: {w} caution"),
            _ => format!("Failsafe: {total} notices"),
        },
    }
}

/// Toast when `.param` file values are loaded as drafts.
pub fn params_loaded_drafts_toast(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} parametre taslak olarak yüklendi"),
        Lang::En => {
            if count == 1 {
                "1 parameter loaded as draft".to_string()
            } else {
                format!("{count} parameters loaded as drafts")
            }
        }
    }
}

/// Toast when parsing a `.param` file fails.
pub fn params_parse_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Ayrıştırma hatası: {err}"),
        Lang::En => format!("Parse error: {err}"),
    }
}

/// Toast when parameters are exported to a `.param` file.
pub fn params_saved_toast(path: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Parametreler kaydedildi: {path}"),
        Lang::En => format!("Parameters saved: {path}"),
    }
}

/// Toast when saving a `.param` file fails.
pub fn params_save_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Kaydetme hatası: {err}"),
        Lang::En => format!("Save error: {err}"),
    }
}

/// Title for the `.param` diff comparison modal.
pub fn params_compare_title(path: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Karşılaştırma: {path}"),
        Lang::En => format!("Compare: {path}"),
    }
}

/// Pending changes count label in the bottom bar on the Parameters page.
pub fn params_dirty_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} değişiklik yazılmadı"),
        Lang::En => {
            if count == 1 {
                "1 pending change".to_string()
            } else {
                format!("{count} pending changes")
            }
        }
    }
}

/// Progress bar text while downloading parameters from the vehicle.
pub fn params_pulling_progress(received: u16, total: u16) -> String {
    match current_lang() {
        Lang::Tr => format!("Parametreler indiriliyor… {received} / {total}"),
        Lang::En => format!("Downloading parameters… {received} / {total}"),
    }
}

/// Small status label shown on the Parameters page when downloaded via MAVFTP.
pub fn params_downloaded_via_ftp(secs: f32) -> String {
    match current_lang() {
        Lang::Tr => format!("FTP ile indirildi ({secs:.1} s)"),
        Lang::En => format!("Downloaded via FTP ({secs:.1} s)"),
    }
}

/// Label for an enum parameter value not present in metadata options.
pub fn params_unknown_enum(val: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{val} (listede yok)"),
        Lang::En => format!("{val} (not listed)"),
    }
}

/// Hover tooltip when parameter write verification fails with value mismatch.
pub fn params_write_mismatch_tip(req: &str, actual: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Değer uyuşmadı! İstenen: {req}, Araçtaki: {actual}"),
        Lang::En => format!("Value mismatch! Requested: {req}, Vehicle: {actual}"),
    }
}

/// Header text inside the review pending parameter changes modal.
pub fn params_review_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Araca yazılmayı bekleyen {count} parametre değişikliği:"),
        Lang::En => {
            if count == 1 {
                "1 parameter change waiting to be written to the vehicle:".to_string()
            } else {
                format!("{count} parameter changes waiting to be written to the vehicle:")
            }
        }
    }
}

/// Summary count in the `.param` diff comparison modal.
pub fn params_diff_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Toplam {count} farklı parametre bulundu"),
        Lang::En => {
            if count == 1 {
                "1 differing parameter found".to_string()
            } else {
                format!("{count} differing parameters found")
            }
        }
    }
}

/// Apply button label in the `.param` diff comparison modal.
pub fn params_diff_apply_btn(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Seçilenleri uygula ({count})"),
        Lang::En => format!("Apply selected ({count})"),
    }
}

/// Pending change counter in the PID tuning bottom bar.
pub fn tuning_changes_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} değişiklik"),
        Lang::En => {
            if count == 1 {
                "1 change".to_string()
            } else {
                format!("{count} changes")
            }
        }
    }
}

/// Vehicle current value label in muted text on tuning rows.
pub fn tuning_vehicle_value(val: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Araç: {val}"),
        Lang::En => format!("Vehicle: {val}"),
    }
}

/// Parameter count badge in the tuning backup list modal.
pub fn tuning_backup_param_count(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{count} parametre"),
        Lang::En => {
            if count == 1 {
                "1 parameter".to_string()
            } else {
                format!("{count} parameters")
            }
        }
    }
}

/// Summary toast when some tuning parameter writes failed.
pub fn tuning_write_partial_err(ok: usize, failed: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("{ok} yazıldı, {failed} hata"),
        Lang::En => format!("{ok} written, {failed} failed"),
    }
}

/// Error message when pre-write tuning backup saving fails.
pub fn tuning_backup_save_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Ayar yedeği kaydedilemedi: {err}"),
        Lang::En => format!("Failed to save tuning backup: {err}"),
    }
}

/// Error message when loading a tuning backup file fails.
pub fn tuning_backup_load_err(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Yedek okunamadı: {err}"),
        Lang::En => format!("Failed to read backup: {err}"),
    }
}

/// Localized title for a `SetupStep`.
pub fn setup_step_title(step: SetupStep) -> &'static str {
    match step {
        SetupStep::Firmware => t(Key::SetupStepTitleFirmware),
        SetupStep::Frame => t(Key::SetupStepTitleFrame),
        SetupStep::Accel => t(Key::SetupStepTitleAccel),
        SetupStep::Level => t(Key::SetupStepTitleLevel),
        SetupStep::Compass => t(Key::SetupStepTitleCompass),
        SetupStep::Rc => t(Key::SetupStepTitleRc),
        SetupStep::FlightModes => t(Key::SetupStepTitleFlightModes),
        SetupStep::Battery => t(Key::SetupStepTitleBattery),
        SetupStep::ServoOutputs => t(Key::SetupStepTitleServoOutputs),
        SetupStep::Failsafe => t(Key::SetupStepTitleFailsafe),
        SetupStep::MotorTest => t(Key::SetupStepTitleMotorTest),
        SetupStep::Esc => t(Key::SetupStepTitleEsc),
    }
}

/// Localized description for a `SetupStep`.
pub fn setup_step_desc(step: SetupStep) -> &'static str {
    match step {
        SetupStep::Firmware => t(Key::SetupStepDescFirmware),
        SetupStep::Frame => t(Key::SetupStepDescFrame),
        SetupStep::Accel => t(Key::SetupStepDescAccel),
        SetupStep::Level => t(Key::SetupStepDescLevel),
        SetupStep::Compass => t(Key::SetupStepDescCompass),
        SetupStep::Rc => t(Key::SetupStepDescRc),
        SetupStep::FlightModes => t(Key::SetupStepDescFlightModes),
        SetupStep::Battery => t(Key::SetupStepDescBattery),
        SetupStep::ServoOutputs => t(Key::SetupStepDescServoOutputs),
        SetupStep::Failsafe => t(Key::SetupStepDescFailsafe),
        SetupStep::MotorTest => t(Key::SetupStepDescMotorTest),
        SetupStep::Esc => t(Key::SetupStepDescEsc),
    }
}

/// Localized label for a `FlashStage`.
pub fn flash_stage_label(stage: FlashStage) -> &'static str {
    match stage {
        FlashStage::Detecting => t(Key::SetupFlashDetecting),
        FlashStage::Erasing => t(Key::SetupFlashErasing),
        FlashStage::Programming => t(Key::SetupFlashProgramming),
        FlashStage::Verifying => t(Key::SetupFlashVerifying),
        FlashStage::Rebooting => t(Key::SetupFlashRebooting),
        FlashStage::Done => t(Key::SetupFlashDone),
        FlashStage::Failed => t(Key::SetupFlashFailed),
    }
}

/// Step counter text in Setup wizard bottom navigation bar.
pub fn setup_step_counter(step: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Adım {step} / 12"),
        Lang::En => format!("Step {step} / 12"),
    }
}

/// Localized label for a servo output channel (`Çıkış 1` / `Out 1`).
pub fn setup_servo_channel_label(channel: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Çıkış {channel}"),
        Lang::En => format!("Out {channel}"),
    }
}

/// Localized label for a relay channel (`Röle 1` / `Relay 1`).
pub fn setup_servo_relay_title(number: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Röle {number}"),
        Lang::En => format!("Relay {number}"),
    }
}

/// Localized validation error text for a specific servo output channel.
pub fn setup_servo_validation_notice(channel: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Çıkış {channel}: {}", t(Key::SetupServoValidationOrder)),
        Lang::En => format!("Output {channel}: {}", t(Key::SetupServoValidationOrder)),
    }
}

/// Quiet summary notice in Setup Frame step.
pub fn setup_frame_notice(class_name: &str, type_name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "Seçili düzen: {class_name} {type_name}. Motor yönlerini pervane takmadan önce kontrol edin."
        ),
        Lang::En => format!(
            "Selected layout: {class_name} {type_name}. Verify motor directions before mounting propellers."
        ),
    }
}

/// Confirm position button label in Setup Accel step.
pub fn setup_accel_confirm_pos(pos: u32) -> String {
    match current_lang() {
        Lang::Tr => format!("Pozisyonu onayla (#{pos})"),
        Lang::En => format!("Confirm position (#{pos})"),
    }
}

/// Per-compass progress row label in Setup Compass step.
pub fn setup_compass_id(id: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Pusula #{id}:"),
        Lang::En => format!("Compass #{id}:"),
    }
}

/// Final interference summary label in CompassMot result.
pub fn setup_compassmot_final_interference(pct: u16) -> String {
    match current_lang() {
        Lang::Tr => format!("Son etkileşim: %{pct}"),
        Lang::En => format!("Final interference: {pct}%"),
    }
}

/// Active flight mode slot readout in Setup Flight Modes step.
pub fn setup_fm_active_slot(slot_str: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Aktif yuva: {slot_str}"),
        Lang::En => format!("Active slot: {slot_str}"),
    }
}

/// Flight mode slot row label in Setup Flight Modes step.
pub fn setup_fm_slot_label(slot: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Yuva {slot}:"),
        Lang::En => format!("Slot {slot}:"),
    }
}

/// Failsafe issues warning banner text in Setup Failsafe step.
pub fn setup_fs_warnings_banner(lines: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Failsafe uyarıları:\n{lines}"),
        Lang::En => format!("Failsafe warnings:\n{lines}"),
    }
}

/// Motor testing active status text in Setup Motor Test step.
pub fn setup_motor_testing(motor: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Motor {motor} test ediliyor..."),
        Lang::En => format!("Testing motor {motor}..."),
    }
}

/// Motor test completed status text in Setup Motor Test step.
pub fn setup_motor_completed(motor: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Motor {motor} testi başarıyla tamamlandı."),
        Lang::En => format!("Motor {motor} test completed successfully."),
    }
}

/// Motor test failed status text in Setup Motor Test step.
pub fn setup_motor_failed(motor: u8, reason: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Motor {motor} testi başarısız: {reason}"),
        Lang::En => format!("Motor {motor} test failed: {reason}"),
    }
}

/// Motor test start button and dialog title in Setup Motor Test step.
pub fn setup_motor_start_btn(motor: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Motor {motor} testini başlat"),
        Lang::En => format!("Start motor {motor} test"),
    }
}

/// Motor test confirmation description in Setup Motor Test step.
pub fn setup_motor_confirm_desc(motor: u8, throttle: f32, dur: f32) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "Motor {motor} %{throttle:.0} gazla {dur:.1} saniye boyunca dönecektir. Araçtan uzak durun."
        ),
        Lang::En => format!(
            "Motor {motor} will spin at {throttle:.0}% throttle for {dur:.1} seconds. Stand clear of the vehicle."
        ),
    }
}

/// Failsafe diagram throttle threshold summary in illustrations.
#[allow(dead_code)]
pub fn setup_ill_fs_summary_thr(thr: i32) -> String {
    match current_lang() {
        Lang::Tr => format!("Gaz eşiği: {thr} µs"),
        Lang::En => format!("Throttle threshold: {thr} µs"),
    }
}

/// Failsafe diagram summary with geofence enabled in illustrations.
#[allow(dead_code)]
pub fn setup_ill_fs_summary_fence(thr: i32, alt_max: i32) -> String {
    match current_lang() {
        Lang::Tr => format!("Gaz eşiği <= {thr}  |  Maks {alt_max} m"),
        Lang::En => format!("Throttle <= {thr}  |  Max {alt_max} m"),
    }
}

/// Firmware board illustration flashing percentage caption.
pub fn setup_ill_flashing_pct(pct: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Yazılıyor %{pct}"),
        Lang::En => format!("Flashing {pct}%"),
    }
}

/// Flight modes diagram channel header in illustrations.
pub fn setup_ill_ch_switch_range(ch: i32) -> String {
    match current_lang() {
        Lang::Tr => format!("CH{ch} anahtar aralığı"),
        Lang::En => format!("CH{ch} switch range"),
    }
}

/// Flight modes diagram active mode caption in illustrations.
pub fn setup_ill_active_mode(name: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Aktif mod: {name}"),
        Lang::En => format!("Active mode: {name}"),
    }
}

/// Offline map tile count and estimated size summary.
pub fn settings_map_offline_estimate(tiles: u64, size_str: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{tiles} karo · tahmini ~{size_str} (~20 KB/karo)"),
        Lang::En => format!("{tiles} tiles · estimated ~{size_str} (~20 KB/tile)"),
    }
}

/// Offline map download progress readout.
pub fn settings_map_offline_progress(done: u64, total: u64, failed: u64) -> String {
    match current_lang() {
        Lang::Tr => {
            if failed > 0 {
                format!("{done} / {total} karo ({failed} hatalı)")
            } else {
                format!("{done} / {total} karo")
            }
        }
        Lang::En => {
            if failed > 0 {
                format!("{done} / {total} tiles ({failed} failed)")
            } else {
                format!("{done} / {total} tiles")
            }
        }
    }
}

/// Offline map download completion summary without errors.
pub fn settings_map_offline_done_ok(downloaded: u64, skipped: u64) -> String {
    match current_lang() {
        Lang::Tr => format!("İndirme tamamlandı: {downloaded} yeni, {skipped} mevcut"),
        Lang::En => format!("Download complete: {downloaded} new, {skipped} existing"),
    }
}

/// Offline map download completion summary when cancelled or with failures.
pub fn settings_map_offline_done_warn(
    downloaded: u64,
    skipped: u64,
    failed: u64,
    cancelled: bool,
) -> String {
    match current_lang() {
        Lang::Tr => {
            if cancelled {
                format!("İptal edildi: {downloaded} indirildi, {skipped} mevcut, {failed} hatalı")
            } else {
                format!("Tamamlandı: {downloaded} indirildi, {skipped} mevcut, {failed} hatalı")
            }
        }
        Lang::En => {
            if cancelled {
                format!("Cancelled: {downloaded} downloaded, {skipped} existing, {failed} failed")
            } else {
                format!("Finished: {downloaded} downloaded, {skipped} existing, {failed} failed")
            }
        }
    }
}

/// Traffic badge label on the Fly map top-right overlay.
pub fn fly_traffic_badge(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Trafik {count}"),
        Lang::En => format!("Traffic {count}"),
    }
}

/// Header for the Fly traffic list popup.
pub fn fly_traffic_list_header(count: usize) -> String {
    format!("{} ({count})", t(Key::FlyTrafficTitle))
}

/// Formats an RTK byte rate (`B/s` or `KB/s`).
pub fn format_rtk_rate(bytes_per_s: f32) -> String {
    let bps = if bytes_per_s.is_finite() && bytes_per_s >= 0.0 {
        bytes_per_s
    } else {
        0.0
    };
    if bps >= 1024.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else {
        format!("{bps:.0} B/s")
    }
}

/// Tooltip for the top bar RTK badge while injecting.
pub fn rtk_top_bar_tooltip(
    state_text: &str,
    rate_text: &str,
    fix_text: &str,
    err: Option<&str>,
) -> String {
    match current_lang() {
        Lang::Tr => match err {
            Some(e) => format!("RTK: {state_text} ({e})\nHız: {rate_text}\nAraç GPS: {fix_text}"),
            None => format!("RTK: {state_text}\nHız: {rate_text}\nAraç GPS: {fix_text}"),
        },
        Lang::En => match err {
            Some(e) => {
                format!("RTK: {state_text} ({e})\nRate: {rate_text}\nVehicle GPS: {fix_text}")
            }
            None => format!("RTK: {state_text}\nRate: {rate_text}\nVehicle GPS: {fix_text}"),
        },
    }
}

/// Progress banner text for an active MAVFTP upload or download.
pub fn files_transfer_progress(is_upload: bool, path: &str, pct: Option<f32>) -> String {
    let pct_str = pct.map(|p| format!(" %{p:.0}")).unwrap_or_default();
    match (current_lang(), is_upload) {
        (Lang::Tr, true) => format!("Yükleniyor: {path}{pct_str}"),
        (Lang::Tr, false) => format!("İndiriliyor: {path}{pct_str}"),
        (Lang::En, true) => format!("Uploading: {path}{pct_str}"),
        (Lang::En, false) => format!("Downloading: {path}{pct_str}"),
    }
}

/// Delete confirmation modal body naming the selected remote file or folder.
pub fn files_delete_confirm_desc(remote_path: &str, is_dir: bool) -> String {
    match (current_lang(), is_dir) {
        (Lang::Tr, true) => format!(
            "'{remote_path}' klasörü kalıcı olarak silinecek (boş olmalıdır). Devam edilsin mi?"
        ),
        (Lang::Tr, false) => {
            format!("'{remote_path}' dosyası araçtan kalıcı olarak silinecek. Devam edilsin mi?")
        }
        (Lang::En, true) => {
            format!("Folder '{remote_path}' will be permanently removed (must be empty). Continue?")
        }
        (Lang::En, false) => {
            format!("File '{remote_path}' will be permanently deleted from the vehicle. Continue?")
        }
    }
}

/// Target path summary inside the Lua script upload confirm modal.
pub fn files_script_target_desc(filename: &str, remote_path: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Dosya: {filename}\nHedef: {remote_path}"),
        Lang::En => format!("File: {filename}\nDestination: {remote_path}"),
    }
}

/// Current SCR_ENABLE parameter readout inside the Lua script upload confirm modal.
pub fn files_scr_enable_status(val: Option<f64>) -> String {
    match (current_lang(), val) {
        (Lang::Tr, Some(v)) => format!("Mevcut SCR_ENABLE değeri: {v:.0}"),
        (Lang::Tr, None) => "Mevcut SCR_ENABLE değeri: Veri yok".to_string(),
        (Lang::En, Some(v)) => format!("Current SCR_ENABLE value: {v:.0}"),
        (Lang::En, None) => "Current SCR_ENABLE value: No data".to_string(),
    }
}

/// Toast/status message after an FTP download finishes.
pub fn files_download_complete(remote_path: &str, bytes: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("İndirildi: {remote_path} ({bytes} bayt)"),
        Lang::En => format!("Downloaded: {remote_path} ({bytes} bytes)"),
    }
}

/// Status text after an FTP upload completes, including CRC32 values if available.
pub fn files_upload_status(
    remote_path: &str,
    bytes: usize,
    local_crc: u32,
    remote_crc: Option<u32>,
) -> String {
    match (current_lang(), remote_crc) {
        (Lang::Tr, Some(rc)) => {
            format!("{remote_path} ({bytes} bayt) — CRC32: 0x{local_crc:08X} / 0x{rc:08X}")
        }
        (Lang::Tr, None) => format!("{remote_path} ({bytes} bayt) — CRC32: 0x{local_crc:08X}"),
        (Lang::En, Some(rc)) => {
            format!("{remote_path} ({bytes} bytes) — CRC32: 0x{local_crc:08X} / 0x{rc:08X}")
        }
        (Lang::En, None) => format!("{remote_path} ({bytes} bytes) — CRC32: 0x{local_crc:08X}"),
    }
}

/// Top bar banner & modal title for a newer release (`vX.Y.Z`).
pub fn update_banner_title(version: &str) -> String {
    let ver = version.strip_prefix('v').unwrap_or(version);
    match current_lang() {
        Lang::Tr => format!("Yeni sürüm v{ver}"),
        Lang::En => format!("New version v{ver}"),
    }
}

/// Current version label shown in Settings → General → Updates.
pub fn settings_update_current_version(version: &str) -> String {
    let ver = version.strip_prefix('v').unwrap_or(version);
    match current_lang() {
        Lang::Tr => format!("Mevcut sürüm: v{ver}"),
        Lang::En => format!("Current version: v{ver}"),
    }
}

/// Status text when the app is on the latest release.
pub fn settings_update_up_to_date(version: &str) -> String {
    let ver = version.strip_prefix('v').unwrap_or(version);
    match current_lang() {
        Lang::Tr => format!("Güncelsiniz (v{ver})"),
        Lang::En => format!("Up to date (v{ver})"),
    }
}

/// Status text when a newer release was found.
pub fn settings_update_available(version: &str) -> String {
    let ver = version.strip_prefix('v').unwrap_or(version);
    match current_lang() {
        Lang::Tr => format!("Yeni sürüm bulundu: v{ver}"),
        Lang::En => format!("New version found: v{ver}"),
    }
}

/// Status text when a manual update check failed.
pub fn settings_update_error(err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Denetlenemedi: {err}"),
        Lang::En => format!("Check failed: {err}"),
    }
}

/// Toast shown when switching the active vehicle.
pub fn active_vehicle_toast(sysid: u8) -> String {
    match current_lang() {
        Lang::Tr => format!("Aktif araç: #{sysid}"),
        Lang::En => format!("Active vehicle: #{sysid}"),
    }
}

/// Confirmation dialog title prefixed with active vehicle id when > 1 vehicle is present.
pub fn vehicle_dialog_title(sysid: u8, title: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Araç #{sysid} — {title}"),
        Lang::En => format!("Vehicle #{sysid} — {title}"),
    }
}

/// Row summary for one vehicle in the top-bar vehicle switcher menu.
pub fn vehicle_menu_row(sysid: u8, mode: &str, battery: Option<i8>, armed: bool) -> String {
    let bat = match battery {
        Some(pct) => match current_lang() {
            Lang::Tr => format!("%{pct}"),
            Lang::En => format!("{pct}%"),
        },
        None => "—".to_string(),
    };
    let arm_str = if armed { "ARM" } else { "DISARM" };
    format!("#{sysid} · {mode} · {bat} · {arm_str}")
}

/// Hover tooltip on a non-active vehicle icon on the map.
pub fn vehicle_map_tooltip(sysid: u8, mode: &str, battery: Option<i8>, armed: bool) -> String {
    let summary = vehicle_menu_row(sysid, mode, battery, armed);
    match current_lang() {
        Lang::Tr => format!("{summary}\nAktif araç yapmak için tıklayın"),
        Lang::En => format!("{summary}\nClick to select active vehicle"),
    }
}

/// Top bar sharing badge text (`Paylaşım N` / `Sharing N`).
pub fn share_top_bar_badge(count: usize) -> String {
    match current_lang() {
        Lang::Tr => format!("Paylaşım {count}"),
        Lang::En => format!("Sharing {count}"),
    }
}

/// Hover tooltip for the top bar sharing badge.
pub fn share_top_bar_tooltip(port: u16, is_full_control: bool, count: usize) -> String {
    let mode = if is_full_control {
        t(Key::ShareModeFullControl)
    } else {
        t(Key::ShareModeReadOnly)
    };
    match current_lang() {
        Lang::Tr => format!("MAVLink paylaşımı ({mode}) · 0.0.0.0:{port}\nCanlı istemci: {count}"),
        Lang::En => format!("MAVLink sharing ({mode}) · 0.0.0.0:{port}\nLive clients: {count}"),
    }
}

/// Elapsed seconds label for a connected sharing peer's last seen timestamp.
pub fn share_last_seen_ago(secs: u64) -> String {
    match current_lang() {
        Lang::Tr => format!("{secs} sn önce"),
        Lang::En => format!("{secs} s ago"),
    }
}

/// Localized airspace zone kind label.
pub fn wx_zone_kind_label(kind: lunar_app::airspace::ZoneKind) -> &'static str {
    wx_zone_kind_label_for(kind, current_lang())
}

/// Message shown when no airspace zones match the current position.
pub fn wx_no_zones_here(date_str: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("Bu konumda bilinen bölge yok (veri: openAIP, {date_str})"),
        Lang::En => format!("No known zones at this position (data: openAIP, {date_str})"),
    }
}

/// Formats a single weather assessment reason in the selected display units.
pub fn wx_reason_text(
    reason: &lunar_app::wx::Reason,
    wind_unit: lunar_app::settings::WindUnit,
    temp_unit: lunar_app::settings::TempUnit,
    wind_alt_used_m: Option<u16>,
) -> String {
    use lunar_app::wx::{FlightLevel, WxField};

    let band = wind_alt_used_m
        .map(|m| format!(" ({m} m)"))
        .unwrap_or_default();
    let field_name = match (current_lang(), reason.field) {
        (Lang::Tr, WxField::Wind) => format!("Rüzgâr{band}"),
        (Lang::Tr, WxField::Gust) => "Hamle".to_string(),
        (Lang::Tr, WxField::PrecipProb) => "Yağış".to_string(),
        (Lang::Tr, WxField::Temp) => "Sıcaklık".to_string(),
        (Lang::Tr, WxField::Visibility) => "Görüş".to_string(),
        (Lang::Tr, WxField::Kp) => "Kp".to_string(),
        (Lang::Tr, WxField::Sats) => "Uydu".to_string(),
        (Lang::En, WxField::Wind) => format!("Wind{band}"),
        (Lang::En, WxField::Gust) => "Gust".to_string(),
        (Lang::En, WxField::PrecipProb) => "Rain".to_string(),
        (Lang::En, WxField::Temp) => "Temperature".to_string(),
        (Lang::En, WxField::Visibility) => "Visibility".to_string(),
        (Lang::En, WxField::Kp) => "Kp".to_string(),
        (Lang::En, WxField::Sats) => "Satellites".to_string(),
    };

    let Some(val) = reason.value else {
        return match current_lang() {
            Lang::Tr => format!("{field_name}: veri yok"),
            Lang::En => format!("{field_name}: no data"),
        };
    };

    let (val_str, lim_str) = match reason.field {
        WxField::Wind | WxField::Gust => {
            let (vs, u) = wind_unit.format(val);
            let (ls, _) = wind_unit.format(reason.limit);
            (format!("{vs} {u}"), format!("{ls} {u}"))
        }
        WxField::Temp => {
            let (vs, u) = temp_unit.format(val);
            let (ls, _) = temp_unit.format(reason.limit);
            (format!("{vs} {u}"), format!("{ls} {u}"))
        }
        WxField::PrecipProb => (format!("{val:.0}%"), format!("{:.0}%", reason.limit)),
        WxField::Visibility => (format!("{val:.0} m"), format!("{:.0} m", reason.limit)),
        WxField::Kp => (format!("{val:.1}"), format!("{:.1}", reason.limit)),
        WxField::Sats => (format!("{val:.0}"), format!("{:.0}", reason.limit)),
    };

    let cmp = match reason.level {
        FlightLevel::NoGo => match reason.field {
            WxField::Visibility | WxField::Sats => "<",
            WxField::Temp
                if reason
                    .limit_min
                    .is_some_and(|mn| (reason.limit - mn).abs() < 1e-3) =>
            {
                "<"
            }
            _ => ">",
        },
        _ => match current_lang() {
            Lang::Tr => "sınıra yakın:",
            Lang::En => "near limit:",
        },
    };
    format!("{field_name} {val_str} {cmp} {lim_str}")
}

/// Weather source footer string with optional fetch time.
pub fn wx_footer_weather(
    source: Option<lunar_app::wx::WxSource>,
    fetched_time: Option<&str>,
) -> String {
    let base = match (current_lang(), source) {
        (Lang::Tr, Some(lunar_app::wx::WxSource::OpenMeteo)) => "Hava: Open-Meteo.com (CC BY 4.0)",
        (Lang::Tr, Some(lunar_app::wx::WxSource::MetNorway)) => "Hava: MET Norway (CC BY 4.0)",
        (Lang::Tr, None) => "Hava: Open-Meteo.com / MET Norway (CC BY 4.0)",
        (Lang::En, Some(lunar_app::wx::WxSource::OpenMeteo)) => {
            "Weather: Open-Meteo.com (CC BY 4.0)"
        }
        (Lang::En, Some(lunar_app::wx::WxSource::MetNorway)) => "Weather: MET Norway (CC BY 4.0)",
        (Lang::En, None) => "Weather: Open-Meteo.com / MET Norway (CC BY 4.0)",
    };
    match fetched_time {
        Some(t) => format!("{base} · {t}"),
        None => base.to_string(),
    }
}

/// Note showing which wind altitude band is used for assessment.
pub fn wx_wind_band_note(alt_m: u16) -> String {
    match current_lang() {
        Lang::Tr => format!("Seçilen rüzgâr bandı: {alt_m} m"),
        Lang::En => format!("Wind band used: {alt_m} m"),
    }
}

/// Fly weather chip tooltip text.
pub fn wx_fly_chip_tooltip(verdict_label: &str, reasons: &[String]) -> String {
    let mut out = match current_lang() {
        Lang::Tr => format!("Uçuş koşulları: {verdict_label}"),
        Lang::En => format!("Flight conditions: {verdict_label}"),
    };
    for r in reasons.iter().take(4) {
        out.push('\n');
        out.push_str(r);
    }
    out.push('\n');
    out.push_str(match current_lang() {
        Lang::Tr => "Hava sayfasını açmak için tıklayın",
        Lang::En => "Click to open Weather page",
    });
    out
}

/// Plan page mission airspace warning grouped by zone, listing affected waypoints and legs.
pub fn plan_airspace_zone_warn_for(
    zone_name: &str,
    kind_label: &str,
    limits: &str,
    wp_seqs: &[u16],
    legs: &[(u16, u16)],
    lang: Lang,
) -> String {
    let mut parts = Vec::with_capacity(2);
    if !wp_seqs.is_empty() {
        let wp_str = match lang {
            Lang::Tr => {
                if wp_seqs.len() == 1 {
                    format!("{}. nokta", wp_seqs[0])
                } else {
                    let nums: Vec<String> = wp_seqs.iter().map(|s| format!("{s}.")).collect();
                    format!("{} nokta", nums.join(", "))
                }
            }
            Lang::En => {
                let nums: Vec<String> = wp_seqs.iter().map(u16::to_string).collect();
                format!("WP {}", nums.join(", "))
            }
        };
        parts.push(wp_str);
    }
    if !legs.is_empty() {
        let leg_str = match lang {
            Lang::Tr => {
                let segs: Vec<String> = legs.iter().map(|(a, b)| format!("{a}–{b}")).collect();
                format!("{} bacağı", segs.join(", "))
            }
            Lang::En => {
                let segs: Vec<String> = legs.iter().map(|(a, b)| format!("{a}–{b}")).collect();
                if legs.len() == 1 {
                    format!("leg {}", segs[0])
                } else {
                    format!("legs {}", segs.join(", "))
                }
            }
        };
        parts.push(leg_str);
    }
    if parts.is_empty() {
        format!("{zone_name} ({kind_label}, {limits})")
    } else {
        format!("{zone_name} ({kind_label}, {limits}): {}", parts.join(", "))
    }
}

/// Toggle label for expanding extra airspace warnings on the Plan page.
pub fn plan_airspace_more(extra: usize) -> String {
    plan_airspace_more_for(extra, current_lang())
}

/// Language-explicit variant of [`plan_airspace_more`].
pub fn plan_airspace_more_for(extra: usize, lang: Lang) -> String {
    match lang {
        Lang::Tr => format!("+{extra} daha"),
        Lang::En => format!("+{extra} more"),
    }
}

/// Formats a TOML syntax error with optional 1-based line and column for the plugin settings editor.
pub fn plugin_settings_toml_error(
    line: Option<usize>,
    column: Option<usize>,
    message: &str,
) -> String {
    match (current_lang(), line, column) {
        (Lang::Tr, Some(l), Some(c)) => {
            format!("TOML sözdizimi hatası (satır {l}, sütun {c}): {message}")
        }
        (Lang::En, Some(l), Some(c)) => {
            format!("TOML syntax error (line {l}, column {c}): {message}")
        }
        (Lang::Tr, _, _) => format!("TOML sözdizimi hatası: {message}"),
        (Lang::En, _, _) => format!("TOML syntax error: {message}"),
    }
}

/// Formats a file read error for the plugin settings editor.
pub fn plugin_settings_read_error(filename: &str, err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{filename} okunamadı: {err}"),
        Lang::En => format!("Could not read {filename}: {err}"),
    }
}

/// Formats a file write error for the plugin settings editor.
pub fn plugin_settings_write_error(filename: &str, err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("{filename} kaydedilemedi: {err}"),
        Lang::En => format!("Could not save {filename}: {err}"),
    }
}

/// Localized airspace zone kind label for a specific language.
pub fn wx_zone_kind_label_for(kind: lunar_app::airspace::ZoneKind, lang: Lang) -> &'static str {
    use lunar_app::airspace::ZoneKind;
    match (lang, kind) {
        (Lang::Tr, ZoneKind::Prohibited) => "Yasaklı",
        (Lang::Tr, ZoneKind::Restricted) => "Kısıtlı",
        (Lang::Tr, ZoneKind::Danger) => "Tehlikeli",
        (Lang::Tr, ZoneKind::Warning) => "Uyarı",
        (Lang::Tr, ZoneKind::Alert) => "Alarm",
        (Lang::Tr, ZoneKind::Protected) => "Korunan",
        (Lang::Tr, ZoneKind::Tfr) => "Geçici kısıtlı",
        (Lang::Tr, ZoneKind::LowOverflightRestriction) => "Alçak uçuş kısıtlı",
        (Lang::Tr, ZoneKind::GlidingSector) => "Planör",
        (Lang::Tr, ZoneKind::AerialSporting) => "Hava sporu",
        (Lang::Tr, ZoneKind::Other(_)) => "Diğer",
        (_, other) => other.short_label(),
    }
}

/// Localized description of a single GNSS anomaly reason.
pub fn gnss_reason_text(reason: &lunar_core::security::GnssReason) -> String {
    lunar_app::alerts::format_gnss_reason(reason, current_lang() == Lang::En)
}

/// Formats the `MAVn · SERIALx` label for a telemetry channel row.
pub fn signing_ports_channel_label(channel: u8, serial: Option<u8>) -> String {
    match serial {
        Some(s) => format!("MAV{channel} · SERIAL{s}"),
        None => match current_lang() {
            Lang::Tr => format!("MAV{channel} · SERIAL?"),
            Lang::En => format!("MAV{channel} · SERIAL?"),
        },
    }
}

/// Formats the `İmzasız kabul: ...` label for a row.
pub fn signing_ports_accepts_label(accepts: Option<bool>) -> String {
    let value = match accepts {
        Some(true) => t(Key::SigningPortsAcceptsUnsignedYes),
        Some(false) => t(Key::SigningPortsAcceptsUnsignedNo),
        None => t(Key::SigningPortsAcceptsUnsignedUnknown),
    };
    match current_lang() {
        Lang::Tr => format!("İmzasız kabul: {value}"),
        Lang::En => format!("Accept unsigned: {value}"),
    }
}

/// Formats the confirmation dialog consequence for clearing bit 0 of `MAVn_OPTIONS`.
pub fn signing_ports_confirm_desc(param_name: &str, old_val: u32, new_val: u32) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "{param_name} bit 0 (imzasız MAVLink2 kabulü) kapatılacak ({old_val} → {new_val}, diğer bitler korunur). \
             Değişikliğin geçerli olması için araç yeniden başlatılmalıdır. \
             Bu porttaki imzasız cihazlar (ör. eski bir GCS veya OSD) çalışmayı durdurur."
        ),
        Lang::En => format!(
            "{param_name} bit 0 (accept unsigned MAVLink2) will be cleared ({old_val} → {new_val}, other bits preserved). \
             A vehicle reboot is required for the change to take effect. \
             Unsigned devices on this port (e.g. an old GCS or OSD) will stop working."
        ),
    }
}

/// Formats the GCS system ID single value or range line.
pub fn signing_ports_gcs_id_line(range: Option<(u32, u32)>) -> String {
    match range {
        Some((lo, hi)) if lo == hi => match current_lang() {
            Lang::Tr => format!("GCS sistem ID: {lo}"),
            Lang::En => format!("GCS system ID: {lo}"),
        },
        Some((lo, hi)) => match current_lang() {
            Lang::Tr => format!("GCS sistem ID aralığı: {lo}–{hi}"),
            Lang::En => format!("GCS system ID range: {lo}–{hi}"),
        },
        None => t(Key::SigningPortsSysidUnknown).to_string(),
    }
}

/// Formats the `MAV_OPTIONS` bit 0 read-only status line.
pub fn signing_ports_only_gcs_line(only: Option<bool>) -> String {
    let val = match only {
        Some(true) => t(Key::SigningPortsOnlyGcsOn),
        Some(false) => t(Key::SigningPortsOnlyGcsOff),
        None => t(Key::SigningPortsOnlyGcsUnknown),
    };
    match current_lang() {
        Lang::Tr => format!("Sadece bu ID'lerden MAVLink kabul: {val}"),
        Lang::En => format!("Accept MAVLink only from these IDs: {val}"),
    }
}

/// Formats the danger lockout warning when our sysid is outside the allowed GCS range.
pub fn signing_ports_lockout_warning(our_sysid: u8) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "Bu GCS (ID {our_sysid}) aralık dışında; MAV_OPTIONS açıkken araç bu istasyonu dinlemez."
        ),
        Lang::En => format!(
            "This GCS (ID {our_sysid}) is outside the range; with MAV_OPTIONS enabled the vehicle will ignore this station."
        ),
    }
}

/// Formats the success message shown ONLY after a verified `PARAM_VALUE` echo.
pub fn signing_ports_write_ok(channel: u8, echoed_value: u32) -> String {
    match current_lang() {
        Lang::Tr => format!(
            "MAV{channel}_OPTIONS = {echoed_value} araç tarafından doğrulandı (PARAM_VALUE). Geçerli olması için aracı yeniden başlatın."
        ),
        Lang::En => format!(
            "MAV{channel}_OPTIONS = {echoed_value} verified by vehicle (PARAM_VALUE). Reboot the vehicle to apply."
        ),
    }
}

/// Formats the error message when clearing bit 0 fails or times out.
pub fn signing_ports_write_err(channel: u8, err: &str) -> String {
    match current_lang() {
        Lang::Tr => format!("MAV{channel}_OPTIONS yazılamadı: {err}"),
        Lang::En => format!("Failed to write MAV{channel}_OPTIONS: {err}"),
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

    #[test]
    fn test_plan_airspace_zone_warn_format() {
        assert_eq!(
            plan_airspace_zone_warn_for(
                "LT-D20 ANKARA / MÜRTED",
                "Tehlikeli",
                "GND–12000 ft",
                &[3],
                &[(2, 3)],
                Lang::Tr,
            ),
            "LT-D20 ANKARA / MÜRTED (Tehlikeli, GND–12000 ft): 3. nokta, 2–3 bacağı"
        );
        assert_eq!(plan_airspace_more_for(3, Lang::Tr), "+3 daha");

        assert_eq!(
            plan_airspace_zone_warn_for(
                "LT-D20 ANKARA / MÜRTED",
                "Danger",
                "GND–12000 ft",
                &[3],
                &[(2, 3)],
                Lang::En,
            ),
            "LT-D20 ANKARA / MÜRTED (Danger, GND–12000 ft): WP 3, leg 2–3"
        );
        assert_eq!(plan_airspace_more_for(3, Lang::En), "+3 more");
    }
}
