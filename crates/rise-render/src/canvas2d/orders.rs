use rise_core::{EntityId, FactionId, Order, World};

use super::{Canvas2dRenderer, IsoCamera, trace_diamond};

impl Canvas2dRenderer {
    pub(super) fn draw_destinations(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        viewer: FactionId,
    ) {
        for id in selected {
            if let Some((target, fill, outline)) = world
                .units
                .get(id)
                .filter(|unit| unit.owner == viewer)
                .and_then(|unit| destination_marker(unit.order))
            {
                let (x, y) = cam.world_to_screen(target);
                let radius = 5.0 * cam.zoom;
                trace_diamond(&self.ctx, x, y, radius, radius * 0.55);
                self.ctx.set_fill_style_str(fill);
                self.ctx.fill();
                self.ctx.set_line_width(1.5);
                self.ctx.set_stroke_style_str(outline);
                self.ctx.stroke();
            } else if let Some(building) = world.buildings.get(id).filter(|b| b.owner == viewer)
                && let Some(rally) = building.rally_point
            {
                let (x, y) = cam.world_to_screen(rally);
                self.draw_rally_flag(x.into(), y.into(), cam.zoom.into());
            }
        }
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

fn destination_marker(order: Order) -> Option<(rise_core::Vec2, &'static str, &'static str)> {
    match order {
        Order::MoveTo(point) => Some((point, "#c0ffda", "#21513c")),
        Order::AttackMove { destination, .. } => Some((destination, "#ffc08e", "#812e20")),
        Order::Idle
        | Order::Attack(_)
        | Order::Gather(_)
        | Order::Work(_)
        | Order::Construct
        | Order::Trade(_)
        | Order::DeployMerchant { .. }
        | Order::Garrison { .. } => None,
    }
}
