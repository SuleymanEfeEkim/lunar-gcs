# 009b — Parameter renames across ArduCopter versions (found on SITL 4.8-dev)

Verified on Mission Planner SITL (ArduCopter V4.8.0-dev, 1434 params):
- `RTL_ALT` (cm) no longer exists → `RTL_ALT_M` (m). Many params gained unit suffixes (`RTL_SPEED_MS`, `RTL_CLIMB_MIN_M`, `RTL_ALT_FINAL_M`).
- `ARMING_CHECK` no longer exists → `ARMING_SKIPCHK` (bitmask of checks to SKIP; 0 = all checks enforced).
Stable 4.5/4.6 firmware (what a Cube Orange will likely run) still uses the old names. The code must handle both.

## Files you MAY edit
`crates/lunar-core/src/params/*.rs`, `crates/lunar-core/tests/sitl_params.rs`, `crates/lunar-core/src/security/arm_gate.rs` (only if needed), `ui/src/components/params/*` (only the failsafe panel text if needed), i18n files.

## Changes
1. `failsafe_issues`:
   - If `ARMING_CHECK` exists: 0 → danger "Tüm pre-arm kontrolleri kapalı (ARMING_CHECK=0)".
   - Else if `ARMING_SKIPCHK` exists: value ≠ 0 → danger if it is -1 or has all known check bits set, otherwise warn "Bazı pre-arm kontrolleri atlanıyor (ARMING_SKIPCHK=<value>)"; 0 → no issue.
   - If neither exists → warn "Arm kontrol parametresi bulunamadı" (never silently pass).
   - Keep the other checks; for each, if the parameter does not exist on this firmware, do not report it as danger — add a single info-level note listing missing names.
   - Unit tests for: old-firmware set, new-firmware set (SKIPCHK 0 / partial / -1), neither present.
2. Add `params::alias` helper: `fn resolve<'a>(params: &'a HashMap<String,f64>, names: &[&str]) -> Option<(&'a str, f64)>` returning the first existing name. Use it for RTL altitude in `sitl_params.rs` (`["RTL_ALT_M", "RTL_ALT"]`; when using RTL_ALT the value is cm — test adds 100 cm / 1 m accordingly).
3. SITL test prints the failsafe issues found.

## Verify (only these commands, typed exactly)
`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
