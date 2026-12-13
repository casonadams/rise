use super::{AnimationTime, BattleView, Canvas2dRenderer, DrawableUnit, draw_hp_bar};
use rise_core::{TICKS_PER_SECOND, World, sim::Recovery};
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn vitals(&self, world: &World, u: &DrawableUnit, zoom: f32, battle: &BattleView) {
        let bar = u.sy - u.sprite.actor_size(u.kind) * 0.85 * zoom;
        let width = 16.0 * zoom;
        let marked = self.presentation.health.unit(u);
        self.unit_badge(u, bar, zoom);
        if marked {
            draw_hp_bar(&self.ctx, u.sx, bar, width, u.hp_ratio);
        }
        let Some(unit) = world.units.get(&u.id) else {
            return;
        };
        let stripes = unit.service.rank().chevrons();
        let scale = f64::from((zoom * 0.62).clamp(0.84, 1.52));
        let left = f64::from(u.sx - width * 0.5);
        let height = f64::from(bar) + 1.5;
        if stripes > 0 && (u.selected || zoom >= 1.1) {
            let x = if marked { left - 4.0 * scale } else { left };
            chevrons(&self.ctx, x, height, scale, stripes);
        }
        if let Some(state) = world.recovery(unit) {
            let time = self.animation(world, battle);
            let x = f64::from(u.sx + width * 0.5) + 5.0 * scale;
            care(&self.ctx, (x, height), scale, state, time);
        }
    }
}

fn chevrons(ctx: &CanvasRenderingContext2d, x: f64, y: f64, scale: f64, count: u8) {
    let start = y + 1.5 * scale * f64::from(count - 1);
    ctx.begin_path();
    for i in 0..count {
        let mid = start - f64::from(i) * 3.0 * scale;
        ctx.move_to(x - 3.1 * scale, mid + scale);
        ctx.line_to(x, mid - scale);
        ctx.line_to(x + 3.1 * scale, mid + scale);
    }
    ctx.set_stroke_style_str("#372311");
    ctx.set_line_width(3.35 * scale);
    ctx.stroke();
    ctx.set_stroke_style_str("#ffdb76");
    ctx.set_line_width(1.6 * scale);
    ctx.stroke();
}

fn care(
    ctx: &CanvasRenderingContext2d,
    (x, y): (f64, f64),
    scale: f64,
    state: Recovery,
    time: AnimationTime,
) {
    let (color, rise) = match state {
        Recovery::Returning => ("#99d6ff", 0.),
        Recovery::Sheltering => ("#ffcc78", 0.),
        Recovery::Healing => (
            "#72ffbb",
            f64::from(time.cycle(u64::from(TICKS_PER_SECOND))) * 4.,
        ),
    };
    let y = y - rise * scale;
    for (color, half, arm) in [("#102e28", 4.0, 2.0), (color, 3.1, 1.15)] {
        let d = half * scale;
        let w = arm * scale;
        ctx.set_fill_style_str(color);
        ctx.fill_rect(x - d, y - w, 2. * d, 2. * w);
        ctx.fill_rect(x - w, y - d, 2. * w, 2. * d);
    }
}
