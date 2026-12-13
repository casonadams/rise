use super::{Canvas2dRenderer, IsoCamera, trace_diamond, trace_ellipse};
use rise_core::World;
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn mission_zone(&self, world: &World, cam: &IsoCamera, time: super::AnimationTime) {
        let Some(zone) = world.mission_zone() else {
            return;
        };
        let center = cam.world_to_screen(zone.center);
        let radii = super::reach_radii(cam, zone.radius);
        if !cam.contains(center.0, center.1, radii.0 + 14.) {
            return;
        }
        let ctx = &self.ctx;
        let (a, b) = center;
        let phase = time.angle(80);
        ctx.save();
        trace_ellipse(ctx, a, b, radii.0, radii.1);
        ctx.set_fill_style_str("rgba(247,189,65,.10)");
        ctx.fill();
        for (stroke, width) in [("rgba(55,33,7,.7)", 4.0), ("#f9ce66", 1.75)] {
            ctx.set_stroke_style_str(stroke);
            ctx.set_line_width(width);
            ctx.stroke();
        }
        let r = (2.0 + cam.zoom).min(6.);
        for i in 0..16 {
            let angle = std::f32::consts::TAU * i as f32 / 16.;
            let x = a + radii.0 * angle.cos();
            let y = b + radii.1 * angle.sin();
            jewel(ctx, (x, y), r);
        }
        let size = (r + 2.) * (1. + phase.cos() * 0.13);
        jewel(ctx, center, size);
        ctx.restore();
    }
}

pub(super) fn zone_marker(
    ctx: &CanvasRenderingContext2d,
    (x, y): (f32, f32),
    (rx, ry): (f32, f32),
) {
    trace_ellipse(ctx, x, y, rx, ry);
    ctx.set_fill_style_str("rgba(255,192,85,.2)");
    ctx.fill();
    ctx.set_line_width(1.6);
    ctx.set_stroke_style_str("#ffd471");
    ctx.stroke();
    jewel(ctx, (x, y), 3.);
}

fn jewel(ctx: &CanvasRenderingContext2d, (x, y): (f32, f32), size: f32) {
    trace_diamond(ctx, x, y, size, size * 1.4);
    ctx.set_fill_style_str("#ffdf85");
    ctx.set_stroke_style_str("#633f1b");
    ctx.set_line_width(1.3);
    ctx.fill();
    ctx.stroke();
}
