use rise_core::sim::{Impact, Subject};
use rise_core::{EntityId, Tick};
use web_sys::CanvasRenderingContext2d;

use super::{Canvas2dRenderer, DrawableBuilding, IsoCamera, Sprite, trace_ellipse};
use crate::battle::{BattleView, DamageNumber, Flight, HitEffect, Trail};

type Point = (f32, f32);

impl Canvas2dRenderer {
    pub(super) fn draw_effects(
        &self,
        tick: Tick,
        cam: &IsoCamera,
        battle: &BattleView,
        selected: &[EntityId],
    ) {
        if battle.effects().is_empty() {
            return;
        }
        self.ctx.save();
        self.ctx.set_line_cap("round");
        for hit in battle.effects() {
            let path = hit.path(cam);
            let elapsed = hit.elapsed(tick);
            if elapsed < hit.travel_ticks {
                flight(&self.ctx, cam, &path, hit, elapsed as f32 + battle.phase());
                continue;
            }
            if !cam.contains(path.end.0, path.end.1, 85. * cam.zoom) {
                continue;
            }
            let since = elapsed - hit.travel_ticks;
            let life = (since as f32 + battle.phase()) / (hit.lifetime() - hit.travel_ticks) as f32;
            self.impact(cam, path.end, hit, life);
        }
        for number in battle.damage_numbers(cam, tick, selected) {
            damage_number(&self.ctx, number, cam.zoom);
        }
        self.ctx.restore();
    }

    pub(super) fn draw_damage(
        &self,
        b: &DrawableBuilding,
        hp: f32,
        cam: &IsoCamera,
        time: super::AnimationTime,
    ) {
        let (w, h) = Sprite::dimensions(b.kind);
        let z = cam.zoom;
        let phase = time.cycle(52) + (b.id.0 % 17) as f32 / 17.;
        self.ctx.save();
        let origin = (b.sx - w * z * 0.12, b.sy - h * z * 0.35);
        self.smoke(origin, phase, z);
        if hp < 0.33 {
            let second = (b.sx + w * z * 0.2, b.sy - h * z * 0.16);
            self.smoke(second, phase + 0.31, z * 0.8);
            self.flames(second, phase, z);
            self.flames(origin, phase + 0.11, z * 1.3);
        }
        self.ctx.restore();
    }
}

fn dot(ctx: &CanvasRenderingContext2d, (x, y): Point, r: f32, color: &str) {
    ctx.set_fill_style_str(color);
    trace_ellipse(ctx, x, y, r, r);
    ctx.fill();
}

fn streak(ctx: &CanvasRenderingContext2d, a: Point, b: Point, width: f32, color: &str) {
    ctx.set_line_width(f64::from(width));
    ctx.set_stroke_style_str(color);
    ctx.begin_path();
    ctx.move_to(a.0.into(), a.1.into());
    ctx.line_to(b.0.into(), b.1.into());
    ctx.stroke();
}

fn flight(
    ctx: &CanvasRenderingContext2d,
    cam: &IsoCamera,
    path: &Flight,
    hit: &HitEffect,
    elapsed: f32,
) {
    let t = elapsed / hit.travel_ticks as f32;
    let p = path.position(t);
    let z = cam.zoom;
    if !cam.contains(p.0, p.1, 130. * z) {
        return;
    }
    ctx.set_global_alpha(1.);
    match hit.trail {
        Trail::Contact => {}
        Trail::Arc => {
            let tail = path.position(t - 0.105);
            streak(ctx, tail, p, 1.6 * z, "#513221");
            streak(ctx, tail, p, 0.78 * z, "#ffe9b8");
            dot(ctx, p, 1.12 * z, "#fffbde");
        }
        Trail::Flash => {
            streak(
                ctx,
                path.position(t - 0.32),
                p,
                z * 2.7,
                "rgba(255,174,49,0.49)",
            );
            streak(ctx, path.position(t - 0.21), p, z * 0.76, "#fffbc0");
            dot(ctx, path.start, z * (3. - elapsed), "#fff4b0");
        }
        Trail::Heavy => {
            for i in 1..=5 {
                let t = (t - i as f32 * 0.026).max(0.);
                dot(
                    ctx,
                    path.position(t),
                    z * (1.5 + i as f32 * 0.46),
                    "rgba(248,217,167,0.43)",
                );
            }
            dot(ctx, p, 3.1 * z, "#392520");
            dot(ctx, (p.0 - z, p.1 - z), 1.25 * z, "#ffbc54");
        }
    }
}

impl Canvas2dRenderer {
    fn plume(&self, cell: u8, pos: Point, size: f32, anchor: f32) {
        let sprite = Sprite {
            sheet: crate::art::Sheet::Embers,
            cell,
        };
        self.atlas
            .draw(&self.ctx, sprite, pos, (size, size), anchor);
    }

    fn smoke(&self, (x, y): Point, phase: f32, z: f32) {
        for i in 0..4 {
            let t = (phase + i as f32 * 0.25).fract();
            let drift = 22. * t * t + 2.3 * (11. * t + phase).sin();
            self.ctx.set_global_alpha(f64::from(0.86 * (1. - t)));
            self.plume(
                4 + i,
                (x + z * drift, y - z * t * 45.),
                z * (19. + t * 22.),
                0.6,
            );
        }
    }

    fn flames(&self, p: Point, phase: f32, z: f32) {
        self.ctx.set_global_alpha(1.);
        self.plume(((phase * 5.).fract() * 4.) as u8, p, z * 23., 0.84);
    }

    fn impact(&self, cam: &IsoCamera, p: Point, hit: &HitEffect, t: f32) {
        let heavy = hit.trail == Trail::Heavy || hit.impact != Impact::Hit;
        let z = cam.zoom * if heavy { 1.6 } else { 1. };
        let phase = (hit.target.id.0 % 19 + hit.launched.0 as u32 % 29) as f32;
        let frame = (t * 4.) as u8;
        if heavy {
            self.ctx.set_global_alpha(f64::from((1. - t) * 0.84));
            let base = if matches!(hit.target.kind, Subject::Building(_)) {
                4
            } else {
                12
            };
            self.plume(
                base + frame,
                (p.0, p.1 - z * t * 12.),
                z * (24. + t * 12.),
                0.54,
            );
        }
        self.ctx.set_global_alpha((1. - t).into());
        self.plume(8 + frame, p, z * 26., 0.5);
        sparks(&self.ctx, p, phase, z, t, if heavy { 10 } else { 4 });
    }
}

fn sparks(ctx: &CanvasRenderingContext2d, p: Point, phase: f32, z: f32, t: f32, count: i32) {
    for i in 1..=count {
        let angle = i as f32 * 2.4 + phase;
        let speed = z * (8. + (i % 3) as f32 * 5.);
        let dx = speed * angle.sin();
        let dy = speed * (angle.cos() - 1.);
        let pos = |t: f32| (p.0 + dx * t, p.1 + dy * t + 14. * z * t * t);
        let color = if i % 2 == 0 { "#ff9e29" } else { "#fff9bc" };
        streak(ctx, pos((t - 0.12).max(0.)), pos(t + 0.06), z * 0.77, color);
    }
}

fn damage_number(ctx: &CanvasRenderingContext2d, number: DamageNumber, z: f32) {
    let (x, y) = number.position;
    let t = number.life;
    let size = DamageNumber::text_height(z);
    ctx.set_global_alpha(f64::from(((1. - t) * 2.).min(1.)));
    ctx.set_font(&format!("bold {size}px system-ui"));
    ctx.set_text_align("center");
    ctx.set_fill_style_str("#fff2d1");
    ctx.set_line_width(3.);
    ctx.set_stroke_style_str("#4b211e");
    let label = format!("−{}", number.damage);
    let result = ctx
        .stroke_text(&label, x.into(), y.into())
        .and_then(|()| ctx.fill_text(&label, x.into(), y.into()));
    if let Err(error) = result {
        web_sys::console::error_1(&error);
    }
}
