use super::{AnimationTime, Canvas2dRenderer, IsoCamera, trace_diamond, trace_ellipse};
use crate::scene::faction_color;
use rise_core::{
    FactionId, World,
    sim::{RequestKind, TeamRequest},
};
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn team_markers(
        &self,
        world: &World,
        cam: &IsoCamera,
        viewer: FactionId,
        time: AnimationTime,
    ) {
        for call in world.team_requests(viewer) {
            let point = cam.world_to_screen(call.destination());
            if cam.contains(point.0, point.1, 86.) {
                pin(&self.ctx, call, point, Scale::Field, time);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scale {
    Field,
    Chart,
    Inset,
}

fn color(kind: RequestKind) -> &'static str {
    match kind {
        RequestKind::Scout => "#9ee9ef",
        RequestKind::Defend => "#8bf1bc",
        RequestKind::Advance => "#ffbc7c",
    }
}

pub(super) fn pin(
    ctx: &CanvasRenderingContext2d,
    call: &TeamRequest,
    (x, y): (f32, f32),
    scale: Scale,
    time: AnimationTime,
) {
    let accent = color(call.kind);
    let team = faction_color(call.id.sender);
    let (size, ratio) = match scale {
        Scale::Field => (15., 0.53),
        Scale::Chart => (10., 1.),
        Scale::Inset => (4., 1.),
    };
    let cycle = time.cycle(35);
    let radius = size * (0.75 + cycle);
    ctx.save();
    ctx.set_global_alpha(f64::from(1. - cycle));
    trace_ellipse(ctx, x, y, radius, radius * ratio);
    ctx.set_stroke_style_str(accent);
    ctx.set_line_width(2.5);
    ctx.stroke();
    ctx.set_global_alpha(1.);
    trace_diamond(ctx, x, y, size * 0.7, size * ratio * 0.7);
    ctx.set_fill_style_str(&team);
    ctx.fill();
    ctx.set_stroke_style_str("#0c252a");
    ctx.set_line_width(3.);
    ctx.stroke();
    ctx.set_stroke_style_str(accent);
    ctx.set_line_width(1.6);
    ctx.stroke();
    if !matches!(scale, Scale::Inset) {
        flag(ctx, (x.into(), y.into()), call.kind.label(), &team, accent);
    }
    ctx.restore();
}

fn flag(ctx: &CanvasRenderingContext2d, (x, y): (f64, f64), text: &str, team: &str, accent: &str) {
    let left = x - 34.;
    let top = y - 36.;
    ctx.fill_rect(x - 0.8, top + 17., 1.6, 17.);
    ctx.set_fill_style_str("rgba(7,27,31,.95)");
    ctx.fill_rect(left, top, 68., 19.);
    ctx.set_line_width(1.);
    ctx.stroke_rect(left, top, 68., 19.);
    ctx.set_fill_style_str(team);
    ctx.fill_rect(left + 2., top + 2., 4., 15.);
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    ctx.set_fill_style_str(accent);
    ctx.set_font("bold 11px sans-serif");
    if let Err(error) = ctx.fill_text(text, x + 2., top + 10.) {
        web_sys::console::error_1(&error);
    }
}
