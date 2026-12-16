#![allow(dead_code)]
//! Icon glyphs (Phosphor icon font, MIT). One place for every icon so the UI never uses emoji
//! or symbols that the text font may not contain (DESIGN.md §10).

use egui_phosphor::regular as ph;

// Navigation
pub const FLY: &str = ph::PAPER_PLANE_TILT;
pub const PLAN: &str = ph::MAP_TRIFOLD;
pub const SETUP: &str = ph::WRENCH;
pub const PARAMS: &str = ph::SLIDERS_HORIZONTAL;
pub const ANALYSIS: &str = ph::CHART_LINE;
pub const SIMULATION: &str = ph::FLASK;
pub const PLUGINS: &str = ph::PUZZLE_PIECE;
pub const SETTINGS: &str = ph::GEAR;

// Fly tools
pub const POWER: &str = ph::POWER;
pub const TAKEOFF: &str = ph::AIRPLANE_TAKEOFF;
pub const LAND: &str = ph::AIRPLANE_LANDING;
pub const HOME: &str = ph::HOUSE;
pub const PLAY: &str = ph::PLAY;
pub const PAUSE: &str = ph::PAUSE;
pub const STOP: &str = ph::STOP;
pub const MODE: &str = ph::COMPASS;

// Status indicators
pub const AIRCRAFT: &str = ph::AIRPLANE_TILT;
pub const TRAFFIC: &str = ph::AIRPLANE;
pub const BATTERY: &str = ph::BATTERY_FULL;
pub const BATTERY_LOW: &str = ph::BATTERY_LOW;
pub const BATTERY_CRIT: &str = ph::BATTERY_WARNING;
pub const GPS: &str = ph::GPS_FIX;
pub const EKF: &str = ph::PULSE;
pub const LINK: &str = ph::BROADCAST;
pub const BELL: &str = ph::BELL;
pub const SOUND_ON: &str = ph::SPEAKER_HIGH;
pub const SOUND_OFF: &str = ph::SPEAKER_SLASH;
pub const CONNECT: &str = ph::PLUGS_CONNECTED;
pub const DISCONNECT: &str = ph::PLUGS;

// Generic
pub const USER: &str = ph::USER;
pub const CLOSE: &str = ph::X;
pub const CHECK: &str = ph::CHECK;
pub const WARNING: &str = ph::WARNING;
pub const LOCK: &str = ph::LOCK;
pub const DOWNLOAD: &str = ph::DOWNLOAD_SIMPLE;
pub const SAVE: &str = ph::FLOPPY_DISK;
pub const COMPARE: &str = ph::SCALES;
pub const SEARCH: &str = ph::MAGNIFYING_GLASS;
pub const COPY: &str = ph::COPY;
pub const CARET_RIGHT: &str = ph::CARET_RIGHT;
pub const CARET_LEFT: &str = ph::CARET_LEFT;
pub const CARET_DOWN: &str = ph::CARET_DOWN;
pub const CARET_UP: &str = ph::CARET_UP;
pub const UNDO: &str = ph::ARROW_COUNTER_CLOCKWISE;
pub const CLOCK: &str = ph::CLOCK;
pub const ARROW_RIGHT: &str = ph::ARROW_RIGHT;
pub const ARROW_LEFT: &str = ph::ARROW_LEFT;
pub const ARROW_UP: &str = ph::ARROW_UP;
pub const ARROW_DOWN: &str = ph::ARROW_DOWN;
pub const PLUS: &str = ph::PLUS;
pub const MINUS: &str = ph::MINUS;
pub const LOCATE: &str = ph::CROSSHAIR;
pub const REFRESH: &str = ph::ARROWS_CLOCKWISE;
pub const COMPASS: &str = ph::COMPASS;
pub const CPU: &str = ph::CPU;
pub const GAUGE: &str = ph::GAUGE;
pub const RADIO: &str = ph::RADIO_BUTTON;
pub const SHIELD_WARNING: &str = ph::SHIELD_WARNING;
pub const HARD_DRIVE: &str = ph::HARD_DRIVE;
pub const FAN: &str = ph::FAN;
pub const INFO: &str = ph::INFO;
pub const PENCIL: &str = ph::PENCIL_SIMPLE;
pub const TRASH: &str = ph::TRASH;
pub const FOLDER: &str = ph::FOLDER;
pub const FOLDER_OPEN: &str = ph::FOLDER_OPEN;
pub const KEY: &str = ph::KEY;
pub const CHART_BAR: &str = ph::CHART_BAR;
pub const ACTIVITY: &str = ph::ACTIVITY;
pub const FILE_TEXT: &str = ph::FILE_TEXT;
pub const SHIELD_CHECK: &str = ph::SHIELD_CHECK;
pub const SHIELD: &str = ph::SHIELD;
pub const SLIDERS: &str = ph::SLIDERS;
pub const MAP_PIN: &str = ph::MAP_PIN;
pub const EYE: &str = ph::EYE;
pub const EYE_SLASH: &str = ph::EYE_SLASH;
pub const CIRCLE: &str = ph::CIRCLE;
pub const VIDEO_CAMERA: &str = ph::VIDEO_CAMERA;
pub const UPLOAD: &str = ph::UPLOAD_SIMPLE;
pub const STACK: &str = ph::STACK_SIMPLE;

// Window controls
pub const WIN_MINIMIZE: &str = ph::MINUS;
pub const WIN_MAXIMIZE: &str = ph::SQUARE;
pub const WIN_RESTORE: &str = ph::COPY;
pub const WIN_CLOSE: &str = ph::X;
