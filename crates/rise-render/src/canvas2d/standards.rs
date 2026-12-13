use super::{
    AnimationTime, Canvas2dRenderer, DrawableBuilding, DrawableUnit, IsoCamera, Sprite,
    faction_color, trace_ellipse,
};
use crate::presentation::Identity;
use rise_core::{BuildingKind, FactionId};
use web_sys::CanvasRenderingContext2d as Context;

impl Canvas2dRenderer {
    pub(super) fn pennant(&self, b: &DrawableBuilding, cam: &IsoCamera, time: AnimationTime) {
        let numbered = self.presentation.identity == Identity::Numbered;
        if matches!(
            b.kind,
            BuildingKind::Farm | BuildingKind::Woodcutter | BuildingKind::Mine
        ) && !b.selected
            && !numbered
        {
            return;
        }
        let (w, h) = Sprite::dimensions(b.kind);
        let (x, y) = (b.sx + w * cam.zoom * 0.32, b.sy - h * cam.zoom * 0.24);
        let size = if b.is_capital { 1.16 } else { 0.88 };
        let scale = f64::from((cam.zoom * size).clamp(if numbered { 1.12 } else { 0.65 }, 2.45));
        let wind = f64::from(time.angle(49)) + f64::from(b.id.0) * 0.45;
        let ctx = &self.ctx;
        ctx.save();
        if let Err(error) = ctx.transform(scale, 0., 0., scale, x.into(), y.into()) {
            web_sys::console::error_1(&error);
            ctx.restore();
            return;
        }
        mast(ctx);
        cloth(ctx, wind, &faction_color(b.owner));
        if numbered {
            number(ctx, b.owner, (6., -10.), 0.77);
        } else {
            emblem(ctx, b);
        }
        ctx.restore();
    }

    pub(super) fn unit_badge(&self, unit: &DrawableUnit, top: f32, zoom: f32) {
        if self.presentation.identity == Identity::Numbered {
            let scale = (zoom * 0.58).clamp(0.86, 1.35);
            number(&self.ctx, unit.owner, (unit.sx, top - 8. * scale), scale);
        }
    }
}

fn mast(ctx: &Context) {
    ctx.set_fill_style_str("#4f321e");
    ctx.fill_rect(-0.8, -17., 1.6, 24.);
    ctx.set_fill_style_str("#f0cb6e");
    ctx.fill_rect(-0.5, -17., 0.63, 23.);
    trace_ellipse(ctx, 0., -17.1, 1.22, 1.22);
    ctx.fill();
    ctx.set_line_width(0.45);
    ctx.set_stroke_style_str("#51341f");
    ctx.stroke();
}

fn cloth(ctx: &Context, wind: f64, color: &str) {
    let crest = wind.sin() * 1.5;
    let tip = wind.cos() * 1.8;
    ctx.begin_path();
    ctx.move_to(0., -15.);
    ctx.bezier_curve_to(6., -18. + crest, 10., -12. + tip, 17. + crest, -15. + tip);
    ctx.line_to(13. + crest, -10. + tip);
    ctx.line_to(17. + crest, -5. + tip);
    ctx.bezier_curve_to(10., -2. + tip, 6., -8. + crest, 0., -5.);
    ctx.close_path();
    ctx.set_line_width(1.5);
    ctx.set_stroke_style_str("#38291f");
    ctx.stroke();
    ctx.set_fill_style_str(color);
    ctx.fill();
    let silk = ctx.create_linear_gradient(0., 0., 17. + crest, 0.);
    for (stop, shade) in [
        (0., "#1f100c75"),
        (0.27, "#ffedd943"),
        (0.64, "#0c182a83"),
        (0.92, "#ffffff27"),
    ] {
        if let Err(error) = silk.add_color_stop(stop, shade) {
            web_sys::console::error_1(&error);
        }
    }
    ctx.set_fill_style_canvas_gradient(&silk);
    ctx.fill();
    ctx.set_stroke_style_str("#ffdd86");
    ctx.set_line_width(0.72);
    ctx.stroke();
}

fn emblem(ctx: &Context, building: &DrawableBuilding) {
    let capital = building.is_capital;
    let r = if capital { 3.5 } else { 2.7 };
    ctx.begin_path();
    for n in 0..8 {
        let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
        let span = if n % 2 == 0 { r } else { r * 0.42 };
        ctx.line_to(6. + angle.sin() * span, -10. + angle.cos() * span);
    }
    ctx.close_path();
    ctx.set_fill_style_str(if capital { "#ffde72" } else { "#fff9e1" });
    ctx.fill();
    ctx.set_stroke_style_str("#553119");
    ctx.set_line_width(0.47);
    ctx.stroke();
}

pub(super) fn number(ctx: &Context, owner: FactionId, (x, y): (f32, f32), scale: f32) {
    ctx.save();
    trace_ellipse(ctx, x, y, 6.9 * scale, 6.9 * scale);
    ctx.set_fill_style_str("#071c24");
    ctx.fill();
    ctx.set_stroke_style_str(&faction_color(owner));
    ctx.set_line_width(f64::from(scale * 1.6));
    ctx.stroke();
    ctx.set_fill_style_str("#fff8e9");
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    ctx.set_font(&format!("bold {}px sans-serif", (10.6 * scale).round()));
    let seat = owner.seat_number().to_string();
    if let Err(error) = ctx.fill_text(&seat, x.into(), f64::from(y + scale * 0.35)) {
        web_sys::console::error_1(&error);
    }
    ctx.restore();
}
