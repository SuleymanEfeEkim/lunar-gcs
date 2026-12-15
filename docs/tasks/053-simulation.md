# 053 — Built-in simulation (SITL) like Mission Planner, shareable on the LAN

## Why
User wants a Mission Planner-style simulation feature: one click downloads ArduPilot SITL,
starts a virtual vehicle at a chosen spot and connects the GCS to it; and the running sim can
be shared on the local network so teammates' GCS (ours, QGC, MP) can connect too.
ROADMAP rule: we don't write a physics sim; we launch ArduPilot SITL.

## Files you may touch
- NEW `crates/lunar-app/src/sim.rs` (+ `pub mod sim;` in lib.rs) — logic, no egui
- NEW `crates/lunar-gcs/src/pages/simulation.rs` (+ register page in `pages/mod.rs`, nav item
  "Simülasyon" with a flask/cube icon in the pill nav, between Analiz and Eklenti)
- `crates/lunar-gcs/src/app.rs` (own a `SimManager`, pass to page, stop sim on exit)
- `crates/lunar-gcs/src/widgets/top_bar.rs` (nav item only), `icons.rs` (constants only)
- `crates/lunar-app/Cargo.toml` (reqwest/sha or similar only if not already in workspace —
  prefer existing workspace deps; any new dep must be MIT/Apache/BSD)
Read first: AGENTS.md, docs/SPEC.md, `docs/design/DESIGN.md`, `crates/lunar-app/src/settings.rs`.

## Logic (`sim.rs`)
- Binaries (Windows): from `https://firmware.ardupilot.org/Tools/MissionPlanner/sitl/`
  channel subfolders `CopterStable/` (default) or root (= latest/dev): `ArduCopter.elf` saved
  as `ArduCopter.exe` + all `cyg*.dll` listed in that folder's `list.json` (or a fixed list:
  cygatomic-1, cyggcc_s-1, cyggcc_s-seh-1, cyggomp-1, cygiconv-2, cygintl-8, cygquadmath-0,
  cygssp-0, cygstdc++-6, cygwin1). Store in `~/.lunaruav/sitl/<channel>/`. Show download
  progress; resume-safe (download to `.part` then rename); keep `build.txt`/`git.txt` to show
  the version. Linux: same folder name scheme but binary `arducopter` from
  `https://firmware.ardupilot.org/Copter/stable/SITL_x86_64_linux_gnu/` (chmod +x).
- Default params: download `copter.parm` from
  `https://raw.githubusercontent.com/ArduPilot/ardupilot/master/Tools/autotest/default_params/copter.parm`
  once, pass with `--defaults`.
- Launch: `ArduCopter.exe -M<frame> -O<lat>,<lon>,<alt>,<heading> -s<speedup>
  --serial0 tcp:0 --defaults <parm> --instance <n>` with working dir = a per-instance folder
  (eeprom kept there; "Sıfırla" deletes it). Frames: quad (`+` / `X` → `quad`), hexa, octa,
  heli, plane/rover later (Copter only now, others greyed "yakında").
  Hidden console window (CREATE_NO_WINDOW). Capture stdout/stderr into a ring buffer (log view).
- Ports: instance n listens TCP 5760+10n. The GCS connects to `tcp:127.0.0.1:5760+10n`
  automatically when started from the page (use the existing connect API).
- **LAN share**: optional toggle. When on, start a small MAVLink forwarder thread in
  lunar-app (tokio) that copies bytes between the SITL TCP connection and a UDP server
  socket bound to `0.0.0.0:<port>` (default 14550, user editable) — every UDP peer that sends
  a packet is added as a client and receives the stream (like mavlink-router's server mode).
  Our GCS's own link also goes through the forwarder in that case so both work at once.
  Show the machine's LAN IPv4 addresses (if-addrs crate already in workspace) as
  "udp:192.168.1.23:14550" copy chips. Warn once that Windows firewall may ask.
- Stop: kill process, close forwarder; also on app exit. Never leave orphans.
- Errors via thiserror, logs via tracing. Unit tests: command line builder, port math,
  frame mapping, URL builder, UDP client registry add/expire (30 s idle).

## Page (`simulation.rs`)
Two columns (≥900 px) / stacked:
- Left card "Simülasyon kur": araç tipi (Copter; others disabled), çerçeve (segmented with
  tiny frame drawings from `widgets/illustrations.rs` if available), sürüm (Kararlı / Geliştirici),
  başlangıç konumu (lat/lon/alt/heading inputs + "Haritadan seç" opens a small walkers map
  picker + preset buttons: "Teknofest alanı", "Mevcut harita merkezi"), hız çarpanı (1x/2x/5x),
  "Ağda paylaş" toggle + port. Primary "Simülasyonu başlat" / danger "Durdur"; ghost "Sıfırla".
- Right card: status (İndiriliyor %, Başlatılıyor, Çalışıyor · sürüm · uptime), connection
  strings to share, and a mono log tail (last 200 lines) with copy.
Everything real: no fake progress; disabled states with hover reasons.

## Rules
- AGENTS.md. No unwrap/expect outside tests. Never block the UI thread (downloads/process on
  tokio). Must fit 1024x600. Keep Turkish UTF-8.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`, `cargo test -p lunar-app`.
  Write only inside the repo, relative paths. Edit in place.
