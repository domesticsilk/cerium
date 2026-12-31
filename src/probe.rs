//! Background media probe: cover art and queue metadata from a second,
//! headless mpv core. Artwork and tag reads never block the UI thread.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use libmpv2::{events::Event, Mpv};

const TIMEOUT: Duration = Duration::from_secs(4);
const IDLE_UNLOAD: Duration = Duration::from_secs(30);
const MAX_ART: u32 = 1024;
const META_CACHE: usize = 512;
const ART_CACHE_FILES: usize = 256;
const JPEG_QUALITY: i64 = 92;
const SIDECARS: [&str; 4] = ["cover", "folder", "front", "album"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

struct ArtImage {
    file: PathBuf,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    /// Blurred backdrop and dominant colour, computed on the worker so
    /// `poll` never histograms or blurs on the UI thread.
    small: egui::ColorImage,
    tint: egui::Color32,
}

enum ArtError {
    Missing,
    Failed,
}

enum Request {
    Cover {
        generation: u64,
        path: PathBuf,
        embedded: bool,
        cache: PathBuf,
        wake: egui::Context,
    },
    Meta {
        path: PathBuf,
        wake: egui::Context,
    },
}

enum Response {
    Cover {
        generation: u64,
        result: Result<ArtImage, ArtError>,
    },
    Meta {
        path: PathBuf,
        meta: Option<TrackMeta>,
    },
}

struct Cover {
    texture: egui::TextureHandle,
    blur: egui::TextureHandle,
    tint: egui::Color32,
}

enum ArtState {
    Idle,
    Loading,
    Ready(Cover),
    Missing,
    Failed,
}

/// What the audio view paints while a cover is unavailable.
pub enum Artwork<'a> {
    Loading,
    Ready(&'a egui::TextureHandle),
    Missing,
    Failed,
}

/// The current cover and the session's queue metadata cache.
pub struct Media {
    tx: Sender<Request>,
    rx: Receiver<Response>,
    path: Option<PathBuf>,
    embedded: bool,
    generation: u64,
    /// Mirror of `generation` the worker reads to skip stale cover jobs.
    shared_generation: Arc<AtomicU64>,
    art: ArtState,
    file: Option<PathBuf>,
    meta: HashMap<PathBuf, Option<TrackMeta>>,
    meta_order: VecDeque<PathBuf>,
    inflight: Option<PathBuf>,
    cache_root: PathBuf,
    ctx: Option<egui::Context>,
}

impl Default for Media {
    fn default() -> Self {
        Self::new()
    }
}

impl Media {
    pub fn new() -> Self {
        let (tx, requests) = mpsc::channel();
        let (responses, rx) = mpsc::channel();
        let shared_generation = Arc::new(AtomicU64::new(0));
        let worker_generation = Arc::clone(&shared_generation);
        let cache_root = cache_root();
        let worker_cache = cache_root.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("cerium-probe".to_string())
            .spawn(move || worker(requests, responses, worker_generation, worker_cache))
        {
            log::warn!("media probe worker did not start: {error}");
        }
        Self {
            tx,
            rx,
            path: None,
            embedded: false,
            generation: 0,
            shared_generation,
            art: ArtState::Idle,
            file: None,
            meta: HashMap::new(),
            meta_order: VecDeque::new(),
            inflight: None,
            cache_root,
            ctx: None,
        }
    }

    fn next_generation(&mut self) {
        self.generation += 1;
        self.shared_generation
            .store(self.generation, Ordering::Release);
    }

    /// Ask for the cover of `path` once; the result arrives through `poll`.
    /// Prefer `artwork_in`, which hands the worker the live egui context.
    pub fn artwork(&mut self, path: Option<&Path>, embedded: bool) -> Artwork<'_> {
        self.artwork_in(self.ctx.clone().as_ref(), path, embedded)
    }

    /// `artwork` with the caller's context, so a result can wake the real
    /// window even before the first `poll`.
    pub fn artwork_in(
        &mut self,
        ctx: Option<&egui::Context>,
        path: Option<&Path>,
        embedded: bool,
    ) -> Artwork<'_> {
        if let Some(ctx) = ctx {
            self.ctx.get_or_insert_with(|| ctx.clone());
        }
        if self.path.as_deref() != path {
            self.path = path.map(Path::to_path_buf);
            self.embedded = embedded;
            self.next_generation();
            self.art = ArtState::Idle;
            self.file = None;
        } else if embedded && !self.embedded {
            // `has_cover` often flips a frame after the path changes. An
            // earlier sidecar-only answer (or request) must not suppress
            // the embedded cover for the rest of the track.
            self.embedded = true;
            if !matches!(self.art, ArtState::Ready(_)) {
                self.next_generation();
                self.art = ArtState::Idle;
                self.file = None;
            }
        }
        if let Some(path) = path {
            if matches!(self.art, ArtState::Idle) {
                self.art = ArtState::Loading;
                let cache = cache_file(path, &self.cache_root);
                let sent = self.tx.send(Request::Cover {
                    generation: self.generation,
                    path: path.to_path_buf(),
                    embedded,
                    cache,
                    wake: self.wake(),
                });
                if sent.is_err() {
                    self.art = ArtState::Failed;
                }
            }
        }
        match &self.art {
            ArtState::Loading => Artwork::Loading,
            ArtState::Ready(cover) => Artwork::Ready(&cover.texture),
            ArtState::Failed => Artwork::Failed,
            ArtState::Idle | ArtState::Missing => Artwork::Missing,
        }
    }

    /// The small blurred sleeve and its dominant colour, once a cover is ready
    /// for `path`. The path check keeps the previous track's cover out of the
    /// frame painted before `artwork` notices the switch.
    pub fn backdrop(&self, path: Option<&Path>) -> Option<(&egui::TextureHandle, egui::Color32)> {
        if self.path.as_deref() != path {
            return None;
        }
        match &self.art {
            ArtState::Ready(cover) => Some((&cover.blur, cover.tint)),
            _ => None,
        }
    }

    /// The extracted or sidecar image behind a ready cover, for MPRIS.
    pub fn art_file(&self) -> Option<&Path> {
        match self.art {
            ArtState::Ready(_) => self.file.as_deref(),
            _ => None,
        }
    }

    /// Drain worker results. Called once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.ctx.get_or_insert_with(|| ctx.clone());
        while let Ok(response) = self.rx.try_recv() {
            match response {
                Response::Cover { generation, result } => {
                    if generation != self.generation {
                        continue;
                    }
                    self.art = match result {
                        Ok(image) => {
                            let (small, tint) = (image.small, image.tint);
                            self.file = Some(image.file);
                            let texture = ctx.load_texture(
                                format!("cerium-cover-{generation}"),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [image.width, image.height],
                                    &image.rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            );
                            let blur = ctx.load_texture(
                                format!("cerium-cover-blur-{generation}"),
                                small,
                                egui::TextureOptions::LINEAR,
                            );
                            ArtState::Ready(Cover {
                                texture,
                                blur,
                                tint,
                            })
                        }
                        Err(ArtError::Missing) => ArtState::Missing,
                        Err(ArtError::Failed) => ArtState::Failed,
                    };
                }
                Response::Meta { path, meta } => {
                    if self.inflight.as_deref() == Some(path.as_path()) {
                        self.inflight = None;
                    }
                    if self.meta.insert(path.clone(), meta).is_none() {
                        self.meta_order.push_back(path);
                    }
                    while self.meta_order.len() > META_CACHE {
                        if let Some(oldest) = self.meta_order.pop_front() {
                            self.meta.remove(&oldest);
                        }
                    }
                }
            }
        }
    }

    /// A handle that turns a worker result into the next frame. Callers
    /// that pass their context to `artwork_in`/`request_meta_in` (or have
    /// polled once) always wake the real window; the detached default is
    /// only a last resort for the legacy entry points.
    fn wake(&self) -> egui::Context {
        self.ctx.clone().unwrap_or_default()
    }

    /// Cached queue metadata. `None` means "not read yet" or "unreadable";
    /// both fall back to the file name.
    pub fn meta(&self, path: &Path) -> Option<&TrackMeta> {
        self.meta.get(path)?.as_ref()
    }

    /// Queue rows ask one at a time, so a cover request never waits behind a
    /// backlog of tag scans. Prefer `request_meta_in` with the live context.
    pub fn request_meta(&mut self, path: &Path) {
        self.request_meta_in(None, path);
    }

    pub fn request_meta_in(&mut self, ctx: Option<&egui::Context>, path: &Path) {
        if let Some(ctx) = ctx {
            self.ctx.get_or_insert_with(|| ctx.clone());
        }
        if self.meta.contains_key(path) || self.inflight.is_some() {
            return;
        }
        if self
            .tx
            .send(Request::Meta {
                path: path.to_path_buf(),
                wake: self.wake(),
            })
            .is_ok()
        {
            self.inflight = Some(path.to_path_buf());
        }
    }
}

fn worker(
    requests: Receiver<Request>,
    responses: Sender<Response>,
    current_generation: Arc<AtomicU64>,
    cache_root: PathBuf,
) {
    prune_art_cache(&cache_root);
    let mut core: Option<Mpv> = None;
    loop {
        // Idle cores unload: the last probed file must not keep its
        // demuxer, decoder buffers and file handle for the whole session.
        let request = if core.is_some() {
            match requests.recv_timeout(IDLE_UNLOAD) {
                Ok(request) => request,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    core = None;
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match requests.recv() {
                Ok(request) => request,
                Err(_) => return,
            }
        };
        match request {
            Request::Cover {
                generation,
                path,
                embedded,
                cache,
                wake,
            } => {
                // Rapid track skipping queues covers nobody will paint;
                // `poll` would discard them anyway, so do not decode.
                if generation < current_generation.load(Ordering::Acquire) {
                    continue;
                }
                let result = cover(&mut core, &path, embedded, &cache);
                if responses
                    .send(Response::Cover { generation, result })
                    .is_err()
                {
                    return;
                }
                wake.request_repaint();
            }
            Request::Meta { path, wake } => {
                let meta = read_meta(&mut core, &path);
                if responses.send(Response::Meta { path, meta }).is_err() {
                    return;
                }
                wake.request_repaint();
            }
        }
    }
}

/// Bound the on-disk artwork cache: keep the newest `ART_CACHE_FILES`
/// covers, delete the rest. Runs once on the worker thread at startup.
fn prune_art_cache(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    if files.len() <= ART_CACHE_FILES {
        return;
    }
    files.sort_by_key(|(modified, _)| *modified);
    let excess = files.len() - ART_CACHE_FILES;
    for (_, path) in files.into_iter().take(excess) {
        let _ = std::fs::remove_file(path);
    }
}

/// A known cover file beside the media, same stem first.
pub fn sidecar_image(media: &Path) -> Option<PathBuf> {
    // A bare file name has an empty parent, which `read_dir` rejects.
    let directory = match media.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let stem = media
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut best: Option<(u8, PathBuf)> = None;
    for entry in std::fs::read_dir(directory).ok()?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let priority = if !stem.is_empty() && name == stem {
            0
        } else if let Some(index) = SIDECARS.iter().position(|sidecar| *sidecar == name) {
            index as u8 + 1
        } else {
            continue;
        };
        if best.as_ref().is_none_or(|(held, _)| priority < *held) {
            best = Some((priority, path));
        }
    }
    best.map(|(_, path)| path)
}

fn cover(
    core: &mut Option<Mpv>,
    path: &Path,
    embedded: bool,
    cache: &Path,
) -> Result<ArtImage, ArtError> {
    if let Some(sidecar) = sidecar_image(path) {
        match decode(&sidecar) {
            Ok(image) => return Ok(image),
            // A corrupt sidecar must not hide valid embedded art.
            Err(error) if !embedded => return Err(error),
            Err(_) => log::debug!("sidecar cover unreadable, trying embedded art"),
        }
    }
    if !embedded {
        return Err(ArtError::Missing);
    }
    if cache.is_file() {
        if let Ok(image) = decode(cache) {
            return Ok(image);
        }
    }
    let mpv = probe_core(core).ok_or(ArtError::Failed)?;
    load(mpv, path).ok_or(ArtError::Failed)?;
    if !has_album_art(mpv) {
        return Err(ArtError::Missing);
    }
    let parent = cache.parent().ok_or(ArtError::Failed)?;
    ensure_private_dir(parent).map_err(|error| {
        log::debug!("cover cache directory failed: {error}");
        ArtError::Failed
    })?;
    // Unique temp name inside the private cache directory; removed on
    // every failure path instead of leaking partial screenshots.
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let temporary = cache.with_file_name(format!(
        ".{}-{}-{}.tmp.jpg",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed),
        cache
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("cover")
    ));
    let Some(target) = temporary.to_str() else {
        log::debug!("cover cache path is not valid UTF-8");
        return Err(ArtError::Failed);
    };
    // Wait for a decoded frame so the screenshot cannot race the decoder
    // and come back empty or stale. A timeout just proceeds: the shot
    // itself is the real check.
    wait_for_restart(mpv);
    if mpv
        .command("screenshot-to-file", &[target, "video"])
        .is_err()
        || !temporary.is_file()
    {
        let _ = std::fs::remove_file(&temporary);
        return Err(ArtError::Failed);
    }
    std::fs::rename(&temporary, cache).map_err(|error| {
        log::debug!("cover cache rename failed: {error}");
        let _ = std::fs::remove_file(&temporary);
        ArtError::Failed
    })?;
    decode(cache)
}

/// Create `dir` (and parents) owner-only on Unix, refusing a pre-planted
/// symlink at the leaf so a shared temp fallback cannot redirect writes.
fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "cache directory is a symlink",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn wait_for_restart(mpv: &Mpv) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        match mpv.wait_event(0.05) {
            Some(Ok(Event::PlaybackRestart)) => return,
            Some(Ok(Event::EndFile(_))) | Some(Err(_)) => return,
            _ => {}
        }
    }
}

fn read_meta(core: &mut Option<Mpv>, path: &Path) -> Option<TrackMeta> {
    let mpv = probe_core(core)?;
    load(mpv, path)?;
    let text = |key: &str| {
        mpv.get_property::<String>(key)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    Some(TrackMeta {
        title: text("metadata/by-key/Title").unwrap_or_default(),
        artist: text("metadata/by-key/Artist")
            .or_else(|| text("metadata/by-key/Album_Artist"))
            .unwrap_or_default(),
        album: text("metadata/by-key/Album").unwrap_or_default(),
        duration: mpv
            .get_property::<f64>("duration")
            .ok()
            .filter(|duration| duration.is_finite() && *duration > 0.0)
            .unwrap_or(0.0),
    })
}

/// The probe core stays out of the way until a cover or a tag read needs it.
fn probe_core(slot: &mut Option<Mpv>) -> Option<&Mpv> {
    if slot.is_none() {
        match Mpv::with_initializer(|init| {
            crate::player::quiet_mpv(&init)?;
            init.set_option("vo", "null")?;
            init.set_option("ao", "null")?;
            init.set_option("pause", "yes")?;
            init.set_option("hr-seek", "no")?;
            init.set_option("hwdec", "no")?;
            // One cover frame needs no frame threading; cap decoder
            // buffers like the thumbnail core does.
            init.set_option("vd-lavc-threads", "1")?;
            init.set_option("cover-art-auto", "no")?;
            init.set_option("screenshot-format", "jpg")?;
            init.set_option("screenshot-jpeg-quality", JPEG_QUALITY)?;
            init.set_option("screenshot-high-bit-depth", "no")?;
            init.set_option("force-window", "no")?;
            Ok(())
        }) {
            Ok(mpv) => *slot = Some(mpv),
            Err(error) => {
                log::warn!("probe mpv core did not start: {error}");
                return None;
            }
        }
    }
    slot.as_ref()
}

fn load(mpv: &Mpv, path: &Path) -> Option<()> {
    // mpv paths are strings; never hand it a lossy-mangled name.
    let name = path.to_str().or_else(|| {
        log::debug!("probe path is not valid UTF-8: {}", path.display());
        None
    })?;
    // Drop events from the previous file, then ignore the rest until the new
    // file starts: replacing a loaded file reports `EndFile` late, and that
    // stale report must not abort the load it was overtaken by.
    while mpv.wait_event(0.0).is_some() {}
    mpv.command("loadfile", &[name, "replace"]).ok()?;
    let deadline = Instant::now() + TIMEOUT;
    let mut started = false;
    while Instant::now() < deadline {
        match mpv.wait_event(0.05) {
            Some(Ok(Event::StartFile)) => started = true,
            Some(Ok(Event::FileLoaded)) if started => {
                // A late load from an earlier request must not be read as
                // this file's metadata or cover.
                return match mpv.get_property::<String>("path") {
                    Ok(loaded) if loaded == name => Some(()),
                    _ => {
                        log::debug!("probe loaded a different file than {}", path.display());
                        let _ = mpv.command("stop", &[]);
                        None
                    }
                };
            }
            Some(Ok(Event::EndFile(_))) | Some(Err(_)) if started => {
                log::debug!("probe load aborted for {}", path.display());
                let _ = mpv.command("stop", &[]);
                return None;
            }
            _ => {}
        }
    }
    // Stop the timed-out load so it cannot finish later and poison the
    // next file's metadata or artwork.
    log::debug!("probe load timed out for {}", path.display());
    let _ = mpv.command("stop", &[]);
    None
}

fn has_album_art(mpv: &Mpv) -> bool {
    let count = mpv.get_property::<i64>("track-list/count").unwrap_or(0);
    (0..count).any(|index| {
        mpv.get_property::<bool>(&format!("track-list/{index}/albumart"))
            .unwrap_or(false)
    })
}

fn decode(path: &Path) -> Result<ArtImage, ArtError> {
    // Cap allocations before decoding: a hostile or absurd sidecar must
    // not spike memory on its way down to a 1024px thumbnail.
    let mut reader = image::ImageReader::open(path).map_err(|error| {
        log::debug!("cover decode failed for {}: {error}", path.display());
        ArtError::Failed
    })?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|error| {
        log::debug!("cover decode failed for {}: {error}", path.display());
        ArtError::Failed
    })?;
    let image = if image.width() > MAX_ART || image.height() > MAX_ART {
        image.thumbnail(MAX_ART, MAX_ART)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let (small, tint) = backdrop_assets(&rgba);
    Ok(ArtImage {
        file: path.to_path_buf(),
        width: width as usize,
        height: height as usize,
        rgba: rgba.into_raw(),
        small,
        tint,
    })
}

fn backdrop_assets(image: &image::RgbaImage) -> (egui::ColorImage, egui::Color32) {
    let tint = dominant_color(image);
    let small = image::imageops::resize(image, 32, 32, image::imageops::FilterType::Triangle);
    let small = image::imageops::blur(&small, 1.2);
    (
        egui::ColorImage::from_rgba_unmultiplied([32, 32], small.as_raw()),
        tint,
    )
}

/// The most common mid-tone colour in a coarse 4×4×4 histogram. Transparent
/// and near-black/white pixels do not vote; a cover with no mid-tones gets a
/// neutral grey.
fn dominant_color(image: &image::RgbaImage) -> egui::Color32 {
    let mut bins = [0u32; 64];
    let mut sums = [[0u64; 3]; 64];
    for pixel in image.pixels() {
        if pixel[3] < 128 {
            continue;
        }
        let [r, g, b, _] = pixel.0;
        let luma = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
        if !(20..=235).contains(&luma) {
            continue;
        }
        let index = (((r >> 6) as usize) << 4) | (((g >> 6) as usize) << 2) | ((b >> 6) as usize);
        bins[index] += 1;
        for (sum, channel) in sums[index].iter_mut().zip([r, g, b]) {
            *sum += u64::from(channel);
        }
    }
    let (index, count) = (0..64)
        .map(|index| (index, bins[index]))
        .max_by_key(|&(_, count)| count)
        .unwrap();
    if count == 0 {
        return egui::Color32::from_rgb(32, 32, 34);
    }
    let count = u64::from(count);
    egui::Color32::from_rgb(
        (sums[index][0] / count) as u8,
        (sums[index][1] / count) as u8,
        (sums[index][2] / count) as u8,
    )
}

fn cache_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("cerium").join("artwork")
}

/// Absolute path plus size and modification time, so editing a file gets a
/// fresh cover while replaying an unchanged one reuses the cache. FNV-1a
/// is stable across Rust versions, unlike `DefaultHasher`, so the on-disk
/// cache survives compiler upgrades.
fn cache_file(media: &Path, root: &Path) -> PathBuf {
    fn fnv(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let absolute = std::path::absolute(media).unwrap_or_else(|_| media.to_path_buf());
    fnv(&mut hash, absolute.as_os_str().as_encoded_bytes());
    if let Ok(metadata) = std::fs::metadata(&absolute) {
        fnv(&mut hash, &metadata.len().to_le_bytes());
        if let Ok(modified) = metadata.modified() {
            if let Ok(since) = modified.duration_since(UNIX_EPOCH) {
                fnv(&mut hash, &since.as_secs().to_le_bytes());
                fnv(&mut hash, &since.subsec_nanos().to_le_bytes());
            }
        }
    }
    root.join(format!("{hash:016x}.jpg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_prefers_the_track_name_then_cover_names() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("Song.flac");
        std::fs::write(&media, b"x").unwrap();
        std::fs::write(dir.path().join("folder.jpg"), b"x").unwrap();
        assert_eq!(sidecar_image(&media), Some(dir.path().join("folder.jpg")));
        std::fs::write(dir.path().join("Song.PNG"), b"x").unwrap();
        assert_eq!(sidecar_image(&media), Some(dir.path().join("Song.PNG")));
        std::fs::write(dir.path().join("cover.jpg"), b"x").unwrap();
        std::fs::remove_file(dir.path().join("Song.PNG")).unwrap();
        assert_eq!(sidecar_image(&media), Some(dir.path().join("cover.jpg")));
    }

    #[test]
    fn cache_key_changes_when_the_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("song.flac");
        std::fs::write(&media, b"first").unwrap();
        let first = cache_file(&media, dir.path());
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(&media, b"second-longer").unwrap();
        assert_ne!(first, cache_file(&media, dir.path()));
    }

    #[test]
    fn dominant_color_finds_the_larger_opaque_colour() {
        let mut image = image::RgbaImage::new(4, 1);
        for x in 0..3 {
            image.put_pixel(x, 0, image::Rgba([220, 30, 20, 255]));
        }
        image.put_pixel(3, 0, image::Rgba([20, 60, 220, 255]));
        assert_eq!(dominant_color(&image), egui::Color32::from_rgb(220, 30, 20));
    }

    #[test]
    fn dominant_color_ignores_transparent_pixels() {
        let mut image = image::RgbaImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        image.put_pixel(1, 0, image::Rgba([40, 90, 160, 255]));
        assert_eq!(dominant_color(&image), egui::Color32::from_rgb(40, 90, 160));
    }

    #[test]
    fn backdrop_does_not_show_another_tracks_cover() {
        let ctx = egui::Context::default();
        let image = || egui::ColorImage::filled([1, 1], egui::Color32::WHITE);
        let mut media = Media::new();
        media.path = Some(PathBuf::from("/music/a.flac"));
        media.art = ArtState::Ready(Cover {
            texture: ctx.load_texture("cover", image(), egui::TextureOptions::NEAREST),
            blur: ctx.load_texture("blur", image(), egui::TextureOptions::NEAREST),
            tint: egui::Color32::WHITE,
        });
        assert!(media.backdrop(Some(Path::new("/music/a.flac"))).is_some());
        assert!(
            media.backdrop(Some(Path::new("/music/b.flac"))).is_none(),
            "the previous track's cover leaked through"
        );
    }

    #[test]
    fn backdrop_assets_are_small_and_keep_the_cover_colour() {
        let image = image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 40, 40, 255]));
        let (small, tint) = backdrop_assets(&image);
        assert_eq!(small.size, [32, 32]);
        assert_eq!(tint, egui::Color32::from_rgb(200, 40, 40));
    }

    #[test]
    fn embedded_flip_reasks_for_the_cover() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("song.flac");
        std::fs::write(&media, b"x").unwrap();
        let mut probe = Media::new();
        let _ = probe.artwork(Some(&media), false);
        let generation = probe.generation;
        // has_cover flips a frame later: the sidecar-only answer must not
        // suppress the embedded cover for the rest of the track.
        let _ = probe.artwork(Some(&media), true);
        assert!(probe.generation > generation);
        assert!(probe.embedded);
        assert!(matches!(probe.art, ArtState::Loading));
    }

    #[test]
    fn art_cache_prune_keeps_the_newest_files() {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..(ART_CACHE_FILES + 3) {
            std::fs::write(dir.path().join(format!("{index:04}.jpg")), b"x").unwrap();
        }
        prune_art_cache(dir.path());
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            ART_CACHE_FILES
        );
    }

    #[test]
    fn cache_key_is_stable_for_an_unchanged_file() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("song.flac");
        std::fs::write(&media, b"same").unwrap();
        assert_eq!(
            cache_file(&media, dir.path()),
            cache_file(&media, dir.path())
        );
    }
}
