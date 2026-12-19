# 093 — Python plugin SDK (single file) + 3 ready-to-copy templates

## Goal
The host already starts Python plugins (`[entrypoint] main_py = "main.py"` → `python` on Windows,
`python3` elsewhere; see `crates/lunar-plugin-host/src/process.rs`). There is no Python SDK and no
example, so nobody uses it. Add a tiny, **standard-library-only** SDK and three short, real,
useful templates so a team can write a plugin in 15–30 lines.

## A. SDK — `sdk/python/lunar_plugin.py` (new, stdlib only, Python ≥ 3.8, no third-party imports)
Mirror the protocol in `docs/PLUGINS.md` §5 and the Rust SDK (`crates/lunar-plugin-sdk/src/lib.rs`):
newline-delimited JSON-RPC 2.0 over stdin/stdout, UTF-8, one message per line; **stdout is protocol
only** (all logging goes to stderr via a `log()` helper); handle `initialize` (store `data_dir`,
`lang`, plugin id; reply with the same result shape the Rust SDK returns), `start`, `ping`,
`shutdown` (reply, then exit cleanly), `bus.event`. Malformed lines → `PARSE_ERROR` reply when the id
is known, never crash. A reader thread + a queue so calls to the host (`bus.subscribe`, `ui.notify`,
`param.get`) can wait for their responses (match by id, timeout → exception) while events keep
flowing — avoid the deadlock the Rust SDK fixed in task 041d2.

Public API (keep it this small):
```python
from lunar_plugin import Plugin

p = Plugin()

@p.on_start
def start(ctx):            # ctx.data_dir (pathlib.Path), ctx.lang ("tr"/"en"), ctx.is_english
    p.subscribe_telemetry(max_hz=2)

@p.on_telemetry
def telem(t):              # t: dict with the documented telemetry keys (alt_rel, battery_voltage, armed, ...)
    ...

p.notify(level, text)      # level: "info" | "warning" | "error"  → ui.notify
p.log(text)                # stderr
p.run()                    # blocks until shutdown
```
Also `p.on_event(topic)` decorator for other bus topics and `p.call(method, params, timeout=5.0)`.

## B. Templates — `sdk/python/examples/<id>/` (each: `plugin.toml` + `main.py`, ≤ ~40 lines of Python)
Each `plugin.toml` sets `main_py = "main.py"`, `permissions = ["telemetry_read"]` only (no vehicle
commands, no `param.set`), Turkish name/description, and a short `[settings]` file where it makes
sense. The `main.py` imports the SDK via a 2-line `sys.path` insert pointing to `../../` **and** works
when `lunar_plugin.py` is copied next to `main.py` (document both).
1. `merhaba-python` — logs every arm/disarm and mode change, sends an `info` notify "Arm edildi" /
   "Disarm edildi" (English when `ctx.is_english`). The 15-line "hello world".
2. `pil-gunlugu` — per-flight battery logger: on arm opens `<data_dir>/pil/<UTC>.csv` with
   `t_s, voltage, current, remaining, alt_rel`, closes on disarm; at disarm notifies used mAh (if the
   telemetry provides it) and min voltage. Low-cell warning: `[settings] pil.toml` → `hucre_sayisi`,
   `min_hucre_v` (default 3.5); warns once per 30 s when `voltage / hucre_sayisi < min_hucre_v`.
3. `eve-uzaklik` — distance-from-home watcher: uses `dist_home_m` (or computes from home_lat/lon and
   lat/lon if missing), `[settings] uzaklik.toml` `uyari_m` (default 400) → warning once when crossing,
   again only after coming back under 90 % of it.

## C. Tests (so CI proves they really run)
New `crates/lunar-plugin-host/tests/python_templates.rs`: for each template, if a Python interpreter
is available (`python3 --version` / `python --version` succeeds) start it through the **real host
process code** (the same path `process.rs` uses), send `initialize` (temp data dir) + `start`, feed
two telemetry `bus.event`s (disarmed → armed), assert the plugin answers `ping`, sends the expected
`ui.notify`/`bus.subscribe`, and exits cleanly on `shutdown`. If no interpreter is found the test
prints "python not found, skipping" and passes (the Windows dev PC has no Python; GitHub's Linux
runner does). No `unwrap` restrictions in tests.

## D. Docs
`docs/PLUGINS.md`: new section "Python ile eklenti (5 dakikada)" — copy a template folder to
`~/.lunaruav/plugins/<id>/`, copy `lunar_plugin.py` next to `main.py`, restart / Eklentiler → yenile.
Keep it short; link the three templates. Update the outdated "Planlanan" wording in §1 headings only if
it is clearly wrong now (the protocol is implemented).

## Files you may change (nothing else)
- `sdk/python/**` (new), `crates/lunar-plugin-host/tests/python_templates.rs` (new),
  `crates/lunar-plugin-host/Cargo.toml` (dev-dependencies only, if really needed), `docs/PLUGINS.md`

## Acceptance
1. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass
   (Python tests skip locally).
2. SDK uses only the standard library; stdout carries only JSON-RPC lines.
3. Templates have only `telemetry_read`.

Follow AGENTS.md. Only relative paths inside the repo. Allowed commands exactly as in docs/tasks/_run.md.
You cannot run Python yourself — write it carefully and keep it simple.
