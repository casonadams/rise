use super::{AnimationTime, Canvas2dRenderer, IsoCamera, Sprite, faction_color, trace_ellipse};
use rise_core::{FactionId, Visibility, World, sim::LandmarkStatus};

use crate::overview::Feature;

impl Canvas2dRenderer {
    pub(super) fn draw_landmarks(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        time: AnimationTime,
    ) {
        let width = cam.zoom * Sprite::RUIN_WIDTH;
        for (site, status) in world.known_landmarks(viewer) {
            let (x, y) = cam.world_to_screen(site.pos);
            if !cam.contains(x, y, width + 16.) {
                continue;
            }
            let tile = site.pos.to_tile();
            let fog = world.visibility_at(viewer, tile.0, tile.1) == Visibility::Explored;
            self.ctx.set_global_alpha(if fog { 0.58 } else { 1. });
            self.draw_shadow(x, y, width * 0.5);
            if let LandmarkStatus::Restored { owner, .. } = status {
                trace_ellipse(&self.ctx, x, y, width * 0.51, width * 0.21);
                self.ctx.set_line_width(f64::from(cam.zoom).max(1.));
                self.ctx.set_stroke_style_str(&faction_color(owner));
                self.ctx.stroke();
            }
            self.atlas.draw(
                &self.ctx,
                Sprite::ruin(site.kind, status),
                (x, y),
                (width, width * 0.91),
                0.79,
            );
            let pos = (x, y - Sprite::TOKEN_OFFSET * cam.zoom);
            let radius = Sprite::token_radius(cam.zoom);
            let token = if status == LandmarkStatus::Lost {
                Sprite::treasure(site.kind)
            } else {
                Sprite::resource(site.kind.resource())
            };
            self.draw_token(pos, radius, token, status, time);
            if let Some(left) = world.survey_remaining(viewer, site.id) {
                self.survey_progress(pos, radius, left);
            }
            self.ctx.set_global_alpha(1.);
        }
    }

    fn survey_progress(&self, (x, y): (f32, f32), radius: f32, left: u32) {
        let ctx = &self.ctx;
        let elapsed = rise_core::sim::Landmark::SURVEY_TICKS.saturating_sub(left);
        let progress = f64::from(elapsed) / f64::from(rise_core::sim::Landmark::SURVEY_TICKS);
        let start = -std::f64::consts::FRAC_PI_2;
        let end = start + std::f64::consts::TAU * progress;
        let r = radius + 3.;
        trace_ellipse(ctx, x, y, r, r);
        ctx.set_stroke_style_str("#0b242a");
        ctx.set_line_width(4.);
        ctx.stroke();
        ctx.begin_path();
        if let Err(err) = ctx.arc(x.into(), y.into(), r.into(), start, end) {
            web_sys::console::error_1(&err);
            return;
        }
        ctx.set_stroke_style_str("#83ffd4");
        ctx.set_line_width(3.);
        ctx.stroke();
    }

    fn draw_token(
        &self,
        (x, y): (f32, f32),
        radius: f32,
        token: Sprite,
        status: LandmarkStatus,
        time: AnimationTime,
    ) {
        let ctx = &self.ctx;
        let r = if status == LandmarkStatus::Lost {
            radius
        } else {
            radius * 0.76
        };
        ctx.set_stroke_style_str(Feature::landmark_tint(status));
        if status == LandmarkStatus::Lost {
            let pulse = (time.angle(48).cos() + 1.) * 0.5;
            let halo = r + 2. + 4. * pulse;
            trace_ellipse(ctx, x, y, halo, halo);
            ctx.set_line_width(f64::from(1.7 - pulse * 1.5));
            ctx.stroke();
        }
        trace_ellipse(ctx, x, y, r, r);
        ctx.set_line_width(1.4);
        ctx.set_fill_style_str("#0b242a");
        ctx.fill();
        ctx.stroke();
        self.atlas
            .draw(ctx, token, (x, y), (r * 1.75, r * 1.75), 0.5);
    }
}
