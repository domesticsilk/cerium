//! Background media probe: cover art and queue metadata from a second,
//! headless mpv core. Artwork and tag reads never block the UI thread.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, UNIX_EPOCH};

use libmpv2::{events::Event, Mpv};

const TIMEOUT: Duration = Duration::from_secs(4);
const MAX_ART: u32 = 1024;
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
    generation: u64,
    art: ArtState,
    file: Option<PathBuf>,
    meta: HashMap<PathBuf, Option<TrackMeta>>,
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
        if let Err(error) = std::thread::Builder::new()
            .name("cerium-probe".to_string())
            .spawn(move || worker(requests, responses))
        {
            log::warn!("media probe worker did not start: {error}");
        }
        Self {
            tx,
            rx,
            path: None,
            generation: 0,
            art: ArtState::Idle,
            file: None,
            meta: HashMap::new(),
            inflight: None,
            cache_root: cache_root(),
            ctx: None,
        }
    }

    /// Ask for the cover of `path` once; the result arrives through `poll`.
    pub fn artwork(&mut self, path: Option<&Path>, embedded: bool) -> Artwork<'_> {
        if self.path.as_deref() != path {
            self.path = path.map(Path::to_path_buf);
            self.generation += 1;
            self.art = ArtState::Idle;
            self.file = None;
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
                            let (small, tint) = backdrop_assets(
                                &image.rgba,
                                image.width as u32,
                                image.height as u32,
                            );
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
                    self.meta.insert(path, meta);
                }
            }
        }
    }

    /// A handle that turns a worker result into the next frame.
    fn wake(&self) -> egui::Context {
        self.ctx.clone().unwrap_or_default()
    }

    /// Cached queue metadata. `None` means "not read yet" or "unreadable";
    /// both fall back to the file name.
    pub fn meta(&self, path: &Path) -> Option<&TrackMeta> {
        self.meta.get(path)?.as_ref()
    }

    /// Queue rows ask one at a time, so a cover request never waits behind a
    /// backlog of tag scans.
    pub fn request_meta(&mut self, path: &Path) {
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

fn worker(requests: Receiver<Request>, responses: Sender<Response>) {
    let mut core: Option<Mpv> = None;
    while let Ok(request) = requests.recv() {
        match request {
            Request::Cover {
                generation,
                path,
                embedded,
                cache,
                wake,
            } => {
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

/// A known cover file beside the media, same stem first.
pub fn sidecar_image(media: &Path) -> Option<PathBuf> {
    let directory = media.parent()?;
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
        if !matches!(extension.as_str(), "jpg" | "jpeg" | "png") {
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
        return decode(&sidecar);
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
    std::fs::create_dir_all(parent).map_err(|error| {
        log::debug!("cover cache directory failed: {error}");
        ArtError::Failed
    })?;
    let temporary = cache.with_file_name(format!(
        ".{}-{}.tmp.jpg",
        std::process::id(),
        cache
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("cover")
    ));
    let _ = std::fs::remove_file(&temporary);
    let target = temporary.to_string_lossy();
    if mpv
        .command("screenshot-to-file", &[target.as_ref(), "video"])
        .is_err()
    {
        return Err(ArtError::Failed);
    }
    if !temporary.is_file() {
        return Err(ArtError::Failed);
    }
    std::fs::rename(&temporary, cache).map_err(|error| {
        log::debug!("cover cache rename failed: {error}");
        let _ = std::fs::remove_file(&temporary);
        ArtError::Failed
    })?;
    decode(cache)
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
        duration: mpv.get_property::<f64>("duration").ok().unwrap_or(0.0),
    })
}

/// The probe core stays out of the way until a cover or a tag read needs it.
fn probe_core(slot: &mut Option<Mpv>) -> Option<&Mpv> {
    if slot.is_none() {
        match Mpv::with_initializer(|init| {
            init.set_option("config", "no")?;
            init.set_option("vo", "null")?;
            init.set_option("ao", "null")?;
            init.set_option("pause", "yes")?;
            init.set_option("hr-seek", "no")?;
            init.set_option("hwdec", "no")?;
            init.set_option("osc", "no")?;
            init.set_option("input-default-bindings", "no")?;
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
    // Drop events from the previous file, then ignore the rest until the new
    // file starts: replacing a loaded file reports `EndFile` late, and that
    // stale report must not abort the load it was overtaken by.
    while mpv.wait_event(0.0).is_some() {}
    mpv.command("loadfile", &[path.to_string_lossy().as_ref(), "replace"])
        .ok()?;
    let deadline = Instant::now() + TIMEOUT;
    let mut started = false;
    while Instant::now() < deadline {
        match mpv.wait_event(0.05) {
            Some(Ok(Event::StartFile)) => started = true,
            Some(Ok(Event::FileLoaded)) if started => return Some(()),
            Some(Ok(Event::EndFile(_))) | Some(Err(_)) if started => {
                log::debug!("probe load aborted for {}", path.display());
                return None;
            }
            _ => {}
        }
    }
    log::debug!("probe load timed out for {}", path.display());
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
    let image = image::open(path).map_err(|error| {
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
    Ok(ArtImage {
        file: path.to_path_buf(),
        width: width as usize,
        height: height as usize,
        rgba: rgba.into_raw(),
    })
}

fn backdrop_assets(rgba: &[u8], width: u32, height: u32) -> (egui::ColorImage, egui::Color32) {
    let Some(image) = image::RgbaImage::from_raw(width, height, rgba.to_vec()) else {
        return (
            egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT),
            egui::Color32::from_rgb(32, 32, 34),
        );
    };
    let tint = dominant_color(&image);
    let small = image::imageops::resize(&image, 32, 32, image::imageops::FilterType::Triangle);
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
/// fresh cover while replaying an unchanged one reuses the cache.
fn cache_file(media: &Path, root: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    let absolute = std::path::absolute(media).unwrap_or_else(|_| media.to_path_buf());
    absolute.hash(&mut hasher);
    if let Ok(metadata) = std::fs::metadata(&absolute) {
        metadata.len().hash(&mut hasher);
        if let Ok(modified) = metadata.modified() {
            if let Ok(since) = modified.duration_since(UNIX_EPOCH) {
                since.as_secs().hash(&mut hasher);
            }
        }
    }
    root.join(format!("{:016x}.jpg", hasher.finish()))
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
        let rgba = [200, 40, 40, 255].repeat(64 * 64);
        let (small, tint) = backdrop_assets(&rgba, 64, 64);
        assert_eq!(small.size, [32, 32]);
        assert_eq!(tint, egui::Color32::from_rgb(200, 40, 40));
    }
}
