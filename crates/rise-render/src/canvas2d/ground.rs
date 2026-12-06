use rise_core::Terrain;
use web_sys::CanvasRenderingContext2d;

use super::TileStamp;

pub(super) fn detail(ctx: &CanvasRenderingContext2d, tile: &TileStamp, terrain: Terrain) {
    let pattern = (tile.x * 73) ^ (tile.y * 151);
    let z = f64::from(tile.zoom);
    let x = f64::from(tile.sx) + f64::from(pattern.rem_euclid(7) - 3) * z;
    let y = f64::from(tile.sy) + f64::from((pattern >> 3).rem_euclid(5) - 2) * z;
    match terrain {
        Terrain::Forest => {
            pine(ctx, x - 5.0 * z, y - z, 0.85 * z);
            pine(ctx, x + 4.0 * z, y + 2.0 * z, z);
        }
        Terrain::Hill => {
            facet(
                ctx,
                [
                    (x - 8.0 * z, y),
                    (x - z, y - 6.0 * z),
                    (x + 4.0 * z, y + 2.0 * z),
                ],
                "#a69c79",
            );
            facet(
                ctx,
                [
                    (x - z, y - 6.0 * z),
                    (x + 8.0 * z, y),
                    (x + 4.0 * z, y + 2.0 * z),
                ],
                "#736e53",
            );
        }
        Terrain::Grass if pattern % 3 == 0 => {
            ctx.set_fill_style_str("#829c5c");
            ctx.fill_rect(x, y - 2.0 * z, z, 2.5 * z);
            ctx.fill_rect(x + 2.0 * z, y - 3.0 * z, z, 3.0 * z);
        }
        Terrain::Water => {
            ctx.set_fill_style_str("#558da4");
            ctx.fill_rect(x, y, 6.0 * z, z);
        }
        Terrain::Grass => {}
    }
}

fn pine(ctx: &CanvasRenderingContext2d, x: f64, y: f64, z: f64) {
    ctx.set_fill_style_str("#67583e");
    ctx.fill_rect(x - z, y - 3.0 * z, 2.0 * z, 4.0 * z);
    let tip = (x - z, y - 14.0 * z);
    let base = (x + z, y - z);
    facet(ctx, [tip, base, (x - 6.0 * z, y - 3.0 * z)], "#64915c");
    facet(ctx, [tip, (x + 6.0 * z, y - 4.0 * z), base], "#345e44");
}

fn facet(ctx: &CanvasRenderingContext2d, [a, b, c]: [(f64, f64); 3], color: &str) {
    ctx.begin_path();
    ctx.move_to(a.0, a.1);
    ctx.line_to(b.0, b.1);
    ctx.line_to(c.0, c.1);
    ctx.close_path();
    ctx.set_fill_style_str(color);
    ctx.fill();
}
