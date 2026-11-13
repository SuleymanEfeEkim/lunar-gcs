# 039 — Plugin developer guide + README section

Write the documentation a plugin author needs. Documentation only: no code changes.

## Files you MAY create / edit
`docs/PLUGINS.md` (new), `README.md`. Forbidden: everything else.

## Read first (sources of truth — document what the code really does, never invent API)
`docs/SPEC.md` (plugin protocol section), `docs/ROADMAP.md` (plugin sections), `crates/lunar-plugin-host/src/**`, `crates/lunar-plugin-sdk/src/**`, the example plugins under `plugins/` (ornek-a, ornek-b: their `plugin.toml` and source), `crates/lunar-app/src/plugins.rs`. If something in SPEC/ROADMAP is not implemented in the code, list it under "Henüz uygulanmadı" instead of documenting it as working.

## docs/PLUGINS.md (Turkish, plain language, code samples in Rust)
1. Eklenti nedir: separate process, stdin/stdout JSON-RPC, what plugins can and can never do (failsafe, geofence, arming, calibration parameters are off limits).
2. Hızlı başlangıç: create a plugin from zero in 5 steps (folder layout, `plugin.toml`, `Cargo.toml` using `lunar-plugin-sdk`, minimal `main.rs`, where to put it so the GCS finds it, how to see it on the Eklentiler page).
3. `plugin.toml` reference: every field the manifest parser accepts, with types, required/optional, example.
4. Bağımlılıklar: by name + semver range, by capability, optional dependencies, cycle rejection, start order, what happens when a dependency is disabled or crashes.
5. İzinler: every permission name the host knows, what it allows, which need user approval.
6. JSON-RPC API reference: every method and notification in both directions (host → plugin, plugin → host) with the exact JSON shape of params and result, and error codes. Generate this from the code.
7. SDK reference: the public types and functions of `lunar-plugin-sdk` with a short example each.
8. Test etme: how the example plugins are tested; how to run a plugin by hand.
9. Henüz uygulanmadı: features described in SPEC/ROADMAP that the code does not have yet (for example drone-side plugins via Lunar Agent, plugin UI panels in the native app, Python SDK if missing).

## README.md
Add a short "Eklenti geliştirme" section (5–10 lines) that says what a plugin is and links to docs/PLUGINS.md. Do not rewrite the rest of the README.

## Verify
No cargo command is needed. If you want to check nothing broke, the only allowed command is 'cargo test --workspace'.
