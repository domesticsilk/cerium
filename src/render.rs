use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use egui::{PaintCallback, PaintCallbackInfo};
use egui_glow::glow::{self, HasContext as _};
use egui_glow::{CallbackFn, Painter};
use libmpv2::render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType};
use raw_window_handle::RawDisplayHandle;

use crate::player::Player;

pub type ProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

/// The native display the render context must know for hardware decoding.
///
/// The pointer is borrowed from the windowing system and must outlive the
/// render context. Cerium never owns or closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayKind {
    X11(usize),
    Wayland(usize),
    /// Native WGL on Windows. The render API needs no display pointer; video
    /// decodes with D3D11VA copy-back because WGL cannot share D3D11 textures.
    Win32,
    None,
}

impl DisplayKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::X11(_) => "X11",
            Self::Wayland(_) => "Wayland",
            Self::Win32 => "Win32",
            Self::None => "none",
        }
    }
}

/// Map winit's display handle to the two backends libmpv accepts.
///
/// The XCB variant is deliberately not converted here: `MPV_RENDER_PARAM_X11_DISPLAY`
/// wants an Xlib `Display*`, and turning an `xcb_connection_t*` into one needs a
/// second library and a second connection. winit's X11 backend reports Xlib, so
/// XCB means a different stack and hardware decoding falls back to software.
pub fn display_kind_from_raw(raw: &RawDisplayHandle) -> DisplayKind {
    match raw {
        RawDisplayHandle::Xlib(handle) => handle
            .display
            .map(|display| DisplayKind::X11(display.as_ptr() as usize))
            .unwrap_or(DisplayKind::None),
        RawDisplayHandle::Wayland(handle) => DisplayKind::Wayland(handle.display.as_ptr() as usize),
        RawDisplayHandle::Windows(_) => DisplayKind::Win32,
        _ => DisplayKind::None,
    }
}

struct Target {
    framebuffer: glow::Framebuffer,
    native: i32,
    texture: glow::Texture,
    size: (i32, i32),
}

#[derive(Clone, Debug, Default)]
pub struct RenderStats {
    pub frames: u64,
    pub failures: u64,
    /// Total wall time spent in paint callbacks, microseconds.
    pub paint_micros: u64,
    pub last_error: Option<String>,
}

/// The one long-lived mpv render context and its offscreen target.
///
/// # Lifetime invariant
///
/// `RenderContext<'static>` is constructed from `player.handle()` and then the
/// player is moved into the same struct. The transmute is sound only because
/// this type guarantees, in every path, that the render context is freed before
/// the player, and that every GL or render call happens with the GL context that
/// created the render context current. `shutdown` is the primary mechanism;
/// field order is the fallback.
pub struct RenderSession {
    context: Mutex<Option<RenderContext<'static>>>,
    target: Mutex<Option<Target>>,
    player: Mutex<Option<Player>>,
    display: DisplayKind,
    live: AtomicBool,
    shutdown: AtomicBool,
    /// Set by mpv's update callback; the UI may repaint at display refresh
    /// without asking mpv to render the same video frame again.
    frame_pending: Arc<AtomicBool>,
    stats: Mutex<RenderStats>,
    thread: ThreadId,
    last_render_log: Mutex<Option<Instant>>,
    /// Consecutive render failures and when the next retry is allowed;
    /// a persistent error must not spin render() on every repaint.
    render_failure_streak: Mutex<u32>,
    render_retry_after: Mutex<Option<Instant>>,
    /// Size whose framebuffer creation last failed, with the same backoff.
    target_failed_size: Mutex<Option<(i32, i32)>>,
}

/// Lock, recovering from poisoning: a panic elsewhere must not strand the
/// render context and player in the wrong drop order.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Retry delay after `streak` consecutive render failures.
fn render_backoff(streak: u32) -> Duration {
    let shift = streak.saturating_sub(1).min(5);
    Duration::from_millis((100u64 << shift).min(2_000))
}

// SAFETY: the only non-Send/Sync field is the libmpv render context. This type
// confines every render-context access to the thread that created it (paint and
// shutdown run on eframe's GL thread), and the live flag prevents use after
// shutdown. The unsafe impl is required because egui's paint callback type is
// Send + Sync; it does not make the context safe to use from another thread.
unsafe impl Send for RenderSession {}
unsafe impl Sync for RenderSession {}

impl RenderSession {
    pub fn new(
        mut player: Player,
        proc: ProcAddress,
        display: DisplayKind,
    ) -> Result<Arc<Self>, String> {
        match display {
            DisplayKind::None => {
                // Linux hardware decoding needs the X11/Wayland display in the
                // render context; without it mpv would try and fail per file.
                log::warn!("no native display handle; hardware decoding disabled");
                let _ = player.handle_mut().set_property("hwdec", "no");
            }
            DisplayKind::Win32 => {
                // WGL cannot share D3D11 textures, so zero-copy d3d11va is out.
                // Copy-back still decodes on the GPU and falls back to software.
                log::info!("Windows OpenGL: using D3D11VA copy-back decoding");
                let _ = player.handle_mut().set_property("hwdec", "auto-copy");
            }
            DisplayKind::X11(_) | DisplayKind::Wayland(_) => {}
        }
        let mut params: Vec<RenderParam<ProcAddress>> = vec![
            RenderParam::ApiType(RenderParamApiType::OpenGl),
            RenderParam::InitParams(OpenGLInitParams {
                get_proc_address: get_proc,
                ctx: proc,
            }),
        ];
        match display {
            DisplayKind::X11(pointer) => {
                params.push(RenderParam::X11Display(pointer as *const c_void));
            }
            DisplayKind::Wayland(pointer) => {
                params.push(RenderParam::WaylandDisplay(pointer as *const c_void));
            }
            DisplayKind::Win32 | DisplayKind::None => {}
        }

        let context = player
            .handle()
            .create_render_context(params)
            .map_err(|error| error.to_string())?;
        // SAFETY: the context is freed before the player by `shutdown` and by
        // field order in `Drop`; every render call keeps the creating GL context
        // current. See the type-level invariant.
        let context: RenderContext<'static> = unsafe { std::mem::transmute(context) };

        Ok(Arc::new(Self {
            context: Mutex::new(Some(context)),
            target: Mutex::new(None),
            player: Mutex::new(Some(player)),
            display,
            live: AtomicBool::new(true),
            shutdown: AtomicBool::new(false),
            frame_pending: Arc::new(AtomicBool::new(true)),
            stats: Mutex::new(RenderStats::default()),
            thread: std::thread::current().id(),
            last_render_log: Mutex::new(None),
            render_failure_streak: Mutex::new(0),
            render_retry_after: Mutex::new(None),
            target_failed_size: Mutex::new(None),
        }))
    }

    pub fn display(&self) -> DisplayKind {
        self.display
    }

    pub fn is_live(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    pub fn stats(&self) -> RenderStats {
        lock(&self.stats).clone()
    }

    /// Run a command on the player. Returns `None` after shutdown.
    pub fn with_player<R>(&self, f: impl FnOnce(&mut Player) -> R) -> Option<R> {
        let mut guard = lock(&self.player);
        guard.as_mut().map(f)
    }

    /// Register the frame-ready callback. Must not call libmpv from the callback.
    pub fn set_update_callback(&self, ctx: egui::Context) {
        let pending = Arc::clone(&self.frame_pending);
        let Ok(mut guard) = self.context.lock() else {
            return;
        };
        if let Some(context) = guard.as_mut() {
            context.set_update_callback(move || {
                pending.store(true, Ordering::Release);
                // egui turns a zero-delay request into two repaints; one is
                // enough to present this frame, and the second would only blit
                // the same picture again.
                ctx.request_repaint_after(Duration::from_millis(1));
            });
        }
    }

    /// Build a paint callback that owns the session, not a raw pointer.
    pub fn paint(self: &Arc<Self>, rect: egui::Rect) -> PaintCallback {
        let session = Arc::clone(self);
        let callback = CallbackFn::new(move |info, painter: &Painter| {
            if session.live.load(Ordering::Acquire) {
                session.paint_inner(&info, painter);
            }
        });
        PaintCallback {
            rect,
            callback: Arc::new(callback),
        }
    }

    fn take_render_request(&self, recreated: bool) -> bool {
        let pending = self.frame_pending.swap(false, Ordering::AcqRel);
        recreated || pending
    }

    fn paint_inner(&self, info: &PaintCallbackInfo, painter: &Painter) {
        debug_assert_eq!(std::thread::current().id(), self.thread);
        let paint_start = Instant::now();
        let viewport = info.viewport_in_pixels();
        let (width, height) = (viewport.width_px, viewport.height_px);
        if width <= 0 || height <= 0 {
            return;
        }

        let Ok(mut context_guard) = self.context.lock() else {
            return;
        };
        let Some(context) = context_guard.as_mut() else {
            return;
        };
        // Lock order matches `shutdown`: render context, then target.
        let Some((framebuffer, native, recreated)) = self.target(painter.gl(), width, height)
        else {
            return;
        };

        let gl = painter.gl();
        let backed_off =
            lock(&self.render_retry_after).is_some_and(|retry_after| Instant::now() < retry_after);
        if self.take_render_request(recreated) {
            if backed_off && !recreated {
                // Persistent failure: keep the last frame and retry after
                // the backoff instead of clearing to black and spinning.
                self.frame_pending.store(true, Ordering::Release);
            } else {
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                    gl.viewport(0, 0, width, height);
                    // The clear must cover the whole offscreen target, not
                    // just egui's clip rect.
                    let scissor = gl.is_enabled(glow::SCISSOR_TEST);
                    if scissor {
                        gl.disable(glow::SCISSOR_TEST);
                    }
                    // mpv leaves alpha undefined outside the video; start opaque.
                    gl.clear_color(0.0, 0.0, 0.0, 1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                    if scissor {
                        gl.enable(glow::SCISSOR_TEST);
                    }
                }
                let result = context.render::<ProcAddress>(native, width, height, true);
                match result {
                    Ok(()) => {
                        *lock(&self.render_failure_streak) = 0;
                        *lock(&self.render_retry_after) = None;
                        lock(&self.stats).frames += 1;
                    }
                    Err(error) => {
                        self.frame_pending.store(true, Ordering::Release);
                        let streak = {
                            let mut streak = lock(&self.render_failure_streak);
                            *streak = streak.saturating_add(1);
                            *streak
                        };
                        *lock(&self.render_retry_after) =
                            Some(Instant::now() + render_backoff(streak));
                        self.record_render_error(error.to_string());
                    }
                }
            }
        }

        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(framebuffer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, painter.intermediate_fbo());
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                viewport.left_px,
                viewport.from_bottom_px,
                viewport.left_px + width,
                viewport.from_bottom_px + height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
            // Force the window opaque; the compositor must not blur the desktop.
            gl.color_mask(false, false, false, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.color_mask(true, true, true, true);
        }
        lock(&self.stats).paint_micros += paint_start.elapsed().as_micros() as u64;
    }

    fn record_render_error(&self, message: String) {
        let mut should_log = true;
        if let Ok(mut last) = self.last_render_log.lock() {
            should_log = last.is_none_or(|instant| instant.elapsed() >= Duration::from_secs(5));
            if should_log {
                *last = Some(Instant::now());
            }
        }
        {
            let mut stats = lock(&self.stats);
            stats.failures += 1;
            stats.last_error = Some(message.clone());
        }
        if should_log {
            log::error!("mpv render failed: {message}");
        }
    }

    fn target(
        &self,
        gl: &glow::Context,
        width: i32,
        height: i32,
    ) -> Option<(glow::Framebuffer, i32, bool)> {
        if *lock(&self.target_failed_size) == Some((width, height))
            && lock(&self.render_retry_after)
                .is_some_and(|retry_after| Instant::now() < retry_after)
        {
            return None;
        }
        let mut slot = self.target.lock().ok()?;
        if let Some(target) = slot.as_ref() {
            if target.size == (width, height) {
                return Some((target.framebuffer, target.native, false));
            }
        }

        if let Some(old) = slot.take() {
            unsafe {
                gl.delete_framebuffer(old.framebuffer);
                gl.delete_texture(old.texture);
            }
        }

        let (framebuffer, texture) = unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                width,
                height,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            let framebuffer = match gl.create_framebuffer() {
                Ok(framebuffer) => framebuffer,
                Err(_) => {
                    // Do not leak the texture allocated above.
                    gl.bind_texture(glow::TEXTURE_2D, None);
                    gl.delete_texture(texture);
                    drop(slot);
                    self.note_target_failure(width, height);
                    return None;
                }
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                log::error!("offscreen framebuffer incomplete at {width}x{height}");
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                gl.bind_texture(glow::TEXTURE_2D, None);
                gl.delete_framebuffer(framebuffer);
                gl.delete_texture(texture);
                drop(slot);
                self.note_target_failure(width, height);
                return None;
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            (framebuffer, texture)
        };

        *lock(&self.target_failed_size) = None;
        *slot = Some(Target {
            framebuffer,
            native: framebuffer.0.get() as i32,
            texture,
            size: (width, height),
        });
        Some((framebuffer, framebuffer.0.get() as i32, true))
    }

    fn note_target_failure(&self, width: i32, height: i32) {
        *lock(&self.target_failed_size) = Some((width, height));
        *lock(&self.render_retry_after) = Some(Instant::now() + Duration::from_secs(2));
    }

    /// Free the render context and the player, on the GL thread.
    ///
    /// Idempotent. If the caller cannot prove a current GL context, the session
    /// leaks rather than freeing GL objects on an unknown thread. A missed
    /// shutdown is logged and leaks in `Drop`.
    pub fn shutdown(&self, gl: Option<&glow::Context>) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        self.live.store(false, Ordering::SeqCst);
        debug_assert_eq!(std::thread::current().id(), self.thread);

        let Some(gl) = gl else {
            log::error!("render shutdown without a current GL context; leaking");
            self.leak_context_and_player();
            return;
        };

        // 1. Render context before the core. Poisoned mutexes are
        // recovered: dropping the player first would free the mpv handle
        // under a live render context.
        let context = lock(&self.context).take();
        drop(context);

        // 2. GL target.
        if let Some(target) = lock(&self.target).take() {
            unsafe {
                gl.delete_framebuffer(target.framebuffer);
                gl.delete_texture(target.texture);
            }
        }

        // 3. Core.
        let _player = lock(&self.player).take();
        log::debug!("render session shut down");
    }

    fn leak_context_and_player(&self) {
        if let Some(context) = lock(&self.context).take() {
            std::mem::forget(context);
        }
        let _target = lock(&self.target).take();
        if let Some(player) = lock(&self.player).take() {
            std::mem::forget(player);
        }
    }
}

impl Drop for RenderSession {
    fn drop(&mut self) {
        // Even after shutdown, anything still held (a poisoned mutex once
        // stranded the context here) leaks rather than dropping the player
        // before the render context.
        let context = self
            .context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        let player = self
            .player
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if context.is_some() || player.is_some() {
            log::warn!("render session dropped with live resources; leaking");
        }
        if let Some(context) = context {
            std::mem::forget(context);
        }
        if let Some(player) = player {
            std::mem::forget(player);
        }
    }
}

fn get_proc(ctx: &ProcAddress, name: &str) -> *mut c_void {
    let Ok(symbol) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    ctx(&symbol) as *mut c_void
}

#[cfg(test)]
impl RenderSession {
    /// A session with no mpv core, render context, or target, for testing
    /// shutdown without a GL display.
    fn test_stub() -> Arc<Self> {
        Arc::new(Self {
            context: Mutex::new(None),
            target: Mutex::new(None),
            player: Mutex::new(None),
            display: DisplayKind::None,
            live: AtomicBool::new(true),
            shutdown: AtomicBool::new(false),
            frame_pending: Arc::new(AtomicBool::new(true)),
            stats: Mutex::new(RenderStats::default()),
            thread: std::thread::current().id(),
            last_render_log: Mutex::new(None),
            render_failure_streak: Mutex::new(0),
            render_retry_after: Mutex::new(None),
            target_failed_size: Mutex::new(None),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{WaylandDisplayHandle, XlibDisplayHandle};
    use std::ptr::NonNull;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn display_kind_maps_xlib_and_wayland() {
        let pointer = NonNull::<c_void>::dangling();
        let xlib = RawDisplayHandle::Xlib(XlibDisplayHandle::new(Some(pointer), 0));
        assert_eq!(
            display_kind_from_raw(&xlib),
            DisplayKind::X11(pointer.as_ptr() as usize)
        );

        let wayland = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(pointer));
        assert_eq!(
            display_kind_from_raw(&wayland),
            DisplayKind::Wayland(pointer.as_ptr() as usize)
        );
    }

    #[test]
    fn display_kind_rejects_unknown_backends() {
        let handle = RawDisplayHandle::Xlib(XlibDisplayHandle::new(None, 0));
        assert_eq!(display_kind_from_raw(&handle), DisplayKind::None);
    }

    #[test]
    fn render_session_is_send_and_sync() {
        assert_send_sync::<RenderSession>();
    }

    #[test]
    fn shutdown_is_idempotent_without_resources() {
        let session = RenderSession::test_stub();
        assert!(session.is_live());
        session.shutdown(None);
        assert!(!session.is_live());
        session.shutdown(None);
        assert!(session.with_player(|_| ()).is_none());
    }

    #[test]
    fn render_backoff_grows_and_caps() {
        assert_eq!(render_backoff(1), Duration::from_millis(100));
        assert_eq!(render_backoff(2), Duration::from_millis(200));
        assert_eq!(render_backoff(5), Duration::from_millis(1600));
        assert_eq!(render_backoff(50), Duration::from_millis(2000));
    }

    #[test]
    fn shutdown_recovers_from_a_poisoned_context_mutex() {
        let session = RenderSession::test_stub();
        let poisoner = Arc::clone(&session);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.context.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert!(session.context.is_poisoned());
        session.shutdown(None);
        assert!(!session.is_live());
        assert!(session.with_player(|_| ()).is_none());
    }

    #[test]
    fn cached_frame_is_reused_until_a_new_one_arrives() {
        let session = RenderSession::test_stub();
        assert!(session.take_render_request(false));
        assert!(!session.take_render_request(false));
        session.frame_pending.store(true, Ordering::Release);
        assert!(session.take_render_request(false));
        assert!(!session.take_render_request(false));
        session.frame_pending.store(true, Ordering::Release);
        assert!(session.take_render_request(true));
        assert!(!session.take_render_request(false));
    }
}
