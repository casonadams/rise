use super::{hash, surface};
use wasm_bindgen::Clamped;
use web_sys::{CanvasPattern, CanvasRenderingContext2d as Context, Document};

const SIZE: u32 = 512;
const TEXELS_PER_POINT: f64 = 3.;

pub(super) fn patch(ctx: &Context, doc: &Document) -> Option<CanvasPattern> {
    let (canvas, brush) = surface(doc, SIZE, SIZE)?;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let grain = hash(x, y);
            let base = if grain < 0.5 {
                [21, 36, 17]
            } else {
                [240, 223, 140]
            };
            pixels.extend([base[0], base[1], base[2], ((grain - 0.5).abs() * 38.) as u8]);
        }
    }
    for seed in 0..4100 {
        sprig(&mut pixels, seed);
    }
    let image = web_sys::ImageData::new_with_u8_clamped_array(Clamped(&pixels), SIZE).ok()?;
    brush.put_image_data(&image, 0., 0.).ok()?;
    ctx.create_pattern_with_html_canvas_element(&canvas, "repeat")
        .ok()?
}

fn sprig(pixels: &mut [u8], seed: u32) {
    let (u, v) = (
        crate::terrain::scramble(seed, 0, 7) % SIZE,
        crate::terrain::scramble(seed, 1, 5) % SIZE,
    );
    let mut put = |x: u32, y: u32, color: [u8; 4]| {
        let i = (((y + v) % SIZE * SIZE + (x + u) % SIZE) * 4) as usize;
        pixels[i..i + 4].copy_from_slice(&color);
    };
    let light = if hash(seed, 3) > 0.67 {
        [255, 217, 104, 70]
    } else {
        [232, 246, 156, 48]
    };
    for blade in 0..3 {
        let base = 2 + blade * 2;
        let height = 1 + crate::terrain::scramble(seed, blade, 13) % 5;
        put(base, 5, [25, 45, 14, 49]);
        put(base + 1, 5, [29, 49, 14, 22]);
        for step in 1..height {
            put(base + step / 3, 5 - step, [52, 70, 12, 29]);
        }
        put(base + height / 3, 5 - height, light);
    }
}

pub(super) fn fill(ctx: &Context, pattern: &CanvasPattern) {
    ctx.save();
    let scale = TEXELS_PER_POINT.recip();
    match ctx.scale(scale, scale) {
        Ok(()) => {
            ctx.set_fill_style_canvas_pattern(pattern);
            ctx.fill();
        }
        Err(error) => web_sys::console::error_1(&error),
    }
    ctx.restore();
}
