use super::{Inset, chart::label};
use crate::overview::{Hub, Nameplate, RouteMap};
use rise_core::{FactionId, Order, UnitKind, World, sim::TradeRoad};
use web_sys::CanvasRenderingContext2d as Context;

pub(super) const ROAD: &str = "#e1bc8d";
pub(super) const LAND: &str = "#ffdc90";
pub(super) const SHIPPING: &str = "#86daf5";
pub(super) const ACTIVE: &str = "#6cf0b9";
pub(super) const PREVIEW: &str = "#fff1a9";

type Point = (f64, f64);

impl Inset<'_> {
    pub(super) fn network(&self, world: &World, viewer: FactionId, map: RouteMap) {
        let hubs = Hub::chart(world, viewer, self.size);
        let hub = |id| hubs.iter().find(|h| h.id == id);
        let carrier = world
            .trade_carriers(viewer)
            .find(|u| Some(u.id) == map.carrier());
        let ctx = self.ctx;
        ctx.save();
        ctx.set_line_cap("round");
        let roads = world.trade_roads(viewer).collect::<Vec<_>>();
        for road in &roads {
            self.paved_route(road, ROAD, 8.);
        }
        for unit in world.trade_carriers(viewer) {
            if let Order::Trade(route) = unit.order
                && let (Some(first), Some(second)) = (hub(route.origin), hub(route.destination))
            {
                let focus = match carrier {
                    Some(active) if active.id == unit.id => Focus::Selected,
                    Some(_) => Focus::Other,
                    None => Focus::All,
                };
                let road = roads.iter().copied().find(|r| r.links(first.id, second.id));
                self.route(first, second, unit.pos, road, focus);
            }
        }
        ctx.set_global_alpha(1.);
        if let RouteMap::Review(order) = map
            && let (Some(from), Some(to)) = (hub(order.origin), hub(order.destination))
        {
            let color = if world.route_offer(viewer, order).is_ok() {
                PREVIEW
            } else {
                "#ff9568"
            };
            connection(ctx, from.point, to.point, color);
        }
        for site in &hubs {
            paint_stop(ctx, site, map, carrier.map(|u| u.kind));
        }
        ctx.restore();
    }

    fn paved_route(&self, road: &TradeRoad, color: &str, width: f64) {
        for (a, b) in road.segments() {
            link(self.ctx, self.point(a), self.point(b), color, width);
        }
    }

    fn route(
        &self,
        first: &Hub,
        second: &Hub,
        position: rise_core::Vec2,
        road: Option<&TradeRoad>,
        focus: Focus,
    ) {
        let (color, w, r, alpha) = match focus {
            Focus::Selected => (ACTIVE, 3.8, 6., 1.),
            Focus::Other => (tint(first), 2., 3., 0.6),
            Focus::All => (tint(first), 2., 3., 1.),
        };
        let ctx = self.ctx;
        ctx.set_global_alpha(alpha);
        if let Some(road) = road {
            self.paved_route(road, color, w);
        } else {
            link(ctx, first.point, second.point, color, w);
        }
        let (x, y) = self.point(position);
        super::super::trace_ellipse(ctx, x as f32, y as f32, r, r);
        ctx.set_fill_style_str(color);
        ctx.fill();
        ctx.set_stroke_style_str("#0a1c25");
        ctx.set_line_width(1.5);
        ctx.stroke();
    }
}

#[derive(Clone, Copy)]
enum Focus {
    Selected,
    Other,
    All,
}

fn paint_stop(ctx: &Context, site: &Hub, map: RouteMap, active: Option<UnitKind>) {
    let selected = map.origin() == Some(site.id) || map.destination() == Some(site.id);
    let available = active.is_none_or(|kind| kind == site.kind);
    ctx.set_global_alpha(if available { 1. } else { 0.47 });
    let (color, radius) = if selected {
        (PREVIEW, 13.)
    } else {
        (tint(site), 10.)
    };
    draw_hub(ctx, site, color, radius);
}

fn tint(hub: &Hub) -> &'static str {
    if hub.kind == UnitKind::TradeShip {
        SHIPPING
    } else {
        LAND
    }
}

fn link(ctx: &Context, a: Point, b: Point, color: &str, width: f64) {
    ctx.begin_path();
    ctx.move_to(a.0, a.1);
    ctx.line_to(b.0, b.1);
    ctx.set_line_width(width + 2.6);
    ctx.set_stroke_style_str("#123138");
    ctx.stroke();
    ctx.set_line_width(width);
    ctx.set_stroke_style_str(color);
    ctx.stroke();
}

fn connection(ctx: &Context, a: Point, b: Point, color: &str) {
    let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 14.).ceil().max(1.);
    let point = |t: f64| (a.0 + (b.0 - a.0) * t / steps, a.1 + (b.1 - a.1) * t / steps);
    for n in 0..steps as u32 {
        link(ctx, point(n.into()), point(f64::from(n) + 0.59), color, 3.);
    }
}

fn draw_hub(ctx: &Context, hub: &Hub, color: &str, size: f32) {
    let (x, y) = hub.point;
    let port = hub.kind == UnitKind::TradeShip;
    if let Some(tag) = hub.label {
        let left = tag.x - tag.width * 0.5;
        let top = tag.y - Nameplate::HEIGHT * 0.5;
        ctx.begin_path();
        ctx.move_to(x, y);
        ctx.line_to(tag.x, tag.y);
        ctx.set_line_width(1.);
        ctx.set_stroke_style_str("#10232e");
        ctx.stroke();
        ctx.set_fill_style_str("#09232d");
        ctx.fill_rect(left, top, tag.width, Nameplate::HEIGHT);
        ctx.set_stroke_style_str(color);
        ctx.stroke_rect(left, top, tag.width, Nameplate::HEIGHT);
        ctx.set_text_align("center");
        ctx.set_fill_style_str("#fffae2");
        ctx.set_font("bold 12px Georgia, serif");
        label(ctx, &hub.name, tag.x, tag.y + 4.);
    }
    super::super::trace_ellipse(ctx, x as f32, y as f32, size, size);
    ctx.set_line_width(2.4);
    ctx.set_stroke_style_str(color);
    ctx.set_fill_style_str("#08242b");
    ctx.fill();
    ctx.stroke();
    ctx.set_text_align("center");
    ctx.set_font("bold 13px sans-serif");
    ctx.set_fill_style_str(color);
    label(ctx, if port { "⚓" } else { "◆" }, x, y + 4.);
}
