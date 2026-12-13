use super::{Canvas2dRenderer, FrameScene, IsoCamera, RenderOverlay};
use crate::sites::{SiteLabel, Vacancy};
use rise_core::{EntityId, World};
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn draw_sites(
        &self,
        world: &World,
        cam: &IsoCamera,
        overlay: RenderOverlay,
        scene: &FrameScene,
        selected: &[EntityId],
    ) {
        let labels = overlay.labels.layout(world, overlay.viewer, cam);
        for city in scene.buildings.iter().filter(|b| b.city_status.is_some()) {
            if !labels.iter().any(|s| s.id == city.id) {
                self.city_badge(city, cam);
            }
        }
        if labels.is_empty() {
            return;
        }
        self.ctx.save();
        self.ctx.set_font("bold 12px system-ui,sans-serif");
        self.ctx.set_text_baseline("middle");
        for label in &labels {
            connector(&self.ctx, label);
        }
        for label in &labels {
            self.draw_site_label(label, selected);
        }
        self.ctx.restore();
    }

    fn draw_site_label(&self, label: &SiteLabel, selected: &[EntityId]) {
        let ctx = &self.ctx;
        let (left, top) = (f64::from(label.left), f64::from(label.top));
        let (width, height) = (f64::from(label.width), f64::from(SiteLabel::HEIGHT));
        let active = selected.contains(&label.id);
        let accent = match label.vacancy {
            Vacancy::Open | Vacancy::Available => "#f5c96e",
            Vacancy::None if active => "#ffedb3",
            Vacancy::None => "#7da9a4",
        };
        let panel = if active {
            "#1c5353"
        } else {
            "rgba(4,25,28,0.93)"
        };
        ctx.set_fill_style_str(panel);
        ctx.fill_rect(left, top, width, height);
        ctx.set_line_width(if active { 2. } else { 1. });
        ctx.set_stroke_style_str(accent);
        ctx.stroke_rect(left + 0.5, top + 0.5, width - 1., height - 1.);
        let y = top + height * 0.5;
        let mut right = left + width;
        if label.vacancy == Vacancy::Available {
            right -= f64::from(SiteLabel::ACTION);
            assign(ctx, right, top);
        }
        if let Some((sprite, value)) = &label.badge {
            let w = value.len() as f64 * 7. + 23.;
            let icon = (right - w + 4., y);
            if !self.atlas.draw(
                ctx,
                *sprite,
                (icon.0 as f32, icon.1 as f32),
                (19., 19.),
                0.5,
            ) {
                ctx.set_fill_style_str(accent);
                ctx.fill_rect(icon.0 - 2., y - 2., 4., 4.);
            }
            ctx.set_text_align("right");
            text(
                ctx,
                value,
                (right - 6., y),
                w - 19.,
                if label.vacancy != Vacancy::None {
                    accent
                } else {
                    "#9fe5ca"
                },
            );
            right -= w;
        }
        ctx.set_text_align("left");
        text(
            ctx,
            &label.name,
            (left + 8., y),
            right - left - 15.,
            "#fff2d1",
        );
    }
}

fn connector(ctx: &CanvasRenderingContext2d, label: &SiteLabel) {
    let (x, y) = label.anchor;
    let start = x.clamp(label.left + 4., label.left + label.width - 4.);
    let edge = y.clamp(label.top, label.top + SiteLabel::HEIGHT);
    ctx.begin_path();
    ctx.move_to(f64::from(start), f64::from(edge));
    ctx.line_to(f64::from(x), f64::from(y));
    ctx.set_line_width(2.6);
    ctx.set_stroke_style_str("#1b2d2a");
    ctx.stroke();
    ctx.set_line_width(1.);
    ctx.set_stroke_style_str("#e6cd91");
    ctx.stroke();
    ctx.set_fill_style_str("#ffe2a2");
    ctx.fill_rect(f64::from(x) - 1.5, f64::from(y) - 1.5, 3., 3.);
}

fn assign(ctx: &CanvasRenderingContext2d, x: f64, y: f64) {
    let (side, height) = (f64::from(SiteLabel::ACTION), f64::from(SiteLabel::HEIGHT));
    ctx.set_fill_style_str("#f5c96e");
    ctx.fill_rect(x, y, side, height);
    ctx.set_fill_style_str("#163338");
    ctx.fill_rect(x + side * 0.5 - 6., y + height * 0.5 - 1., 12., 2.);
    ctx.fill_rect(x + side * 0.5 - 1., y + height * 0.5 - 6., 2., 12.);
}

fn text(ctx: &CanvasRenderingContext2d, value: &str, (x, y): (f64, f64), width: f64, color: &str) {
    ctx.set_fill_style_str(color);
    if let Err(problem) = ctx.fill_text_with_max_width(value, x, y + 0.5, width) {
        web_sys::console::error_1(&problem);
    }
}
