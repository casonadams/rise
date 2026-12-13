use super::Inset;
use crate::{
    FrameScene, RenderOverlay,
    aviation::Guidance,
    canvas2d::{trace_diamond, trace_ellipse},
    faction_color,
};
use rise_core::{FIXED_SCALE, Vec2, World};

impl Inset<'_> {
    pub(super) fn airspace(&self, world: &World, scene: &FrameScene, overlay: RenderOverlay) {
        let ctx = self.ctx;
        if let Some(guide) = overlay
            .flight
            .and_then(|p| p.guidance(world, overlay.viewer))
        {
            self.flight_path(&guide);
        }
        for drop in &scene.airspace.drops {
            let (x, y) = self.point(drop.position);
            ctx.set_fill_style_str("#9ef5c8");
            ctx.fill_rect(x - 1., y - 3., 2., 6.);
            ctx.fill_rect(x - 3., y - 1., 6., 2.);
        }
        for aircraft in &scene.airspace.aircraft {
            let (x, y) = self.point(aircraft.position);
            let r = (self.size as f32 / 88.).clamp(3., 6.);
            trace_diamond(ctx, x as f32, y as f32, r, r * 1.3);
            ctx.set_stroke_style_str("#fff4bd");
            ctx.set_line_width(1.4);
            ctx.set_fill_style_str(&faction_color(aircraft.owner));
            ctx.fill();
            ctx.stroke();
        }
    }

    fn map_ring(&self, at: Vec2, radius: i32) {
        let (x, y) = self.point(at);
        let r = f64::from(radius) / f64::from(FIXED_SCALE);
        trace_ellipse(
            self.ctx,
            x as f32,
            y as f32,
            (r * self.step.0) as f32,
            (r * self.step.1) as f32,
        );
        self.ctx.stroke();
    }

    fn flight_path(&self, guide: &Guidance) {
        let ctx = self.ctx;
        ctx.set_line_width(1.6);
        ctx.set_stroke_style_str("#ffdc8c");
        self.map_ring(guide.offer.origin, guide.offer.range);
        ctx.set_stroke_style_str("#83ffdf");
        for &site in &guide.landings {
            let (x, y) = self.point(site);
            trace_ellipse(ctx, x as f32, y as f32, 8., 8.);
            ctx.stroke();
        }
        if let Some(target) = &guide.destination {
            let (x, y) = self.point(guide.offer.origin);
            let (a, b) = self.point(target.position);
            if !target.valid {
                ctx.set_stroke_style_str("#ff917d");
            }
            ctx.begin_path();
            ctx.move_to(x, y);
            ctx.line_to(a, b);
            ctx.stroke();
            self.map_ring(target.position, target.radius);
        }
    }
}
