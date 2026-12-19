# 092 — Vehicle-side signing status per telemetry port (MAVn_OPTIONS, MAV_GCS_SYSID)

## Why
Signing on the GCS is only half the story. On ArduPilot a telemetry port can still **accept
unsigned MAVLink2** if bit 0 of its `MAVn_OPTIONS` is set — an attacker on that radio can then
command the vehicle even though "signing is on". Pilots never see this today. Show it, explain it,
and let the pilot close the hole (safe direction only).

Verified on ArduCopter 4.7.4 SITL (19 Dec 2026, params exist with these names; descriptions in
`crates/lunar-core/assets/apm.pdef.xml`):
- `MAV1_OPTIONS` … `MAVn_OPTIONS` bitmask: 0 Accept unsigned MAVLink2 · 1 Don't forward · 2 Ignore
  Streamrate · 3 Forward bad-CRC packets · 4 Unicast. **Reboot required.**
- `MAV_GCS_SYSID` (default 255), `MAV_GCS_SYSID_HI` (default 0): which source sysids count as a GCS
  (failsafe, RC override). If `HI >= SYSID` the whole range counts.
- `MAV_OPTIONS` bit 0: accept MAVLink **only** from that GCS sysid range.
- Channel mapping: MAV1 = the first `SERIALx` (x = 0,1,2…) whose `SERIALx_PROTOCOL` is 1 or 2
  (MAVLink1/2), MAV2 the second one, and so on. (SITL: SERIAL0/1/2 = 2 → MAV1/2/3.)

## Core logic — new `crates/lunar-app/src/signing_ports.rs` (+ `pub mod signing_ports;` in lib.rs)
Pure functions over a `&dyn Fn(&str) -> Option<f64>` param lookup (or the existing param list type),
fully unit-tested:
```rust
pub struct PortSigningInfo {
    pub channel: u8,              // n of MAVn
    pub serial: Option<u8>,       // x of SERIALx, None if mapping unknown
    pub options: Option<u32>,     // MAVn_OPTIONS, None if not loaded
    pub accepts_unsigned: Option<bool>,
    pub no_forward: bool, pub unicast: bool,
}
pub fn port_signing_report(get: &dyn Fn(&str) -> Option<f64>) -> Vec<PortSigningInfo>;
pub struct GcsIdPolicy { pub sysid: Option<u32>, pub sysid_hi: Option<u32>, pub only_gcs_ids: Option<bool> }
pub fn gcs_id_policy(get: &dyn Fn(&str) -> Option<f64>) -> GcsIdPolicy;
pub fn gcs_id_range(p: &GcsIdPolicy) -> Option<(u32, u32)>;          // (lo, hi) per the rule above
/// True when MAV_OPTIONS bit 0 is set and our own sysid (255) is outside the range → this GCS would be locked out.
pub fn would_lock_out(p: &GcsIdPolicy, our_sysid: u8) -> bool;
```

## UI — Settings → İmza anahtarları (`crates/lunar-gcs/src/pages/settings.rs`, may move the new
section into a new file `crates/lunar-gcs/src/widgets/signing_ports.rs`)
New card **"Araç tarafı / Vehicle side"** under the key list, only when connected and parameters are
loaded (otherwise one muted line: "Bağlanın ve parametreleri yükleyin" + the existing pull-params action
if one is easily reachable).
1. Line: this connection is signed / unsigned (from the session's existing signing state).
2. Table, one row per MAVn: `MAVn · SERIALx · İmzasız kabul: Evet/Hayır · (Unicast / No forward tags)`.
   Rows with `accepts_unsigned == Some(true)` in danger colour with the text
   "Bu port imza açıkken de imzasız komut kabul ediyor".
   Button **"Kapat"** on such a row → confirm dialog (existing `confirm_dialog` widget): explains the
   bit, that a **reboot is required**, and that unsigned devices on that port (e.g. an OSD or an old
   GCS) will stop working → on confirm, write `MAVn_OPTIONS` with bit 0 cleared (keep the other bits)
   using the same param-set path the Parameters page uses; show success **only after the PARAM_VALUE
   echo** (rule: no fake confirmations), then the existing "reboot required" hint/banner if there is one.
   Never offer to *set* bit 0 here.
3. GCS sysid block (read-only in v1): "GCS sistem ID: 255" or "GCS sistem ID aralığı: 250–255", and
   "Sadece bu ID'lerden MAVLink kabul: Açık/Kapalı". If `would_lock_out` → danger line "Bu GCS (ID 255)
   aralık dışında; MAV_OPTIONS açıkken araç bu istasyonu dinlemez". Short help text: with two team
   ground stations use different sysids inside the range so both count as GCS for failsafe.
4. One info line: "Değişiklikler araç yeniden başlatılınca geçerli olur."

Permissions: the card is shown to the roles that can see the keys tab today; the "Kapat" button only
to roles allowed to write parameters (reuse the existing permission check used by the Parameters page).

All text via i18n (`crates/lunar-gcs/src/i18n/{mod.rs,tr.rs,en.rs}`), fits 1024x600.

## Files you may change (nothing else)
- `crates/lunar-app/src/signing_ports.rs` (new), `crates/lunar-app/src/lib.rs` (one `pub mod` line)
- `crates/lunar-gcs/src/pages/settings.rs`, `crates/lunar-gcs/src/widgets/signing_ports.rs` (new),
  `crates/lunar-gcs/src/widgets/mod.rs` (one line), `crates/lunar-gcs/src/i18n/{mod.rs,tr.rs,en.rs}`

## Acceptance
1. Unit tests for `signing_ports.rs`: SITL mapping (SERIAL0..2 = 2, SERIAL3/4 = 5 → MAV1..3), gaps
   (SERIAL1 = 0 → MAV2 is SERIAL2), bit decoding, missing params → `None`s, range rule (HI < SYSID → single
   id; HI ≥ SYSID → range), `would_lock_out` cases.
2. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.
3. No unwrap/expect in non-test code. Param write only for clearing bit 0, only after confirm, success only on PARAM_VALUE.
4. (Claude) SITL: set `MAV3_OPTIONS=1` with lunar-cli → row shows danger; "Kapat" → PARAM_VALUE 0 → row ok
   after reboot; restore SITL params afterwards.

Follow AGENTS.md. Only relative paths inside the repo. Allowed commands exactly as in docs/tasks/_run.md.
