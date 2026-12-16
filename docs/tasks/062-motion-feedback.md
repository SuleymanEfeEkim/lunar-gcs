# 062 — Better page transition + press/hover animation on every control

User feedback on 060: "the page transition is quite bad; every button press needs a proper animation".
Today (060): the new page fades in over 180 ms with a 14 px slide. It feels like a flicker, not a
transition, and buttons give no press feedback. UI-only; nothing sent to the vehicle changes.

All motion is skipped when `settings.reduce_motion` is true or the app runs with `--screenshot`
(already wired in `app.rs`; reuse the same checks). Every animation must request repaints only while
running. Use `ctx.animate_value_with_time` / `animate_bool_with_time` (keyed by widget id) where possible.
Durations: hover 120 ms, press 90 ms in / 160 ms out, page 280 ms, dialogs 180 ms, toasts 220 ms.
Easing: ease-out cubic/quint (add a tiny `theme::ease_out_quint` helper next to the 060 one).

## A. Page transition (`crates/lunar-gcs/src/app.rs`)
Replace the 060 effect with:
- duration 280 ms, ease-out quint;
- new page: opacity 0 → 1, slide 36 px in the travel direction (index order of the nav), and scale
  0.985 → 1.0 around the page center, using `ui.with_visual_transform(TSTransform, ...)` (egui 0.33).
  Clip to the central rect so nothing draws over the header.
- a soft accent "sweep": a 2 px line under the header that grows from the clicked tab toward the
  page center and fades out within the same 280 ms (painted on the header bottom edge).
- If the user switches again mid-animation, start from the current eased position (no jump back to 0).
- Map pages (Fly, Plan) must not reload tiles or lose map position because of the transform.

## B. Navigation pill (`widgets/nav_rail.rs`, `widgets/shared.rs::pill_nav_item`)
- The active background pill and its underline glow **slide** from the old tab to the new one
  (animate x and width, 220 ms ease-out), instead of jumping. Draw the moving highlight once behind the
  items; items only draw icon/label.
- Hover: background fades in (120 ms), icon lifts 1 px.
- Press: whole item scales to 0.94 (visual transform) and springs back.

## C. Press + hover feedback for all buttons
One helper in `widgets/shared.rs`, e.g. `fn press_feedback(ui, response, rect)` /
`fn animated_button_frame(...)`, used by every custom button helper:
`primary_button`, `secondary_button`, `danger_button`, `icon_button`, `float_icon_button`,
`ghost_button(_enabled)`, `round_icon_button`, `segmented_control`, `tab_bar`, `popup_menu_item`,
`dialog_close_button`, `toast_close_button`, `ghost_close_button`, `toggle_switch`.
- Hover: fill/stroke colors blend over 120 ms (no instant swap).
- Press (`is_pointer_button_down_on()`): content scales to 0.96 and the fill darkens/brightens ~8 %;
  release springs back over 160 ms. A click also emits a short ripple: an expanding, fading circle from
  the pointer position clipped to the button shape (≤ 300 ms). Keep it subtle on small icon buttons.
- `segmented_control` / `tab_bar`: the selected background slides between options (like the nav pill).
- `toggle_switch`: knob slides and the track color blends (160 ms).
- Disabled buttons: no hover/press animation.
- For plain egui widgets used directly (`ui.button`, checkboxes, combo boxes, sliders) set global style in
  `theme.rs`: `style.animation_time = 0.12`, and `visuals.widgets.active.expansion = -1.0`,
  `hovered.expansion = 0.5` so they visibly "press in".

## D. Dialogs, popups, toasts
- `shared::modal` / `modal_with` and `widgets/confirm_dialog.rs`: scrim fades in, dialog scales 0.96 → 1 and
  fades in (180 ms). Closing may be instant.
- `popup_frame` users (dropdowns, mode menu, connection menu): fade + 6 px drop-in (140 ms) when opened.
- `toast_banner`: slides in from the right + fades (220 ms); fades out before removal if the code knows
  the expiry time (otherwise only the entry animation).
- Collapsible cards that already expand/collapse (e.g. Vehicle card collapse): animate height if the
  widget already has a stable id; skip if it would need a layout rewrite.

## Files you may touch
- `crates/lunar-gcs/src/app.rs`, `theme.rs`
- `crates/lunar-gcs/src/widgets/{shared,nav_rail,top_bar,confirm_dialog,mode_menu,connection_bar,fly_tools}.rs`
Nothing else. No new dependencies. No i18n changes needed (if one is, add both tr and en).

## Rules
- AGENTS.md. No unwrap/expect outside tests.
- No behavior change: same responses returned (`clicked()` etc. must still fire exactly once per click;
  slide-to-confirm and confirm dialogs keep their logic; buttons must still be clickable during animations).
- Hit-testing must match what the user sees once the animation ends; never leave a widget transformed.
- Idle CPU: when nothing animates, the app must not repaint continuously.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`. Write only inside the repo, relative paths.

## Done when
- Page switch: smooth 280 ms slide+fade+scale with a moving nav highlight; no flicker.
- Every custom button shows hover blend, press scale, and ripple; toggles and segmented controls slide.
- Dialogs/popups/toasts animate in. Reduce motion disables all of it.
- fmt, clippy (-D warnings) and workspace tests pass.
