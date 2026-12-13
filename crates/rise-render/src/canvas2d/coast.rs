use rise_core::{FactionId, Visibility, World};
use wasm_bindgen::{Clamped, JsValue};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

use super::{Canvas2dRenderer, IsoCamera, ground};

const FRINGE: i32 = 6;

fn fog_pixel(world: &World, viewer: FactionId, x: i32, y: i32) -> [u8; 4] {
    let u = x.clamp(0, world.map.width - 1);
    let v = y.clamp(0, world.map.height - 1);
    let mut pixel = match world.visibility_at(viewer, u, v) {
        Visibility::Unexplored => {
            let (x, y) = (u as u32, v as u32);
            let mist = (12. * ground::noise(x, y, 8) + 6. * ground::noise(x, y, 2)) as u8;
            [6 + mist / 2, 24 + mist, 32 + mist, 255]
        }
        Visibility::Explored => [10, 24, 34, 137],
        Visibility::Visible => return [0; 4],
    };
    let radius_sq = FRINGE * FRINGE;
    let distance_sq = (x - u).pow(2) + (y - v).pow(2);
    if distance_sq > 0 {
        let taper = (radius_sq - distance_sq).max(0);
        pixel[3] = (i32::from(pixel[3]) * taper * taper / (radius_sq * radius_sq)) as u8;
    }
    pixel
}

pub(super) struct Fog {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
}

impl Fog {
    pub(super) fn new(document: &Document) -> Option<Self> {
        let (canvas, ctx) = ground::surface(document, 1, 1)?;
        Some(Self { canvas, ctx })
    }

    pub(super) fn paint(
        &self,
        ctx: &CanvasRenderingContext2d,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
    ) {
        ctx.save();
        if let Err(error) = self.project(ctx, world, viewer, cam) {
            web_sys::console::error_1(&error);
        }
        ctx.restore();
    }

    fn project(
        &self,
        ctx: &CanvasRenderingContext2d,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
    ) -> Result<(), JsValue> {
        let w = (world.map.width + 2 * FRINGE) as u32;
        let h = (world.map.height + 2 * FRINGE) as u32;
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in -FRINGE..world.map.height + FRINGE {
            for x in -FRINGE..world.map.width + FRINGE {
                pixels.extend(fog_pixel(world, viewer, x, y));
            }
        }
        let image = ImageData::new_with_u8_clamped_array(Clamped(&pixels), w)?;
        self.ctx.put_image_data(&image, 0., 0.)?;
        let (hw, hh) = cam.tile_half_size();
        let (x, y) = cam.tile_to_screen(0., 0.);
        ctx.transform(
            hw.into(),
            hh.into(),
            (-hw).into(),
            hh.into(),
            x.into(),
            y.into(),
        )?;
        let start = -f64::from(FRINGE);
        ctx.draw_image_with_html_canvas_element(&self.canvas, start, start)
    }
}

impl Canvas2dRenderer {
    pub(super) fn draw_island(&self, world: &World, cam: &IsoCamera) {
        let (ox, oy) = cam.tile_to_screen(0., 0.);
        let z = cam.zoom;
        let ctx = &self.ctx;
        self.ground.ocean(ctx);
        ctx.fill_rect(
            (-ox / z).into(),
            (-oy / z).into(),
            (cam.viewport_w / z).into(),
            (cam.viewport_h / z).into(),
        );
        let (hw, hh) = cam.tile_half_size();
        let half_tile = (hw / z, hh / z);
        self.shore.trace(ctx, world, half_tile);
        self.ground.fill_land(ctx, world.settings().landscape);
        if let Err(error) = self.shore.draw(ctx, world, half_tile) {
            web_sys::console::error_1(&error);
        }
    }
}
