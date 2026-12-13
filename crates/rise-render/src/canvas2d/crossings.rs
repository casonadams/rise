use super::{Canvas2dRenderer, TileStamp};
use rise_core::{Map, Terrain};
use web_sys::CanvasRenderingContext2d;

impl Canvas2dRenderer {
    pub(super) fn bridge(&self, map: &Map, tile: &TileStamp) {
        let (x, y) = (tile.x, tile.y);
        let at = |a, b| map.terrain_at(a, b) == Terrain::Bridge;
        if at(x - 1, y) || at(x, y - 1) {
            return;
        }
        let len = (x..map.width).take_while(|&a| at(a, y)).count() as i32;
        let lanes = (y..map.height).take_while(|&b| at(x, b)).count() as f64;
        let (hw, hh) = (f64::from(tile.hw), f64::from(tile.hh));
        let origin = (f64::from(tile.sx), f64::from(tile.sy) - hh);
        let ctx = &self.ctx;
        ctx.save();
        if let Err(e) = ctx.transform(hw, hh, -hw, hh, origin.0, origin.1) {
            web_sys::console::error_1(&e);
            ctx.restore();
            return;
        }
        let width = f64::from(len);
        ctx.set_fill_style_str("rgba(1,30,43,0.14)");
        for i in 0..5 {
            let inset = f64::from(i) * 0.08;
            ctx.fill_rect(inset, 0.2, width - 2. * inset, lanes + 0.38 - inset);
        }
        for column in (0..=len).step_by(2) {
            let u = f64::from(column);
            ctx.set_fill_style_str("rgba(163,226,217,.45)");
            ctx.fill_rect(u - 0.14, lanes + 0.04, 0.39, 0.29);
            ctx.set_fill_style_str("rgba(240,252,234,.7)");
            ctx.fill_rect(u - 0.06, lanes + 0.21, 0.22, 0.075);
        }
        piers(ctx, len, lanes);
        paving(ctx, len, lanes);
        for v in [0.06, lanes - 0.10] {
            parapet(ctx, len, v);
        }
        ctx.restore();
    }
}

fn piers(ctx: &CanvasRenderingContext2d, len: i32, lanes: f64) {
    ctx.save();
    if let Err(e) = ctx.transform(1., 0., 0.5, 0.5, 0., lanes) {
        web_sys::console::error_1(&e);
        ctx.restore();
        return;
    }
    for i in 0..len / 2 {
        let left = f64::from(i * 2);
        ctx.begin_path();
        ctx.move_to(left - 0.22, -0.38);
        ctx.line_to(left + 1.83, -0.38);
        ctx.line_to(left + 1.83, 0.52);
        ctx.line_to(left + 1.66, 0.52);
        ctx.bezier_curve_to(left + 1.54, -0.36, left + 0.16, -0.36, left + 0.03, 0.52);
        ctx.line_to(left - 0.22, 0.52);
        ctx.close_path();
        ctx.set_fill_style_str("#7b6248");
        ctx.fill();
        ctx.set_stroke_style_str("#53412e");
        ctx.set_line_width(0.025);
        ctx.stroke();
        ctx.set_fill_style_str("#b09670");
        ctx.fill_rect(left - 0.2, 0.07, 0.17, 0.30);
        ctx.set_fill_style_str("#69523d");
        ctx.fill_rect(left - 0.25, 0.39, 0.32, 0.13);
        ctx.set_fill_style_str("#bdab88");
        ctx.fill_rect(left - 0.25, 0.35, 0.32, 0.06);
    }
    ctx.restore();
}

fn paving(ctx: &CanvasRenderingContext2d, len: i32, lanes: f64) {
    let width = f64::from(len);
    ctx.set_fill_style_str("#826952");
    ctx.fill_rect(-0.5, -0.17, width + 0.64, lanes);
    let palette = ["#c7ac84", "#d2b88e", "#dabf94", "#c5ad8c", "#e0c59e"];
    for row in 0..(lanes * 4.) as i32 {
        for i in 0..len * 2 + 1 {
            let offset = f64::from(i) * 0.5 + f64::from(row % 2) * 0.16;
            ctx.set_fill_style_str(palette[((row * 7 + i * 3) % 5) as usize]);
            ctx.fill_rect(offset - 0.5, f64::from(row) * 0.25 - 0.17, 0.48, 0.232);
        }
    }
}

fn parapet(ctx: &CanvasRenderingContext2d, len: i32, side: f64) {
    let width = f64::from(len) + 0.48;
    for (y, color) in [(-0.16, "#71523e"), (-0.22, "#a58255"), (-0.27, "#fae1b5")] {
        ctx.set_fill_style_str(color);
        ctx.fill_rect(-0.45, side + y, width, 0.085);
    }
    for i in 0..=len {
        let u = f64::from(i);
        for (inset, tint) in [
            (0.18, "#815837"),
            (0.23, "#c09662"),
            (0.32, "#946944"),
            (0.37, "#f7d99c"),
        ] {
            ctx.set_fill_style_str(tint);
            ctx.fill_rect(u - inset - 0.1, side - inset - 0.08, 0.2, 0.17);
        }
    }
}
