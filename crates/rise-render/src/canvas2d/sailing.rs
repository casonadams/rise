use super::{Canvas2dRenderer, DrawableUnit, IsoCamera, Sprite, trace_diamond, trace_ellipse};
use rise_core::{FactionId, World, sim::Landscape};

impl Canvas2dRenderer {
    pub(super) fn wake(&self, unit: &DrawableUnit, size: f32, phase: f32) {
        let ctx = &self.ctx;
        let (x, y) = (unit.sx, unit.sy);
        let swell = 0.016 * phase.cos();
        ctx.set_line_width(f64::from((size * 0.013).max(0.8)));
        for (offset, color) in [
            (0.06, "rgba(164,240,249,.32)"),
            (-0.04, "rgba(231,255,253,.72)"),
        ] {
            trace_ellipse(
                ctx,
                x,
                y + size * offset * 0.3,
                size * (0.44 + offset),
                size * (0.115 + offset * 0.6 + swell),
            );
            ctx.set_stroke_style_str(color);
            ctx.stroke();
        }
    }

    pub(super) fn draw_shoals(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        clock: super::AnimationTime,
    ) {
        let time = clock.angle(180);
        let ctx = &self.ctx;
        let z = cam.zoom;
        for point in world.discovered_shoals(viewer) {
            let (x, y) = cam.world_to_screen(point);
            if !cam.contains(x, y, 32. * z) {
                continue;
            }
            let (tx, ty) = point.to_tile();
            let phase = time + (tx * 17 + ty * 29) as f32;
            let occupied = world.fishing_boat_at(viewer, point).is_some();
            let size = (37. * z).max(19.);
            let rise = phase.sin() * 1.25 * z;
            for i in 0..2 {
                let k = ((phase / std::f32::consts::TAU) * 3. + 0.5 * i as f32).fract();
                trace_ellipse(
                    ctx,
                    x,
                    y + 2. * z,
                    size * (0.31 + 0.29 * k),
                    size * (0.105 + 0.09 * k),
                );
                ctx.set_global_alpha(f64::from((1. - k) * 0.6));
                ctx.set_stroke_style_str("#d3ffff");
                ctx.set_line_width(f64::from(z) * 0.8);
                ctx.stroke();
            }
            let sprite = Sprite::wildlife(u8::from(
                world.settings().landscape == Landscape::Riverlands,
            ));
            ctx.set_global_alpha(if occupied { 0.35 } else { 1. });
            self.atlas.draw(
                ctx,
                sprite,
                (x + phase.cos() * z, y + rise + 5. * z),
                (size, size * 0.88),
                0.86,
            );
            ctx.set_global_alpha(1.);
            if (tx + ty) % 4 == 0 {
                self.gull((x, y), phase, z);
            }
            let color = if occupied { "#79dba3" } else { "#ffdb88" };
            trace_diamond(ctx, x, y + 10. * z, (2.6 * z).max(2.2), (3.1 * z).max(2.6));
            ctx.set_fill_style_str(color);
            ctx.fill();
            ctx.set_stroke_style_str("#163340");
            ctx.stroke();
        }
    }

    fn gull(&self, (x, y): (f32, f32), phase: f32, z: f32) {
        let t = ((phase / std::f32::consts::TAU) % 1.).abs();
        let x = x + (t - 0.5) * 115. * z;
        let y = y - (28. + phase.sin() * 9.) * z;
        let size = 14. * z;
        self.ctx
            .set_global_alpha(f64::from((t * (1. - t) * 6.).min(0.88)));
        self.atlas
            .draw(&self.ctx, Sprite::wildlife(2), (x, y), (size, size), 0.5);
        self.ctx.set_global_alpha(1.);
    }
}
