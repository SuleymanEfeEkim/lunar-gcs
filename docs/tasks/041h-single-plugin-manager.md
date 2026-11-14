# 041h — One PluginManager for the whole app

Root cause found by the reviewer: `PluginsPageState::default()` (crates/lunar-gcs/src/pages/plugins.rs ~line 30) creates its OWN `PluginManager::new()`, while `LunarGcsApp` (app.rs ~line 253) has the real `plugin_manager` that starts plugins and drains host calls. So the page shows the second manager's states ("Hazır") instead of the real ones (Error), and pressing "Başlat" on the page would start a second copy of the plugin in a second runtime.

## Read ONLY
`crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/app.rs` (fields, `new`, the Plugins page call ~line 561, and wherever `plugin_manager` is used), `crates/lunar-app/src/plugins.rs` (public API only).

## Files you MAY edit
`crates/lunar-gcs/src/pages/plugins.rs`, `crates/lunar-gcs/src/app.rs`.

## Changes
1. Remove the `manager` field from `PluginsPageState`; it keeps only UI state (cached `plugins`, `states`, selection, search, dialogs, `last_states_refresh`, errors, expanded logs). `Default` must not create a manager.
2. `render_plugins_page(ui, state, manager: &PluginManager, session, colors)` — app.rs passes `&self.plugin_manager`. Every former `state.manager.x()` becomes `manager.x()`. `reload` takes `manager: &PluginManager`.
3. First render (empty cache) loads `plugins` and `states` from the passed manager; afterwards refresh states at most twice per second as today.
4. The state badge in each row must use the colors already defined for the detail panel (Hata → danger on danger_bg, Çalışıyor → ok on ok_bg, etc.) and show the reason line for Error/Crashed/Waiting/MissingDeps under the description.
5. Grep for any other `PluginManager::new()` in crates/lunar-gcs and remove it (only app.rs may construct one).

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo test --workspace', 'cargo build -p lunar-gcs'.
