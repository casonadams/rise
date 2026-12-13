use super::{AnimationTime, Canvas2dRenderer, IsoCamera};
use rise_core::{FactionId, Visibility, World};
use web_sys::CanvasRenderingContext2d as Context;

type Point = (f32, f32);

impl Canvas2dRenderer {
    pub(super) fn seabirds(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        time: AnimationTime,
    ) {
        if cam.zoom < 0.8 {
            return;
        }
        let w = world.map.width as f32;
        let h = world.map.height as f32;
        let centers = [(4., 6.), (w - 7., 3.), (6., h - 4.), (w - 5., h - 7.)];
        let ctx = &self.ctx;
        ctx.save();
        for (i, (x, y)) in centers.into_iter().enumerate() {
            let (sx, sy) = cam.tile_to_screen(x, y);
            if !cam.contains(sx, sy, 285. * cam.zoom) {
                continue;
            }
            let t = time.angle(632 + 29 * i as u64) + i as f32 * 1.92;
            for (j, (lag, side)) in [(0., 0.), (0.12, -16.), (0.22, 11.)]
                .into_iter()
                .enumerate()
            {
                let phase = t - lag;
                let radius = 176. + side + 24. * (2. * phase).sin();
                let px = sx + cam.zoom * radius * phase.cos();
                let py = sy + cam.zoom * 0.44 * radius * phase.sin();
                let (tx, ty) = cam.screen_to_world(px, py).to_tile();
                let border = (
                    tx.clamp(0, world.map.width - 1),
                    ty.clamp(0, world.map.height - 1),
                );
                if world.visibility_at(viewer, border.0, border.1) != Visibility::Visible {
                    continue;
                }
                let wind = phase * 4. + j as f32 * 0.4;
                let beat = time.angle(8 + j as u64) + j as f32;
                let lift = 0.17 + beat.sin() * (wind.cos() * 1.7).clamp(0., 1.);
                gull(ctx, (px, py), phase, lift, cam.zoom);
            }
        }
        ctx.restore();
    }
}

fn gull(ctx: &Context, (x, y): Point, angle: f32, lift: f32, z: f32) {
    super::super::trace_ellipse(ctx, x + 11. * z, y + 6. * z, 5. * z, 1.4 * z);
    ctx.set_fill_style_str("rgba(8,26,36,.21)");
    ctx.fill();
    let (u, v) = (-angle.sin(), angle.cos());
    let altitude = 34. + angle.cos() * 8. - lift * 0.62;
    let local = |ahead: f32, across: f32, height: f32| {
        (
            f64::from(x + z * (ahead * u - across * v)),
            f64::from(y + z * ((ahead * v + across * u) * 0.5 - height - altitude)),
        )
    };
    let body = local(0., 0., 0.);
    ctx.set_line_join("round");
    ctx.set_line_width(f64::from(z) * 0.56);
    ctx.set_stroke_style_str("rgba(11,38,48,.78)");
    for sign in [-1., 1.] {
        let bank = sign * 1.1;
        let wrist = local(0.8, 4. * sign, 2.2 + lift * 1.8 + bank);
        let tip = local(-2., (7.5 - lift.abs()) * sign, 5. * lift + bank);
        let edge = local(-1.3, 3.7 * sign, 1.9 + lift * 1.8 + bank);
        ctx.begin_path();
        ctx.move_to(body.0, body.1);
        ctx.quadratic_curve_to(wrist.0, wrist.1, tip.0, tip.1);
        ctx.quadratic_curve_to(edge.0, edge.1, body.0, body.1);
        ctx.set_fill_style_str(if sign * lift > 0. {
            "#cbd7d6"
        } else {
            "#fffeed"
        });
        ctx.fill();
        ctx.stroke();
    }
    let tail = local(-3.5, 0., 0.5);
    let head = local(3., 0., 1.);
    ctx.begin_path();
    ctx.move_to(tail.0, tail.1);
    ctx.line_to(head.0, head.1);
    ctx.set_line_width(f64::from(z) * 1.8);
    ctx.stroke();
    ctx.set_stroke_style_str("#fffdf3");
    ctx.set_line_width(f64::from(z));
    ctx.stroke();
}
