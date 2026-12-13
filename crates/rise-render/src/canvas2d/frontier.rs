use super::{Canvas2dRenderer, IsoCamera, TileStamp, World, append_diamond, faction_color};
use rise_core::{FactionId, Vec2, sim::FrontierSurvey};
use web_sys::CanvasRenderingContext2d;

impl TileStamp {
    fn edges(&self, ctx: &CanvasRenderingContext2d, join: impl Fn(i32, i32) -> bool) -> bool {
        let Self {
            x,
            y,
            sx,
            sy,
            hw,
            hh,
        } = *self;
        let mut drawn = false;
        for (nx, ny, ax, ay, bx, by) in [
            (x + 1, y, hw, 0., 0., hh),
            (x, y + 1, 0., hh, -hw, 0.),
            (x - 1, y, -hw, 0., 0., -hh),
            (x, y - 1, 0., -hh, hw, 0.),
        ] {
            if join(nx, ny) {
                continue;
            }
            ctx.move_to(f64::from(sx + ax), f64::from(sy + ay));
            ctx.line_to(f64::from(sx + bx), f64::from(sy + by));
            drawn = true;
        }
        drawn
    }
}

impl Canvas2dRenderer {
    pub(super) fn draw_border(&self, world: &World, owner: FactionId, tile: &TileStamp) {
        let ctx = &self.ctx;
        ctx.begin_path();
        if tile.edges(ctx, |x, y| {
            world.map.owner_at(x, y) == Some(owner) || !world.map.is_passable(x, y)
        }) {
            ctx.set_stroke_style_str("rgba(255,242,204,0.66)");
            ctx.set_line_width(2.5);
            ctx.stroke();
            ctx.set_stroke_style_str(&faction_color(owner));
            ctx.set_line_width(1.45);
            ctx.stroke();
        }
    }

    pub(super) fn draw_open_land(&self, cam: &IsoCamera, survey: &FrontierSurvey) {
        let ctx = &self.ctx;
        let (hw, hh) = cam.tile_half_size();
        let visible = survey.open_tiles().iter().filter_map(|&(x, y)| {
            let (sx, sy) = cam.world_to_screen(Vec2::from_tile(x, y));
            cam.contains(sx, sy, hw + 2.).then_some(TileStamp {
                x,
                y,
                sx,
                sy,
                hw,
                hh,
            })
        });
        ctx.begin_path();
        for cell in visible.clone() {
            append_diamond(ctx, cell.sx, cell.sy, hw, hh);
        }
        ctx.set_fill_style_str("rgba(255,210,93,.2)");
        ctx.fill();
        ctx.begin_path();
        for cell in visible {
            cell.edges(ctx, |x, y| survey.includes((x, y)));
        }
        ctx.set_stroke_style_str("rgba(54,32,8,.65)");
        ctx.set_line_width(4.);
        ctx.stroke();
        ctx.set_stroke_style_str("#ffdf88");
        ctx.set_line_width(2.);
        ctx.stroke();
    }
}
