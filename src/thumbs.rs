//! Hover thumbnails from a second, headless mpv core.
//!
//! The worker decodes one frame per second bucket off the playback thread, so
//! hovering never seeks or stalls the file being watched.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use libmpv2::{events::Event, Mpv};

const BUCKET: f64 = 1.0;
const CACHE: usize = 16;
const IDLE_UNLOAD: Duration = Duration::from_secs(30);
const THUMB_WIDTH: i64 = 256;
const JPEG_QUALITY: i64 = 80;
const BLUR_SIGMA: f32 = 8.0;
const TIMEOUT: Duration = Duration::from_secs(3);
const RETRY_AFTER: Duration = Duration::from_secs(5);

pub fn bucket_at(seconds: f64) -> u64 {
    if !seconds.is_finite() {
        return 0;
    }
    (seconds.max(0.0) / BUCKET).floor() as u64
}

/// Middle of the bucket, kept clear of the end so a seek never hits EOF.
pub fn bucket_time(bucket: u64, duration: f64) -> f64 {
    let time = (bucket as f64 + 0.5) * BUCKET;
    if duration.is_finite() && duration > 0.0 {
        time.min((duration - 0.25).max(0.0))
    } else {
        time
    }
}

struct Frame {
    generation: u64,
    bucket: u64,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    blurred: Vec<u8>,
}

#[derive(Clone)]
struct Thumb {
    sharp: egui::TextureHandle,
    blurred: egui::TextureHandle,
}

/// The frame to paint for a hovered second. `sharp` is `None` while the
/// exact bucket decodes; the caller then keeps showing `blurred`.
pub struct ThumbView<'a> {
    pub blurred: &'a egui::TextureHandle,
    pub sharp: Option<&'a egui::TextureHandle>,
}

struct Request {
    generation: u64,
    path: PathBuf,
    bucket: u64,
    time: f64,
    wake: egui::Context,
}

pub struct Thumbnailer {
    tx: Sender<Request>,
    rx: Receiver<Frame>,
    path: Option<PathBuf>,
    generation: u64,
    requested: Option<(u64, u64)>,
    prefetched: Option<(u64, u64)>,
    failed: Option<((u64, u64), Instant)>,
    cache: HashMap<(u64, u64), Thumb>,
    last: Option<((u64, u64), Thumb)>,
    order: Vec<(u64, u64)>,
}

impl Default for Thumbnailer {
    fn default() -> Self {
        Self::new()
    }
}

impl Thumbnailer {
    pub fn new() -> Self {
        let (tx, requests) = mpsc::channel();
        let (frames, rx) = mpsc::channel();
        if let Err(error) = std::thread::Builder::new()
            .name("cerium-thumbs".to_string())
            .spawn(move || worker(requests, frames))
        {
            log::warn!("thumbnail worker did not start: {error}");
        }
        Self {
            tx,
            rx,
            path: None,
            generation: 0,
            requested: None,
            prefetched: None,
            failed: None,
            cache: HashMap::new(),
            last: None,
            order: Vec::new(),
        }
    }

    /// Frame for the bucket under the cursor, queueing a decode on first use.
    /// While the exact bucket decodes, the previous frame is returned blurred.
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        bucket: u64,
        duration: f64,
    ) -> Option<ThumbView<'_>> {
        if self.path.as_deref() != Some(path) {
            self.path = Some(path.to_path_buf());
            self.generation += 1;
            self.requested = None;
            self.prefetched = None;
            self.failed = None;
            self.cache.clear();
            self.last = None;
            self.order.clear();
        }
        self.poll(ctx);
        let key = (self.generation, bucket);
        if let Some(thumb) = self.cache.get(&key).cloned() {
            // The frame is already here: warm the next second while hovering.
            if let Some(next_bucket) = bucket.checked_add(1) {
                let next = (self.generation, next_bucket);
                if self.prefetched != Some(next) && !self.cache.contains_key(&next) {
                    self.prefetched = Some(next);
                    let _ = self.tx.send(Request {
                        generation: self.generation,
                        path: path.to_path_buf(),
                        bucket: next_bucket,
                        time: bucket_time(next_bucket, duration),
                        wake: ctx.clone(),
                    });
                }
            }
            self.last = Some((key, thumb));
        } else if self.requested != Some(key) && !self.recently_failed(key) {
            self.requested = Some(key);
            let sent = self.tx.send(Request {
                generation: self.generation,
                path: path.to_path_buf(),
                bucket,
                time: bucket_time(bucket, duration),
                wake: ctx.clone(),
            });
            if sent.is_err() {
                self.requested = None;
            }
        }
        let (held, thumb) = self.last.as_ref()?;
        if held.0 != self.generation {
            return None;
        }
        Some(ThumbView {
            blurred: &thumb.blurred,
            sharp: (held.1 == bucket).then_some(&thumb.sharp),
        })
    }

    /// A bucket that just failed is retried after a pause, not on every
    /// hover frame and not never.
    fn recently_failed(&self, key: (u64, u64)) -> bool {
        matches!(self.failed, Some((failed, at)) if failed == key && at.elapsed() < RETRY_AFTER)
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(frame) = self.rx.try_recv() {
            if frame.generation != self.generation {
                continue;
            }
            let key = (frame.generation, frame.bucket);
            if frame.width == 0 || frame.height == 0 {
                // Marker from the worker: unpin the bucket so a later
                // hover can ask again. Width 0 is a failure (retry after
                // a pause); width 1 means superseded by a newer request.
                if self.requested == Some(key) {
                    self.requested = None;
                }
                if self.prefetched == Some(key) {
                    self.prefetched = None;
                }
                if frame.width == 0 {
                    self.failed = Some((key, Instant::now()));
                }
                continue;
            }
            if self.cache.contains_key(&key) {
                continue;
            }
            let sharp = ctx.load_texture(
                format!("thumb-{}-{}-sharp", frame.generation, frame.bucket),
                egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba),
                egui::TextureOptions::LINEAR,
            );
            let blurred = ctx.load_texture(
                format!("thumb-{}-{}-blur", frame.generation, frame.bucket),
                egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.blurred,
                ),
                egui::TextureOptions::LINEAR,
            );
            self.cache.insert(key, Thumb { sharp, blurred });
            self.order.push(key);
            while self.order.len() > CACHE {
                let oldest = self.order.remove(0);
                self.cache.remove(&oldest);
            }
        }
    }
}

fn start_core() -> Result<Mpv, libmpv2::Error> {
    let vf = format!("scale={THUMB_WIDTH}:-2");
    Mpv::with_initializer(|init| {
        crate::player::quiet_mpv(&init)?;
        init.set_option("vo", "null")?;
        init.set_option("audio", "no")?;
        init.set_option("pause", "yes")?;
        init.set_option("hr-seek", "no")?;
        init.set_option("hwdec", "no")?;
        // One frame per second needs no frame threading; 16 threads on a 4K
        // file cost ~300 MB of decoder buffers.
        init.set_option("vd-lavc-threads", "1")?;
        init.set_option("screenshot-format", "jpg")?;
        init.set_option("screenshot-jpeg-quality", JPEG_QUALITY)?;
        init.set_option("screenshot-high-bit-depth", "no")?;
        init.set_option("vf", vf.as_str())?;
        Ok(())
    })
}

/// A private per-worker directory under the temp dir, created with
/// `create_dir` (never following a pre-planted symlink) and owner-only
/// permissions on Unix, so the screenshot file inside it is not a
/// predictable shared-`/tmp` path.
fn private_temp_dir() -> Option<PathBuf> {
    use std::time::{SystemTime, UNIX_EPOCH};
    for attempt in 0..16 {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "cerium-thumbs-{}-{}-{attempt}",
            std::process::id(),
            nonce
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
                }
                return Some(dir);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                log::warn!("thumbnail temp directory failed: {error}");
                return None;
            }
        }
    }
    None
}

fn worker(requests: Receiver<Request>, frames: Sender<Frame>) {
    let Some(temp_dir) = private_temp_dir() else {
        return;
    };
    let shot = temp_dir.join("thumb.jpg");
    let mut mpv: Option<Mpv> = None;
    let mut loaded: Option<PathBuf> = None;

    loop {
        let mut request = if mpv.is_some() {
            match requests.recv_timeout(IDLE_UNLOAD) {
                Ok(request) => request,
                Err(RecvTimeoutError::Timeout) => {
                    mpv = None;
                    loaded = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match requests.recv() {
                Ok(request) => request,
                Err(_) => break,
            }
        };
        // Keep only the newest queued frame: fast cursor movement must not
        // build a decode backlog. Superseded requests get a marker so the
        // UI unpins their bucket instead of waiting for a frame that will
        // never come.
        while let Ok(newer) = requests.try_recv() {
            let _ = frames.send(Frame {
                generation: request.generation,
                bucket: request.bucket,
                width: 1,
                height: 0,
                rgba: Vec::new(),
                blurred: Vec::new(),
            });
            request = newer;
        }
        let generation = request.generation;
        let path = request.path;
        let bucket = request.bucket;
        let time = request.time;
        let wake = request.wake;
        // Zero-size frame: the bucket failed and may be retried later.
        let fail = |frames: &Sender<Frame>| {
            let _ = frames.send(Frame {
                generation,
                bucket,
                width: 0,
                height: 0,
                rgba: Vec::new(),
                blurred: Vec::new(),
            });
            wake.request_repaint();
        };

        if mpv.is_none() {
            match start_core() {
                Ok(core) => mpv = Some(core),
                Err(error) => {
                    // Stay alive: a later hover retries instead of losing
                    // thumbnails for the whole session.
                    log::warn!("thumbnail mpv core did not start: {error}");
                    fail(&frames);
                    continue;
                }
            }
        }
        let mpv = mpv.as_ref().expect("thumbnail core started above");

        if loaded.as_ref() != Some(&path) {
            loaded = None;
            if !load_file(mpv, &path) {
                fail(&frames);
                continue;
            }
            loaded = Some(path.clone());
        }
        // Drop load-time events so the seek's restart is not mistaken for them.
        while mpv.wait_event(0.0).is_some() {}

        let started = Instant::now();
        if !time.is_finite() {
            fail(&frames);
            continue;
        }
        let seek = format!("{:.3}", time.max(0.0));
        if mpv.command("seek", &[&seek, "absolute+keyframes"]).is_err()
            || !wait_for(mpv, |event| matches!(event, Event::PlaybackRestart))
        {
            // The core may be unloaded or still seeking; do not trust
            // `loaded` or let a stale restart satisfy the next seek.
            let _ = mpv.command("stop", &[]);
            loaded = None;
            fail(&frames);
            continue;
        }
        let _ = std::fs::remove_file(&shot);
        let Some(shot_name) = shot.to_str() else {
            fail(&frames);
            continue;
        };
        if mpv
            .command("screenshot-to-file", &[shot_name, "video"])
            .is_err()
        {
            fail(&frames);
            continue;
        }
        let Ok(image) = image::open(&shot) else {
            log::debug!("thumbnail decode failed");
            fail(&frames);
            continue;
        };
        let image = image.to_rgba8();
        let (width, height) = image.dimensions();
        let rgba = image.into_raw();
        let blurred = blur_rgba(&rgba, width as usize, height as usize);
        log::debug!("thumbnail bucket {bucket} in {:?}", started.elapsed());
        let _ = frames.send(Frame {
            generation,
            bucket,
            width: width as usize,
            height: height as usize,
            rgba,
            blurred,
        });
        wake.request_repaint();
    }
    let _ = std::fs::remove_dir_all(&temp_dir);
}

/// Load `path`, ignoring the previous file's late `EndFile` until the new
/// file actually starts. On timeout the load is stopped so it cannot
/// complete later and be mistaken for the next request's file.
fn load_file(mpv: &Mpv, path: &Path) -> bool {
    let Some(name) = path.to_str() else {
        log::debug!("thumbnail path is not valid UTF-8: {}", path.display());
        return false;
    };
    while mpv.wait_event(0.0).is_some() {}
    if mpv.command("loadfile", &[name, "replace"]).is_err() {
        return false;
    }
    let deadline = Instant::now() + TIMEOUT;
    let mut started = false;
    while Instant::now() < deadline {
        match mpv.wait_event(0.05) {
            Some(Ok(Event::StartFile)) => started = true,
            Some(Ok(Event::FileLoaded)) if started => return true,
            Some(Ok(Event::EndFile(_))) | Some(Err(_)) if started => return false,
            _ => {}
        }
    }
    log::debug!("thumbnail load timed out for {}", path.display());
    let _ = mpv.command("stop", &[]);
    false
}

/// Gaussian blur for the held frame, computed off the UI thread. A buffer that
/// does not match its dimensions is passed through unchanged.
fn blur_rgba(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
        return rgba.to_vec();
    };
    match image::RgbaImage::from_raw(width, height, rgba.to_vec()) {
        Some(image) => image::imageops::blur(&image, BLUR_SIGMA).into_raw(),
        None => rgba.to_vec(),
    }
}

fn wait_for(mpv: &Mpv, wanted: impl Fn(&Event) -> bool) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        match mpv.wait_event(0.05) {
            Some(Ok(event)) if wanted(&event) => return true,
            Some(Ok(Event::EndFile(_))) => return false,
            Some(Err(error)) => {
                log::debug!("thumbnail mpv event failed: {error}");
                return false;
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_are_one_second_and_centered() {
        assert_eq!(bucket_at(0.0), 0);
        assert_eq!(bucket_at(0.999), 0);
        assert_eq!(bucket_at(1.0), 1);
        assert_eq!(bucket_at(f64::INFINITY), 0);
        assert_eq!(bucket_at(f64::NAN), 0);
        assert_eq!(bucket_at(-3.0), 0);
        assert_eq!(bucket_time(0, 10.0), 0.5);
        assert_eq!(bucket_time(9, 10.0), 9.5);
        assert!((bucket_time(9, 9.2) - 8.95).abs() < 1e-9);
        assert_eq!(bucket_time(9, f64::INFINITY), 9.5);
    }

    #[test]
    fn private_temp_dir_is_unique_and_owner_only() {
        let first = private_temp_dir().unwrap();
        let second = private_temp_dir().unwrap();
        assert_ne!(first, second);
        assert!(first.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        std::fs::remove_dir_all(first).unwrap();
        std::fs::remove_dir_all(second).unwrap();
    }

    #[test]
    fn blur_softens_an_impulse_and_keeps_dimensions() {
        let (width, height) = (9usize, 9usize);
        let mut rgba = vec![0u8; width * height * 4];
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let center = ((height / 2) * width + width / 2) * 4;
        rgba[center..center + 3].fill(255);
        let blurred = blur_rgba(&rgba, width, height);
        assert_eq!(blurred.len(), rgba.len());
        assert!(blurred[center] < 255);
        assert!(blurred[center + 4] > 0);
        assert_eq!(blurred[center + 3], 255);
    }

    #[test]
    fn blur_passes_mismatched_buffers_through() {
        let rgba = vec![7u8; 16];
        assert_eq!(blur_rgba(&rgba, 2, 2), rgba);
    }
}
