# 018 — Firmware upload over USB (Stage 9, SPEC §2.9) ⚠️ safety-critical

User request: flash ArduPilot firmware to the Pixhawk/Cube like Mission Planner, over the USB cable. Read `AGENTS.md`, `docs/SPEC.md` §2.9 (protocol, rules) and §6, `docs/ROADMAP.md` Aşama 9, `crates/lunar-core/src/link/usb_ids.rs`, `crates/lunar-core/src/command.rs` (`reboot_autopilot`), the bridge and the Setup page.

**Licence rule:** implement the bootloader protocol from SPEC §2.9 / public protocol description. Do NOT copy code or comments from ArduPilot's or PX4's `uploader.py`, Mission Planner or QGC.

## Files you MAY create / edit
`crates/lunar-firmware/*` (new crate, add to workspace `[workspace.dependencies]`), `src-tauri/Cargo.toml` + `src-tauri/src/*`, `crates/lunar-core/src/link/usb_ids.rs` (only if needed), `ui/src/components/setup/FirmwareStep.tsx` (new), `ui/src/pages/SetupPage.tsx` + `ui/src/store/setup.ts` (add the step first in the list), `ui/src/lib/*`, i18n, tests.
Allowed new dependencies (all MIT/Apache): `flate2`, `base64`, `serde_json`, `reqwest` with `default-features = false, features = ["rustls-tls", "gzip"]`, `tokio-serial` (already in workspace). Nothing else.

## Core crate `lunar-firmware`
1. **Manifest:** download `https://firmware.ardupilot.org/manifest.json.gz` (cache to `~/.lunaruav/firmware/manifest.json.gz`, max age 24 h; work offline from the cache). Filter: `vehicletype == "Copter"`, `format == "apj"`, `board_id == <board>`, release type OFFICIAL (stable) / BETA / DEV(latest). Return a list of `{ version, release_type, url, git_sha, board_id, platform }`.
2. **APJ:** parse JSON; `image` = base64 → zlib → bytes; check `image_size`; expose `board_id`, `board_revision`, `version`, optional `extf_image` (external flash: refuse with a clear error for now).
3. **Bootloader detection:** list serial ports; a port with ArduPilot bootloader USB id (0x1209:0x5741) or any autopilot id answering GET_SYNC is a bootloader. Flow when a vehicle is connected over USB: send `reboot_autopilot` with param1 = 3 (reboot to bootloader) — add `CommandClient::reboot_to_bootloader()` in lunar-core command.rs (refused while armed), close the MAVLink link, then poll ports for up to 15 s for the bootloader. Also support "kartı şimdi tak" (unplugged board plugged in → bootloader runs ~5 s at power-up).
4. **Protocol (SPEC §2.9):** `INSYNC 0x12`, `EOC 0x20`, `OK 0x10`, `FAILED 0x11`, `INVALID 0x13`; `GET_SYNC 0x21`, `GET_DEVICE 0x22` (BL_REV 1, BOARD_ID 2, BOARD_REV 3, FLASH_SIZE 4), `CHIP_ERASE 0x23`, `PROG_MULTI 0x27` (≤ 252 bytes, length-prefixed, 4-byte aligned, pad with 0xFF), `GET_CRC 0x29`, `REBOOT 0x30`. Support bootloader revisions 2–5. Erase timeout ~20 s, CRC: compute over the image padded with 0xFF to flash size (standard CRC32 as the bootloader uses) and compare.
5. **Rules:** `board_id` of the file must equal the bootloader's BOARD_ID — otherwise refuse (no force option). Image larger than FLASH_SIZE → refuse. Never flash while a MAVLink connection reports armed. Progress events: `Detecting`, `Erasing`, `Programming{pct}`, `Verifying`, `Rebooting`, `Done`, `Failed{reason}`. If anything fails after erase, report "Kart bootloader'da kaldı; tekrar yükleyebilirsiniz" (the bootloader stays because the app CRC is invalid).
6. **Testability:** put the protocol behind a trait `BootloaderPort: AsyncRead + AsyncWrite` and write a **fake bootloader** (in tests) that implements the device side. Unit tests: sync, get_device, erase, program all chunks (check bytes received equal the image), CRC match → reboot, CRC mismatch → Failed, board_id mismatch → refused before erase, image too large → refused, APJ decode (small synthetic apj built in the test), manifest filter (small synthetic JSON).

## Bridge + UI — Setup › Firmware (first step)
- Shows the detected board (from the bootloader or the connected vehicle's AUTOPILOT_VERSION board id if available), the list "Kararlı / Beta / En son" with version numbers from the manifest, and "Dosyadan yükle (.apj)" (path input; no new Tauri plugin).
- Big propeller/power warning; requires USB (if the current link is UDP/TCP/telemetry radio show "Firmware yüklemek için kartı USB kablo ile bağlayın").
- "Yükle" → in-app ConfirmDialog with slide-to-confirm (existing component) → progress bar with the real phases → result from the real CRC/verify step only.
- Hardware is not available yet: everything must be testable with the fake bootloader; in the UI show "Donanım bekliyor — gerçek kartta henüz denenmedi" as a small note under the button.

## Verify (only these commands, typed exactly)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'npm --workspace ui run typecheck', 'npm --workspace ui run lint', 'npm --workspace ui run test'.
