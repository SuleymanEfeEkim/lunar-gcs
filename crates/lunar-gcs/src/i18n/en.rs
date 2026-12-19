//! English translations.

use super::Key;

pub fn text(key: Key) -> &'static str {
    match key {
        // Common
        Key::Close => "Close",
        Key::Cancel => "Cancel",
        Key::ConfirmCancel => "Cancel",
        Key::Save => "Save",
        Key::Delete => "Delete",
        Key::Edit => "Edit",
        Key::Confirm => "Confirm",
        Key::NoData => "No data",

        // Top bar & App shell
        Key::SignOut => "Sign out",
        Key::MessagesAndAlerts => "Messages & Security Alerts",
        Key::AlarmSoundsOnTooltip => "Alarm sounds on — click to mute",
        Key::AlarmSoundsMutedTooltip => {
            "Alarm sounds MUTED (this session). Click to unmute; they come back when the app restarts."
        }
        Key::SwitchToLightTheme => "Switch to light theme",
        Key::SwitchToDarkTheme => "Switch to dark theme",
        Key::FlyLayoutTitle => "Fly Screen Layout",
        Key::LayoutDefault => "Default",
        Key::LayoutTestFlight => "Test flight",
        Key::WindowRestore => "Restore down",
        Key::WindowMaximize => "Maximize",
        Key::WindowMinimize => "Minimize",
        Key::CloseGuardTitle => "Vehicle is armed",
        Key::CloseGuardConsequence => {
            "Closing the ground station will cut telemetry and command links. Close anyway?"
        }
        Key::Disconnected => "Disconnected",
        Key::RebootNowBtn => "Reboot",
        Key::RebootDisarmFirst => "Disarm first",
        Key::RebootConfirmTitle => "Reboot autopilot",
        Key::RebootConfirmDesc => {
            "The autopilot will reboot. The vehicle link will briefly drop while changes take effect."
        }

        // Connection badge
        Key::ConnSignedText => "Connected · signed",
        Key::ConnSignedHint => "MAVLink2 signed connection",
        Key::ConnUnsignedText => "Connected · unsigned",
        Key::ConnUnsignedHint => {
            "Unsigned connection: another GCS could send commands to the vehicle. Settings, Signing Keys."
        }
        Key::ConnLostText => "Connection lost",
        Key::ConnLostHint => "No heartbeat from vehicle",
        Key::ConnConnectingText => "Connecting…",
        Key::ConnConnectingHint => "Opening connection",
        Key::ConnWaitingText => "Waiting for vehicle…",
        Key::ConnWaitingHint => "Link open, no heartbeat from vehicle",
        Key::ConnIdleHint => "Vehicle not connected",

        // KPI strip & popups
        Key::GpsNoFix => "No fix",
        Key::KpiFlightMode => "Flight Mode",
        Key::KpiModeHint => "Flight mode",
        Key::KpiArmedText => "Armed",
        Key::KpiArmedHint => "Flight mode · Motors armed: propellers may spin",
        Key::KpiDisarmedText => "Disarmed",
        Key::KpiDisarmedHint => "Flight mode · Arm status: disarmed",
        Key::KpiBattery => "Battery",
        Key::KpiBatteryHint => "Battery status",
        Key::KpiGpsHint => "GPS position",
        Key::KpiEkfNormal => "Normal",
        Key::KpiEkfAboveThreshold => "Above threshold",
        Key::KpiEkfHint => "EKF variance",
        Key::KpiLinkLost => "Lost",
        Key::KpiLinkConnLost => "Connection lost",
        Key::KpiLinkConnecting => "Connecting",
        Key::KpiLinkWaiting => "Waiting",
        Key::KpiLinkHint => "Telemetry link quality (100 - packet loss %)",
        Key::KpiAltSpeed => "Alt · Speed",
        Key::KpiAltSpeedHint => "Relative altitude and groundspeed",
        Key::PopupNormal => "Normal",
        Key::PopupBattLow => "Low — plan return",
        Key::PopupBattCrit => "Critical — land immediately or RTL",
        Key::PopupBattVoltage => "Voltage",
        Key::PopupBattCurrent => "Current",
        Key::PopupBattRemaining => "Remaining",
        Key::PopupBattWarnThreshold => "Warning threshold",
        Key::PopupBattWarnThresholdVal => "10.5 V (fallback: 30%)",
        Key::PopupBattCritThreshold => "Critical threshold",
        Key::PopupBattCritThresholdVal => "10.0 V (fallback: 15%)",
        Key::PopupGpsGood => "Good — position reliable",
        Key::PopupGpsWarn => "Weak — fly with caution",
        Key::PopupPosUnreliable => "Unreliable — do not fly in position modes",
        Key::PopupGpsFixStatus => "Fix status",
        Key::PopupGpsSatellites => "Satellites",
        Key::PopupGpsCriteria => "Good: 3D fix, at least 8 satellites, HDOP at most 1.4",
        Key::PopupEkfGood => "Normal — position estimate healthy",
        Key::PopupEkfWarn => "Warning — estimate degrading",
        Key::PopupEkfTitle => "EKF (Position Estimate)",
        Key::PopupEkfWorstVariance => "Worst variance",
        Key::PopupEkfCriteria => "Above 0.5 warning, above 0.8 critical.",
        Key::PopupLinkGood => "Good",
        Key::PopupLinkWarn => "Weak — packet loss detected, watch range",
        Key::PopupLinkCrit => "Critical — link dropping or lost",
        Key::PopupLinkTitle => "Telemetry Link",
        Key::PopupLinkPacketLoss => "Packet loss",
        Key::PopupLinkRxPackets => "Received packets",
        Key::PopupLinkTxPackets => "Sent packets",
        Key::PopupLinkLostPackets => "Lost packets",
        Key::PopupLinkDataRate => "Data rate",
        Key::PopupLinkNoStats => "No link statistics",

        // Connection bar
        Key::ConnDisconnect => "Disconnect",
        Key::ConnDisconnectTooltip => "Terminate vehicle connection",
        Key::ConnDisconnectDialogTitle => "Disconnect?",
        Key::ConnDisconnectArmedConsequence => {
            "Vehicle is ARMED! Disconnecting stops telemetry and command transmission; GCS failsafe (FS_GCS_ENABLE) may trigger on the vehicle."
        }
        Key::ConnDisconnectDisarmedConsequence => {
            "Telemetry stream will stop and commands cannot be sent to the vehicle."
        }
        Key::ConnAutoConnection => "Auto connection",
        Key::ConnProfileFallback => "Profile",
        Key::ConnConnect => "Connect",
        Key::ConnSigningDisabled => "MAVLink Signing: Disabled",
        Key::ConnAuto => "Auto",
        Key::ConnUdpListen => "UDP Listen",
        Key::ConnUdpSend => "UDP Send",
        Key::ConnTcpClient => "TCP Client",
        Key::ConnUnknownProfile => "Unknown Profile",
        Key::ConnSerialPorts => "Serial Ports",
        Key::ConnNoPortsFound => "No ports found",
        Key::ConnNetworkLinks => "Network Links",
        Key::ConnUdpListenOption => "UDP Listen (0.0.0.0:14550)",
        Key::ConnUdpSendOption => "UDP Send (192.168.4.1:14550)",
        Key::ConnTcpClientOption => "TCP Client (127.0.0.1:5760)",
        Key::ConnSavedProfiles => "Saved Profiles",
        Key::ConnSelectPortTooltip => "Select connection port",
        Key::ConnPortAutopilot => "Autopilot",
        Key::ConnPortRadio => "Radio",
        Key::ConnPortSerial => "Serial",
        Key::ConnErrNoPort => "No suitable serial port or autopilot found to connect",
        Key::ConnErrProfileNotFound => "Selected connection profile not found",
        Key::ConnErrEmptyAddress => "Address field cannot be empty",
        Key::ConnErrInvalidHostPort => "Invalid host:port format (example: 0.0.0.0:14550)",
        Key::ConnErrInvalidPortRange => "Port must be a valid number between 1 and 65535",
        Key::ConnErrPortZero => "Port number cannot be 0",

        // Confirm dialog
        Key::ActionDisconnect => "Disconnect",
        Key::ActionResetLayout => "Reset to default",
        Key::ActionDisablePlugin => "Disable",
        Key::ActionLand => "Land",
        Key::ActionPause => "Pause",
        Key::PropellerWarning => "Make sure no one is near the propellers",
        Key::TargetAltitudeLabel => "Target altitude (1 – 120 m)",
        Key::TargetAltitudeUnitHint => "meters (1 – 120 m)",
        Key::ArmBlockersHeader => "Arm blockers:",
        Key::ArmBlockersFooter => "Action blocked due to safety blockers.",
        Key::VehicleRejectedHeader => "Vehicle rejected (Pre-arm checks):",
        Key::SlideBlocked => "Blocked",
        Key::SlideToConfirm => "Slide to confirm",
        Key::SlideKeyboardHint => "Keyboard: hold Enter or Space for 1.5 s",

        // Messages drawer
        Key::MessagesClearAll => "Clear All",
        Key::MessagesDismissAlert => "Dismiss this alert",
        Key::MessagesFilterAll => "All",
        Key::MessagesFilterCrit => "Critical",
        Key::MessagesFilterWarn => "Warning",
        Key::MessagesFilterInfo => "Info",
        Key::MessagesEmpty => "No events or messages yet.",
        Key::MessagesEmptyFiltered => "No messages match the current filter.",
        Key::MessagesSearchHint => "Search… (e.g. PreArm)",
        Key::MessagesResume => "Resume",
        Key::MessagesFreeze => "Freeze",
        Key::MessagesResumeTooltip => "Resume stream",
        Key::MessagesFreezeTooltip => "Freeze list (prevent scrolling while reading)",
        Key::MessagesCopied => "Copied",
        Key::MessagesCopy => "Copy",
        Key::MessagesCopyTooltip => "Copy visible rows to clipboard",
        Key::MessagesSaveTooltip => "Save visible rows as .txt",
        Key::MessagesFileFilterText => "Text",
        Key::MessagesDefaultFilename => "lunaruav-events.txt",
        Key::MessagesFileSaved => "File saved successfully",
        Key::MessagesSourceVehicle => "Vehicle",
        Key::MessagesLevelDebug => "Debug",

        // Mode menu
        Key::ModeMenuTitle => "Flight mode",
        Key::ModeMenuPrimary => "Common modes",
        Key::ModeMenuOther => "Other modes",
        Key::ModeHintGuided => "Flies via GCS commands (Go here, takeoff)",
        Key::ModeHintLoiter => "Holds position and altitude via GPS",
        Key::ModeHintPoshold => "Flies with sticks, holds when released",
        Key::ModeHintAltHold => "Holds altitude, does not hold position",
        Key::ModeHintAuto => "Flies the uploaded mission",
        Key::ModeHintRtl => "Returns to home and lands",
        Key::ModeHintSmartRtl => "Returns home along the flown path",
        Key::ModeHintLand => "Lands at the current position",
        Key::ModeHintBrake => "Stops immediately and holds position",
        Key::ModeHintStabilize => "Manual flight, self-leveling only",
        Key::ModeHintAcro => "Manual acro flight (experienced pilot)",
        Key::ModeHintCircle => "Orbits around a point",
        Key::ModeHintDrift => "Plane-like coordinated manual flight",
        Key::ModeHintSport => "Rate-controlled manual flight",
        Key::ModeHintFlip => "Performs a flip (dangerous)",
        Key::ModeHintAutotune => "Automatic PID tuning flight",
        Key::ModeHintThrow => "Throw-to-launch takeoff",
        Key::ModeHintGuidedNogps => "GCS control without GPS",
        Key::ModeHintFlowhold => "Holds position with optical flow",
        Key::ModeHintFollow => "Follows another vehicle",
        Key::ModeHintZigzag => "Zigzag survey",
        Key::ModeHintSystemid => "System identification (test)",
        Key::ModeHintAutorotate => "Helicopter autorotation",
        Key::ModeHintAutoRtl => "Return to launch at end of mission",
        Key::ModeHintTurtle => "Flips an inverted vehicle upright",

        // Login screen
        Key::LoginHidePassword => "Hide password",
        Key::LoginShowPassword => "Show password",
        Key::LoginBrandSubtitle => "Ground control station",
        Key::LoginCreateAdminTitle => "Initial admin account",
        Key::LoginSignInTitle => "Sign in",
        Key::LoginCreateAdminSubtitle => {
            "User authentication is enabled, but no account exists yet. This account can add other users and send all commands."
        }
        Key::LoginSignInSubtitle => "Your username and password registered on this station.",
        Key::LoginUsername => "Username",
        Key::LoginPassword => "Password",
        Key::LoginPasswordConfirm => "Confirm password",
        Key::LoginCheckUsername => "Username 3–32 chars: letters, digits, . _ -",
        Key::LoginCheckPassword => "Password at least 8 characters",
        Key::LoginCheckMatch => "Passwords match",
        Key::LoginCreateAndSignIn => "Create account and sign in",
        Key::LoginSignInButton => "Sign in",
        Key::LoginForgotPassword => {
            "If you forgot your password, contact your station administrator."
        }
        Key::LoginPasswordsMismatch => "Passwords do not match",

        // Roles
        Key::RoleAdmin => "Admin",
        Key::RoleModerator => "Moderator",
        Key::RoleViewer => "Viewer",

        // Settings
        Key::SettingsTitle => "Settings",
        Key::SettingsTabChangePassword => "Change password",
        Key::SettingsTabAbout => "About",
        Key::SettingsTabGeneral => "General",
        Key::SettingsTabProfiles => "Connection profiles",
        Key::SettingsTabKeys => "Signing keys",
        Key::SettingsTabMap => "Map",
        Key::SettingsTabVideo => "Video",
        Key::SettingsTabJoystick => "Joystick",
        Key::SettingsTabRtk => "RTK",
        Key::SettingsTabShare => "Sharing",
        Key::SettingsTabUsers => "Users",
        Key::SettingsGeneralTitle => "General settings",
        Key::SettingsGeneralSubtitle => {
            "Interface theme, measurement units, and audio alert preferences"
        }
        Key::SettingsGroupAppearance => "Appearance",
        Key::SettingsThemeLabel => "Theme",
        Key::SettingsThemeDesc => "Dark in control room, light under sunlight",
        Key::SettingsThemeLight => "Light",
        Key::SettingsThemeDark => "Dark",
        Key::SettingsLangLabel => "Dil / Language",
        Key::SettingsLangDesc => "Interface language changes immediately",
        Key::SettingsPanelOpacityLabel => "Panel opacity",
        Key::SettingsPanelOpacityDesc => {
            "Opacity of panels floating over the Fly screen map (40–100%)"
        }
        Key::SettingsReduceMotionLabel => "Reduce motion",
        Key::SettingsReduceMotionDesc => "Disables page and theme transition animations",
        Key::SettingsGroupUnits => "Units",
        Key::SettingsAltUnitLabel => "Altitude unit",
        Key::SettingsAltUnitDesc => "Height unit used in the instrument panel and mission plan",
        Key::SettingsAltUnitMeters => "Meters (m)",
        Key::SettingsAltUnitFeet => "Feet (ft)",
        Key::SettingsSpeedUnitLabel => "Speed unit",
        Key::SettingsSpeedUnitDesc => "Display unit for groundspeed and climb rate",
        Key::SettingsGroupAudio => "Audio alerts",
        Key::SettingsVolumeLabel => "Alert volume",
        Key::SettingsVolumeDesc => "Volume for critical and caution alerts",
        Key::SettingsVolumeTest => "Test",
        Key::SettingsPluginAlertToastsLabel => "Show plugin alerts on screen",
        Key::SettingsPluginAlertToastsDesc => {
            "Displays plugin notifications as on-screen toast alerts"
        }
        Key::SettingsPluginAlertVoiceLabel => "Speak plugin alerts (warning and error)",
        Key::SettingsPluginAlertVoiceDesc => {
            "Speaks warning and error plugin notifications via text-to-speech"
        }
        Key::SettingsGroupRecording => "Telemetry recording",
        Key::SettingsTlogLabel => "Record telemetry (.tlog)",
        Key::SettingsTlogDesc => "Saved to ~/.lunaruav/tlogs on every connection",
        Key::SettingsProfilesSubtitle => {
            "Save frequently used serial ports and network addresses for quick connection"
        }
        Key::SettingsProfilesAddBtn => "Add new profile",
        Key::SettingsProfilesNewDefault => "New Profile",
        Key::SettingsProfilesEditTitle => "Edit profile",
        Key::SettingsProfilesCreateTitle => "Create new profile",
        Key::SettingsProfilesNameLabel => "Profile name:",
        Key::SettingsProfilesKindLabel => "Connection type:",
        Key::SettingsProfilesKindUdp => "UDP listen",
        Key::SettingsProfilesKindUdpOut => "UDP send",
        Key::SettingsProfilesKindTcp => "TCP client",
        Key::SettingsProfilesKindSerial => "Serial port",
        Key::SettingsProfilesPortLabel => "Port name:",
        Key::SettingsProfilesAddrLabel => "Network address:",
        Key::SettingsProfilesBaudLabel => "Baud rate:",
        Key::SettingsProfilesSavedGroup => "Saved profiles",
        Key::SettingsProfilesEmpty => {
            "No saved profiles. Use the button above to add a new profile."
        }
        Key::SettingsProfilesDeleteDesc => "This connection profile will be deleted.",
        Key::SettingsKeysSubtitle => "Manage secret keys for MAVLink 2 packet signing",
        Key::SettingsKeysAddBtn => "Create new key",
        Key::SettingsKeysSecurityNotice => {
            "Security policy: Keys are listed by their SHA-256 fingerprint. Secret key material is never displayed in the UI or written to logs."
        }
        Key::SettingsKeysCreateTitle => "Create new signing key",
        Key::SettingsKeysNameLabel => "Key name:",
        Key::SettingsKeysNameHint => "e.g. uav-pilot-1",
        Key::SettingsKeysPassphraseLabel => "Passphrase (optional):",
        Key::SettingsKeysPassphraseHint => "Generated randomly if left blank",
        Key::SettingsKeysCreateSave => "Create and save",
        Key::SettingsKeysEmptyNameErr => "Key name cannot be empty",
        Key::SettingsKeysSavedGroup => "Saved keys",
        Key::SettingsKeysEmpty => {
            "No saved signing keys. Use the button above to create a new key."
        }
        Key::SettingsKeysDeleteDesc => {
            "This key will be permanently deleted. The vehicle may reject packets signed with this key."
        }
        Key::SettingsMapTitle => "Map settings",
        Key::SettingsMapSubtitle => "Default map layer, vehicle tracking, and offline tile cache",
        Key::SettingsMapGroupDisplay => "Display and tracking",
        Key::SettingsMapDefaultLayerLabel => "Default map layer",
        Key::SettingsMapDefaultLayerDesc => {
            "Esri World Imagery satellite, OpenStreetMap street, or OpenTopoMap terrain"
        }
        Key::SettingsMapLayerSatellite => "Satellite",
        Key::SettingsMapLayerStreet => "Street",
        Key::SettingsMapLayerTerrain => "Terrain",
        Key::SettingsMapAutoFollowLabel => "Auto-follow vehicle",
        Key::SettingsMapAutoFollowDesc => "Keeps the map centered on the vehicle during flight",
        Key::SettingsMapShowTrafficLabel => "Show ADS-B traffic",
        Key::SettingsMapShowTrafficDesc => {
            "Displays nearby aircraft and proximity warnings on the map"
        }
        Key::SettingsMapGroupCache => "Offline cache",
        Key::SettingsMapTileCacheLabel => "Tile cache",
        Key::SettingsMapTileCacheDesc => "Offline map tiles stored on disk",
        Key::SettingsMapClearCache => "Clear cache",
        Key::SettingsMapCacheCleared => "Cache cleared",
        Key::SettingsMapGroupOffline => "Offline map",
        Key::SettingsMapOfflinePolicyNotice => {
            "Only the satellite (Esri) layer can be downloaded. The street (OpenStreetMap) layer stays online-only per tile usage policy."
        }
        Key::SettingsMapOfflineAreaLabel => "Visible area",
        Key::SettingsMapOfflineAreaNoBounds => {
            "Fly map area not recorded yet — open the Fly page first to frame the area to download."
        }
        Key::SettingsMapOfflineZoomRangeLabel => "Zoom range",
        Key::SettingsMapOfflineZoomRangeDesc => "Zoom levels to download (hard cap Z17)",
        Key::SettingsMapOfflineZoomMin => "Min",
        Key::SettingsMapOfflineZoomMax => "Max",
        Key::SettingsMapOfflineDownloadBtn => "Download visible area",
        Key::SettingsMapOfflineTooManyTiles => {
            "Maximum 20,000 tiles per job. Zoom out the range or pick a smaller area."
        }
        Key::SettingsMapOfflineRuntimeUnavailable => "Background download runtime is unavailable.",
        Key::SettingsMapOfflineStoredLabel => "Downloaded map size",
        Key::SettingsMapOfflineStoredDesc => {
            "Satellite tiles stored on disk (~/.lunaruav/offline_tiles/esri)"
        }
        Key::SettingsMapOfflineDeleteBtn => "Delete offline map",
        Key::SettingsMapOfflineDeleteTitle => "Delete offline map?",
        Key::SettingsMapOfflineDeleteDesc => {
            "All downloaded offline satellite tiles will be permanently deleted from disk."
        }
        Key::SettingsMapOfflineDeletedBadge => "Offline map deleted",
        Key::SettingsVideoSubtitle => "Camera video stream settings and live link status",
        Key::SettingsVideoGroupStream => "Stream settings",
        Key::SettingsVideoEnableLabel => "Show camera feed",
        Key::SettingsVideoEnableDesc => "Enables live video stream on the Fly screen",
        Key::SettingsVideoUrlLabel => "Video URL",
        Key::SettingsVideoUrlDesc => {
            "UDP (udp://0.0.0.0:5600) or RTSP (rtsp://192.168.144.25:8554/main.264)"
        }
        Key::SettingsVideoStatusLabel => "Stream status",
        Key::SettingsVideoStatusDesc => "Live resolution and frame rate of the active video stream",
        Key::SettingsVideoOff => "Off",
        Key::SettingsVideoWaiting => "Waiting for video…",
        Key::SettingsVideoStalled => "Video stalled",
        Key::SettingsAboutSubtitle => {
            "LunarUAV Ground Control Station version and license information"
        }
        Key::SettingsAboutGroupApp => "Application",
        Key::SettingsAboutAppDesc => {
            "Modern, secure, and lightweight ground control station for ArduPilot unmanned vehicles"
        }
        Key::SettingsAboutGroupComponents => "Components and licenses",
        Key::SettingsAboutRustStd => "Rust Standard Library",
        Key::SettingsAboutWalkers => "walkers (Map Engine)",
        Key::SettingsAboutEguiPlot => "egui_plot (Chart Plotting)",
        Key::SettingsAboutMavlink => "mavlink-rust (MAVLink Communication)",
        Key::SettingsAboutPhosphor => "Phosphor Icons (Icon Set)",
        Key::SettingsAboutMitLicense => "MIT License",
        Key::SettingsAboutGroupMapSources => "Map sources and attributions",
        Key::SettingsAboutOsmAttr => "(c) OpenStreetMap contributors (ODbL license)",
        Key::SettingsAboutEsriAttr => {
            "Esri, Maxar, Earthstar Geographics, and the GIS User Community"
        }
        Key::SettingsAboutOpenTopoAttr => "(c) OpenTopoMap (CC-BY-SA license)",
        Key::SettingsUsersSubtitle => "User accounts, permissions, and sign-in settings",
        Key::SettingsUsersAddBtn => "Add user",
        Key::SettingsUsersGroupSecurity => "Sign-in security",
        Key::SettingsUsersRequireAuthLabel => "Require user login",
        Key::SettingsUsersRequireAuthDesc => {
            "Requires authentication at startup and for remote access"
        }
        Key::SettingsUsersAddFormTitle => "Add new user",
        Key::SettingsUsersUsernameLabel => "Username:",
        Key::SettingsUsersRoleLabel => "Role:",
        Key::SettingsUsersPasswordLabel => "Password:",
        Key::SettingsUsersPasswordConfirmLabel => "Confirm password:",
        Key::SettingsUsersRegisteredGroup => "Registered users",
        Key::SettingsUsersEmpty => "No registered users.",
        Key::SettingsUsersDeleteDesc => "This action cannot be undone.",
        Key::SettingsUsersResetPassword => "Reset password",
        Key::SettingsUsersNewPasswordLabel => "New password:",
        Key::SettingsUsersRepeatLabel => "Confirm:",
        Key::SettingsUsersUpdatePassword => "Update password",
        Key::SettingsChangePwSubtitle => "Set a new password for your account",
        Key::SettingsChangePwFallbackUser => "User",
        Key::SettingsChangePwNewLabel => "New password",
        Key::SettingsChangePwNewDesc => "Enter a strong password",
        Key::SettingsChangePwConfirmLabel => "Confirm new password",
        Key::SettingsChangePwConfirmDesc => "Re-enter the password to verify",
        Key::SettingsChangePwSuccess => "Password updated successfully.",

        // RTK
        Key::RtkSubtitle => "RTCM3 corrections via NTRIP caster or local serial base station",
        Key::RtkSourceLabel => "Correction source",
        Key::RtkSourceDesc => "Select where RTCM3 corrections are received from",
        Key::RtkSourceNtrip => "NTRIP client",
        Key::RtkSourceSerial => "Serial base station",
        Key::RtkNtripGroup => "NTRIP connection",
        Key::RtkHostLabel => "Caster host",
        Key::RtkHostDesc => "NTRIP caster hostname or IP address (e.g. rtk2go.com)",
        Key::RtkPortLabel => "Port",
        Key::RtkPortDesc => "Default NTRIP port is 2101",
        Key::RtkMountpointLabel => "Mountpoint",
        Key::RtkMountpointDesc => "Correction stream mountpoint",
        Key::RtkMountpointListBtn => "Mountpoint list",
        Key::RtkMountpointFetching => "Fetching...",
        Key::RtkMountpointEmpty => "No mountpoints found on caster.",
        Key::RtkUsernameLabel => "Username",
        Key::RtkPasswordLabel => "Password",
        Key::RtkRememberPasswordLabel => "Remember password",
        Key::RtkSendGgaLabel => "Send my position (GGA)",
        Key::RtkSendGgaDesc => "Sends vehicle position to VRS casters every 10 s",
        Key::RtkSerialGroup => "Serial base station",
        Key::RtkSerialPortLabel => "Serial port",
        Key::RtkSerialPortDesc => "Port connected to u-blox F9P/M8P base station",
        Key::RtkSerialPortSelect => "Select port",
        Key::RtkSerialBaudLabel => "Baud rate",
        Key::RtkSerialBaudDesc => "Base station serial baud rate",
        Key::RtkStartBtn => "Start",
        Key::RtkStopBtn => "Stop",
        Key::RtkDisabledNoVehicle => "Connect to a vehicle first",
        Key::RtkDisabledNoPermission => "Flight control permission required",
        Key::RtkStatusCardTitle => "Live RTK status",
        Key::RtkStateLabel => "State",
        Key::RtkStateStopped => "Stopped",
        Key::RtkStateConnecting => "Connecting",
        Key::RtkStateStreaming => "Streaming",
        Key::RtkStateError => "Error",
        Key::RtkDataRateLabel => "Data rate",
        Key::RtkTotalBytesLabel => "Total data",
        Key::RtkDroppedLabel => "Dropped (>720 B)",
        Key::RtkRtcmTypesLabel => "RTCM message types",
        Key::RtkVehicleFixLabel => "Vehicle GPS fix",
        Key::RtkFixNoRtk => "No RTK",
        Key::RtkFixFloat => "RTK Float",
        Key::RtkFixFixed => "RTK Fixed",

        // Navigation
        Key::NavFly => "Fly",
        Key::NavFlyHint => "Fly screen and map",
        Key::NavPlan => "Plan",
        Key::NavPlanHint => "Mission and route planning",
        Key::NavSetup => "Setup",
        Key::NavSetupHint => "Vehicle calibration and hardware setup",
        Key::NavParams => "Params",
        Key::NavParamsHint => "Vehicle parameters",
        Key::NavAnalysis => "Analysis",
        Key::NavAnalysisHint => "MAVLink message inspector and plots",
        Key::NavSimulation => "Simulation",
        Key::NavSimulationHint => "Built-in ArduPilot SITL simulation",
        Key::NavPlugins => "Plugins",
        Key::NavPluginsHint => "Installed plugins",
        Key::NavSettingsHint => "Application settings",

        // Map view
        Key::MapZoomOut => "Zoom out",
        Key::MapZoomIn => "Zoom in",
        Key::MapCenter => "Center",
        Key::MapCenterTooltip => "Center map on vehicle",
        Key::MapNoVehiclePos => "No vehicle position",

        // ADS-B traffic
        Key::TrafficCallsign => "Callsign",
        Key::TrafficIcao => "ICAO",
        Key::TrafficAltitude => "Altitude",
        Key::TrafficSpeed => "Speed",
        Key::TrafficDistance => "Distance",
        Key::TrafficSquawk => "Squawk",
        Key::TrafficThreatWarn => "Proximity warning",
        Key::TrafficThreatDanger => "Proximity danger",
        Key::FlyTrafficTitle => "Air traffic",
        Key::FlyTrafficCloseTooltip => "Close traffic list",
        Key::FlyTrafficCenterTooltip => "Center map on target",

        // Fly page & widgets
        Key::FlyModeFallback => "Mode",
        Key::FlyConnectFirst => "Connect to vehicle first",
        Key::FlySendingCommand => "Sending command…",
        Key::FlyNotArmed => "Vehicle is not armed",
        Key::FlyVehicleTitle => "Vehicle",
        Key::FlyExpand => "Expand",
        Key::FlyCollapse => "Collapse",
        Key::FlyStatusLabel => "Status",
        Key::FlyPositionLabel => "Position",
        Key::FlyArm => "Arm",
        Key::FlyDisarm => "Disarm",
        Key::FlyTakeoff => "Takeoff",
        Key::FlyMission => "Mission",
        Key::FlySelectModeTooltip => "Select flight mode",
        Key::FlyToolsArmBtn => "ARM",
        Key::FlyToolsArmHint => "Arm / Disarm",
        Key::FlyToolsTakeoffHint => "Takeoff",
        Key::FlyToolsLandHint => "Land",
        Key::FlyToolsRtlHint => "RTL (Return to launch)",
        Key::FlyToolsMissionHint => "Start mission",
        Key::FlyToolsPauseHint => "Pause (Brake)",
        Key::FlyToolsModeHint => "Change flight mode",
        Key::FlyToolsN2Tooltip => "Commands in next stage (N2)",
        Key::FlyArmedLayoutSaved => "Vehicle armed; layout saved",
        Key::FlyStartMissionTitle => "Start Mission",
        Key::FlyArmVehicleTitle => "Arm Vehicle",
        Key::FlyArmVehicleConsequence => {
            "Motors will start spinning and the vehicle will be ready to fly."
        }
        Key::FlyLayoutSaved => "Layout saved",
        Key::FlyDisarmAirTitle => "Disarm in Flight",
        Key::FlyDisarmAirConsequence => {
            "CAUTION: Motors will stop while the vehicle is airborne! The vehicle may crash."
        }
        Key::FlyDisarmConsequence => "Motors will stop.",
        Key::FlyTakeoffTitle => "Takeoff",
        Key::FlyTakeoffConsequence => {
            "Vehicle will climb to target altitude and hold in Loiter/Guided mode."
        }
        Key::FlyLandConsequence => "Vehicle will land at its current position.",
        Key::FlyRtlTitle => "RTL (Return to Launch)",
        Key::FlyRtlConsequence => "Vehicle will return to the Home position and land.",
        Key::FlyMissionCheckCmd => "Mission Check",
        Key::FlyCheckingMissionToast => "Checking mission on vehicle…",
        Key::FlyPermissionDenied => "You do not have permission for this action",
        Key::FlyNoVehicleConnected => "No vehicle connected",
        Key::FlyPauseTitle => "Pause Vehicle (BRAKE)",
        Key::FlyPauseConsequence => "Vehicle will stop in place and hold position (BRAKE mode).",
        Key::FlyModeCmd => "Mode",
        Key::FlyGotoRequiresGuided => {
            "For Go here, the vehicle must be in GUIDED mode and airborne (Takeoff: GUIDED -> Arm -> Takeoff)."
        }
        Key::FlyGotoTitle => "Go Here",
        Key::FlyGotoRoiHere => "Look here (ROI)",
        Key::FlyClearRoi => "Clear ROI",
        Key::FlyMapNoVehicle => "No vehicle connected",
        Key::FlyMapPermissionDenied => "Permission denied (Flight Control required)",
        Key::FlyDiffMissionTitle => "Vehicle mission differs",
        Key::FlyDiffMissionDesc => {
            "The mission on the vehicle differs from your draft on the Plan page:"
        }
        Key::FlyDiffOnVehicle => "On vehicle:",
        Key::FlyDiffInDraft => "In draft:",
        Key::FlyDiffWhichPrompt => "Which mission would you like to start?",
        Key::FlyDiffUploadAndStart => "Upload draft and start",
        Key::FlyDiffStartVehicle => "Start vehicle mission",
        Key::FlyStartMissionCmd => "Start Mission",
        Key::FlyVehicleMissionUnknown => "Vehicle mission unknown",
        Key::FlyDraftNotUploaded => "Plan draft not uploaded to vehicle",
        Key::FlyCannotEditArmed => "Cannot edit while vehicle is armed",
        Key::FlyEditScreenTooltip => "Edit screen",

        // Instrument panel
        Key::InstAttitudeTitle => "Attitude",
        Key::InstCompassTitle => "Compass",
        Key::InstFlightDisplayTitle => "Flight Display",
        Key::InstRelAltitude => "Rel. altitude",
        Key::InstGroundspeed => "Groundspeed",
        Key::InstHomeDistance => "Home distance",
        Key::InstFlightTime => "Flight time",
        Key::InstClimbRate => "Climb rate",
        Key::InstSystemHealthTitle => "System Health",
        Key::InstStatusWarn => "Caution",
        Key::InstStatusCrit => "Critical",
        Key::InstMessagesTitle => "Messages",
        Key::InstOpenMessagesTooltip => "Open messages and security alerts window",
        Key::InstNoMessages => "No messages yet.",
        Key::InstCompassNorth => "N",
        Key::InstCompassEast => "E",
        Key::InstCompassSouth => "S",
        Key::InstCompassWest => "W",

        // Dashboard & Editor
        Key::DashVideoDisabledHint => "Video is not enabled in Settings",
        Key::DashTeknofestHint => "Visible in TEKNOFEST layout profile",
        Key::DashTestFlightHint => "Visible in Test flight layout profile",
        Key::DashVideoOff => "Video off",
        Key::DashVideoShrink => "Minimize",
        Key::DashVideoExpand => "Expand",
        Key::DashTeknofestTitle => "Teknofest mission",
        Key::DashTargetWaypoint => "Target Waypoint:",
        Key::DashRemainingDist => "Remaining Distance:",
        Key::DashNoMissionUploaded => "No mission uploaded on vehicle",
        Key::DashTestTelemetryTitle => "Test flight telemetry",
        Key::DashEkfVibration => "EKF & Vibration",
        Key::DashEkfNormal => "EKF Normal",
        Key::DashEkfWarning => "EKF Warning",
        Key::DashGpsStatus => "GPS Status",
        Key::DashLinkStats => "Link Statistics",
        Key::DashPower => "Power",
        Key::DashEventLogTitle => "Event Log",
        Key::DashLogFilterAll => "All",
        Key::DashNoEvents => "No events",
        Key::WidgetMap => "Map",
        Key::WidgetVehicle => "Vehicle",
        Key::WidgetAttitude => "Attitude",
        Key::WidgetCompass => "Compass",
        Key::WidgetFlightValues => "Flight display",
        Key::WidgetSystemHealth => "System health",
        Key::WidgetMessages => "Messages",
        Key::WidgetVideo => "Video",
        Key::WidgetCamera => "Camera",
        Key::WidgetTeknofestMission => "Teknofest mission",
        Key::WidgetTestFlightTelemetry => "Test flight telemetry",
        Key::WidgetTestFlightLog => "Test flight log",
        Key::DashCameraTitle => "Camera & Gimbal",
        Key::DashCameraTakePhoto => "Take photo",
        Key::DashCameraPhotoCount => "Photos",
        Key::DashCameraTriggerDistLabel => "Trigger (m)",
        Key::DashCameraTriggerOn => "On",
        Key::DashCameraTriggerOff => "Off",
        Key::DashCameraGimbalAttitude => "Gimbal",
        Key::DashCameraPitchLabel => "Pitch",
        Key::DashCameraYawLabel => "Yaw",
        Key::DashCameraGimbalNeutral => "Neutral",
        Key::DashCameraGimbalRc => "RC",
        Key::DashCameraGimbalApply => "Apply",
        Key::DashCameraDisabledNoVehicle => "Connect a vehicle to send commands",
        Key::DashCameraDisabledNoPerm => "Flight Control permission required",
        Key::KpiLabelMode => "Mode",
        Key::KpiLabelBattery => "Battery",
        Key::KpiLabelGps => "GPS",
        Key::KpiLabelEkf => "EKF",
        Key::KpiLabelLink => "Link",
        Key::KpiLabelAltSpeed => "Alt·Speed",
        Key::EditorTitle => "Edit screen",
        Key::EditorResetTitle => "Reset to Default",
        Key::EditorResetConsequence => {
            "All views and top strip cards will be reset to factory defaults."
        }
        Key::EditorDone => "Done",
        Key::EditorDefaultRestored => "Default layout restored",
        Key::EditorViewNew => "New",
        Key::EditorViewDuplicate => "Clone",
        Key::EditorViewRename => "Rename",
        Key::EditorMinOneView => "At least one view must remain",
        Key::EditorDeleteViewTitle => "Delete View",
        Key::EditorExport => "Export",
        Key::EditorDefaultExportFile => "view.json",
        Key::EditorJsonFilter => "JSON Layout",
        Key::EditorImport => "Import",
        Key::EditorViewImported => "View imported",
        Key::EditorMinOneKpi => "At least one card must remain selected",
        Key::EditorMoveDown => "Move down",
        Key::EditorMoveUp => "Move up",
        Key::EditorSectionView => "1. View",
        Key::EditorSectionViewHelp => "Select, clone, or export a view",
        Key::EditorViewNewTip => "Create a new view",
        Key::EditorViewDuplicateTip => "Clone selected view",
        Key::EditorViewRenameTip => "Rename selected view",
        Key::EditorViewDeleteTip => "Delete selected view",
        Key::EditorViewExportTip => "Export view as JSON file",
        Key::EditorViewImportTip => "Import view from JSON file",
        Key::EditorSectionPanels => "2. Panels in this view",
        Key::EditorSectionPanelsHelp => "Eye: show/hide · Trash: remove",
        Key::EditorHidePanel => "Hide",
        Key::EditorShowPanel => "Show",
        Key::EditorRemovePanel => "Remove",
        Key::EditorPanelRequiredTooltip => "This panel is required",
        Key::EditorSectionAddPanel => "3. Add panel",
        Key::EditorSectionAddPanelHelp => "Click to add to the center of the map",
        Key::EditorSectionKpi => "4. Top strip cards",
        Key::EditorSectionKpiHelp => "Cards shown in the top telemetry bar",
        Key::EditorCanvasHint => "Drag: move · Bottom-right corner: resize · Done: save",

        // Analysis
        Key::AnalysisTitle => "Analysis",
        Key::AnalysisSubtitle => "MAVLink message inspector, live telemetry plots, and flight logs",
        Key::AnalysisTabInspector => "MAVLink inspector",
        Key::AnalysisTabPlot => "Live plot",
        Key::AnalysisTabLogCharts => "Log charts",
        Key::AnalysisTabReplay => "Replay",
        Key::AnalysisTabLogs => "Flight logs",
        Key::AnalysisTabFiles => "Files",
        Key::AnalysisTabLogbook => "Logbook",
        Key::LogbookStatFlights => "Flights",
        Key::LogbookStatTotalTime => "Total time",
        Key::LogbookStatLongest => "Longest flight",
        Key::LogbookStatMaxAlt => "Max altitude",
        Key::LogbookStatMaxDist => "Max distance",
        Key::LogbookStatTotalPath => "Total path",
        Key::LogbookStatTotalMah => "Used mAh",
        Key::LogbookFilterAll => "All",
        Key::LogbookFilter7d => "Last 7 days",
        Key::LogbookFilter30d => "Last 30 days",
        Key::LogbookFilterAllSysids => "All vehicles",
        Key::LogbookFilterSysidLabel => "Vehicle:",
        Key::LogbookExportBtn => "Export CSV",
        Key::LogbookCsvFilter => "CSV File",
        Key::LogbookDefaultExportFile => "flight-logbook.csv",
        Key::LogbookExportedBadge => "Exported",
        Key::LogbookRefreshBtn => "Refresh",
        Key::LogbookColNo => "#",
        Key::LogbookColDate => "Date",
        Key::LogbookColDuration => "Duration",
        Key::LogbookColMaxAlt => "Alt",
        Key::LogbookColMaxDist => "Dist",
        Key::LogbookColPath => "Path",
        Key::LogbookColMaxSpeed => "Speed",
        Key::LogbookColBattery => "Battery",
        Key::LogbookColMinVolt => "Min V",
        Key::LogbookColMah => "mAh",
        Key::LogbookColModes => "Modes",
        Key::LogbookColNote => "Note",
        Key::LogbookNoteConnLost => "Connection lost",
        Key::LogbookEmptyNoPluginTitle => "Flight Logbook plugin (ucus-defteri) is not installed",
        Key::LogbookEmptyNoPluginDesc => {
            "The Flight Logbook plugin (ucus-defteri) automatically records each flight's duration, max altitude, distance, path length, and battery usage to ucus-defteri.csv. To install it, extract the plugins zip from the release page into ~/.lunaruav/plugins/ (on Windows: %USERPROFILE%\\.lunaruav\\plugins\\) and restart Lunar GCS."
        }
        Key::LogbookEmptyNoFlightsTitle => {
            "No flights recorded yet. Flights appear here after arming and flying."
        }
        Key::LogbookEmptyNoMatchTitle => "No flights match the current filter.",
        Key::LogbookResetFiltersBtn => "Reset filters",
        Key::AnalysisSearchPlaceholder => "Search message name or ID…",
        Key::AnalysisClearSearch => "Clear search",
        Key::AnalysisSortName => "Name",
        Key::AnalysisInspectorDisconnected => {
            "Vehicle not connected. MAVLink messages will appear here once connected."
        }
        Key::AnalysisInspectorEmpty => "No MAVLink messages received yet.",
        Key::AnalysisInspectorNoMatch => "No messages match the search.",
        Key::AnalysisInspectorSelectPrompt => {
            "Select a MAVLink message on the left to inspect details."
        }
        Key::AnalysisSilentBadge => "Silent (>5 s)",
        Key::AnalysisRateLabel => "Rate",
        Key::AnalysisTotalLabel => "Total",
        Key::AnalysisLastReceivedLabel => "Last received",
        Key::AnalysisRateHistoryTitle => "Rate history (last 20 samples)",
        Key::AnalysisNoDecodedFields => "No decoded field data for this message.",
        Key::AnalysisLatestFieldsTitle => "Latest message fields",
        Key::AnalysisPlotAltShort => "Alt",
        Key::AnalysisPlotSpeedShort => "Speed",
        Key::AnalysisPlotClimbShort => "Climb",
        Key::AnalysisPlotRollShort => "Roll",
        Key::AnalysisPlotPitchShort => "Pitch",
        Key::AnalysisPlotBatteryShort => "Battery",
        Key::AnalysisPlotLossShort => "Loss",
        Key::AnalysisPlotAltLabel => "Altitude (m)",
        Key::AnalysisPlotSpeedLabel => "Groundspeed (m/s)",
        Key::AnalysisPlotClimbLabel => "Climb rate (m/s)",
        Key::AnalysisPlotRollLabel => "Roll (°)",
        Key::AnalysisPlotPitchLabel => "Pitch (°)",
        Key::AnalysisPlotBatteryLabel => "Battery (V)",
        Key::AnalysisPlotLossLabel => "Packet loss (%)",
        Key::AnalysisPlotClear => "Clear",
        Key::AnalysisPlotResume => "Resume",
        Key::AnalysisPlotPause => "Pause",
        Key::AnalysisPlotPausedEmpty => "Live plot paused — resume to continue plotting telemetry.",
        Key::AnalysisPlotDisconnectedEmpty => "Connect to a vehicle to view live telemetry plots.",
        Key::AnalysisPlotWaitingEmpty => "Waiting for live telemetry samples from vehicle.",
        Key::AnalysisPlotXAxis => "Last 60 seconds (s)",
        Key::AnalysisRuntimeUnavailable => "Tokio runtime unavailable",
        Key::AnalysisLogsListing => "Listing…",
        Key::AnalysisLogsFetchBtn => "Fetch log list",
        Key::AnalysisLogsSaveFolder => "Save folder:",
        Key::AnalysisLogsPickFolder => "Choose folder…",
        Key::AnalysisLogsCancelDownload => "Cancel",
        Key::AnalysisLogsDisconnected => "Connect to a vehicle to list flight logs.",
        Key::AnalysisLogsFetching => "Fetching flight logs from vehicle…",
        Key::AnalysisLogsEmptyPrompt => "Fetch the log list to view flight logs on the vehicle.",
        Key::AnalysisLogsColId => "Log ID",
        Key::AnalysisLogsColSize => "Size",
        Key::AnalysisLogsColTimestamp => "Timestamp",
        Key::AnalysisLogsColAction => "Action",
        Key::AnalysisLogsDownloading => "Downloading…",
        Key::AnalysisLogsDownload => "Download",
        Key::AnalysisLogsMethodFtp => "FTP",
        Key::AnalysisLogsMethodClassic => "Classic (slow)",
        Key::AnalysisLogsFtpFallbackNote => "FTP unavailable, downloading with classic method",
        Key::AnalysisLogsFtpNotSupported => "Vehicle does not support MAVFTP",
        Key::AnalysisLogsFtpNotFound => "Log file not found over FTP",
        Key::AnalysisLogsFtpCancelled => "Download cancelled",
        Key::AnalysisBinOpenBtn => "Open log (.bin)",
        Key::AnalysisBinFileFilter => "DataFlash Log",
        Key::AnalysisBinRecentPlaceholder => "Select saved .bin…",
        Key::AnalysisBinNoSavedFiles => "No saved .bin files",
        Key::AnalysisBinRefreshTooltip => "Refresh logs folder",
        Key::AnalysisBinOpenInCharts => "Open in charts",
        Key::AnalysisBinEmptyTitle => "No DataFlash log file opened yet.",
        Key::AnalysisBinEmptyDesc => {
            "Open a .bin file above or choose one from your downloaded logs."
        }
        Key::AnalysisBinSearchPlaceholder => "Search message or field…",
        Key::AnalysisBinPresetVibration => "Vibration",
        Key::AnalysisBinPresetBattery => "Battery",
        Key::AnalysisBinPresetGps => "GPS",
        Key::AnalysisBinPresetEkf => "EKF",
        Key::AnalysisBinPresetAltitude => "Altitude",
        Key::AnalysisBinPresetAttitude => "Attitude",
        Key::AnalysisBinClearSeries => "Clear selection",
        Key::AnalysisBinMaxSeriesTooltip => "Maximum 6 series can be selected at once",
        Key::AnalysisBinSummaryDuration => "Duration",
        Key::AnalysisBinSummaryMessages => "Messages",
        Key::AnalysisBinSummaryMaxVibe => "Max vibration",
        Key::AnalysisBinSummaryMinVolt => "Min battery",
        Key::AnalysisBinSummaryErrs => "ERR",
        Key::AnalysisBinMessagesToggle => "Messages",
        Key::AnalysisBinNoMessagesText => "No MSG / STATUSTEXT messages in this log.",
        Key::AnalysisBinSelectSeriesHint => "Select fields on the left or click a preset to plot.",
        Key::AnalysisBinXAxis => "Time (s)",
        Key::AnalysisBinNoMatchingMsgs => "No matching messages found.",
        Key::AnalysisBinInstanceLabel => "Inst:",
        Key::AnalysisReplayOpenBtn => "Open tlog",
        Key::AnalysisReplayFileFilter => "Telemetry Log (.tlog)",
        Key::AnalysisReplayRecentPlaceholder => "Select saved .tlog…",
        Key::AnalysisReplayNoSavedFiles => "No recordings in ~/.lunaruav/tlogs",
        Key::AnalysisReplayRefreshTooltip => "Refresh folder",
        Key::AnalysisReplayBadge => "REPLAY — not live",
        Key::AnalysisReplayEmptyTitle => "Open a .tlog file to replay",
        Key::AnalysisReplayEmptyDesc => {
            "Watch recorded telemetry sessions with map track and flight instruments."
        }
        Key::AnalysisReplayNoValidPackets => {
            "No valid MAVLink telemetry packets found in this file."
        }
        Key::AnalysisReplayFitTrack => "Fit track",
        Key::AnalysisReplayNoTrack => "No GPS position data in this recording",
        Key::AnalysisReplayPlay => "Play",
        Key::AnalysisReplayPause => "Pause",
        Key::AnalysisReplayValuesTitle => "Flight values",
        Key::AnalysisReplayModeLabel => "Mode",
        Key::AnalysisReplayAltLabel => "Rel. altitude",
        Key::AnalysisReplaySpeedLabel => "Ground speed",
        Key::AnalysisReplayClimbLabel => "Climb",
        Key::AnalysisReplayHeadingLabel => "Heading",
        Key::AnalysisReplayBatteryLabel => "Battery",
        Key::AnalysisReplayGpsLabel => "GPS",
        Key::AnalysisReplayMessagesTitle => "Vehicle messages",
        Key::AnalysisReplayNoMessages => "No messages up to this point",
        Key::EventsTitle => "Events",
        Key::EventsEmpty => "No events found",
        Key::EventModeChange => "Mode change",
        Key::EventArmed => "Armed",
        Key::EventDisarmed => "Disarmed",
        Key::EventVibration => "Vibration",
        Key::EventVoltageDrop => "Voltage drop",
        Key::EventEkfLaneSwitch => "EKF lane switch",
        Key::EventEkfVariance => "EKF variance",
        Key::EventLinkLoss => "Link loss",
        Key::EventFailsafe => "Failsafe / error",

        // Simulation
        Key::SimErrLatNan => "Latitude must be a valid number",
        Key::SimErrLonNan => "Longitude must be a valid number",
        Key::SimErrAltNan => "Altitude must be a valid number",
        Key::SimErrHeadingNan => "Heading must be a valid number",
        Key::SimErrPortRange => "Port must be between 1 and 65535",
        Key::SimErrLatRange => "Latitude must be between -90 and 90",
        Key::SimErrLonRange => "Longitude must be between -180 and 180",
        Key::SimErrAltRange => "Altitude must be between -500 and 10000 m",
        Key::SimErrHeadingInvalid => "Heading must be valid",
        Key::SimTitle => "Simulation",
        Key::SimSubtitle => {
            "Launch an ArduPilot SITL virtual vehicle and share it with teammates on your local network"
        }
        Key::SimSetupTitle => "Setup simulation",
        Key::SimVehicleTypeLabel => "Vehicle type",
        Key::SimFrameLabel => "Frame",
        Key::SimChannelLabel => "Release",
        Key::SimChannelStable => "Stable",
        Key::SimChannelDev => "Dev",
        Key::SimLockedWhileRunning => "Cannot be changed while simulation is running",
        Key::SimReadyCached => "Ready (cached)",
        Key::SimDownloadOnLaunch => "Downloaded on first launch",
        Key::SimStartLocationLabel => "Starting location",
        Key::SimLatLabel => "Latitude",
        Key::SimLonLabel => "Longitude",
        Key::SimAltLabel => "Altitude (m)",
        Key::SimHeadingLabel => "Heading (°)",
        Key::SimPickFromMap => "Pick on map",
        Key::SimPresetTeknofest => "Teknofest field",
        Key::SimPresetMapCenter => "Current map center",
        Key::SimSpeedupLabel => "Speedup",
        Key::SimLanShareLabel => "Share on LAN",
        Key::SimUdpPortLabel => "UDP Port",
        Key::SimEnableLanShareFirst => "Enable Share on LAN first",
        Key::SimLanFirewallNotice => {
            "When LAN sharing is enabled, Windows Firewall may ask for network permission."
        }
        Key::SimStartBtn => "Start simulation",
        Key::SimStoppingBtn => "Stopping…",
        Key::SimStoppingTooltip => "Stopping SITL",
        Key::SimStopBtn => "Stop",
        Key::SimResetBtn => "Reset",
        Key::SimStopFirstTooltip => "Stop the simulation first",
        Key::SimNoEepromTooltip => "No EEPROM data to reset",
        Key::SimResetEepromTooltip => "Delete saved SITL parameters (EEPROM)",
        Key::SimEepromResetNotice => "EEPROM reset; default parameters will load on next launch.",
        Key::SimCopterOnlyTooltip => "Coming soon — only Copter is supported for now",
        Key::SimStatusError => "Error",
        Key::SimStatusErrorDetail => "Simulation failed to start or stopped",
        Key::SimStatusReady => "Ready",
        Key::SimStatusIdleDetail => "Simulation is not running",
        Key::SimStatusDownloading => "Downloading",
        Key::SimStatusStarting => "Starting",
        Key::SimStatusStartingDetail => "Launching ArduCopter SITL, waiting for connection…",
        Key::SimStatusUnknownVersion => "unknown version",
        Key::SimStatusRunning => "Running",
        Key::SimStatusStopping => "Stopping",
        Key::SimStatusStoppingDetail => "Stopping SITL…",
        Key::SimStatusCardTitle => "Status & connection",
        Key::SimConnAddressesLabel => "Connection addresses",
        Key::SimLinkThisGcs => "This GCS",
        Key::SimLinkSitlTcp => "SITL TCP",
        Key::SimNoLanIpFound => "No LAN IPv4 address found",
        Key::SimLinkLan => "Local network",
        Key::SimLogTitle => "Simulation log",
        Key::SimLogEmptyTooltip => "Log is empty",
        Key::SimLogEmptyHint => "SITL output will appear here when simulation starts.",
        Key::SimPickerModalTitle => "Pick starting location on map",
        Key::SimPickerConfirmBtn => "Select location",
        Key::SimPickerInstructions => {
            "Click a point on the map to set the vehicle's starting coordinates."
        }

        // Plugins & Remote Access
        Key::RiskLow => "Low",
        Key::RiskMedium => "Medium",
        Key::RiskHigh => "High",
        Key::PermTelemetryRead => "Can read telemetry data",
        Key::PermParamRead => "Can read vehicle parameters",
        Key::PermVehicleCommand => {
            "Can send safe flight commands to the vehicle (RTL, Land, Pause, GUIDED goto)"
        }
        Key::PermParamWrite => "Can modify vehicle parameters (excluding protected parameters)",
        Key::PluginStateRunning => "Running",
        Key::PluginStateStarting => "Starting",
        Key::PluginStateReady => "Ready",
        Key::PluginStateCrashed => "Crashed",
        Key::PluginStateError => "Error",
        Key::PluginStateDisabled => "Disabled",
        Key::PluginStateMissingDeps => "Missing deps",
        Key::PluginsTitle => "Plugins",
        Key::PluginsSubtitle => {
            "Manage extension and plugin packages, inspect permissions and dependencies"
        }
        Key::PluginsSearchHint => "Search plugins...",
        Key::PluginsFilterRunning => "Running",
        Key::PluginsFilterError => "Error",
        Key::PluginsFilterStopped => "Stopped",
        Key::PluginsGroupBuiltIn => "Built-in",
        Key::PluginsGroupInstalled => "Installed plugins",
        Key::PluginsNoneInstalled => "No plugins installed.",
        Key::PluginsDevGuide => "Developer guide: docs/PLUGINS.md",
        Key::PluginsSearchPaths => "Search paths: plugins/ or ~/.lunaruav/plugins/",
        Key::PluginsNoMatch => "No plugins match the filter.",
        Key::PluginsNoneSelected => "No plugin selected",
        Key::PluginsSelectPrompt => "Select a plugin on the left to view details.",
        Key::PluginsTabPermissions => "Permissions",
        Key::PluginsTabDependencies => "Dependencies",
        Key::PluginsTabLogs => "Logs",
        Key::PluginsTabRules => "Rules",
        Key::PluginsTabSettings => "Settings",
        Key::PluginSettingsUnsaved => "Unsaved changes",
        Key::PluginSettingsReloadBtn => "Reload",
        Key::PluginSettingsCreateDefaultBtn => "Create default",
        Key::PluginSettingsMissingFile => {
            "File does not exist yet; the plugin creates it on first run."
        }
        Key::PluginSettingsValidToml => "Valid TOML",
        Key::PluginSettingsSaveAndRestartBtn => "Save & restart",
        Key::PluginSettingsSavedNote => "Saved",
        Key::PluginSettingsAndroidNoRestart => "Plugin process cannot be restarted on Android",
        Key::PluginRulesAddBtn => "+ Add rule",
        Key::PluginRulesResetBtn => "Reset to defaults",
        Key::PluginRulesResetConfirmTitle => "Reset to default rules?",
        Key::PluginRulesResetConfirmDesc => {
            "Current rules will be replaced and kurallar.toml will be overwritten with the default rules."
        }
        Key::PluginRulesAutoReloadHint => {
            "Saved rules are automatically reloaded by the plugin within ~5 s"
        }
        Key::PluginRulesEmpty => "No rules yet. Click '+ Add rule' to add one.",
        Key::PluginRulesParseFallbackHint => {
            "Could not parse rules file; showing raw text editor to prevent data loss:"
        }
        Key::PluginRulesArmedOnly => "Armed only",
        Key::PluginRulesRepeatLabel => "Repeat",
        Key::PluginRulesMessageHint => "Alert message…",
        Key::PluginRulesNewDefaultMsg => "Altitude limit exceeded",
        Key::PluginRulesMoveUpTip => "Move up",
        Key::PluginRulesMoveDownTip => "Move down",
        Key::PluginRulesDeleteTip => "Delete rule",
        Key::PluginRulesLevelInfo => "Info",
        Key::PluginRulesLevelWarning => "Warning",
        Key::PluginRulesLevelError => "Error",
        Key::PluginRulesFieldAlt => "Altitude (m)",
        Key::PluginRulesFieldAltMsl => "MSL Altitude (m)",
        Key::PluginRulesFieldDistHome => "Distance from home (m)",
        Key::PluginRulesFieldGroundspeed => "Groundspeed (m/s)",
        Key::PluginRulesFieldClimb => "Climb rate (m/s)",
        Key::PluginRulesFieldSatellites => "Satellite count",
        Key::PluginRulesFieldHdop => "GPS HDOP",
        Key::PluginRulesFieldBatteryPct => "Battery (%)",
        Key::PluginRulesFieldBatteryVolt => "Battery voltage (V)",
        Key::PluginRulesFieldBatteryCurr => "Battery current (A)",
        Key::PluginRulesFieldEkf => "EKF variance",
        Key::PluginsStopBtn => "Stop",
        Key::PluginsStartBtn => "Start",
        Key::PluginsDisabledReason => "Plugin disabled",
        Key::PluginsMissingDepsReason => "Cannot start due to missing dependencies",
        Key::PluginsDevNotSpecified => "Not specified",
        Key::PluginsFieldDeveloper => "Developer",
        Key::PluginsFieldId => "ID",
        Key::PluginsFieldLocation => "Location",
        Key::PluginsFieldEnabled => "Enabled",
        Key::PluginsFieldCapabilities => "Capabilities",
        Key::PluginsNoCapabilities => "No capabilities defined.",
        Key::PluginsNoPermissions => "No special permissions requested.",
        Key::PluginsDepsNeeds => "Required by this plugin",
        Key::PluginsDepsNoNeeds => "This plugin has no dependencies.",
        Key::PluginsDepsDependents => "Dependent plugins",
        Key::PluginsDepsNoDependents => "No other plugins depend on this plugin.",
        Key::PluginsLogsHeader => "Standard error output (last 200 lines)",
        Key::PluginsLogsAutoScroll => "Auto-scroll",
        Key::PluginsLogsEmpty => "This plugin has not produced any log output yet.",
        Key::PluginsDepNotFound => "Not found",
        Key::RemoteStarting => "Starting…",
        Key::RemoteOn => "On",
        Key::RemoteOff => "Off",
        Key::RemoteTitle => "Remote access",
        Key::RemoteShortDesc => "Access over hotspot and local network",
        Key::RemoteDetailDesc => {
            "Devices on the hotspot and local network connect with username and password."
        }
        Key::RemoteTurnOff => "Turn off",
        Key::RemoteTurnOn => "Turn on",
        Key::RemoteAdminOnly => "Admin only",
        Key::RemoteCreateAdminNotice => {
            "Create an Admin account in Settings > Users first. That account is used to sign in when remote access is enabled."
        }
        Key::RemoteAccessAddresses => "Access addresses",
        Key::RemoteNoAddressFound => "No reachable network address found.",
        Key::RemoteServerStoppedHint => {
            "Local network addresses will appear here when the server starts."
        }
        Key::RemoteNoClients => "No connected clients.",
        Key::RemoteFirewallNotice => {
            "User sign-in is required when enabled. Windows Firewall may ask for permission."
        }
        Key::RemoteHotspot => "Hotspot",
        Key::RemoteLocalNetwork => "Local network",
        Key::RemoteAdminRequired => "Administrator permission required for this action",
        Key::RemoteNoRuntime => "Runtime unavailable",
        Key::RemoteStoppedAuthDisabled => "Remote access stopped because user login was disabled",
        Key::RemoteServerTaskClosed => "Failed to start remote access: server task closed",

        // Drone (Lunar Agent)
        Key::PluginsSectionGcs => "This GCS",
        Key::PluginsSectionDroneAgent => "Drone (Lunar Agent)",
        Key::AgentAddressLabel => "Agent address",
        Key::AgentAddressPlaceholder => "192.168.x.x:5800",
        Key::AgentPasswordLabel => "Password",
        Key::AgentConnectBtn => "Connect",
        Key::AgentReconnectBtn => "Reconnect",
        Key::AgentConnectingBtn => "Connecting…",
        Key::AgentStatusConnected => "Connected",
        Key::AgentStatusDisconnected => "Not connected",
        Key::AgentRefreshBtn => "Refresh",
        Key::AgentFieldVersion => "Agent version",
        Key::AgentFieldUptime => "Uptime",
        Key::AgentFieldVehicle => "Vehicle",
        Key::AgentFieldPluginsDir => "Plugins dir",
        Key::AgentDisconnectedTitle => "Not connected to Lunar Agent",
        Key::AgentDisconnectedHint => {
            "Enter the companion computer agent address (host:5800) and password to connect."
        }
        Key::AgentColName => "Name",
        Key::AgentColVersion => "Version",
        Key::AgentColState => "State",
        Key::AgentColActions => "Actions",
        Key::AgentCompanionTag => "Companion",
        Key::AgentModAdminOnly => "Moderator or Admin only",
        Key::AgentReadOnlyBadge => "Read-only",
        Key::AgentPermissionDenied => "Moderator or Admin permission required for this action",
        Key::AgentLoading => "Loading…",
        Key::AgentPluginStarted => "Started",
        Key::AgentPluginStopped => "Stopped",
        Key::AgentPluginEnabled => "Enabled",
        Key::AgentPluginDisabled => "Disabled",
        Key::AgentActionRejected => "Agent rejected the action",

        // Plan
        Key::PlanCmdWaypoint => "Waypoint (WAYPOINT)",
        Key::PlanCmdTakeoff => "Takeoff (TAKEOFF)",
        Key::PlanCmdLand => "Land (LAND)",
        Key::PlanCmdRtl => "Return to Launch (RTL)",
        Key::PlanCmdLoiterTime => "Loiter Time (LOITER_TIME)",
        Key::PlanCmdChangeSpeed => "Change Speed (DO_CHANGE_SPEED)",
        Key::PlanCmdSetRoi => "Set ROI (DO_SET_ROI)",
        Key::PlanCmdCamTriggDist => "Camera Trigger (DO_SET_CAM_TRIGG_DIST)",
        Key::PlanCmdTakePhoto => "Take Photo (DO_DIGICAM_CONTROL)",
        Key::PlanCmdMountControl => "Gimbal Angle (DO_MOUNT_CONTROL)",
        Key::PlanCmdJump => "Jump to Command (DO_JUMP)",
        Key::PlanCmdOther => "Other",
        Key::PlanAddItemMenuBtn => "Add item",
        Key::PlanAddItemTakePhoto => "Take photo",
        Key::PlanAddItemTriggerDist => "Trigger by distance",
        Key::PlanAddItemGimbalAngle => "Gimbal angle",
        Key::PlanAddItemRoi => "ROI",
        Key::PlanTriggerDistLabel => "Trigger distance (m):",
        Key::PlanTriggerOffHint => "0 = disable trigger",
        Key::PlanGimbalPitchLabel => "Pitch (deg):",
        Key::PlanGimbalYawLabel => "Yaw (deg):",
        Key::PlanRoiAltLabel => "ROI altitude (m):",
        Key::PlanLatLabel => "Lat:",
        Key::PlanLonLabel => "Lon:",
        Key::PlanSpeedLabel => "Speed (m/s):",
        Key::PlanHoldTimeLabel => "Hold time (s):",
        Key::PlanDoCmdNoPosNote => "Positionless DO command; executes sequentially at this item.",
        Key::PlanBadgePhoto => "Take photo",
        Key::PlanBadgeTriggerOff => "Trigger off",
        Key::PlanBadgeGimbal => "Gimbal angle",
        Key::PlanBadgeRoi => "ROI",
        Key::PlanRoiMapHint => "Target coordinate (draggable on map).",
        Key::PlanTabMission => "Mission",
        Key::PlanTabFence => "Geofence",
        Key::PlanTabRally => "Rally",
        Key::PlanTabSurvey => "Survey",
        Key::PlanDefaultAltLabel => "Default alt:",
        Key::PlanOpenBtn => "Open (.plan)",
        Key::PlanFileLoaded => "Mission file loaded",
        Key::PlanSaveBtn => "Save (.plan)",
        Key::PlanFileSaved => "Mission file saved",
        Key::PlanDownloadBtn => "Download",
        Key::PlanReadingToast => "Reading mission from vehicle…",
        Key::PlanUploadBtn => "Upload",
        Key::PlanUploadingToast => "Uploading mission to vehicle…",
        Key::PlanClearBtn => "Clear",
        Key::PlanReadingStatus => "Reading vehicle mission…",
        Key::PlanReadAgainBtn => "Read again",
        Key::PlanUnknown => "Unknown",
        Key::PlanDraftLabel => "Draft:",
        Key::PlanDraftEmpty => "draft empty",
        Key::PlanMatchesVehicle => "matches vehicle",
        Key::PlanNotUploaded => "not uploaded",
        Key::PlanOpenVehicleMission => "Open vehicle mission to edit",
        Key::PlanUploading => "Uploading",
        Key::PlanDownloading => "Downloading",
        Key::PlanSummaryTitle => "Mission summary",
        Key::PlanDistanceLabel => "Distance",
        Key::PlanEstTimeLabel => "Est. time",
        Key::PlanWaypointListTitle => "Waypoint list",
        Key::PlanNoWaypointsTitle => "No waypoints added yet.",
        Key::PlanNoWaypointsHint => "Click on the map to add route waypoints.",
        Key::PlanCommandLabel => "Command",
        Key::PlanAltitudeLabel => "Altitude (m):",
        Key::PlanFenceToolsTitle => "Geofence boundary tools",
        Key::PlanFencePolygon => "Polygon",
        Key::PlanFenceCircle => "Circle",
        Key::PlanFenceInclusion => "Inclusion (stay inside)",
        Key::PlanFenceExclusion => "Exclusion (keep out)",
        Key::PlanFencePolyHint => {
            "For polygon: Click on the map to place vertices. Click the first point to close."
        }
        Key::PlanFenceCircleHint => {
            "For circle: Click the center on the map, then click a second point for the radius."
        }
        Key::PlanFenceDefinedTitle => "Defined boundaries",
        Key::PlanFenceTagIncl => "Incl.",
        Key::PlanFenceTagExcl => "Excl.",
        Key::PlanFenceClearAll => "Clear all boundaries",
        Key::PlanRallyTitle => "Emergency landing / rally points",
        Key::PlanRallyHint => "Click on the map to place emergency rally or landing points.",
        Key::PlanRallyDefinedTitle => "Defined rally points",
        Key::PlanRallyClearAll => "Clear all rally points",
        Key::PlanDangerDialogTitle => "Mission Validation Error",
        Key::PlanDangerDialogDesc => {
            "Mission cannot be uploaded due to the following critical safety errors:"
        }
        Key::PlanWarnDialogTitle => "Mission Warning",
        Key::PlanWarnDialogDesc => "The mission contains the following warnings. Upload anyway?",
        Key::PlanClearDialogTitle => "Clear Mission",
        Key::PlanClearDialogDesc => {
            "All mission items and waypoints on the vehicle will be cleared. Are you sure?"
        }
        Key::PlanClearingToast => "Clearing vehicle mission…",
        Key::PlanSurveyTitle => "Survey grid",
        Key::PlanSurveyDrawHint => {
            "Click on the map to add polygon vertices. Click the first point to close."
        }
        Key::PlanSurveyEditHint => "Drag polygon vertices on the map to adjust the area.",
        Key::PlanSurveyClosePolyBtn => "Close polygon",
        Key::PlanSurveyClearPolyBtn => "Clear area",
        Key::PlanSurveyAltitudeLabel => "Altitude (m)",
        Key::PlanSurveyAngleLabel => "Line angle (deg)",
        Key::PlanSurveyFitLongestBtn => "Fit to longest edge",
        Key::PlanSurveyModeManual => "Spacing",
        Key::PlanSurveyModeCamera => "Camera",
        Key::PlanSurveySpacingLabel => "Line spacing (m)",
        Key::PlanSurveyTriggerEnable => "Camera trigger",
        Key::PlanSurveyCameraLabel => "Camera preset",
        Key::PlanSurveyFrontOverlapLabel => "Front overlap (%)",
        Key::PlanSurveySideOverlapLabel => "Side overlap (%)",
        Key::PlanSurveyOvershootLabel => "Overshoot (m)",
        Key::PlanSurveySpeedEnable => "Flight speed",
        Key::PlanSurveyStatsTitle => "Preview summary",
        Key::PlanSurveyStatLines => "Lines",
        Key::PlanSurveyStatLength => "Length",
        Key::PlanSurveyStatTime => "Est. time",
        Key::PlanSurveyStatPhotos => "Photos",
        Key::PlanSurveyStatGsd => "GSD",
        Key::PlanSurveyAddBtn => "Add to mission",
        Key::PlanSurveyDerivedSpacing => "Derived spacing",
        Key::PlanSurveyDerivedTrigger => "Trigger",

        // Parameters
        Key::ParamsTitle => "Parameters",
        Key::ParamsSubtitle => "View and edit vehicle configuration parameters",
        Key::ParamsFailsafeDisconnected => "Failsafe status unknown — vehicle not connected.",
        Key::ParamsFailsafeIncomplete => {
            "Failsafe status unknown — checked once all parameters are downloaded from the vehicle."
        }
        Key::ParamsFailsafeOk => "All critical failsafe parameters are properly configured.",
        Key::ParamsFailsafeShow => "Show",
        Key::ParamsFailsafeHide => "Hide",
        Key::ParamsGotoParam => "Go to parameter",
        Key::ParamsRefreshBtn => "Refresh",
        Key::ParamsRefreshTooltip => "Fetch all parameters from the vehicle again",
        Key::ParamsLoadBtn => "Load from file (.param)",
        Key::ParamsLoadTooltip => "Load values from a .param file as draft changes",
        Key::ParamsDownloadFirstToast => "Download parameters from the vehicle first",
        Key::ParamsFileFilter => "Parameter File",
        Key::ParamsFileNoDiffToast => "All parameters in the file match the vehicle",
        Key::ParamsSaveBtn => "Save (.param)",
        Key::ParamsSaveTooltip => "Export current parameters as a .param file",
        Key::ParamsNoneToExportToast => "No parameters available to export",
        Key::ParamsCompareBtn => "Compare",
        Key::ParamsCompareTooltip => "Compare vehicle parameters against a .param file",
        Key::ParamsSearchHint => "Search…",
        Key::ParamsGroupChanged => "Modified",
        Key::ParamsGroupFavorites => "Favorites",
        Key::ParamsGroupProtected => "Protected",
        Key::ParamsWriteBtn => "Write to vehicle",
        Key::ParamsWritingBtn => "Writing…",
        Key::ParamsReviewBtn => "Review",
        Key::ParamsEmptyDisconnected => {
            "No vehicle connected. Connect to a vehicle to view parameters."
        }
        Key::ParamsEmptyNoParams => "No parameters downloaded yet. Click 'Refresh'.",
        Key::ParamsEmptyNoMatch => "No parameters match the search or filter.",
        Key::ParamsColValue => "Value",
        Key::ParamsColUnits => "Units",
        Key::ParamsColRange => "Range",
        Key::ParamsColDesc => "Description",
        Key::ParamsUnfavTooltip => "Remove from favorites",
        Key::ParamsFavTooltip => "Add to favorites",
        Key::ParamsProtectedTooltip => "Critical parameter: confirmation required to modify.",
        Key::ParamsRevertTooltip => "Revert change",
        Key::ParamsWriteOkTooltip => "Verified and saved by the vehicle.",
        Key::ParamsWriteTimeoutTooltip => "Timeout: vehicle did not respond.",
        Key::ParamsSentToast => "Changes sent to vehicle.",
        Key::ParamsReviewModalTitle => "Review pending changes",
        Key::ParamsRevertDraftTooltip => "Revert draft",
        Key::ParamsCritWindowTitle => "Critical Parameter Confirmation",
        Key::ParamsCritHeading => "Critical Parameter Change",
        Key::ParamsCritDesc => {
            "The requested changes include critical settings that directly affect flight safety:"
        }
        Key::ParamsCritConfirmWrite => "Confirm and Write",
        Key::ParamsDiffSelectAll => "Select all",
        Key::ParamsDiffClearSel => "Clear selection",
        Key::ParamsDiffMissingValue => "None",
        Key::ParamsDiffConfirmCritical => "Confirm writing critical parameters",
        Key::ParamsDiffAppliedToast => "Selected parameters added as drafts",
        Key::ParamsTabList => "List",
        Key::ParamsTabTuning => "Tuning",

        // PID Tuning
        Key::TuningEmptyNoParams => {
            "Tuning controls will appear once parameters are downloaded from the vehicle."
        }
        Key::TuningNoSupportedParams => {
            "No supported ArduCopter tuning parameters were found on this vehicle."
        }
        Key::TuningCardRollPitch => "Roll / Pitch rate controller",
        Key::TuningLinkRollPitch => "Link roll and pitch",
        Key::TuningCardYaw => "Yaw rate controller",
        Key::TuningCardAngle => "Angle (stabilize) controller",
        Key::TuningCardFeel => "Feel and response",
        Key::TuningCardReadOnly => "Read-only info",
        Key::TuningReadOnlyNote => "Change in the parameter list",
        Key::TuningCardAutoTune => "AUTOTUNE guide",
        Key::TuningAutoTuneStep1 => "1. Choose calm wind and an open area.",
        Key::TuningAutoTuneStep2 => "2. Hover the vehicle in AltHold mode.",
        Key::TuningAutoTuneStep3 => "3. Switch flight mode to AUTOTUNE.",
        Key::TuningAutoTuneStep4 => "4. Wait for the \"AutoTune: Success\" message.",
        Key::TuningAutoTuneStep5 => "5. Land and disarm in AUTOTUNE mode to save.",
        Key::TuningAutoTuneAxesLabel => "Axes to tune (AUTOTUNE_AXES)",
        Key::TuningAutoTuneAxisRoll => "Roll",
        Key::TuningAutoTuneAxisPitch => "Pitch",
        Key::TuningAutoTuneAxisYaw => "Yaw",
        Key::TuningAutoTuneAxisYawD => "Yaw D",
        Key::TuningAutoTuneAggrLabel => "Aggressiveness (AUTOTUNE_AGGR)",
        Key::TuningAutoTuneLogsTitle => "Recent AutoTune messages",
        Key::TuningAutoTuneNoLogs => "No data",
        Key::TuningParamInputTc => "Input smoothing (lower = sharper)",
        Key::TuningParamAccelR => "Roll max angular acceleration",
        Key::TuningParamAccelP => "Pitch max angular acceleration",
        Key::TuningParamAccelY => "Yaw max angular acceleration",
        Key::TuningUnitCdegS2 => "deg/s² x100",
        Key::TuningGainP => "Proportional gain (P)",
        Key::TuningGainI => "Integral gain (I)",
        Key::TuningGainD => "Derivative gain (D)",
        Key::TuningGainFf => "Feed-forward (FF)",
        Key::TuningRollLabel => "Roll",
        Key::TuningPitchLabel => "Pitch",
        Key::TuningYawLabel => "Yaw",
        Key::TuningRevertBtn => "Revert",
        Key::TuningRestoreBackupBtn => "Restore backup",
        Key::TuningDisarmFirst => "Disarm first",
        Key::TuningArmedWarning => {
            "Vehicle is armed: parameter writing is disabled (disarm first)."
        }
        Key::TuningStatusPending => "Pending…",
        Key::TuningStatusWritten => "Written",
        Key::TuningConfirmTitle => "Write tuning changes to vehicle",
        Key::TuningLargeChangeBadge => "Large change",
        Key::TuningLargeChangeNote => {
            "Some changes are more than 2x or less than 0.5x the vehicle value."
        }
        Key::TuningProtectedRefused => "Protected parameter cannot be written from this view",
        Key::TuningBackupModalTitle => "Restore tuning backup",
        Key::TuningBackupEmpty => "No saved tuning backups found yet.",
        Key::TuningBackupHint => {
            "The selected backup loads as drafts; press 'Write to vehicle' to apply."
        }
        Key::TuningBackupLoadBtn => "Load",
        Key::TuningBackupLoadedToast => "Backup loaded as drafts",
        Key::TuningWriteStartedToast => "Writing changes to vehicle…",
        Key::TuningWriteAllOkToast => "All tuning changes verified",

        // Setup & Illustrations
        Key::SetupStepTitleFirmware => "Firmware",
        Key::SetupStepTitleFrame => "Frame",
        Key::SetupStepTitleAccel => "Accelerometer",
        Key::SetupStepTitleLevel => "Level & sensors",
        Key::SetupStepTitleCompass => "Compass",
        Key::SetupStepTitleRc => "Radio (RC)",
        Key::SetupStepTitleFlightModes => "Flight modes",
        Key::SetupStepTitleBattery => "Power & battery",
        Key::SetupStepTitleServoOutputs => "Servo outputs",
        Key::SetupStepTitleFailsafe => "Failsafe",
        Key::SetupStepTitleMotorTest => "Motor test",
        Key::SetupStepTitleEsc => "ESC",
        Key::SetupStepDescFirmware => "Flash ArduPilot firmware onto the autopilot board",
        Key::SetupStepDescFrame => "Select airframe class and motor layout",
        Key::SetupStepDescAccel => "6-axis accelerometer orientation calibration",
        Key::SetupStepDescLevel => "Level horizon, gyroscope, and barometer zeroing",
        Key::SetupStepDescCompass => "Internal and external compass magnetic calibration",
        Key::SetupStepDescRc => "RC channels, endpoints, and channel reverse settings",
        Key::SetupStepDescFlightModes => "Channel 5 / mode switch flight mode assignments",
        Key::SetupStepDescBattery => "Battery monitor, capacity, and voltage multiplier",
        Key::SetupStepDescServoOutputs => "SERVO1-16 functions, PWM limits, output test and relays",
        Key::SetupStepDescFailsafe => "Radio, GCS, and battery loss safety actions",
        Key::SetupStepDescMotorTest => "Safely test motor direction and spin order",
        Key::SetupStepDescEsc => "Electronic speed controller (ESC) throttle range calibration",
        Key::SetupFlashDetecting => "Detecting board...",
        Key::SetupFlashErasing => "Erasing flash...",
        Key::SetupFlashProgramming => "Programming...",
        Key::SetupFlashVerifying => "Verifying...",
        Key::SetupFlashRebooting => "Rebooting...",
        Key::SetupFlashDone => "Firmware flashed",
        Key::SetupFlashFailed => "Firmware flash failed",
        Key::SetupDisconnectedNotice => {
            "Vehicle not connected — connect to the vehicle to view settings and calibrate."
        }
        Key::SetupSidebarTitle => "Setup steps",
        Key::SetupStatusCompleted => "Completed",
        Key::SetupStatusWaitingHardware => "Waiting hardware",
        Key::SetupStatusPending => "Pending",
        Key::SetupNavBack => "Back",
        Key::SetupNavNext => "Next",
        Key::SetupPropellerBanner => {
            "Caution: Remove all propellers! Motors may spin unexpectedly during this procedure."
        }
        Key::SetupCustom => "Custom",
        Key::SetupUnknownMode => "Unknown",
        Key::SetupSecondsUnit => "s",
        Key::SetupFwExperimentalNotice => {
            "Verified on real hardware: Cube Orange+ (ArduCopter 4.7.3). Other boards not tested yet."
        }
        Key::SetupFwInstr1 => "Remove propellers and disconnect the battery.",
        Key::SetupFwInstr2 => "Connect the flight controller to the computer via USB cable.",
        Key::SetupFwInstr3 => "When the board is detected, choose a release or custom .apj file.",
        Key::SetupFwInstr4 => "Click Flash firmware and wait until the process completes.",
        Key::SetupFwDetectedBoard => "Detected flight controller",
        Key::SetupFwCurrentLink => "Current link",
        Key::SetupFwNoBoard => "No connected board detected. Check the USB cable.",
        Key::SetupFwRefresh => "Refresh",
        Key::SetupFwReleaseTitle => "Release to flash",
        Key::SetupFwOptOfficial => "Official release",
        Key::SetupFwOptBeta => "Beta release",
        Key::SetupFwOptDev => "Developer (Dev)",
        Key::SetupFwOptCustom => "Custom .apj file",
        Key::SetupFwFilePath => "File path:",
        Key::SetupFwFileHint => "C:\\path\\arducopter.apj",
        Key::SetupFwUsbOnlyWarn => {
            "Cannot flash firmware over telemetry or wireless link. Connect the board via USB cable."
        }
        Key::SetupFwFlashBtn => "Flash firmware",
        Key::SetupFwFlashConfirmDesc => {
            "New firmware will be written to the autopilot. The board will enter bootloader mode and the current connection will be closed."
        }
        Key::SetupFwErrNoBoard => "No board detected, firmware not flashed",
        Key::SetupFrameInstr1 => "Select the frame class matching your vehicle's arm count.",
        Key::SetupFrameInstr2 => {
            "Choose the frame type (X, Plus, V, or H) matching the arm layout."
        }
        Key::SetupFrameInstr3 => {
            "Verify motor numbers and spin directions in the diagram, then save."
        }
        Key::SetupFrameClassLabel => "Frame class (FRAME_CLASS)",
        Key::SetupFrameTypeLabel => "Frame type (FRAME_TYPE)",
        Key::SetupFrameQuad => "Quad (4 motors)",
        Key::SetupFrameHexa => "Hexa (6 motors)",
        Key::SetupFrameOcta => "Octa (8 motors)",
        Key::SetupFrameOctaQuad => "OctaQuad (8 motors coaxial)",
        Key::SetupFrameY6 => "Y6 (6 motors Y-frame)",
        Key::SetupFrameSaveBtn => "Save frame parameters",
        Key::SetupFrameSavedFeedback => "Parameters sent to autopilot.",
        Key::SetupAccelInstr1 => "Click Start accelerometer calibration.",
        Key::SetupAccelInstr2 => {
            "Place the vehicle in the orientation highlighted in orange and hold steady."
        }
        Key::SetupAccelInstr3 => "Click Confirm position for each orientation.",
        Key::SetupAccelInstr4 => "Check the result message once all six positions are complete.",
        Key::SetupAccelStartBtn => "Start accelerometer calibration",
        Key::SetupLevelInstr1 => "Place the vehicle on a completely level, vibration-free surface.",
        Key::SetupLevelInstr2 => "Zero the level horizon with level calibration.",
        Key::SetupLevelInstr3 => "Run gyroscope and barometer calibrations if needed.",
        Key::SetupLevelTitle => "Level horizon",
        Key::SetupLevelDesc => "Place the vehicle level and keep it still.",
        Key::SetupLevelBtn => "Calibrate level",
        Key::SetupGyroTitle => "Gyroscope (Gyro)",
        Key::SetupGyroDesc => "Captures zero offsets while holding the vehicle still.",
        Key::SetupGyroBtn => "Calibrate gyro",
        Key::SetupBaroTitle => "Barometer",
        Key::SetupBaroDesc => "Zeros ground altitude in a draft-free environment.",
        Key::SetupBaroBtn => "Calibrate barometer",
        Key::SetupCompassInstr1 => "Move away from metal objects and power cables.",
        Key::SetupCompassInstr2 => "Click Start compass calibration.",
        Key::SetupCompassInstr3 => "Slowly rotate the vehicle around all axes (yaw, pitch, roll).",
        Key::SetupCompassInstr4 => {
            "Once complete, accept the calibration and reboot the autopilot."
        }
        Key::SetupCompassProgressTitle => "Calibration progress",
        Key::SetupCompassRebootDesc => {
            "Reboot the autopilot for the new compass offsets to take effect."
        }
        Key::SetupCompassRebootBtn => "Reboot autopilot",
        Key::SetupCompassStartBtn => "Start compass calibration",
        Key::SetupCompassRunningMsg => "Compass calibration in progress... Rotate the vehicle.",
        Key::SetupCompassAcceptBtn => "Accept calibration",
        Key::SetupCompassAcceptTitle => "Accept compass calibration",
        Key::SetupCompassAcceptDesc => {
            "New compass offsets will be saved. An autopilot reboot will be required for changes to take effect."
        }
        Key::SetupCompassSuccessMsg => "Compass calibration completed successfully.",
        Key::SetupCompassMotTitle => "Compass-motor interference (CompassMot)",
        Key::SetupCompassMotDesc => {
            "Measures motor current interference on the compass; the autopilot saves COMPASS_MOT_X/Y/Z and COMPASS_MOTCT."
        }
        Key::SetupCompassMotChkSecured => "Vehicle is secured to the ground",
        Key::SetupCompassMotChkProps => "Props on, nobody near",
        Key::SetupCompassMotChkRc => "RC connected, throttle at minimum",
        Key::SetupCompassMotStartBtn => "Start CompassMot",
        Key::SetupCompassMotConfirmTitle => "Start CompassMot calibration",
        Key::SetupCompassMotConfirmDesc => {
            "With propellers installed, the motors will spin up to 50-75% throttle. Make sure the vehicle is securely tied down and the RC throttle stick is at minimum."
        }
        Key::SetupCompassMotStartingMsg => {
            "Sending CompassMot command to vehicle, waiting for ACK…"
        }
        Key::SetupCompassMotRunInstr => {
            "Raise throttle on your RC transmitter to 50–75%, hold for 5–10 s, lower it to zero, then press “Finish & save”. The motors stay armed until you press it."
        }
        Key::SetupCompassMotWaitingData => "Waiting for COMPASSMOT_STATUS telemetry from vehicle…",
        Key::SetupCompassMotStaleWarn => "No CompassMot messages received from the vehicle for 3 s",
        Key::SetupCompassMotThrottleLabel => "Throttle",
        Key::SetupCompassMotCurrentLabel => "Current",
        Key::SetupCompassMotInterferenceLabel => "Interference",
        Key::SetupCompassMotCompLabel => "Compensation vector",
        Key::SetupCompassMotStopBtn => "Finish & save",
        Key::SetupCompassMotFinishSending => "Sending finish command…",
        Key::SetupCompassMotFinishFailed => {
            "Could not send the finish command. If the motors are spinning, cut the vehicle power:"
        }
        Key::SetupCompassMotStopHint => {
            "Finish sent; the vehicle is stopping the motors and saving the result…"
        }
        Key::SetupCompassMotReadingParams => {
            "Reading COMPASS_MOT_* and COMPASS_MOTCT parameters from vehicle…"
        }
        Key::SetupCompassMotResultTitle => "CompassMot result",
        Key::SetupCompassMotCancelledMsg => "Calibration was cancelled or failed.",
        Key::SetupCompassMotNoParamsMsg => "Could not read COMPASS_MOT_* parameters from vehicle.",
        Key::SetupCompassMotSavedParamsTitle => "Parameters read back from vehicle",
        Key::SetupCompassMotVehicleMsgsTitle => "Vehicle messages (STATUSTEXT)",
        Key::SetupCompassMotDisconnectedErr => {
            "Disconnected — CompassMot progress cannot be verified."
        }
        Key::SetupCompassMotArmedByOther => {
            "Vehicle is armed by another source (no CompassMot data)."
        }
        Key::SetupCompassMotResetBtn => "Reset",
        Key::SetupCompassMotRefreshParamsBtn => "Re-read parameters",
        Key::SetupCompassMotCheckAllHint => "Tick all safety checklist items to enable Start.",
        Key::SetupCompassMotTierGood => "Good (< 30%)",
        Key::SetupCompassMotTierWarn => "Moderate (30–60%)",
        Key::SetupCompassMotTierHigh => "High (> 60%)",
        Key::SetupRcInstr1 => {
            "Turn on the transmitter and ensure the receiver is connected to the autopilot."
        }
        Key::SetupRcInstr2 => {
            "Start stick calibration and move all sticks and switches to their extremes."
        }
        Key::SetupRcInstr3 => {
            "Center the sticks (throttle at minimum) and complete trim and calibration."
        }
        Key::SetupRcInstr4 => "Check reversed channels if needed and save parameters.",
        Key::SetupRcCh3Throttle => "CH3 (Throttle)",
        Key::SetupRcReversed => "Reverse",
        Key::SetupRcStartCalBtn => "Start stick calibration",
        Key::SetupRcSaveTrimBtn => "Save trim points",
        Key::SetupRcFinishCalBtn => "Finish calibration",
        Key::SetupRcMapTitle => "RCMAP stick channel mappings",
        Key::SetupRcSaveBtn => "Save RC parameters",
        Key::SetupRcSaveConfirmDesc => {
            "RCMAP, channel reversals, and stick limits will be written to the autopilot. Physically verify all control axis directions."
        }
        Key::SetupFmInstr1 => "Select the RC channel assigned to your flight mode switch.",
        Key::SetupFmInstr2 => {
            "Toggle the switch through its positions and verify the active slot in the diagram."
        }
        Key::SetupFmInstr3 => "Select the desired flight mode for each slot and save.",
        Key::SetupFmChannelLabel => "Flight mode channel (FLTMODE_CH):",
        Key::SetupFmSlotActive => "Active",
        Key::SetupFmSaveBtn => "Save flight modes",
        Key::SetupFmSavedFeedback => "Flight modes saved.",
        Key::SetupBattInstr1 => {
            "Connect the power module between the battery and autopilot and select the monitor type."
        }
        Key::SetupBattInstr2 => "Enter the nominal capacity (mAh) of your battery.",
        Key::SetupBattInstr3 => {
            "Measure actual voltage with a multimeter and calculate the voltage multiplier."
        }
        Key::SetupBattInstr4 => "Save battery parameters to the autopilot.",
        Key::SetupBattMonitorLabel => "Monitor type (BATT_MONITOR):",
        Key::SetupBattDisabled => "Disabled (0)",
        Key::SetupBattVoltOnly => "Voltage only (3)",
        Key::SetupBattVoltCurr => "Voltage and current (4)",
        Key::SetupBattCapacityLabel => "Capacity (BATT_CAPACITY mAh):",
        Key::SetupBattVoltMultLabel => "Voltage multiplier (BATT_VOLT_MULT):",
        Key::SetupBattAmpPerVltLabel => "Amps per volt (BATT_AMP_PERVLT):",
        Key::SetupBattMeasuredLabel => "Measured voltage (voltmeter):",
        Key::SetupBattMeasuredHint => "e.g. 12.58",
        Key::SetupBattCalcBtn => "Calculate multiplier",
        Key::SetupBattSaveBtn => "Save battery parameters",
        Key::SetupBattSavedFeedback => "Battery parameters saved.",
        Key::SetupFsActionRtlLand => "RTL / Land",
        Key::SetupFsInstr1 => "Enable failsafe actions for radio or ground station link loss.",
        Key::SetupFsInstr2 => "Set low and critical battery voltage thresholds for your battery.",
        Key::SetupFsInstr3 => "Set the geofence maximum altitude limit if needed and save.",
        Key::SetupFsThrEnableLabel => "Throttle failsafe (FS_THR_ENABLE):",
        Key::SetupFsEnabledRtl => "Enabled (RTL)",
        Key::SetupFsEnabled1 => "Enabled (1)",
        Key::SetupFsThrValLabel => "Throttle threshold PWM (FS_THR_VALUE):",
        Key::SetupFsGcsEnableLabel => "GCS failsafe (FS_GCS_ENABLE):",
        Key::SetupFsLowVoltLabel => "Low battery voltage (V):",
        Key::SetupFsCritVoltLabel => "Critical battery voltage (V):",
        Key::SetupFsFenceEnableLabel => "Geofence (FENCE_ENABLE):",
        Key::SetupFsMaxAltLabel => "Maximum altitude (m):",
        Key::SetupFsSaveBtn => "Save failsafe parameters",
        Key::SetupFsSavedFeedback => "Failsafe parameters saved.",
        Key::SetupMotorInstr1 => "Remove all propellers before testing.",
        Key::SetupMotorInstr2 => "While the vehicle is disarmed, select the motor to test.",
        Key::SetupMotorInstr3 => "Set a low throttle percentage and short duration.",
        Key::SetupMotorInstr4 => {
            "Start the test and verify that the motor order matches the diagram."
        }
        Key::SetupMotorArmedErr => "Vehicle is ARMED. Disarm first before running motor test.",
        Key::SetupMotorSelectLabel => "Motor to test",
        Key::SetupMotorFrameDetected => "Frame reported by vehicle",
        Key::SetupMotorFrameWaiting => {
            "Waiting for the frame (FRAME_CLASS / FRAME_TYPE) from the vehicle. Motor test is disabled until it arrives."
        }
        Key::SetupMotorFrameUnsupported => {
            "No motor diagram for this frame type. Motor test is disabled so the wrong motor is never spun."
        }
        Key::SetupMotorTestOrderHint => "ArduPilot test order (clockwise from the nose)",
        Key::SetupIllNoDiagram => "No diagram for this frame",
        Key::SetupMotorThrottleLabel => "Throttle % (Max 20%):",
        Key::SetupMotorDurationLabel => "Duration (Max 5 s):",
        Key::SetupServoArmedWarning => {
            "Vehicle is ARMED. Saving servo parameters, servo test, and relay switching are disabled; disarm first."
        }
        Key::SetupServoMotorConfirmTitle => "Confirm motor output change",
        Key::SetupServoMotorConfirmDesc => {
            "This operation modifies motor output assignments or limits. Incorrect assignment causes motors to spin in the wrong order. Ensure propellers are removed."
        }
        Key::SetupServoNoParams => {
            "No SERVO1..16 parameters found on the vehicle yet. Wait for parameter sync or refresh."
        }
        Key::SetupServoPullingParams => "Reading missing servo parameters from vehicle...",
        Key::SetupServoColOutput => "Output",
        Key::SetupServoColPwm => "Live PWM",
        Key::SetupServoColFunction => "Function",
        Key::SetupServoColMin => "Min",
        Key::SetupServoColTrim => "Trim",
        Key::SetupServoColMax => "Max",
        Key::SetupServoColRev => "Rev",
        Key::SetupServoColTest => "Test",
        Key::SetupServoColStatus => "Status",
        Key::SetupServoMotorLockedTooltip => {
            "Output test is disabled for motor functions; use the Motor Test step instead."
        }
        Key::SetupServoTestBtn => "Test",
        Key::SetupServoTestSend => "Send",
        Key::SetupServoTestClose => "Close",
        Key::SetupServoTestPwmLabel => "Test PWM:",
        Key::SetupServoSaveBtn => "Save",
        Key::SetupServoSavingBtn => "Saving...",
        Key::SetupServoRevertBtn => "Revert",
        Key::SetupServoUnsavedNotice => "There are unsaved servo changes.",
        Key::SetupServoSaveSuccess => "All servo changes confirmed by vehicle.",
        Key::SetupServoSaveFailed => "Some servo parameters failed to write or confirm.",
        Key::SetupServoValidationOrder => {
            "Min < Trim < Max required and values must stay within 800-2200."
        }
        Key::SetupServoRelaysTitle => "Relay outputs (RELAY1..6)",
        Key::SetupServoRelaysEmpty => "No RELAY parameters found on the vehicle.",
        Key::SetupServoRelayOn => "On",
        Key::SetupServoRelayOff => "Off",
        Key::SetupServoRelayPinPrefix => "Pin:",
        Key::SetupServoPwmStreamHint => "Live PWM (5 Hz SERVO_OUTPUT_RAW)",
        Key::SetupEscInstr1 => "Remove all propellers and disconnect the battery.",
        Key::SetupEscInstr2 => "Click Start ESC calibration (ESC_CALIBRATION=3).",
        Key::SetupEscInstr3 => "Unplug the USB cable and connect the battery.",
        Key::SetupEscInstr4 => "When LEDs flash red-blue, unplug and reconnect the battery.",
        Key::SetupEscInstr5 => {
            "Lower the throttle stick all the way down and listen for the confirmation beeps."
        }
        Key::SetupEscExperimentalNotice => {
            "ESC calibration has not been tested on physical hardware yet."
        }
        Key::SetupEscArmedErr => "Vehicle is ARMED. Disarm first before proceeding.",
        Key::SetupEscStartBtn => "Start ESC calibration",
        Key::SetupEscConfirmTitle => "ESC calibration",
        Key::SetupEscConfirmDesc => {
            "ESC_CALIBRATION will be set to 3 and motors may receive maximum throttle signal on next boot."
        }
        Key::SetupIllFront => "Front",
        Key::SetupIllPoseLevelTitle => "Level",
        Key::SetupIllPoseLevelHint => "Place on a level surface",
        Key::SetupIllPoseLeftTitle => "Left side",
        Key::SetupIllPoseLeftHint => "Tilt 90° to the left",
        Key::SetupIllPoseRightTitle => "Right side",
        Key::SetupIllPoseRightHint => "Tilt 90° to the right",
        Key::SetupIllPoseNoseDownTitle => "Nose down",
        Key::SetupIllPoseNoseDownHint => "Point nose straight down",
        Key::SetupIllPoseNoseUpTitle => "Nose up",
        Key::SetupIllPoseNoseUpHint => "Point nose straight up",
        Key::SetupIllPoseBackTitle => "On back",
        Key::SetupIllPoseBackHint => "Flip upside down",
        Key::SetupIllPoseFallbackTitle => "Position",
        Key::SetupIllCalibDone => "Calibration complete",
        Key::SetupIllThrottleYaw => "Throttle / Yaw",
        Key::SetupIllLevel => "Level",
        Key::SetupIllPowerModule => "Power module",
        Key::SetupIllFsRcLoss => "RC loss",
        Key::SetupIllFsGcsLoss => "GCS loss",
        Key::SetupIllFsGeofence => "Geofence",
        Key::SetupIllFsOff => "off",
        Key::SetupIllFsActionLand => "Land",
        Key::SetupIllBattPack => "LiPo pack",
        Key::SetupIllRoll => "Roll",
        Key::SetupIllPitch => "Pitch",
        Key::SetupIllBootloaderConnected => "Bootloader connected",
        Key::SetupIllUsbReady => "USB link ready",
        Key::SetupIllConnectUsb => "Connect USB cable",
        Key::SetupIllWaitingSwitch => "Waiting for switch position",
        Key::SetupIllEscHigh => "High",
        Key::SetupIllEscLow => "Low",
        Key::SetupIllEscStageMax => "Max throttle",
        Key::SetupIllEscStagePower => "Power / Beep",
        Key::SetupIllEscStageMin => "Min throttle",
        Key::SetupIllNoProps => "No props",
        Key::SplashSettingsLoaded => "Settings loaded",
        Key::SplashPreparingMap => "Preparing map",
        Key::SplashConnectingVehicle => "Starting vehicle connection",
        Key::SplashReady => "Ready",

        // Joystick
        Key::JoystickSubtitle => {
            "Gamepad / joystick devices, axis mapping, and MANUAL_CONTROL output"
        }
        Key::JoystickNotSupported => "Joystick not supported",
        Key::JoystickControlTitle => "Joystick control",
        Key::JoystickControlDesc => {
            "When enabled, sends MANUAL_CONTROL to the connected vehicle at 20 Hz (session-only, off by default)"
        }
        Key::JoystickControlActive => "Active · 20 Hz",
        Key::JoystickEnableTooltip => "Enable joystick control",
        Key::JoystickDisableTooltip => "Disable joystick control",
        Key::JoystickActiveBadgeTooltip => "Sending MANUAL_CONTROL via joystick (20 Hz)",
        Key::JoystickDevicesGroup => "Devices",
        Key::JoystickNoDevices => "No joystick or gamepad detected.",
        Key::JoystickDeviceConnected => "Connected",
        Key::JoystickDeviceDisconnected => "Disconnected",
        Key::JoystickMappingGroup => "Axis mapping",
        Key::JoystickSelectDeviceHint => "Select a device above to configure its axis mapping.",
        Key::JoystickApplyMode2 => "Mode 2 defaults",
        Key::JoystickClearMapping => "Clear mapping",
        Key::JoystickAxisNotMapped => "Unassigned",
        Key::JoystickRoll => "Roll",
        Key::JoystickPitch => "Pitch",
        Key::JoystickThrottle => "Throttle",
        Key::JoystickYaw => "Yaw",
        Key::JoystickInvertLabel => "Invert",
        Key::JoystickDeadbandLabel => "Deadband",
        Key::JoystickLiveMonitorGroup => "Live axes and buttons",
        Key::JoystickLiveAxesLabel => "Axis readings",
        Key::JoystickLiveButtonsLabel => "Button states",
        Key::JoystickButtonsReadOnlyNote => {
            "Note: Buttons are monitor-only; they do not trigger arm, mode changes, or commands."
        }
        Key::JoystickGateNoDevice => "No mapped joystick device connected",
        Key::JoystickGateNotMapped => "Throttle axis is not mapped for this device",
        Key::JoystickGateThrottleNotCentered => {
            "Throttle stick is not centered (|thr| must be < 0.1)"
        }
        Key::JoystickToastEnabled => "Joystick control enabled",
        Key::JoystickToastDisabled => "Joystick control disabled",
        Key::JoystickToastDeviceDisconnected => "Joystick disconnected — control stopped",
        Key::JoystickToastLinkLost => "Vehicle link lost — joystick control stopped",
        Key::JoystickToastVehicleDisconnected => "Vehicle disconnected — joystick control stopped",
        Key::JoystickToastVehicleChanged => "Vehicle changed — joystick control stopped",
        Key::JoystickToastAxesStale => "Joystick input stalled — control stopped",
        Key::JoystickToastSendFailed => "Failed to send joystick command — control stopped",
        // Parameters pull method
        Key::ParamsDownloadedViaMavlink => "Downloaded via MAVLink",
        // Analysis - Files (MAVFTP)
        Key::FilesPathLabel => "Path",
        Key::FilesUpBtn => "Up",
        Key::FilesRefreshBtn => "Refresh",
        Key::FilesGoBtn => "Go",
        Key::FilesUploadBtn => "Upload",
        Key::FilesNewFolderBtn => "New folder",
        Key::FilesLuaShortcutBtn => "Lua scripts",
        Key::FilesUploadScriptBtn => "Upload script",
        Key::FilesColName => "Name",
        Key::FilesColType => "Type",
        Key::FilesColSize => "Size",
        Key::FilesColActions => "Actions",
        Key::FilesTypeDir => "Folder",
        Key::FilesTypeFile => "File",
        Key::FilesDownloadBtn => "Download",
        Key::FilesDeleteBtn => "Delete",
        Key::FilesCancelBtn => "Cancel",
        Key::FilesDisconnected => "Vehicle not connected. Connect to a vehicle to browse files.",
        Key::FilesLoading => "Listing folder…",
        Key::FilesEmptyFolder => "This folder is empty.",
        Key::FilesArmedWriteDisabled => "Write and delete actions are locked while armed.",
        Key::FilesNoWritePerm => "You do not have permission to write or delete files.",
        Key::FilesNewFolderTitle => "Create new folder",
        Key::FilesNewFolderLabel => "Folder name:",
        Key::FilesNewFolderPlaceholder => "e.g. scripts",
        Key::FilesNewFolderConfirm => "Create",
        Key::FilesDeleteConfirmTitle => "Confirm delete",
        Key::FilesDeleteConfirmBtn => "Delete permanently",
        Key::FilesScriptsMissingTitle => "Lua scripts folder not found",
        Key::FilesScriptsMissingDesc => {
            "/APM/scripts does not exist on the vehicle yet. Create it?"
        }
        Key::FilesScriptsCreateBtn => "Create folder",
        Key::FilesScriptConfirmTitle => "Confirm Lua script upload",
        Key::FilesScriptConfirmWarning => {
            "This script will run on the flight controller after reboot and can change vehicle behaviour."
        }
        Key::FilesScriptScrEnableNote => {
            "Lua scripting requires SCR_ENABLE=1 on the vehicle (this upload does not modify parameters automatically)."
        }
        Key::FilesScriptUploadConfirmBtn => "Upload script",
        Key::FilesCrcVerified => "CRC32 verified",
        Key::FilesCrcMismatch => "CRC32 verification mismatch",
        Key::FilesCrcUnavailable => "Uploaded (CRC32 unavailable)",
        // Updates
        Key::SettingsGroupUpdates => "Updates",
        Key::SettingsUpdateCheckLabel => "Check for updates",
        Key::SettingsUpdateCheckDesc => {
            "Checks for new releases on startup at most once every 24 hours"
        }
        Key::SettingsUpdatePrereleaseLabel => "Include pre-releases",
        Key::SettingsUpdatePrereleaseDesc => "Includes alpha and beta releases in update checks",
        Key::SettingsUpdateNowLabel => "Release check",
        Key::SettingsUpdateCheckNowBtn => "Check now",
        Key::SettingsUpdateChecking => "Checking…",
        Key::SettingsUpdateViewBtn => "Details",
        Key::UpdateOpenReleasePage => "Open release page",
        Key::UpdateSkipVersion => "Skip this version",
        Key::UpdateNoNotes => "No release notes were provided for this version.",
        Key::UpdateQueuedArmedToast => {
            "Update dialog is deferred while armed — it will open after disarming"
        }
        // Multi-vehicle
        Key::MultiVehicleHeader => "Vehicles",
        Key::MultiVehicleChipTooltip => "Switch active vehicle",

        // MAVLink sharing
        Key::ShareSubtitle => {
            "Share the vehicle link over UDP with other ground stations on the local network"
        }
        Key::ShareGroupConfig => "Sharing settings",
        Key::ShareEnableLabel => "Enable network sharing",
        Key::ShareEnableDesc => "Forwards MAVLink traffic over UDP while connected to a vehicle",
        Key::SharePortLabel => "UDP port",
        Key::SharePortDesc => "Default 14551 (cannot match the session's own UDP port)",
        Key::ShareGcsSysidLabel => "This station's GCS id",
        Key::ShareGcsSysidDesc => {
            "Main station 255. A station connecting through another PC's share should use 254. Applies on reconnect."
        }
        Key::SharePortInvalid => "Port must be a valid number between 1 and 65535",
        Key::ShareModeLabel => "Access mode",
        Key::ShareModeDesc => "Read-only mode permits telemetry and read requests only",
        Key::ShareModeReadOnly => "Read-only",
        Key::ShareModeFullControl => "Full control",
        Key::ShareModeArmedTooltip => {
            "Full control mode can only be enabled while the vehicle is disarmed"
        }
        Key::ShareModeNoPermTooltip => "Flight Control permission is required",
        Key::ShareFullControlConfirmTitle => "Enable full control mode?",
        Key::ShareFullControlConfirmDesc => {
            "Warning: In Full Control mode, other devices on the network can arm, change flight mode, and fly the vehicle."
        }
        Key::ShareReadOnlySysidNotice => {
            "In Read-Only mode, give the other station a different GCS system ID (e.g. 254). Packets with our own system ID (255) are dropped to prevent collision."
        }
        Key::ShareSigningNotice => {
            "This link uses MAVLink2 signing. Clients need their own signing key for commands to be accepted; forwarded packets are not re-signed."
        }
        Key::ShareWaitingConnectNotice => {
            "Sharing is enabled — the UDP server will start automatically once connected to a vehicle."
        }
        Key::ShareGroupAddresses => "LAN addresses and help",
        Key::ShareLanIpsLabel => "This PC's IPv4 addresses",
        Key::ShareNoLanIp => "No LAN IPv4 address found",
        Key::ShareHelpText => {
            "QGroundControl on phone: Add link > UDP > server <ip>:<port>. Another Lunar GCS: udpout:<ip>:<port>"
        }
        Key::ShareGroupTargets => "Extra targets (ip:port)",
        Key::ShareTargetHint => "e.g. 192.168.1.50:14550",
        Key::ShareTargetAddBtn => "Add",
        Key::ShareTargetRemoveBtn => "Remove",
        Key::ShareTargetEmpty => {
            "No extra targets yet. Add addresses to push packets to even before they speak."
        }
        Key::ShareGroupClients => "Connected clients",
        Key::ShareClientsColAddr => "Address",
        Key::ShareClientsColSysid => "SysID",
        Key::ShareClientsColInOut => "In / Out",
        Key::ShareClientsColDropped => "Dropped",
        Key::ShareClientsColLastSeen => "Last seen",
        Key::ShareClientsColAction => "Action",
        Key::ShareKickBtn => "Kick",
        Key::ShareClientsEmpty => "No connected clients yet.",
        Key::ShareClientsDisabled => "Sharing is disabled.",

        // Weather & Airspace
        Key::NavWeather => "Weather",
        Key::NavWeatherHint => "Flight weather, space weather, and airspace",
        Key::WxTitle => "Flight weather & airspace",
        Key::WxSubtitle => {
            "Meteorology, Kp, GNSS satellites, and airspace summary for the connected vehicle"
        }
        Key::WxOptInTitle => "Flight weather & airspace is turned off",
        Key::WxOptInDesc => {
            "When turned on, fetches data from Open-Meteo (MET Norway fallback), NOAA SWPC, CelesTrak, and openAIP. Only the vehicle's position rounded to 0.01 degrees (~1 km) is sent to the weather service; nothing is ever sent to the vehicle."
        }
        Key::WxOptInBtn => "Turn on",
        Key::WxDisabledNotice => {
            "Turned off in Settings. You can turn it on from the Weather page or Settings."
        }
        Key::WxWaitingVehicleFix => "Available once a vehicle is connected with a GPS fix",
        Key::WxNoInternet => "No internet connection",
        Key::WxNoInternetHint => "Request failed or timed out; retrying automatically every 60 s.",
        Key::WxRefreshBtn => "Refresh",
        Key::WxRefreshing => "Refreshing…",
        Key::WxAdvisoryNotice => {
            "Advisory only, not official. Check your local aviation authority and NOTAMs before flying."
        }
        Key::WxShgmLinkBtn => "SHGM UAV (iha.shgm.gov.tr)",
        Key::WxVerdictGo => "Go",
        Key::WxVerdictCaution => "Caution",
        Key::WxVerdictNoGo => "No-Go",
        Key::WxVerdictUnknown => "Unknown",
        Key::WxPresetLabel => "Limit preset",
        Key::WxPresetTeknofest => "TEKNOFEST",
        Key::WxPresetSmallQuad => "Small quad",
        Key::WxPresetCustom => "Custom",
        Key::WxFlightAltLabel => "Flight altitude",
        Key::WxAllLimitsOk => "All evaluated conditions are within configured limits.",
        Key::WxNowTitle => "Current conditions",
        Key::WxWind10m => "Wind 10 m",
        Key::WxWind80m => "Wind 80 m",
        Key::WxWind120m => "Wind 120 m",
        Key::WxWindDir => "Wind direction",
        Key::WxGust => "Gust",
        Key::WxRain => "Rain chance",
        Key::WxTemp => "Temperature",
        Key::WxVisibility => "Visibility",
        Key::WxLowCloud => "Low cloud",
        Key::WxKp => "Kp index",
        Key::WxSats => "Visible satellites",
        Key::WxSunTimes => "Sunrise / sunset",
        Key::WxHourlyTitle => "Hourly forecast (48 h)",
        Key::WxColTime => "Time",
        Key::WxColStatus => "Status",
        Key::WxColWind => "Wind",
        Key::WxColGust => "Gust",
        Key::WxColRain => "Rain",
        Key::WxColTemp => "Temp",
        Key::WxColCloud => "Cloud",
        Key::WxColKp => "Kp",
        Key::WxColSats => "Sats",
        Key::WxAirspaceHereTitle => "Airspace at this position",
        Key::WxAirspaceLayerOff => "Airspace layer is turned off.",
        Key::WxAirspaceLoading => "Loading airspace data…",
        Key::WxAirspaceNoCountryData => "No openAIP airspace export available for this country.",
        Key::WxAirspaceAboveFlightAlt => "(above flight altitude)",
        Key::AirspaceToggleLabel => "Airspace",
        Key::PlanAirspaceCheckTitle => "Airspace check",
        Key::PlanAirspaceNoIssues => "No known airspace overlap (openAIP).",
        Key::PlanAirspaceNoMission => "Add mission waypoints to check airspace.",
        Key::PlanAirspaceNoData => "No airspace data loaded for this area.",
        Key::PlanAirspaceUnknownAltNote => "Altitude unknown, all layers shown.",
        Key::PlanAirspaceCollapseBtn => "Show less",
        Key::WxFooterKp => "Kp: NOAA SWPC",
        Key::WxFooterSats => "Satellites: CelesTrak",
        Key::WxFooterAirspace => "Airspace: © openAIP (CC BY-NC 4.0)",
        Key::SettingsTabWeather => "Weather & airspace",
        Key::SettingsWeatherSubtitle => {
            "Advisory flight weather, Kp, satellites, and openAIP airspace settings"
        }
        Key::SettingsWeatherGroupAccess => "Network & data access",
        Key::SettingsWeatherEnableLabel => "Weather & airspace network access",
        Key::SettingsWeatherEnableDesc => {
            "Fetches Open-Meteo, NOAA, and CelesTrak data using the connected vehicle's position rounded to 0.01 degrees"
        }
        Key::SettingsWeatherAirspaceLabel => "Airspace map layer",
        Key::SettingsWeatherAirspaceDesc => {
            "Shows openAIP zones on Fly and Plan maps and checks mission overlap"
        }
        Key::SettingsWeatherAutoDlLabel => "Auto-download airspace data",
        Key::SettingsWeatherAutoDlDesc => {
            "Downloads openAIP files for countries within 50 km of the vehicle"
        }
        Key::SettingsWeatherGroupUnits => "Units & profile",
        Key::SettingsWeatherWindUnitLabel => "Wind unit",
        Key::SettingsWeatherWindUnitDesc => "Wind speed unit used on the Weather page and Fly chip",
        Key::SettingsWeatherTempUnitLabel => "Temperature unit",
        Key::SettingsWeatherTempUnitDesc => "Temperature unit used on the Weather page",
        Key::SettingsWeatherFlightAltDesc => {
            "Used to pick the closest wind altitude band (10 / 80 / 120 m)"
        }
        Key::SettingsWeatherGroupLimits => "Flight limits",
        Key::SettingsWeatherLimitMaxWind => "Max wind",
        Key::SettingsWeatherLimitMaxGust => "Max gust",
        Key::SettingsWeatherLimitMaxRain => "Max rain chance",
        Key::SettingsWeatherLimitMinTemp => "Min temperature",
        Key::SettingsWeatherLimitMaxTemp => "Max temperature",
        Key::SettingsWeatherLimitMinVis => "Min visibility",
        Key::SettingsWeatherLimitMaxKp => "Max Kp",
        Key::SettingsWeatherLimitMinSats => "Min visible satellites",
        Key::SettingsWeatherGroupSources => "Data sources & attributions",
        Key::GnssIntegrityLabel => "GNSS integrity",
        Key::GnssLevelNormal => "Normal",
        Key::GnssLevelSuspicious => "Suspicious",
        Key::GnssLevelHigh => "High suspicion",
        Key::GnssDisclaimer => "Informational; not a definitive detection.",
        Key::GnssNoReasons => "No active anomaly indicators.",
        // Vehicle-side signing ports
        Key::SigningPortsCardTitle => "Vehicle side",
        Key::SigningPortsConnectPrompt => "Connect and load parameters",
        Key::SigningPortsConnSigned => "This connection: signed",
        Key::SigningPortsConnUnsigned => "This connection: unsigned",
        Key::SigningPortsEmpty => "No telemetry port (MAVn / SERIALx) parameters found.",
        Key::SigningPortsAcceptsUnsignedYes => "Yes",
        Key::SigningPortsAcceptsUnsignedNo => "No",
        Key::SigningPortsAcceptsUnsignedUnknown => "Unknown",
        Key::SigningPortsAcceptsUnsignedDanger => {
            "This port accepts unsigned commands even when signing is enabled"
        }
        Key::SigningPortsCloseBtn => "Disable",
        Key::SigningPortsTagUnicast => "Unicast",
        Key::SigningPortsTagNoForward => "No forward",
        Key::SigningPortsOnlyGcsOn => "On",
        Key::SigningPortsOnlyGcsOff => "Off",
        Key::SigningPortsOnlyGcsUnknown => "Unknown",
        Key::SigningPortsSysidUnknown => "GCS system ID: no data",
        Key::SigningPortsMultiGcsHelp => {
            "When using two team ground stations, assign different sysids inside the range so both count as GCS for failsafe."
        }
        Key::SigningPortsRebootNotice => "Changes take effect after rebooting the vehicle.",
        Key::SigningPortsConfirmTitle => "Disable unsigned MAVLink2",
        Key::SigningPortsRebootBanner => {
            "Reboot required: changes take effect after rebooting the vehicle."
        }
        Key::SigningPortsWriting => "Verifying…",
        Key::SigningPortsChannel0Note => {
            "The first MAVLink channel (usually USB) always accepts unsigned packets, even with signing on; keep that cable physically secure."
        }
        Key::SigningPortsNeedSignedLink => {
            "Make this connection signed first: closing it over an unsigned link could lock this station out after the reboot."
        }
    }
}
