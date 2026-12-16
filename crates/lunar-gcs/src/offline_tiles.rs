//! Offline satellite map tile math, storage layout, and background Esri downloader.
//!
//! Tiles are stored at `~/.lunaruav/offline_tiles/esri/{z}/{x}/{y}.png`.
//! Esri World Imagery returns JPEG bytes; they are stored as-is with the `.png`
//! filename expected by `walkers::LocalTiles` (the image decoder inspects file bytes).
//! Only the satellite (Esri) layer is downloadable; OpenStreetMap stays online-only.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use walkers::TileId;

/// Maximum number of tiles allowed in a single offline download job.
pub const MAX_OFFLINE_TILES_PER_JOB: u64 = 20_000;

/// Hard maximum zoom level supported by Esri World Imagery in this app.
pub const MAX_ESRI_ZOOM: u8 = 17;

/// Minimum zoom level selectable in the offline download UI.
pub const MIN_OFFLINE_ZOOM: u8 = 2;

/// Heuristic average satellite tile size used for pre-download size estimates (~20 KB/tile).
pub const ESTIMATED_BYTES_PER_TILE: u64 = 20 * 1024;

/// Maximum concurrent HTTP tile requests per download job.
pub const MAX_CONCURRENT_REQUESTS: usize = 4;

/// Maximum Web Mercator latitude before projection diverges.
const MAX_MERCATOR_LAT: f64 = 85.051_128_78;

static TILE_GENERATION: AtomicU64 = AtomicU64::new(0);
static CLEAR_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Returns the current generation counter incremented when offline tiles are added or deleted.
pub fn tile_generation() -> u64 {
    TILE_GENERATION.load(Ordering::Relaxed)
}

/// Notifies `OfflineFirstTiles` caches to re-check tile presence on disk.
pub fn bump_tile_generation() {
    TILE_GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Returns the generation counter incremented only when offline tiles are deleted.
pub fn clear_generation() -> u64 {
    CLEAR_GENERATION.load(Ordering::Relaxed)
}

/// Notifies `OfflineFirstTiles` caches to drop loaded `LocalTiles` memory after deletion.
pub fn bump_clear_generation() {
    CLEAR_GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Geographic bounding box in WGS84 degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoBounds {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl GeoBounds {
    /// Creates normalized, Mercator-clamped bounds, or `None` if any coordinate is non-finite.
    pub fn new(min_lat: f64, min_lon: f64, max_lat: f64, max_lon: f64) -> Option<Self> {
        if !min_lat.is_finite()
            || !min_lon.is_finite()
            || !max_lat.is_finite()
            || !max_lon.is_finite()
        {
            return None;
        }
        let lo_lat = min_lat
            .min(max_lat)
            .clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
        let hi_lat = min_lat
            .max(max_lat)
            .clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
        let lo_lon = min_lon.min(max_lon).clamp(-180.0, 180.0);
        let hi_lon = min_lon.max(max_lon).clamp(-180.0, 180.0);
        Some(Self {
            min_lat: lo_lat,
            max_lat: hi_lat,
            min_lon: lo_lon,
            max_lon: hi_lon,
        })
    }
}

/// Errors produced when validating or starting an offline tile download job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineTileError {
    TooManyTiles { count: u64, max: u64 },
    InvalidZoomRange { zmin: u8, zmax: u8 },
    HttpClient(String),
}

impl fmt::Display for OfflineTileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyTiles { count, max } => {
                write!(f, "Too many tiles selected ({count} > {max})")
            }
            Self::InvalidZoomRange { zmin, zmax } => {
                write!(f, "Invalid zoom range ({zmin}..={zmax})")
            }
            Self::HttpClient(msg) => write!(f, "HTTP client error: {msg}"),
        }
    }
}

impl std::error::Error for OfflineTileError {}

/// Returns the root directory for offline Esri satellite tiles: `~/.lunaruav/offline_tiles/esri`.
pub fn offline_esri_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| {
            u.home_dir()
                .join(".lunaruav")
                .join("offline_tiles")
                .join("esri")
        })
        .unwrap_or_else(|| {
            std::env::temp_dir()
                .join("lunaruav_offline_tiles")
                .join("esri")
        })
}

/// Returns `{root}/{z}/{x}/{y}.png` for `tile_id`.
pub fn tile_path(root: &Path, tile_id: TileId) -> PathBuf {
    root.join(tile_id.zoom.to_string())
        .join(tile_id.x.to_string())
        .join(format!("{}.png", tile_id.y))
}

/// Returns the Esri World Imagery REST tile URL (`/{z}/{y}/{x}`).
pub fn esri_tile_url(tile_id: TileId) -> String {
    format!(
        "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{}/{}/{}",
        tile_id.zoom, tile_id.y, tile_id.x
    )
}

/// Converts WGS84 `(lat, lon)` at `zoom` to slippy-map `(x, y)` tile indices.
pub fn lat_lon_to_tile(lat: f64, lon: f64, zoom: u8) -> (u32, u32) {
    let clamped_zoom = zoom.min(28);
    let n_u64 = 1_u64 << clamped_zoom;
    let max_idx = (n_u64 - 1) as u32;
    let n = n_u64 as f64;

    let lat_clamped = lat.clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
    let lon_clamped = lon.clamp(-180.0, 180.0);

    let x_f = ((lon_clamped + 180.0) / 360.0) * n;
    let lat_rad = lat_clamped.to_radians();
    let y_f = (1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) / 2.0 * n;

    let x = if x_f.is_finite() {
        (x_f.floor() as i64).clamp(0, i64::from(max_idx)) as u32
    } else {
        0
    };
    let y = if y_f.is_finite() {
        (y_f.floor() as i64).clamp(0, i64::from(max_idx)) as u32
    } else {
        0
    };
    (x, y)
}

/// Computes inclusive `(x_min..=x_max, y_min..=y_max)` tile ranges at `zoom` for a bounding box.
fn tile_range_for_bbox(
    min_lat: f64,
    min_lon: f64,
    max_lat: f64,
    max_lon: f64,
    zoom: u8,
) -> Option<((u32, u32), (u32, u32))> {
    let bounds = GeoBounds::new(min_lat, min_lon, max_lat, max_lon)?;
    // North-west corner gives minimum y and minimum x; south-east corner gives maximum y and maximum x.
    let (x_min, y_min) = lat_lon_to_tile(bounds.max_lat, bounds.min_lon, zoom);
    let (x_max, y_max) = lat_lon_to_tile(bounds.min_lat, bounds.max_lon, zoom);
    Some((
        (x_min.min(x_max), x_min.max(x_max)),
        (y_min.min(y_max), y_min.max(y_max)),
    ))
}

/// Iterates all slippy-map `TileId`s intersecting the bounding box at `zoom`.
pub fn tiles_in_bbox(
    min_lat: f64,
    min_lon: f64,
    max_lat: f64,
    max_lon: f64,
    zoom: u8,
) -> impl Iterator<Item = TileId> {
    let range = tile_range_for_bbox(min_lat, min_lon, max_lat, max_lon, zoom);
    let ((x_min, x_max), (y_min, y_max)) = range.unwrap_or(((1, 0), (1, 0)));
    (y_min..=y_max).flat_map(move |y| (x_min..=x_max).map(move |x| TileId { x, y, zoom }))
}

/// Counts total tiles across inclusive zoom levels `zmin..=zmax` in `O(zmax - zmin)`.
pub fn count_tiles(bbox: GeoBounds, zmin: u8, zmax: u8) -> u64 {
    if zmin > zmax {
        return 0;
    }
    let mut total = 0_u64;
    for zoom in zmin..=zmax {
        if let Some(((x_min, x_max), (y_min, y_max))) =
            tile_range_for_bbox(bbox.min_lat, bbox.min_lon, bbox.max_lat, bbox.max_lon, zoom)
        {
            let nx = u64::from(x_max - x_min) + 1;
            let ny = u64::from(y_max - y_min) + 1;
            total = total.saturating_add(nx.saturating_mul(ny));
        }
    }
    total
}

/// Estimates disk space in bytes for `tile_count` tiles (~20 KB/tile).
pub fn estimate_bytes(tile_count: u64) -> u64 {
    tile_count.saturating_mul(ESTIMATED_BYTES_PER_TILE)
}

/// Snapshot of an active or finished offline tile download job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadSnapshot {
    pub total: u64,
    pub done: u64,
    pub downloaded: u64,
    pub skipped: u64,
    pub failed: u64,
    pub bytes_downloaded: u64,
    pub finished: bool,
    pub cancelled: bool,
    pub last_error: Option<String>,
}

/// Shared atomic progress state updated by background download workers.
pub struct DownloadProgress {
    pub total: u64,
    done: AtomicU64,
    downloaded: AtomicU64,
    skipped: AtomicU64,
    failed: AtomicU64,
    bytes_downloaded: AtomicU64,
    finished: AtomicBool,
    cancelled: AtomicBool,
    cancel_requested: AtomicBool,
    last_error: std::sync::Mutex<Option<String>>,
}

impl DownloadProgress {
    fn new(total: u64) -> Self {
        Self {
            total,
            done: AtomicU64::new(0),
            downloaded: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            failed: AtomicU64::new(0),
            bytes_downloaded: AtomicU64::new(0),
            finished: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            cancel_requested: AtomicBool::new(false),
            last_error: std::sync::Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> DownloadSnapshot {
        DownloadSnapshot {
            total: self.total,
            done: self.done.load(Ordering::Relaxed),
            downloaded: self.downloaded.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            bytes_downloaded: self.bytes_downloaded.load(Ordering::Relaxed),
            finished: self.finished.load(Ordering::Acquire),
            cancelled: self.cancelled.load(Ordering::Acquire),
            last_error: self.last_error.lock().ok().and_then(|guard| guard.clone()),
        }
    }
}

/// Handle held by the UI to observe progress and cancel an offline map download.
#[derive(Clone)]
pub struct DownloadHandle {
    progress: Arc<DownloadProgress>,
}

impl DownloadHandle {
    /// Requests cooperative cancellation of the background download task.
    pub fn request_cancel(&self) {
        self.progress
            .cancel_requested
            .store(true, Ordering::Release);
    }

    /// Returns `true` while background download workers are still running.
    pub fn is_running(&self) -> bool {
        !self.progress.finished.load(Ordering::Acquire)
    }

    /// Returns a point-in-time snapshot of download counters.
    pub fn snapshot(&self) -> DownloadSnapshot {
        self.progress.snapshot()
    }
}

/// Validates the requested area/zoom range and spawns a background tokio task to download
/// Esri satellite tiles into `root` (`{z}/{x}/{y}.png`) with max 4 concurrent requests.
pub fn start_esri_download(
    rt: &tokio::runtime::Handle,
    ctx: egui::Context,
    root: PathBuf,
    bbox: GeoBounds,
    zmin: u8,
    zmax: u8,
) -> Result<DownloadHandle, OfflineTileError> {
    if zmin > zmax || zmax > MAX_ESRI_ZOOM {
        return Err(OfflineTileError::InvalidZoomRange { zmin, zmax });
    }

    let count = count_tiles(bbox, zmin, zmax);
    if count > MAX_OFFLINE_TILES_PER_JOB {
        return Err(OfflineTileError::TooManyTiles {
            count,
            max: MAX_OFFLINE_TILES_PER_JOB,
        });
    }

    let user_agent = format!("LunarGCS/{}", env!("CARGO_PKG_VERSION"));
    let client = reqwest::Client::builder()
        .user_agent(user_agent)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| OfflineTileError::HttpClient(e.to_string()))?;

    let mut tiles = Vec::with_capacity(count as usize);
    for zoom in zmin..=zmax {
        tiles.extend(tiles_in_bbox(
            bbox.min_lat,
            bbox.min_lon,
            bbox.max_lat,
            bbox.max_lon,
            zoom,
        ));
    }

    let total = tiles.len() as u64;
    let progress = Arc::new(DownloadProgress::new(total));
    let handle = DownloadHandle {
        progress: Arc::clone(&progress),
    };

    if total == 0 {
        progress.finished.store(true, Ordering::Release);
        ctx.request_repaint();
        return Ok(handle);
    }

    let worker_count = (total as usize).min(MAX_CONCURRENT_REQUESTS);
    let queue = Arc::new(tokio::sync::Mutex::new(tiles.into_iter()));
    let root = Arc::new(root);

    let rt_clone = rt.clone();
    rt.spawn(async move {
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let client = client.clone();
            let queue = Arc::clone(&queue);
            let progress = Arc::clone(&progress);
            let root = Arc::clone(&root);
            let ctx = ctx.clone();

            workers.push(rt_clone.spawn(async move {
                run_download_worker(client, queue, progress, root, ctx).await;
            }));
        }

        for worker in workers {
            let _ = worker.await;
        }

        if progress.cancel_requested.load(Ordering::Acquire) {
            progress.cancelled.store(true, Ordering::Release);
        }
        progress.finished.store(true, Ordering::Release);
        bump_tile_generation();
        ctx.request_repaint();
    });

    Ok(handle)
}

async fn run_download_worker(
    client: reqwest::Client,
    queue: Arc<tokio::sync::Mutex<std::vec::IntoIter<TileId>>>,
    progress: Arc<DownloadProgress>,
    root: Arc<PathBuf>,
    ctx: egui::Context,
) {
    loop {
        if progress.cancel_requested.load(Ordering::Acquire) {
            break;
        }

        let next_tile = {
            let mut guard = queue.lock().await;
            guard.next()
        };
        let Some(tile_id) = next_tile else {
            break;
        };

        let dest = tile_path(&root, tile_id);
        let already_exists = tokio::fs::metadata(&dest)
            .await
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
        if already_exists {
            progress.skipped.fetch_add(1, Ordering::Relaxed);
            progress.done.fetch_add(1, Ordering::Relaxed);
            ctx.request_repaint();
            continue;
        }

        let url = esri_tile_url(tile_id);
        let mut last_err: Option<String> = None;
        let mut ok_bytes: Option<Vec<u8>> = None;

        // Fetch tile, retrying once on transient error.
        for attempt in 0..2 {
            if progress.cancel_requested.load(Ordering::Acquire) {
                break;
            }
            match fetch_tile_bytes(&client, &url).await {
                Ok(bytes) => {
                    ok_bytes = Some(bytes);
                    break;
                }
                Err(err) => {
                    last_err = Some(err);
                    if attempt == 0 && !progress.cancel_requested.load(Ordering::Acquire) {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                }
            }
        }

        if progress.cancel_requested.load(Ordering::Acquire) {
            break;
        }

        match ok_bytes {
            Some(bytes) => match write_tile_atomic(&dest, &bytes).await {
                Ok(()) => {
                    progress
                        .bytes_downloaded
                        .fetch_add(bytes.len() as u64, Ordering::Relaxed);
                    progress.downloaded.fetch_add(1, Ordering::Relaxed);
                    progress.done.fetch_add(1, Ordering::Relaxed);
                    bump_tile_generation();
                }
                Err(err) => {
                    let msg = err.to_string();
                    tracing::warn!(
                        zoom = tile_id.zoom,
                        x = tile_id.x,
                        y = tile_id.y,
                        error = %msg,
                        "Failed to write offline tile"
                    );
                    record_error(&progress, msg);
                    progress.failed.fetch_add(1, Ordering::Relaxed);
                    progress.done.fetch_add(1, Ordering::Relaxed);
                }
            },
            None => {
                let msg = last_err.unwrap_or_else(|| "Unknown download error".to_string());
                tracing::warn!(
                    zoom = tile_id.zoom,
                    x = tile_id.x,
                    y = tile_id.y,
                    error = %msg,
                    "Failed to download offline tile after retry"
                );
                record_error(&progress, msg);
                progress.failed.fetch_add(1, Ordering::Relaxed);
                progress.done.fetch_add(1, Ordering::Relaxed);
            }
        }

        ctx.request_repaint();
    }
}

fn record_error(progress: &DownloadProgress, msg: String) {
    if let Ok(mut guard) = progress.last_error.lock() {
        *guard = Some(msg);
    }
}

async fn fetch_tile_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("Empty tile response".to_string());
    }
    Ok(bytes.to_vec())
}

async fn write_tile_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let part = dest.with_extension("png.part");
    if let Err(err) = tokio::fs::write(&part, bytes).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(err);
    }
    if let Err(err) = tokio::fs::rename(&part, dest).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_known_point_istanbul_zoom_10() {
        let (x, y) = lat_lon_to_tile(41.0082, 28.9784, 10);
        assert_eq!(x, 594);
        assert_eq!(y, 383);
    }

    #[test]
    fn test_tiny_bbox_tile_iterator_and_count() {
        let bbox = GeoBounds::new(41.00, 28.97, 41.01, 28.98).expect("valid bounds");
        let z10_tiles: Vec<TileId> =
            tiles_in_bbox(bbox.min_lat, bbox.min_lon, bbox.max_lat, bbox.max_lon, 10).collect();
        assert_eq!(z10_tiles.len(), 1);
        assert_eq!(
            z10_tiles[0],
            TileId {
                x: 594,
                y: 383,
                zoom: 10
            }
        );

        let multi_count = count_tiles(bbox, 10, 12);
        let manual_count: u64 = (10..=12)
            .map(|z| {
                tiles_in_bbox(bbox.min_lat, bbox.min_lon, bbox.max_lat, bbox.max_lon, z).count()
                    as u64
            })
            .sum();
        assert_eq!(multi_count, manual_count);
        assert!(multi_count >= 3);
        assert_eq!(count_tiles(bbox, 14, 12), 0);
    }

    #[test]
    fn test_tile_cap_20000_rejected() {
        let large_bbox = GeoBounds::new(36.0, 26.0, 42.0, 45.0).expect("valid bounds");
        let count = count_tiles(large_bbox, 10, 15);
        assert!(count > MAX_OFFLINE_TILES_PER_JOB);

        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let ctx = egui::Context::default();
        let res = start_esri_download(
            rt.handle(),
            ctx,
            PathBuf::from("test_tiles"),
            large_bbox,
            10,
            15,
        );
        assert_eq!(
            res.err(),
            Some(OfflineTileError::TooManyTiles {
                count,
                max: MAX_OFFLINE_TILES_PER_JOB,
            })
        );
    }

    #[test]
    fn test_tile_path_layout() {
        let root = Path::new("/tmp/offline/esri");
        let tile = TileId {
            x: 594,
            y: 383,
            zoom: 10,
        };
        assert_eq!(
            tile_path(root, tile),
            PathBuf::from("/tmp/offline/esri/10/594/383.png")
        );
        assert_eq!(
            esri_tile_url(tile),
            "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/10/383/594"
        );
    }
}
