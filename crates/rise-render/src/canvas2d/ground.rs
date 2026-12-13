mod blades;
mod texture;

use rise_core::Terrain;
pub(super) use texture::{GroundTextures, hash, noise, surface};
use web_sys::CanvasRenderingContext2d;

use super::{TileStamp, trace_ellipse};

pub(super) fn detail(ctx: &CanvasRenderingContext2d, tile: &TileStamp, terrain: Terrain) {
    let variant = tile.x.wrapping_mul(73) ^ tile.y.wrapping_mul(151);
    let x = tile.sx + (variant.rem_euclid(9) - 4) as f32;
    let y = tile.sy + ((variant >> 4).rem_euclid(5) - 2) as f32;
    match terrain {
        Terrain::Forest => grove(ctx, x, y, variant),
        Terrain::Hill => outcrop(ctx, x, y),
        Terrain::Grass | Terrain::Water | Terrain::Bridge => {}
    }
}

fn grove(ctx: &CanvasRenderingContext2d, x: f32, y: f32, variant: i32) {
    let scale = 0.8 + (variant.rem_euclid(7) as f32) * 0.07;
    oval(
        ctx,
        [x + 4.0, y + 1.0],
        [15.0, 4.5],
        "rgba(28, 44, 23, .48)",
    );
    tree(ctx, x + 5.0, y - 3.0, scale * 0.82);
    tree(ctx, x - 7.0, y + 1.0, scale);
    if variant & 1 != 0 {
        tree(ctx, x + 7.0, y + 5.0, scale * 0.67);
    }
}

fn tree(ctx: &CanvasRenderingContext2d, x: f32, y: f32, scale: f32) {
    ctx.set_fill_style_str("#5b4730");
    ctx.fill_rect(
        (x - scale).into(),
        (y - 9.0 * scale).into(),
        (2.0 * scale).into(),
        (10.0 * scale).into(),
    );
    for (dx, dy, rx, ry, color) in [
        (0.0, -11.0, 7.7, 8.8, "#304b2b"),
        (2.7, -14.0, 6.2, 7.4, "#405b32"),
        (-3.1, -15.5, 5.8, 7.0, "#557341"),
        (-0.4, -19.0, 4.5, 5.0, "#6d884a"),
    ] {
        oval(
            ctx,
            [x + dx * scale, y + dy * scale],
            [rx * scale, ry * scale],
            color,
        );
    }
}

fn outcrop(ctx: &CanvasRenderingContext2d, x: f32, y: f32) {
    oval(
        ctx,
        [x + 2.0, y + 1.0],
        [10.5, 4.2],
        "rgba(55, 56, 38, .38)",
    );
    facet(
        ctx,
        [(x - 8.0, y), (x - 1.0, y - 5.0), (x + 4.0, y + 2.0)],
        "#a9a186",
    );
    facet(
        ctx,
        [(x - 1.0, y - 5.0), (x + 8.0, y - 1.0), (x + 4.0, y + 2.0)],
        "#777963",
    );
}

fn oval(ctx: &CanvasRenderingContext2d, [x, y]: [f32; 2], [rx, ry]: [f32; 2], color: &str) {
    trace_ellipse(ctx, x, y, rx, ry);
    ctx.set_fill_style_str(color);
    ctx.fill();
}

fn facet(ctx: &CanvasRenderingContext2d, [a, b, c]: [(f32, f32); 3], color: &str) {
    ctx.begin_path();
    ctx.move_to(a.0.into(), a.1.into());
    ctx.line_to(b.0.into(), b.1.into());
    ctx.line_to(c.0.into(), c.1.into());
    ctx.close_path();
    ctx.set_fill_style_str(color);
    ctx.fill();
}
