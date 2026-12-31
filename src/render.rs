use std::cell::RefCell;
use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    /// Frosted-glass blur pipeline, created lazily on first use.
    blur: Mutex<Option<Blur>>,
    /// Set once if blur setup fails; surfaces keep translucent fills.
    blur_failed: AtomicBool,
    /// Bumped on every fresh mpv frame so the blur cache knows when the
    /// picture changed (paused video reuses the blurred texture).
    frame_serial: AtomicU64,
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
            blur: Mutex::new(None),
            blur_failed: AtomicBool::new(false),
            frame_serial: AtomicU64::new(0),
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
                        self.frame_serial.fetch_add(1, Ordering::Release);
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

        if let Some(blur) = lock(&self.blur).take() {
            blur.destroy(gl);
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

/// One frosted surface to composite: a rounded rect over the picture,
/// filled with a blurred, tinted sample of the video behind it.
#[derive(Clone, Copy)]
pub struct Frost {
    /// Surface rect in egui points.
    pub rect: egui::Rect,
    /// Whole video area in points; maps the rect to texture UVs.
    pub area: egui::Rect,
    pub radius: f32,
    /// Tint colour (linear-ish sRGB bytes) mixed over the blur.
    pub tint: [u8; 3],
    /// How much tint replaces the blurred picture, 0..=1.
    pub tint_mix: f32,
    pub opacity: f32,
    /// Points at the top edge over which alpha ramps in (Glass band
    /// dissolving into the picture); 0 for a hard rounded edge.
    pub feather_top: f32,
}

thread_local! {
    /// The session + video area frosted surfaces sample this frame.
    /// Set by the root UI each frame; UI-thread only by construction.
    static FROST_CONTEXT: RefCell<Option<(Arc<RenderSession>, egui::Rect)>> =
        const { RefCell::new(None) };
}

/// Publish the render session frosted surfaces may sample, or clear it
/// when no video surface is showing (blur then falls back to fills).
pub fn set_frost_context(session: Option<&Arc<RenderSession>>, area: egui::Rect) {
    FROST_CONTEXT.with(|slot| {
        *slot.borrow_mut() = session.map(|session| (Arc::clone(session), area));
    });
}

/// Build the paint callback for one frosted surface, if a video session
/// is available this frame. The caller still draws its translucent fill
/// first: it is the fallback when GL blur setup ever fails.
pub fn frost_callback(
    rect: egui::Rect,
    radius: f32,
    tint: [u8; 3],
    tint_mix: f32,
    opacity: f32,
    feather_top: f32,
) -> Option<PaintCallback> {
    FROST_CONTEXT.with(|slot| {
        let (session, area) = slot.borrow().clone()?;
        if session.blur_failed.load(Ordering::Acquire) || !session.is_live() {
            return None;
        }
        let frost = Frost {
            rect,
            area,
            radius,
            tint,
            tint_mix,
            opacity,
            feather_top,
        };
        let callback = CallbackFn::new(move |info, painter: &Painter| {
            if session.live.load(Ordering::Acquire) {
                session.paint_frost(&info, painter, &frost);
            }
        });
        Some(PaintCallback {
            rect,
            callback: Arc::new(callback),
        })
    })
}

/// Downsample factor for the blur chain: quarter resolution plus two
/// separable Gaussian passes reads as a ~20px backdrop blur and costs
/// almost nothing, even on software GL.
const BLUR_DIVISOR: i32 = 4;

struct Blur {
    blur_program: glow::Program,
    composite_program: glow::Program,
    vao: glow::VertexArray,
    /// Ping-pong targets at quarter resolution.
    targets: [(glow::Framebuffer, glow::Texture); 2],
    size: (i32, i32),
    /// Frame serial the blurred texture was built from.
    serial: u64,
    /// Whether `targets[0]` currently holds a valid blurred frame.
    ready: bool,
}

impl Blur {
    fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.blur_program);
            gl.delete_program(self.composite_program);
            gl.delete_vertex_array(self.vao);
            for (framebuffer, texture) in self.targets {
                gl.delete_framebuffer(framebuffer);
                gl.delete_texture(texture);
            }
        }
    }
}

const QUAD_VERTEX: &str = r"
layout(location = 0) in vec2 pos;
out vec2 uv;
void main() {
    uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
";

/// Separable Gaussian; `step` is one texel in the blur direction,
/// scaled by the pass radius. Weights are a 9-tap sigma~2 kernel;
/// two H+V rounds at quarter resolution give the wide soft falloff.
const BLUR_FRAGMENT: &str = r"
uniform sampler2D tex;
uniform vec2 step;
in vec2 uv;
out vec4 color;
void main() {
    vec3 sum = texture(tex, uv).rgb * 0.227027;
    sum += texture(tex, uv + step * 1.0).rgb * 0.194595;
    sum += texture(tex, uv - step * 1.0).rgb * 0.194595;
    sum += texture(tex, uv + step * 2.0).rgb * 0.121622;
    sum += texture(tex, uv - step * 2.0).rgb * 0.121622;
    sum += texture(tex, uv + step * 3.0).rgb * 0.054054;
    sum += texture(tex, uv - step * 3.0).rgb * 0.054054;
    sum += texture(tex, uv + step * 4.0).rgb * 0.016216;
    sum += texture(tex, uv - step * 4.0).rgb * 0.016216;
    color = vec4(sum, 1.0);
}
";

/// Composite one frosted rect: sample the blurred picture where the
/// rect sits over the video, boost saturation slightly (acrylic),
/// mix the tint, and clip with a rounded-rect SDF. Output is
/// premultiplied, matching egui's blend state.
const COMPOSITE_FRAGMENT: &str = r"
uniform sampler2D tex;
uniform vec2 uv_min;
uniform vec2 uv_max;
uniform vec2 rect_size;
uniform float radius;
uniform vec3 tint;
uniform float tint_mix;
uniform float opacity;
uniform float feather_top;
in vec2 uv;
out vec4 color;
void main() {
    vec2 sample_uv = clamp(mix(uv_min, uv_max, uv), 0.0, 1.0);
    vec3 blurred = texture(tex, sample_uv).rgb;
    float luma = dot(blurred, vec3(0.299, 0.587, 0.114));
    blurred = clamp(mix(vec3(luma), blurred, 1.25), 0.0, 1.0);
    vec3 rgb = mix(blurred, tint, tint_mix);
    vec2 p = (uv - 0.5) * rect_size;
    vec2 q = abs(p) - (rect_size * 0.5 - radius);
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    float alpha = clamp(0.5 - dist, 0.0, 1.0);
    if (feather_top > 0.0) {
        float from_top = (1.0 - uv.y) * rect_size.y;
        alpha *= smoothstep(0.0, feather_top, from_top);
    }
    alpha *= opacity;
    color = vec4(rgb * alpha, alpha);
}
";

fn shader_prefix(gl: &glow::Context) -> &'static str {
    let version = unsafe { gl.get_parameter_string(glow::VERSION) };
    if version.contains("OpenGL ES") {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 330 core\n"
    }
}

fn compile_program(
    gl: &glow::Context,
    prefix: &str,
    fragment: &str,
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program().map_err(|error| error.to_string())?;
        let mut shaders = Vec::new();
        for (kind, source) in [
            (glow::VERTEX_SHADER, QUAD_VERTEX),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind).map_err(|error| error.to_string())?;
            gl.shader_source(shader, &format!("{prefix}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                let log = gl.get_shader_info_log(shader);
                gl.delete_shader(shader);
                gl.delete_program(program);
                return Err(log);
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(log);
        }
        Ok(program)
    }
}

fn blur_target(
    gl: &glow::Context,
    width: i32,
    height: i32,
) -> Result<(glow::Framebuffer, glow::Texture), String> {
    unsafe {
        let texture = gl.create_texture().map_err(|error| error.to_string())?;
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
        for (param, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, param, value as i32);
        }
        let framebuffer = gl.create_framebuffer().map_err(|error| error.to_string())?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        let complete = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.bind_texture(glow::TEXTURE_2D, None);
        if !complete {
            gl.delete_framebuffer(framebuffer);
            gl.delete_texture(texture);
            return Err("blur framebuffer incomplete".to_owned());
        }
        Ok((framebuffer, texture))
    }
}

impl RenderSession {
    fn paint_frost(&self, info: &PaintCallbackInfo, painter: &Painter, frost: &Frost) {
        debug_assert_eq!(std::thread::current().id(), self.thread);
        let gl = painter.gl();
        // Source picture: the mpv offscreen texture, full viewport.
        let (source_texture, source_size) = {
            let slot = lock(&self.target);
            match slot.as_ref() {
                Some(target) => (target.texture, target.size),
                None => return,
            }
        };
        if source_size.0 <= 0 || source_size.1 <= 0 {
            return;
        }
        let mut slot = lock(&self.blur);
        if slot.is_none() {
            match self.create_blur(gl, source_size) {
                Ok(blur) => *slot = Some(blur),
                Err(error) => {
                    log::warn!("backdrop blur unavailable, keeping translucent fills: {error}");
                    self.blur_failed.store(true, Ordering::Release);
                    return;
                }
            }
        }
        let blur = slot.as_mut().expect("blur just created");
        let wanted = (
            (source_size.0 / BLUR_DIVISOR).max(1),
            (source_size.1 / BLUR_DIVISOR).max(1),
        );
        if blur.size != wanted {
            match (
                blur_target(gl, wanted.0, wanted.1),
                blur_target(gl, wanted.0, wanted.1),
            ) {
                (Ok(a), Ok(b)) => {
                    for (framebuffer, texture) in blur.targets {
                        unsafe {
                            gl.delete_framebuffer(framebuffer);
                            gl.delete_texture(texture);
                        }
                    }
                    blur.targets = [a, b];
                    blur.size = wanted;
                    blur.ready = false;
                }
                _ => {
                    log::warn!("backdrop blur resize failed, keeping translucent fills");
                    self.blur_failed.store(true, Ordering::Release);
                    return;
                }
            }
        }

        let serial = self.frame_serial.load(Ordering::Acquire);
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(blur.vao));
            gl.active_texture(glow::TEXTURE0);

            if !blur.ready || blur.serial != serial {
                // Downsample + two separable rounds. Pass order keeps
                // the result in targets[0]: src->A, A->B, B->A, A->B, B->A
                // would be five; instead src->B first, then H/V twice
                // landing in A.
                let (w, h) = (blur.size.0 as f32, blur.size.1 as f32);
                let passes: [(glow::Texture, usize, [f32; 2]); 4] = [
                    (source_texture, 1, [1.0 / w, 0.0]),
                    (blur.targets[1].1, 0, [0.0, 1.0 / h]),
                    (blur.targets[0].1, 1, [1.8 / w, 0.0]),
                    (blur.targets[1].1, 0, [0.0, 1.8 / h]),
                ];
                gl.use_program(Some(blur.blur_program));
                let step = gl.get_uniform_location(blur.blur_program, "step");
                let tex = gl.get_uniform_location(blur.blur_program, "tex");
                gl.uniform_1_i32(tex.as_ref(), 0);
                for (source, dest, step_xy) in &passes {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(blur.targets[*dest].0));
                    gl.viewport(0, 0, blur.size.0, blur.size.1);
                    gl.bind_texture(glow::TEXTURE_2D, Some(*source));
                    gl.uniform_2_f32(step.as_ref(), step_xy[0], step_xy[1]);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
                blur.serial = serial;
                blur.ready = true;
            }

            // Composite into egui's target. egui set the viewport to
            // this callback's rect and re-prepares state afterwards;
            // scissor (the clip rect) goes back on for the quad.
            gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
            let viewport = info.viewport_in_pixels();
            gl.viewport(
                viewport.left_px,
                viewport.from_bottom_px,
                viewport.width_px,
                viewport.height_px,
            );
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE_MINUS_DST_ALPHA,
                glow::ONE,
            );
            gl.use_program(Some(blur.composite_program));
            let program = blur.composite_program;
            let uniform = |name: &str| gl.get_uniform_location(program, name);
            gl.uniform_1_i32(uniform("tex").as_ref(), 0);
            // Rect position inside the video area -> UV window. The
            // mpv texture is bottom-up (render flip), so V inverts.
            let area = frost.area;
            let rect = frost.rect;
            let u0 = (rect.left() - area.left()) / area.width().max(1.0);
            let u1 = (rect.right() - area.left()) / area.width().max(1.0);
            let v_top = 1.0 - (rect.top() - area.top()) / area.height().max(1.0);
            let v_bottom = 1.0 - (rect.bottom() - area.top()) / area.height().max(1.0);
            // Quad uv.y=0 is the bottom of the rect on screen.
            gl.uniform_2_f32(uniform("uv_min").as_ref(), u0, v_bottom);
            gl.uniform_2_f32(uniform("uv_max").as_ref(), u1, v_top);
            gl.uniform_2_f32(uniform("rect_size").as_ref(), rect.width(), rect.height());
            // A radius past half the short side inverts the SDF corners
            // (pill chips pass radius_lg on a 36pt-tall rect).
            let radius = frost
                .radius
                .clamp(0.0, (rect.width().min(rect.height()) * 0.5).max(0.0));
            gl.uniform_1_f32(uniform("radius").as_ref(), radius);
            gl.uniform_3_f32(
                uniform("tint").as_ref(),
                f32::from(frost.tint[0]) / 255.0,
                f32::from(frost.tint[1]) / 255.0,
                f32::from(frost.tint[2]) / 255.0,
            );
            gl.uniform_1_f32(uniform("tint_mix").as_ref(), frost.tint_mix);
            gl.uniform_1_f32(uniform("opacity").as_ref(), frost.opacity.clamp(0.0, 1.0));
            gl.uniform_1_f32(uniform("feather_top").as_ref(), frost.feather_top);
            gl.bind_texture(glow::TEXTURE_2D, Some(blur.targets[0].1));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    fn create_blur(&self, gl: &glow::Context, source_size: (i32, i32)) -> Result<Blur, String> {
        let prefix = shader_prefix(gl);
        let blur_program = compile_program(gl, prefix, BLUR_FRAGMENT)?;
        let composite_program = match compile_program(gl, prefix, COMPOSITE_FRAGMENT) {
            Ok(program) => program,
            Err(error) => {
                unsafe { gl.delete_program(blur_program) };
                return Err(error);
            }
        };
        let size = (
            (source_size.0 / BLUR_DIVISOR).max(1),
            (source_size.1 / BLUR_DIVISOR).max(1),
        );
        let (vao, targets) = unsafe {
            let vao = gl.create_vertex_array().map_err(|e| e.to_string())?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer().map_err(|e| e.to_string())?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let triangle: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                std::slice::from_raw_parts(triangle.as_ptr().cast::<u8>(), 24),
                glow::STATIC_DRAW,
            );
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            // The VBO is referenced by the VAO; deleting the name keeps
            // the buffer alive until the VAO goes.
            gl.delete_buffer(vbo);
            let a = match blur_target(gl, size.0, size.1) {
                Ok(a) => a,
                Err(error) => {
                    gl.delete_vertex_array(vao);
                    return Err(error);
                }
            };
            let b = match blur_target(gl, size.0, size.1) {
                Ok(b) => b,
                Err(error) => {
                    gl.delete_framebuffer(a.0);
                    gl.delete_texture(a.1);
                    gl.delete_vertex_array(vao);
                    return Err(error);
                }
            };
            (vao, [a, b])
        };
        Ok(Blur {
            blur_program,
            composite_program,
            vao,
            targets,
            size,
            serial: u64::MAX,
            ready: false,
        })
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
            blur: Mutex::new(None),
            blur_failed: AtomicBool::new(false),
            frame_serial: AtomicU64::new(0),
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
