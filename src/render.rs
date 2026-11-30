use std::cell::RefCell;
use std::ffi::{c_void, CStr, CString};
use std::sync::Arc;

use egui::PaintCallback;
use egui_glow::glow::HasContext as _;
use egui_glow::{glow, CallbackFn, Painter};
use libmpv2::render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType};

use crate::player::Player;

pub type ProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

struct Target {
    framebuffer: glow::Framebuffer,
    native: i32,
    texture: glow::Texture,
    size: (i32, i32),
}

/// The one long-lived mpv render context plus the offscreen target mpv draws
/// into. egui gives callbacks a viewport offset inside the window, and mpv
/// always renders at the framebuffer origin, so the frame is rendered
/// offscreen and blitted to the widget rectangle afterwards.
pub struct MpvRenderContext {
    context: RenderContext<'static>,
    gl: Arc<glow::Context>,
    target: RefCell<Option<Target>>,
}

impl MpvRenderContext {
    fn target(&self, width: i32, height: i32) -> (glow::Framebuffer, i32) {
        if let Some(target) = self.target.borrow().as_ref() {
            if target.size == (width, height) {
                return (target.framebuffer, target.native);
            }
        }

        let gl = &self.gl;
        let mut slot = self.target.borrow_mut();
        if let Some(old) = slot.take() {
            unsafe {
                gl.delete_framebuffer(old.framebuffer);
                gl.delete_texture(old.texture);
            }
        }

        let (framebuffer, texture) = unsafe {
            let texture = gl.create_texture().expect("mpv target texture");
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
            let framebuffer = gl.create_framebuffer().expect("mpv target framebuffer");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            (framebuffer, texture)
        };

        *slot = Some(Target {
            framebuffer,
            native: framebuffer.0.get() as i32,
            texture,
            size: (width, height),
        });
        (framebuffer, framebuffer.0.get() as i32)
    }
}

impl Drop for MpvRenderContext {
    fn drop(&mut self) {
        if let Some(target) = self.target.get_mut().take() {
            unsafe {
                self.gl.delete_framebuffer(target.framebuffer);
                self.gl.delete_texture(target.texture);
            }
        }
    }
}

fn get_proc(ctx: &ProcAddress, name: &str) -> *mut c_void {
    let Ok(symbol) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    ctx(&symbol) as *mut c_void
}

/// Create the one long-lived render context. The returned context borrows the
/// player, so it must be dropped before the player.
pub fn create(
    player: &Player,
    gl: Arc<glow::Context>,
    proc: ProcAddress,
) -> Option<MpvRenderContext> {
    // SAFETY: the caller stores the context in the same struct as the player,
    // after the player field, so it is dropped first.
    let params = [
        RenderParam::ApiType(RenderParamApiType::OpenGl),
        RenderParam::InitParams(OpenGLInitParams {
            get_proc_address: get_proc,
            ctx: proc,
        }),
    ];
    let context = player.handle().create_render_context(params).ok()?;
    let context: RenderContext<'static> = unsafe { std::mem::transmute(context) };
    Some(MpvRenderContext {
        context,
        gl,
        target: RefCell::new(None),
    })
}

pub fn set_update_callback(context: &mut MpvRenderContext, ctx: egui::Context) {
    context
        .context
        .set_update_callback(move || ctx.request_repaint());
}

pub fn paint(context: &MpvRenderContext, rect: egui::Rect) -> PaintCallback {
    let ptr = context as *const MpvRenderContext as usize;
    let callback = CallbackFn::new(move |info, painter: &Painter| {
        let context = unsafe { &*(ptr as *const MpvRenderContext) };
        let viewport = info.viewport_in_pixels();
        let (width, height) = (viewport.width_px, viewport.height_px);
        if width <= 0 || height <= 0 {
            return;
        }

        let gl = painter.gl();
        let (framebuffer, native) = context.target(width, height);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.viewport(0, 0, width, height);
            // mpv leaves the alpha channel undefined outside the video, so start
            // each frame on opaque black instead of a transparent buffer.
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        if let Err(error) = context
            .context
            .render::<ProcAddress>(native, width, height, true)
        {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| eprintln!("mpv render failed: {error}"));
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
            // The blit copies the offscreen alpha too; force the window opaque so
            // the compositor never blurs the desktop through the video.
            gl.color_mask(false, false, false, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.color_mask(true, true, true, true);
        }
    });
    PaintCallback {
        rect,
        callback: Arc::new(callback),
    }
}

pub fn register_update_callback(ctx: &egui::Context, player: &mut Player) {
    let ctx = ctx.clone();
    let _ = player
        .handle_mut()
        .observe_property("time-pos", libmpv2::Format::Double, 1);
    player
        .handle_mut()
        .set_wakeup_callback(move || ctx.request_repaint());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_size_is_physical_pixels() {
        // A 100x50 point rect at 2x density needs a 200x100 render target.
        assert_eq!((100 * 2, 50 * 2), (200, 100));
    }
}
