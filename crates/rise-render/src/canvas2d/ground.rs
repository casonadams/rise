use rise_core::Terrain;
use web_sys::CanvasRenderingContext2d;

use super::TileStamp;

pub(super) fn base_color(tile: &TileStamp, terrain: Terrain) -> &'static str {
    let variant = (tile.x.wrapping_mul(73) ^ tile.y.wrapping_mul(151)).rem_euclid(4);
    match (terrain, variant) {
        (Terrain::Grass, 0) => "#719454",
        (Terrain::Grass, 1) => "#65884b",
        (Terrain::Grass, 2) => "#779657",
        (Terrain::Grass, _) => "#6b8e50",
        (Terrain::Forest, 0) => "#3c6940",
        (Terrain::Forest, 1) => "#47754a",
        (Terrain::Forest, _) => "#416e43",
        (Terrain::Hill, 0) => "#9b9070",
        (Terrain::Hill, 1) => "#887f63",
        (Terrain::Hill, _) => "#92866a",
        (Terrain::Water, 0) => "#397f9d",
        (Terrain::Water, 1) => "#30718e",
        (Terrain::Water, _) => "#347999",
    }
}

pub(super) fn detail(ctx: &CanvasRenderingContext2d, tile: &TileStamp, terrain: Terrain) {
    let pattern = (tile.x.wrapping_mul(73)) ^ (tile.y.wrapping_mul(151));
    let z = f64::from(tile.zoom);
    let x = f64::from(tile.sx) + f64::from(pattern.rem_euclid(7) - 3) * z;
    let y = f64::from(tile.sy) + f64::from((pattern >> 3).rem_euclid(5) - 2) * z;
    match terrain {
        Terrain::Forest => {
            ctx.set_fill_style_str("rgba(24, 50, 32, 0.28)");
            ctx.fill_rect(x - 8.0 * z, y, 16.0 * z, 2.0 * z);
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
        Terrain::Grass => {
            ctx.set_fill_style_str(if pattern & 1 == 0 {
                "rgba(201, 196, 120, 0.25)"
            } else {
                "rgba(49, 100, 58, 0.22)"
            });
            ctx.fill_rect(x - 8.0 * z, y - z, 6.0 * z, 2.0 * z);
            ctx.fill_rect(x + 3.0 * z, y + 2.0 * z, 4.0 * z, z);
            if pattern.rem_euclid(3) == 0 {
                ctx.set_fill_style_str("#a6b96d");
                ctx.fill_rect(x, y - 3.0 * z, z, 3.0 * z);
                ctx.fill_rect(x + 2.0 * z, y - 4.0 * z, z, 4.0 * z);
            }
        }
        Terrain::Water => {
            ctx.set_fill_style_str("rgba(142, 204, 210, 0.55)");
            ctx.fill_rect(x - 6.0 * z, y - 2.0 * z, 8.0 * z, z);
            ctx.fill_rect(x + 2.0 * z, y + 2.0 * z, 7.0 * z, z);
            ctx.set_fill_style_str("rgba(20, 76, 103, 0.3)");
            ctx.fill_rect(x - 3.0 * z, y + 4.0 * z, 6.0 * z, z);
        }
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
