use super::{Canvas2dRenderer, DrawableUnit, FrameScene, IsoCamera, trace_ellipse};
use crate::battle::{BattleView, Footprint};
use rise_core::{FactionId, Visibility, World};
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn draw_tracks(
        &self,
        world: &World,
        scene: &FrameScene,
        cam: &IsoCamera,
        viewer: FactionId,
        battle: &BattleView,
    ) {
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_line_cap("round");
        for unit in &scene.units {
            if !cam.contains(unit.sx, unit.sy, 160. * cam.zoom) {
                continue;
            }
            for print in battle.prints(unit.id, world.tick) {
                let (x, y) = print.ground.to_tile();
                if world.visibility_at(viewer, x, y) != Visibility::Visible {
                    continue;
                }
                let point = cam.world_to_screen(print.ground);
                let envelope = (1. - print.progress).powi(2);
                ctx.set_global_alpha(f64::from(envelope));
                if world.map.navigable(x, y) {
                    foam(ctx, cam, point, &print, unit);
                } else if cam.zoom >= 0.82 {
                    dust(ctx, cam, point, &print, unit);
                }
            }
        }
        ctx.restore();
    }
}

fn foam(
    ctx: &CanvasRenderingContext2d,
    cam: &IsoCamera,
    (x, y): (f32, f32),
    print: &Footprint,
    unit: &DrawableUnit,
) {
    let (to_x, to_y) = cam.world_to_screen(print.heading);
    let (dx, dy) = (to_x - x, to_y - y);
    let size = cam.zoom * unit.sprite.actor_size(unit.kind);
    let side = (0.12 + 0.29 * print.progress) * size / dx.hypot(dy).max(0.01);
    let (u, v) = (-dy * side, dx * side * 0.68);
    ctx.begin_path();
    ctx.move_to((x + u).into(), (y + v).into());
    ctx.quadratic_curve_to(
        (x - dx * side).into(),
        (y - dy * side).into(),
        (x - u).into(),
        (y - v).into(),
    );
    ctx.set_stroke_style_str("rgba(205,254,255,.78)");
    ctx.set_line_width(f64::from((size * 0.023).max(0.7)));
    ctx.stroke();
}

fn dust(
    ctx: &CanvasRenderingContext2d,
    cam: &IsoCamera,
    (x, y): (f32, f32),
    print: &Footprint,
    unit: &DrawableUnit,
) {
    let size = unit.sprite.actor_size(unit.kind) * cam.zoom;
    let weight = size * 0.068;
    trace_ellipse(ctx, x, y, weight, weight * 0.55);
    ctx.set_fill_style_str("rgba(64,40,18,.46)");
    ctx.fill();
    let drift = print.progress * size;
    let puff = weight + drift * 0.36;
    trace_ellipse(ctx, x + drift * 0.17, y - drift * 0.33, puff, puff * 0.76);
    ctx.set_fill_style_str("rgba(250,224,169,.54)");
    ctx.fill();
}
