use std::ffi::{c_void, CStr, CString};
use std::sync::Arc;

use egui::{PaintCallback, Rect};
use egui_glow::{glow, CallbackFn};
use libmpv2::render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType};

use crate::player::Player;

pub type ProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;
pub type MpvRenderContext = RenderContext<'static>;

pub fn fbo_size(widget_width_px: f32, widget_height_px: f32, pixels_per_point: f32) -> (u32, u32) {
    let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    (
        (widget_width_px.max(0.0) * scale).round() as u32,
        (widget_height_px.max(0.0) * scale).round() as u32,
    )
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
) -> Option<RenderContext<'static>> {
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
    let _ = gl;
    Some(context)
}

pub fn set_update_callback(context: &mut RenderContext<'static>, ctx: egui::Context) {
    context.set_update_callback(move || ctx.request_repaint());
}

pub fn paint(context: &RenderContext<'static>, rect: Rect) -> PaintCallback {
    let ptr = context as *const RenderContext<'static> as usize;
    let callback = CallbackFn::new(move |info, _painter| {
        let context = unsafe { &*(ptr as *const RenderContext<'static>) };
        let (w, h) = fbo_size(
            info.viewport.width(),
            info.viewport.height(),
            info.pixels_per_point,
        );
        let _ = context.render::<ProcAddress>(0, w as i32, h as i32, true);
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
    fn fbo_size_tracks_widget_and_scale() {
        assert_eq!(fbo_size(100.0, 50.0, 2.0), (200, 100));
    }
}
