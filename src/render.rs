use std::ffi::{c_void, CString};
use std::sync::Arc;

use egui::{PaintCallback, Rect};
use egui_glow::{glow, CallbackFn};
use libmpv2::render::{OpenGLInitParams, RenderParam, RenderParamApiType};

use crate::player::Player;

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

fn get_proc(_ctx: &Arc<glow::Context>, name: &str) -> *mut c_void {
    let Ok(symbol) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, symbol.as_ptr()) as *mut c_void }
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

pub fn mpv_paint_callback(player: &Player, rect: Rect) -> PaintCallback {
    // shortcut: the render context is rebuilt per frame, avoiding a self-referential
    // Mpv + RenderContext pair; cache it once a stable GL lifetime is available.
    let mpv: &'static libmpv2::Mpv =
        unsafe { std::mem::transmute::<&libmpv2::Mpv, &'static libmpv2::Mpv>(player.handle()) };
    let callback = CallbackFn::new(move |info, painter| {
        let gl = painter.gl().clone();
        let (w, h) = fbo_size(
            info.viewport.width(),
            info.viewport.height(),
            info.pixels_per_point,
        );
        let params = [
            RenderParam::ApiType(RenderParamApiType::OpenGl),
            RenderParam::InitParams(OpenGLInitParams {
                get_proc_address: get_proc,
                ctx: gl,
            }),
        ];
        if let Ok(context) = mpv.create_render_context(params) {
            let _ = context.render::<Arc<glow::Context>>(0, w as i32, h as i32, true);
        }
    });
    PaintCallback {
        rect,
        callback: Arc::new(callback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fbo_size_tracks_widget_and_scale() {
        assert_eq!(fbo_size(100.0, 50.0, 2.0), (200, 100));
    }
}
