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
        Key::SettingsMapGroupCache => "Offline cache",
        Key::SettingsMapTileCacheLabel => "Tile cache",
        Key::SettingsMapTileCacheDesc => "Offline map tiles stored on disk",
        Key::SettingsMapClearCache => "Clear cache",
        Key::SettingsMapCacheCleared => "Cache cleared",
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
    }
}
