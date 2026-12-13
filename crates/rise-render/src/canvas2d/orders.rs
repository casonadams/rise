mod target;
use crate::{
    FrameScene,
    art::Sprite,
    orders::{Destination, Marker},
};
use rise_core::{
    EntityId, FactionId, World,
    sim::{March, MarchMode},
};

use super::{Canvas2dRenderer, IsoCamera, trace_diamond};

impl Canvas2dRenderer {
    pub(super) fn draw_destinations(
        &self,
        world: &World,
        scene: &FrameScene,
        cam: &IsoCamera,
        selected: &[EntityId],
        viewer: FactionId,
    ) -> Option<Destination> {
        let mut focus = None;
        for &id in selected {
            let Some(to) = Destination::for_unit(world, viewer, id) else {
                continue;
            };
            if focus.is_none() {
                self.draw_route(world, scene, cam, id, to);
                focus = Some(to);
            }
            if to.marker != Marker::Ground {
                continue;
            }
            let (x, y) = cam.world_to_screen(to.point);
            let radius = (5. * cam.zoom).max(3.);
            trace_diamond(&self.ctx, x, y, radius, radius * 0.55);
            self.ctx.set_fill_style_str(to.intent.color());
            self.ctx.fill();
            self.ctx.set_line_width(1.5);
            self.ctx.set_stroke_style_str("#102627");
            self.ctx.stroke();
        }
        focus
    }

    fn draw_route(
        &self,
        world: &World,
        scene: &FrameScene,
        cam: &IsoCamera,
        id: EntityId,
        to: Destination,
    ) {
        let Some(unit) = scene.units.iter().find(|u| u.id == id) else {
            return;
        };
        let ctx = &self.ctx;
        ctx.begin_path();
        ctx.move_to(unit.sx.into(), unit.sy.into());
        for pos in to.path(world, id) {
            let (x, y) = cam.world_to_screen(pos);
            ctx.line_to(x.into(), y.into());
        }
        ctx.set_stroke_style_str("rgba(13,39,43,.62)");
        ctx.set_line_width(3.);
        ctx.stroke();
        ctx.set_stroke_style_str(to.intent.color());
        ctx.set_line_width(1.35);
        ctx.stroke();
    }

    pub(super) fn order_markers(
        &self,
        world: &World,
        cam: &IsoCamera,
        viewer: FactionId,
        selected: &[EntityId],
    ) {
        for point in selected
            .iter()
            .filter_map(|id| world.buildings.get(id))
            .filter(|b| b.owner == viewer)
            .filter_map(|b| b.rally_point)
        {
            let (x, y) = cam.world_to_screen(point);
            self.draw_rally_flag(x.into(), y.into(), cam.zoom.into());
        }
        if let Some(&id) = selected.first()
            && world.queued_stops(id).len() > 0
            && let Some(first) = Destination::for_unit(world, viewer, id)
        {
            for (n, p) in std::iter::once(first.point)
                .chain(world.queued_stops(id))
                .enumerate()
            {
                self.route_marker(cam.world_to_screen(p), n + 1);
            }
        }
    }

    fn route_marker(&self, (x, y): (f32, f32), n: usize) {
        let ctx = &self.ctx;
        ctx.save();
        super::trace_ellipse(ctx, x, y, 10., 10.);
        ctx.set_fill_style_str("#082b31");
        ctx.fill();
        ctx.set_stroke_style_str("#fce3aa");
        ctx.set_line_width(1.5);
        ctx.stroke();
        ctx.set_font("bold 12px system-ui");
        ctx.set_text_align("center");
        ctx.set_fill_style_str("#fff2bb");
        if let Err(e) = ctx.fill_text(&n.to_string(), x.into(), (y + 4.).into()) {
            web_sys::console::error_1(&e);
        }
        ctx.restore();
    }

    pub(super) fn formation_preview(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        viewer: FactionId,
        plan: March,
    ) {
        let accent = match plan.mode {
            MarchMode::Move => "#aeffcc",
            MarchMode::AttackMove => "#ffb087",
            MarchMode::Patrol => "#ffe2a3",
        };
        let mut stations = world.march_plan(viewer, selected, plan);
        if stations.is_empty() {
            return;
        }
        stations.sort_by_key(|s| s.destination.x + s.destination.y);
        let ctx = &self.ctx;
        ctx.save();
        for stop in stations {
            let actor = &world.units[&stop.unit];
            let sprite = Sprite::unit(actor.kind, world.factions[&viewer].age);
            let (x, y) = cam.world_to_screen(stop.destination);
            let r = 14. * cam.zoom;
            super::trace_ellipse(ctx, x, y, r, r * 0.55);
            ctx.set_fill_style_str("rgba(10,30,30,0.65)");
            ctx.fill();
            ctx.set_line_width(2.);
            ctx.set_stroke_style_str(accent);
            ctx.stroke();
            ctx.set_global_alpha(0.73);
            let size = sprite.actor_size(actor.kind) * cam.zoom * 0.85;
            self.atlas.draw_actor(ctx, sprite, viewer, (x, y), size);
            ctx.set_global_alpha(1.);
        }
        if let Some(aim) = plan.face {
            self.facing_arrow(
                cam.world_to_screen(plan.target),
                cam.world_to_screen(aim),
                accent,
            );
        }
        ctx.restore();
    }

    fn facing_arrow(&self, (x, y): (f32, f32), (u, v): (f32, f32), accent: &str) {
        let length = (u - x).hypot(v - y);
        if length < 2. {
            return;
        }
        let (dx, dy) = ((u - x) / length, (v - y) / length);
        let ctx = &self.ctx;
        ctx.begin_path();
        ctx.move_to(x.into(), y.into());
        ctx.line_to(u.into(), v.into());
        for s in [-7., 7.] {
            ctx.move_to(u.into(), v.into());
            ctx.line_to(
                (u - 13. * dx + s * dy).into(),
                (v - 13. * dy - s * dx).into(),
            );
        }
        ctx.set_line_cap("round");
        ctx.set_line_width(6.);
        ctx.set_stroke_style_str("rgba(5,33,36,.82)");
        ctx.stroke();
        ctx.set_line_width(3.);
        ctx.set_stroke_style_str(accent);
        ctx.stroke();
    }

    fn draw_rally_flag(&self, x: f64, y: f64, scale: f64) {
        let top = y - 17.0 * scale;
        let ctx = &self.ctx;
        ctx.begin_path();
        ctx.move_to(x, y);
        ctx.line_to(x, top);
        ctx.set_line_width(2.0 * scale);
        ctx.set_stroke_style_str("#392d1e");
        ctx.stroke();
        ctx.begin_path();
        ctx.move_to(x, top);
        ctx.line_to(x + 12.0 * scale, top + 3.5 * scale);
        ctx.line_to(x, top + 7.0 * scale);
        ctx.close_path();
        ctx.set_fill_style_str("#ffdc78");
        ctx.fill();
        ctx.set_line_width(scale);
        ctx.stroke();
    }
}
