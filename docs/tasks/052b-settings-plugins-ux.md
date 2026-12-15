# 052b — Settings and Plugins pages: clear, compact, easy

## Why
User: Settings is huge stacked boxes with tiny controls on a 2000 px wide canvas; the Plugins
page "looks terrible" (cramped list, long flat detail column, raw labels like "ID: ornek-a").

## Files you may touch
- `crates/lunar-gcs/src/pages/settings.rs`, `crates/lunar-gcs/src/pages/plugins.rs`
- `crates/lunar-gcs/src/widgets/remote_access.rs` (looks only)
- `crates/lunar-gcs/src/widgets/shared.rs` (add helpers only), `crates/lunar-gcs/src/icons.rs`
Read first: AGENTS.md, `docs/design/DESIGN.md`, `.agents/skills/human-made-design/SKILL.md`.

## Settings
1. Content column max width 760, left-aligned next to the section menu (no full-width boxes).
2. **Setting rows** helper `setting_row(ui, colors, title, description, |ui| control)`:
   title 13 semibold + one-line description 12 `fg_muted` on the left, control right-aligned,
   1 px divider between rows, rows grouped under small 11.5 uppercase-free group labels
   ("Görünüm", "Birimler", "Sesli uyarılar"). No card per setting.
3. Theme: two small clickable preview tiles (mini drawn dark and light UI swatches, 96x60)
   with radio state, instead of a text toggle. Units: segmented control. Volume: slider +
   value + "Dene" ghost button on one row.
4. Section menu: 200 px, items 34 px, active = accent text on accent 12 % fill, radius 6,
   icons aligned. Same sections and the same behaviour in every section (profiles, signing
   keys, map, video, users, about) — restyle those sections with the same row pattern.

## Plugins
1. Header: title + one-line purpose; right: search, filter segmented (Tümü / Çalışan / Hata /
   Durdurulmuş), ghost "Eklenti klasörünü aç" (only if such an action already exists; else omit).
2. **List** (left, width 360): sections "Yerleşik" (Uzaktan erişim) and "Kurulu eklentiler".
   Each row 64 px: 36 px rounded icon tile with the plugin's initials (color derived from the
   id hash from a fixed set of 6 muted tones), name 14 semibold + version mono muted,
   one-line description, status dot+text at right. Selected row: `surface_hover` + 2 px accent
   left bar. No buttons inside rows.
3. **Detail** (right): header with icon tile 48 px, name, version, status pill, and actions
   on the right: primary toggle-like "Başlat"/"Durdur" (exactly the existing start/stop calls),
   ghost "Yeniden başlat" only if it exists today. Error text from the plugin shown as a
   danger callout under the header. Below: segmented tabs **Genel / İzinler / Bağımlılıklar /
   Günlük**:
   - Genel: definition list (Geliştirici, Kimlik (mono), Konum (mono, copy button), Yetenekler
     as chips).
   - İzinler: each permission as a row with an icon, human sentence, and a risk tag
     (Düşük/Orta/Yüksek — derive from the existing permission kind; telemetry read = Düşük,
     anything that sends commands/params = Yüksek). Permission checks themselves unchanged.
   - Bağımlılıklar: two small lists (bu eklentinin ihtiyaçları / buna bağımlı olanlar) with
     status dots; empty → one muted line.
   - Günlük: mono log view filling the tab, copy button, auto-scroll toggle.
4. Uzaktan erişim (built-in) selected: same detail layout with its existing controls.
5. Empty state when no plugins: icon, one sentence, link to the docs path text.

## Rules
- AGENTS.md. No unwrap/expect. No change to plugin permission/sandbox/dependency logic,
  user/auth, signing keys. Same actions only. Must fit 1024x600. Keep Turkish UTF-8.
- Only run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo check -p lunar-gcs`. Write only inside the repo, relative paths.
