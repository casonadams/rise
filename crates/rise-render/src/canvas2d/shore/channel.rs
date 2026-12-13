use super::{DENSITY, MARGIN, shore_color, tile};
use rise_core::Map;
use web_sys::CanvasRenderingContext2d;

pub(super) fn trace(ctx: &CanvasRenderingContext2d, map: &Map, (hw, hh): (f32, f32)) {
    ctx.begin_path();
    for y in 1..map.height - 1 {
        let mut start = None;
        for x in 1..map.width {
            if map.terrain_at(x, y).is_land() {
                start.get_or_insert(x);
            } else if let Some(lo) = start.take() {
                let (a, b, c, d) = (lo as f32, y as f32, x as f32, (y + 1) as f32);
                ctx.move_to(((a - b) * hw).into(), ((a + b) * hh).into());
                for (u, v) in [(c, b), (c, d), (a, d)] {
                    ctx.line_to(((u - v) * hw).into(), ((u + v) * hh).into());
                }
                ctx.close_path();
            }
        }
    }
}

pub(super) fn pixels(map: &Map) -> Vec<u8> {
    let margin = MARGIN as i32;
    let cols = map.width + 2 * margin;
    let rows = map.height + 2 * margin;
    let width = cols as u32 * DENSITY;
    let height = rows as u32 * DENSITY;
    let field: Vec<_> = (-1..=rows)
        .flat_map(|y| (-1..=cols).map(move |x| coast_distance(map, x - margin, y - margin)))
        .collect();
    let mut pixels = vec![0; (width * height * 4) as usize];
    let coords: Vec<_> = (0..width.max(height))
        .map(|i| {
            let offset = tile(i) + MARGIN as f32 + 0.5;
            (offset as usize, offset.fract())
        })
        .collect();
    let stride = cols as usize + 2;
    for y in 0..height {
        let (row, v) = coords[y as usize];
        for x in 0..width {
            let (col, u) = coords[x as usize];
            let index = row * stride + col;
            let sample = |i: usize| field[i] + (field[i + 1] - field[i]) * u;
            let distance = sample(index) * (1. - v) + sample(index + stride) * v;
            if (-3. ..=1.1).contains(&distance) {
                let offset = ((y * width + x) * 4) as usize;
                pixels[offset..offset + 4].copy_from_slice(&shore_color(x, y, distance));
            }
        }
    }
    pixels
}

fn coast_distance(map: &Map, x: i32, y: i32) -> f32 {
    let dry = map.terrain_at(x, y).is_land();
    let nearest = (y - 4..=y + 4)
        .flat_map(|v| (x - 4..=x + 4).map(move |u| (u, v)))
        .filter(|&(u, v)| map.terrain_at(u, v).is_land() != dry)
        .map(|(u, v)| (x - u).pow(2) + (y - v).pow(2))
        .min()
        .unwrap_or(25);
    let distance = (nearest as f32).sqrt() - 0.5;
    if dry { distance } else { -distance }
}
