use super::{
    AnimationTime, Canvas2dRenderer, FrameScene, IsoCamera, RenderOverlay, Sprite, trace_diamond,
    trace_ellipse,
};
use crate::aviation::{Aircraft, Airspace, Guidance, SupplyDrop};
use rise_core::{
    BuildingKind, TICKS_PER_SECOND, World,
    sim::{AirService, BOARDING_RADIUS, FlightPhase, SUPPLY_RANGE},
};
use web_sys::CanvasRenderingContext2d;

type Point = (f32, f32);
const ROUTE: &str = "#ffdf89";
const CLEAR: &str = "#89ffdf";
const BLOCKED: &str = "#ff9583";

impl Canvas2dRenderer {
    pub(super) fn flight_zones(
        &self,
        world: &World,
        cam: &IsoCamera,
        scene: &FrameScene,
        overlay: RenderOverlay,
    ) {
        if let Some(guide) = overlay
            .flight
            .and_then(|p| p.guidance(world, overlay.viewer))
        {
            self.guidance(cam, &guide);
        } else if let Some(base) = scene
            .buildings
            .iter()
            .find(|b| b.kind == BuildingKind::Airfield && b.selected && b.owner == overlay.viewer)
        {
            self.flight_ring(
                cam,
                (base.sx, base.sy),
                BOARDING_RADIUS,
                "rgba(129,255,216,.53)",
            );
            if let Some(flight) = world.flight(base.id)
                && flight.phase(world.tick) != FlightPhase::Refueling
            {
                let end = cam.world_to_screen(flight.destination());
                course(&self.ctx, (base.sx, base.sy), end, ROUTE);
            }
        }
        for drop in &scene.airspace.drops {
            if world.allied(overlay.viewer, drop.owner) {
                let center = cam.world_to_screen(drop.position);
                self.flight_ring(cam, center, SUPPLY_RANGE, "rgba(129,255,216,.72)");
            }
        }
    }

    fn flight_ring(&self, cam: &IsoCamera, at: Point, radius: i32, stroke: &str) {
        self.trace_reach(cam, at, radius);
        self.ctx.set_line_width(1.6);
        self.ctx.set_stroke_style_str(stroke);
        self.ctx.stroke();
    }

    fn guidance(&self, cam: &IsoCamera, guide: &Guidance) {
        let origin = cam.world_to_screen(guide.offer.origin);
        self.flight_ring(cam, origin, guide.offer.range, ROUTE);
        let ctx = &self.ctx;
        if guide.service == AirService::Airlift {
            self.flight_ring(cam, origin, BOARDING_RADIUS, CLEAR);
            for &site in &guide.landings {
                let (x, y) = cam.world_to_screen(site);
                trace_ellipse(ctx, x, y, 58. * cam.zoom, 29. * cam.zoom);
                ctx.stroke();
            }
        }
        let Some(target) = &guide.destination else {
            return;
        };
        let end = cam.world_to_screen(target.position);
        let color = if target.valid { CLEAR } else { BLOCKED };
        self.flight_ring(cam, end, target.radius, color);
        ctx.set_fill_style_str(if target.valid {
            "rgba(41,219,179,.11)"
        } else {
            "rgba(255,72,65,.08)"
        });
        ctx.fill();
        course(ctx, origin, end, color);
        trace_diamond(ctx, end.0, end.1, 15. * cam.zoom, 7.5 * cam.zoom);
        ctx.set_fill_style_str(color);
        ctx.fill();
    }

    pub(super) fn draw_airspace(&self, sky: &Airspace, cam: &IsoCamera, time: AnimationTime) {
        for drop in &sky.drops {
            self.supply_crate(cam, drop, time);
        }
        for a in &sky.aircraft {
            if cam.contains(a.ground.0, a.ground.1, a.altitude + a.size) {
                self.aircraft(a, time);
            }
        }
    }

    fn supply_crate(&self, cam: &IsoCamera, drop: &SupplyDrop, time: AnimationTime) {
        let (x, y) = cam.world_to_screen(drop.position);
        let z = cam.zoom;
        let (sprite, dx, dy, w) = if drop.descent > 0. {
            (
                Sprite::service(AirService::Relief),
                time.angle(30).sin() * drop.descent * 8.,
                55. * drop.descent,
                38.,
            )
        } else {
            (Sprite::SUPPLIES, 0., 0., 27.)
        };
        self.draw_shadow(x, y, 13. * z);
        self.atlas.draw(
            &self.ctx,
            sprite,
            (x + dx * z, y - dy * z),
            (w * z, w * z),
            0.9,
        );
        let seconds = drop.remaining.div_ceil(TICKS_PER_SECOND);
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_text_align("center");
        ctx.set_font("bold 11px sans-serif");
        ctx.set_fill_style_str("#c2fff0");
        ctx.set_stroke_style_str("#122924");
        ctx.set_line_width(3.);
        let label = format!("{seconds}s");
        let (cx, cy) = (x.into(), (y + 13.).into());
        if let Err(e) = ctx
            .stroke_text(&label, cx, cy)
            .and_then(|()| ctx.fill_text(&label, cx, cy))
        {
            web_sys::console::error_1(&e);
        }
        ctx.restore();
    }

    fn aircraft(&self, a: &Aircraft, time: AnimationTime) {
        let ctx = &self.ctx;
        let (x, y) = a.ground;
        ctx.save();
        trace_ellipse(
            ctx,
            x + a.altitude * 0.2,
            y + 5.,
            a.size * 0.34,
            a.size * 0.14,
        );
        ctx.set_fill_style_str("rgba(14,23,37,.24)");
        ctx.fill();
        let (s, c) = a.heading.sin_cos();
        let bank = a.bank.cos();
        let flat = Aircraft::FORESHORTENING;
        if let Err(e) = ctx.transform(
            (c * bank).into(),
            (s * bank * flat).into(),
            (-s).into(),
            (c * flat).into(),
            x.into(),
            (y - a.altitude).into(),
        ) {
            web_sys::console::error_1(&e);
        } else {
            let size = a.size;
            slipstream(ctx, size, time);
            let center = (0., size * (Sprite::UNIT_ANCHOR - 0.5));
            if !self.atlas.draw_actor(ctx, a.sprite, a.owner, center, size) {
                trace_diamond(ctx, 0., 0., size * 0.34, size * 0.46);
                ctx.set_fill_style_str(ROUTE);
                ctx.fill();
            }
            if time.cycle(27) < 0.13 {
                for (side, color) in [(-1., "#ff8264"), (1., "#c1ffbd")] {
                    trace_ellipse(ctx, side * size * 0.45, -0.04 * size, 1.9, 2.2);
                    ctx.set_fill_style_str(color);
                    ctx.fill();
                }
            }
        }
        ctx.restore();
    }
}

fn slipstream(ctx: &CanvasRenderingContext2d, size: f32, time: AnimationTime) {
    let s = f64::from(size);
    let len = 0.9 + 0.06 * f64::from(time.angle(14).cos());
    for x in [-0.32 * s, 0.32 * s] {
        ctx.begin_path();
        ctx.move_to(x - 0.7, 0.);
        ctx.line_to(x, s * len);
        ctx.line_to(x + 0.7, 0.);
        ctx.set_fill_style_str("rgba(235,250,255,.57)");
        ctx.fill();
    }
}

fn course(ctx: &CanvasRenderingContext2d, (x, y): Point, (u, v): Point, color: &str) {
    let count = ((u - x).hypot(v - y) / 15.).ceil().max(1.) as i32;
    ctx.begin_path();
    for n in 0..count {
        let a = n as f32 / count as f32;
        let b = (n as f32 + 0.55) / count as f32;
        ctx.move_to((x + (u - x) * a).into(), (y + (v - y) * a).into());
        ctx.line_to((x + (u - x) * b).into(), (y + (v - y) * b).into());
    }
    for (width, stroke) in [(3.5, "rgba(14,23,37,.58)"), (1.6, color)] {
        ctx.set_line_width(width);
        ctx.set_stroke_style_str(stroke);
        ctx.stroke();
    }
}
