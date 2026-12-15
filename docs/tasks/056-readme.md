# 056 — Bilingual README (Türkçe + English) with screenshots and animations

## Why
The project is now public (GPL-3.0). User: README in Turkish AND English, decorated with
images and animations, refreshed after every important update.

## Files you may touch
- `README.md` (Turkish first section, then English; a language switch line at the top:
  "🇹🇷 Türkçe · 🇬🇧 English" anchors — flags/emoji allowed in the README only)
- `docs/media/*` already contains screenshots/GIFs prepared by Claude — reference them, do not
  create binaries.
Read first: AGENTS.md, docs/ROADMAP.md, docs/SPEC.md, the current README.md, `LICENSE`.

## Content (both languages, same structure)
1. Header: centered logo-style title, one-line pitch, shields.io badges (license GPL-3.0,
   Rust, platform Windows | Linux, ArduPilot Copter, status: alpha).
2. Hero GIF (`docs/media/tour.gif`) + dark/light screenshot pair in a 2-column HTML table.
3. Features grouped: Uçuş / Flight (widget dashboard, PFD, map), Görev planlama, Kurulum
   sihirbazı (illustrated), Parametreler, Analiz, Güvenlik (MAVLink2 signing, mode guard,
   rogue GCS + jamming detection, failsafe pre-checks), Eklentiler (process isolated,
   capability deps), Simülasyon (SITL + LAN share — mark "yakında / coming soon" if
   `pages/simulation.rs` doesn't exist), Çoklu dil (same rule for i18n).
   Each with a screenshot from docs/media in `<details>` blocks so the page stays short.
4. Quick start: download installer (Releases) / build from source (`cargo run --release -p
   lunar-gcs`), connect to SITL, minimum requirements, 1024x600 support.
5. Architecture: small mermaid diagram (crates and data flow).
6. Safety notice (no fake confirmations, prop warnings), roadmap summary, contributing,
   license (GPL-3.0-or-later), TEKNOFEST mention, credits (ArduPilot, egui, walkers,
   fonts under OFL).
Only claim features that exist in the code (check files). Keep it honest.

## Rules
- Only write README.md. Only run: `cargo fmt --all`. Relative paths only.
