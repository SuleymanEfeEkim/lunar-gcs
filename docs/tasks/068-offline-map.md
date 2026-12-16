# 068 — Offline satellite map (download an area)

Read `AGENTS.md` first. Pure Rust; no new crates (use the existing `reqwest`, `tokio`,
`walkers`, `directories` deps of `lunar-gcs`; check `crates/lunar-gcs/Cargo.toml`).

## Goal
Fly in the field without internet: the user downloads the satellite imagery of an area
beforehand; the map then shows it from disk even when offline.

## Design (decided)
1. **Storage:** `~/.lunaruav/offline_tiles/esri/{z}/{x}/{y}.png` (Esri returns JPEG; keep
   the bytes as they are, the `.png` name is what `walkers::LocalTiles` looks for and the
   image decoder detects the real format). Only the **satellite (Esri)** layer is
   downloadable. **Do not bulk-download OpenStreetMap tiles** (OSM tile usage policy
   forbids it); the street layer stays online-only and the UI says so.
2. **Offline-first tiles:** in `widgets/map_view.rs` wrap the satellite source in a new
   `OfflineFirstTiles { local: walkers::LocalTiles, http: walkers::HttpTiles, dir }`
   that implements `walkers::Tiles`: if `{dir}/{z}/{x}/{y}.png` exists for the exact tile,
   use `local.at(tile_id)`, otherwise `http.at(tile_id)`. (`LocalTiles::at` falls back to
   lower zooms, so check the exact file first, with a small `HashMap<TileId,bool>` memo so
   the disk isn't hit every frame.) Attribution stays Esri.
3. **Download UI:** Settings → Harita tab: "Çevrimdışı harita" section.
   - "Görünen alanı indir" uses the bounding box of the Fly map's current view
     (store the last visible bounds in `MapState`), plus a zoom range picker
     (min = current zoom, max default min+3, hard cap 17).
   - Before starting show the tile count and the estimated size (≈20 KB/tile) and refuse
     more than **20 000 tiles** per job with a clear message (zoom out or pick a smaller
     area).
   - Download on a background tokio task: max 4 concurrent requests, a proper
     `User-Agent: LunarGCS/<version>`, skip files that already exist, retry once on
     error, progress bar (done/total, failed count) and a Cancel button. Never block the
     UI thread.
   - Show the total offline size and a "Çevrimdışı haritayı sil" button (confirm dialog).
   - Existing "map cache size" logic: computed on a background thread (see
     `refresh_cache_size` in `pages/settings.rs`) — do the same for the offline size.
4. Pure helpers with unit tests in a new `crates/lunar-gcs/src/offline_tiles.rs`:
   - `tiles_in_bbox(min_lat, min_lon, max_lat, max_lon, zoom) -> impl Iterator<TileId>`
     (Web Mercator / slippy-map math), `count_tiles(bbox, zmin, zmax) -> u64`,
     `tile_path(root, tile_id) -> PathBuf`.
   - Tests: a known point → known tile (e.g. lat 41.0082, lon 28.9784, z 10 → x 594,
     y 383), counts for a tiny bbox, the 20 000-tile cap, path layout.

## Files you may change
- `crates/lunar-gcs/src/widgets/map_view.rs`
- `crates/lunar-gcs/src/pages/settings.rs`, `crates/lunar-gcs/src/pages/fly.rs` (only to
  record visible bounds if needed)
- new `crates/lunar-gcs/src/offline_tiles.rs` (+ `mod` line in `main.rs` or `lib.rs`)
- `crates/lunar-gcs/src/i18n/{mod,tr,en}.rs`

## Acceptance
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` pass; unit tests above exist.
- No `unwrap()`/`expect()` outside tests. Everything fits 1024x600. TR + EN strings.
