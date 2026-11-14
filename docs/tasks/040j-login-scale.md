# 040j — Login screen scales with the window

The user approved the login screen exactly as it looks in a 1024x600 window ("her şeyin boyutu mükemmel") but in a full-screen window (1920x1080) everything is small with empty space around it. Scale the whole login screen proportionally instead of re-laying it out.

## Read ONLY
`crates/lunar-gcs/src/app.rs` (the `update` function: the block that shows only the login screen and returns early).

## File you MAY edit
`crates/lunar-gcs/src/app.rs` only.

## Change
- Add a field `pre_login_zoom: Option<f32>` to `LunarGcsApp` (init None).
- In the login-only branch, BEFORE drawing: compute the window size at zoom 1.0 as `base = ctx.screen_rect().size() * ctx.zoom_factor()`; `target = (base.x / 1024.0).min(base.y / 600.0).clamp(1.0, 1.75)`. If `pre_login_zoom` is None, store `Some(ctx.zoom_factor())`. If `(ctx.zoom_factor() - target).abs() > 0.01` call `ctx.set_zoom_factor(target)` and `ctx.request_repaint()`.
- When the login screen is NOT shown and `pre_login_zoom` is Some(z): `ctx.set_zoom_factor(z)`, set it back to None (restore once, right after login).
- Nothing else changes; the login screen itself keeps its 1024x600 layout.

## Verify (only these commands, typed exactly, foreground)
'cargo fmt --all', 'cargo clippy --workspace --all-targets -- -D warnings', 'cargo build -p lunar-gcs'.
