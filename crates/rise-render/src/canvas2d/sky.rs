mod birds;

use super::{AnimationTime, Canvas2dRenderer, IsoCamera, ground};
use rise_core::{FactionId, World};
use wasm_bindgen::Clamped;
use web_sys::{Document, HtmlCanvasElement, ImageData};

pub(super) struct Sky {
    shade: HtmlCanvasElement,
}

const SIDE: u32 = 256;

impl Sky {
    pub(super) fn new(doc: &Document) -> Option<Self> {
        let (shade, ctx) = ground::surface(doc, SIDE, SIDE)?;
        let pixels: Vec<_> = (0..SIDE)
            .flat_map(|y| (0..SIDE).flat_map(move |x| vapor(x, y)))
            .collect();
        let image = ImageData::new_with_u8_clamped_array(Clamped(&pixels), SIDE).ok()?;
        ctx.put_image_data(&image, 0., 0.).ok()?;
        Some(Self { shade })
    }
}

fn vapor(x: u32, y: u32) -> [u8; 4] {
    let nx = x as f32 * 2. / SIDE as f32 - 1.;
    let ny = y as f32 * 2. / SIDE as f32 - 1.;
    let envelope = (1. - nx * nx - ny * ny).max(0.);
    let cloud = ground::noise(x + 8, y, 64) * 0.6
        + ground::noise(x, y, 32) * 0.3
        + ground::noise(x, y, 16) * 0.1;
    let depth = ((cloud - 0.19) * envelope * 2.9).clamp(0., 1.);
    [10, 27, 49, (34. * depth * depth * (3. - 2. * depth)) as u8]
}

impl Canvas2dRenderer {
    pub(super) fn sky(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        time: AnimationTime,
    ) {
        if self.reduced_motion() {
            return;
        }
        let span = world.map.width.max(world.map.height) as f32;
        for row in 0..(span / 7.).ceil() as u32 {
            let hash = crate::terrain::scramble(row, 47, world.seed as u32);
            let latitude = 3.5 + row as f32 * 7.;
            let half = latitude.min(span - latitude) + 14.;
            let progress =
                (time.cycle(2300 + u64::from(hash % 761)) + ground::hash(hash, 5)).fract();
            let wind = (progress * 2. - 1.) * half;
            let x = latitude + wind;
            let y = latitude - wind;
            let (sx, sy) = cam.tile_to_screen(x, y);
            let width = cam.tile_half_size().0 * (18. + (hash >> 26) as f32 * 0.16);
            if cam.contains(sx, sy, width * 0.5) {
                self.cloud_shadow((sx, sy), width);
            }
        }
        self.seabirds(world, viewer, cam, time);
    }

    fn cloud_shadow(&self, (x, y): (f32, f32), width: f32) {
        let height = width * 0.48;
        if let Err(error) = self.ctx.draw_image_with_html_canvas_element_and_dw_and_dh(
            &self.sky.shade,
            f64::from(x - width * 0.5),
            f64::from(y - height * 0.5),
            width.into(),
            height.into(),
        ) {
            web_sys::console::error_1(&error);
        }
    }
}
