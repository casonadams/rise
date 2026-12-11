use rise_core::Terrain;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasPattern, CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

const SIDE: u32 = 256;

pub(in crate::canvas2d) struct GroundTextures {
    land: CanvasPattern,
    water: CanvasPattern,
}

impl GroundTextures {
    pub(in crate::canvas2d) fn new(ctx: &CanvasRenderingContext2d, doc: &Document) -> Option<Self> {
        Some(Self {
            land: pattern(ctx, doc, land_pixel)?,
            water: pattern(ctx, doc, water_pixel)?,
        })
    }

    pub(in crate::canvas2d) fn apply(&self, ctx: &CanvasRenderingContext2d, terrain: Terrain) {
        let texture = match terrain {
            Terrain::Grass | Terrain::Forest | Terrain::Hill => &self.land,
            Terrain::Water => &self.water,
        };
        ctx.set_fill_style_canvas_pattern(texture);
    }
}

fn pattern(
    ctx: &CanvasRenderingContext2d,
    doc: &Document,
    pixel: fn(u32, u32) -> [u8; 4],
) -> Option<CanvasPattern> {
    let canvas: HtmlCanvasElement = doc.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(SIDE);
    canvas.set_height(SIDE);
    let surface: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let pixels: Vec<_> = (0..SIDE)
        .flat_map(|y| (0..SIDE).flat_map(move |x| pixel(x, y)))
        .collect();
    let image = ImageData::new_with_u8_clamped_array(Clamped(&pixels), SIDE).ok()?;
    surface.put_image_data(&image, 0.0, 0.0).ok()?;
    ctx.create_pattern_with_html_canvas_element(&canvas, "repeat")
        .ok()?
}

fn land_pixel(x: u32, y: u32) -> [u8; 4] {
    let meadow = noise(x, y * 2, 64);
    let scrub = noise(x, y * 2, 16);
    let grain = 18.0 * noise(x, y * 2, 4) + 12.0 * hash(x, y);
    [
        (72.0 + 46.0 * meadow + 22.0 * scrub + grain) as u8,
        (92.0 + 27.0 * meadow + 24.0 * scrub + grain) as u8,
        (44.0 + 19.0 * meadow + 10.0 * scrub + grain * 0.65) as u8,
        255,
    ]
}

fn water_pixel(x: u32, y: u32) -> [u8; 4] {
    let swell = noise(x, y * 4, 32);
    let ripples = noise(x, y * 8, 8);
    let foam = 62.0 * (ripples * swell).powi(3);
    [
        (26.0 + 19.0 * swell + foam) as u8,
        (78.0 + 37.0 * swell + foam) as u8,
        (96.0 + 43.0 * swell + foam) as u8,
        255,
    ]
}

fn noise(x: u32, y: u32, step: u32) -> f32 {
    let period = SIDE / step;
    let (ix, iy) = ((x / step) % period, (y / step) % period);
    let fade = |coord: u32| {
        let t = (coord % step) as f32 / step as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let tx = fade(x);
    let row = |iy| hash(ix, iy) + tx * (hash((ix + 1) % period, iy) - hash(ix, iy));
    let a = row(iy);
    a + fade(y) * (row((iy + 1) % period) - a)
}

fn hash(x: u32, y: u32) -> f32 {
    let bits = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
    let mixed = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    ((mixed ^ (mixed >> 15)) >> 24) as f32 / 255.0
}
