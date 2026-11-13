# 038b — Parameters page: failsafe box collapsed on short windows

Small, single-file task. Do it in one pass; do not read other files except `crates/lunar-gcs/src/pages/parameters.rs`.

## File you MAY edit
`crates/lunar-gcs/src/pages/parameters.rs` only.

## Change (exactly this)
- `ParametersPageState` (around line 39) has `failsafe_collapsed: bool`. Add `failsafe_collapse_initialized: bool` (default false).
- At the start of `render_parameters_page` (line 65): if `!state.failsafe_collapse_initialized`, set `state.failsafe_collapsed = ui.ctx().screen_rect().height() < 800.0;` and `state.failsafe_collapse_initialized = true;`. After that the user's chevron click (around line 265) decides; never override it again.
- Nothing else.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo build -p lunar-gcs'. Then stop.
