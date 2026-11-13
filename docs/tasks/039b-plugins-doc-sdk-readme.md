# 039b — docs/PLUGINS.md: honesty fix + quick start + README

Documentation only, no code changes. Read ONLY: `docs/PLUGINS.md`, `crates/lunar-plugin-host/src/host.rs`, `crates/lunar-plugin-host/src/state.rs`, `crates/lunar-plugin-sdk/src/lib.rs`, `plugins/ornek-a/plugin.toml`, `plugins/ornek-b/plugin.toml`, `README.md`.

## Files you MAY edit
`docs/PLUGINS.md`, `README.md`. Nothing else.

## Facts measured by the reviewer (the doc must match these)
- `PluginHost` today ONLY scans folders, parses `plugin.toml`, resolves dependencies (name + semver, capabilities, optional, cycle rejection, topological order) and tracks `PluginState`. Enable/disable cascades to dependents.
- `start_plugin` / `stop_plugin` in host.rs are empty stubs: NO plugin process is started, there is NO stdin/stdout JSON-RPC traffic yet, no heartbeat, no crash detection.
- `lunar-plugin-sdk` is an empty placeholder crate (one doc comment). It has NO public types or functions.
- `plugins/ornek-a` and `plugins/ornek-b` contain only `plugin.toml` (no code); they exist to test dependency resolution.

## Changes
1. At the very top of docs/PLUGINS.md, right under the title, add a short warning box (blockquote) in Turkish: "Durum: manifest okuma ve bağımlılık çözümü çalışıyor. Eklenti süreci başlatma, JSON-RPC iletişimi ve SDK henüz yazılmadı; 5. bölüm planlanan protokoldür (SPEC 4)."
2. Section 1 "Eklenti Nedir": where it describes processes/JSON-RPC, make clear this is the planned design.
3. Section 5 heading: rename to "5. JSON-RPC API (planlanan — henüz uygulanmadı)" and add one sentence under it that the shapes come from docs/SPEC.md section 4 and may change. Do NOT delete the content.
4. In section 3, remove or mark as planned any claim about crash handling, heartbeats or "Crashed" transitions actually happening at runtime (the enum exists, nothing sets Crashed yet).
5. Replace the line `<!-- 039b continues here -->` with:
   - "6. Bugün bir eklenti nasıl eklenir" — folder under `plugins/<id>/`, write `plugin.toml` (use ornek-a/ornek-b as real examples, quote them verbatim), it appears on the Eklentiler page with its dependency state. Say plainly that the plugin's code is not run yet.
   - "7. SDK" — one paragraph: `lunar-plugin-sdk` is a placeholder; nothing to import yet.
   - "8. Henüz uygulanmadı" — bullet list: process start/stop, JSON-RPC, heartbeat/crash detection, SDK, plugin UI panels in the native app, drone-side plugins via Lunar Agent, permission enforcement at runtime.
6. README.md: add a short "Eklenti geliştirme" section (5–8 lines) linking docs/PLUGINS.md and stating the same current status in one sentence. Do not change the rest of the README.

Never invent API. Stop after writing; no cargo command is needed.
