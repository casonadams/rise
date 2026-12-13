mod channel;
use super::ground::{hash, noise, surface};
use rise_core::World;
use std::cell::Cell;
use wasm_bindgen::{Clamped, JsValue};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

const DENSITY: u32 = 28;
const MARGIN: u32 = 3;
type CacheKey = (i32, i32, u64, rise_core::sim::Landscape);

pub(super) struct Shore {
    canvas: HtmlCanvasElement,
    painter: CanvasRenderingContext2d,
    painted: Cell<Option<CacheKey>>,
}

impl Shore {
    pub(super) fn new(document: &Document) -> Option<Self> {
        let (canvas, painter) = surface(document, 1, 1)?;
        Some(Self {
            canvas,
            painter,
            painted: Cell::new(None),
        })
    }

    pub(super) fn trace(
        &self,
        ctx: &CanvasRenderingContext2d,
        world: &World,
        (hw, hh): (f32, f32),
    ) {
        if world.settings().landscape.has_waterways() {
            channel::trace(ctx, &world.map, (hw, hh));
            return;
        }
        let width = world.map.width as f32;
        let height = world.map.height as f32;
        ctx.begin_path();
        for side in 0..4 {
            let span = if side % 2 == 0 { width } else { height };
            for index in 0..(span as u32 - 2) * 4 {
                let along = index as f32 * 0.25 + 1.;
                let cross = profile(along, span, world.seed, side);
                let (x, y) = match side {
                    0 => (along, cross),
                    1 => (width - cross, along),
                    2 => (width - along, height - cross),
                    _ => (cross, height - along),
                };
                ctx.line_to(((x - y) * hw).into(), ((x + y) * hh).into());
            }
        }
        ctx.close_path();
    }

    pub(super) fn draw(
        &self,
        ctx: &CanvasRenderingContext2d,
        world: &World,
        (hw, hh): (f32, f32),
    ) -> Result<(), JsValue> {
        let key = (
            world.map.width,
            world.map.height,
            world.seed,
            world.settings().landscape,
        );
        if self.painted.get() != Some(key) {
            self.paint(world)?;
            self.painted.set(Some(key));
        }
        ctx.save();
        let (dx, dy) = (hw / DENSITY as f32, hh / DENSITY as f32);
        let result = ctx
            .transform(
                dx.into(),
                dy.into(),
                (-dx).into(),
                dy.into(),
                0.,
                (-2. * hh * MARGIN as f32).into(),
            )
            .and_then(|()| ctx.draw_image_with_html_canvas_element(&self.canvas, 0., 0.));
        ctx.restore();
        result
    }

    fn paint(&self, world: &World) -> Result<(), JsValue> {
        let (w, h) = (world.map.width, world.map.height);
        let width = (w as u32 + MARGIN * 2) * DENSITY;
        let height = (h as u32 + MARGIN * 2) * DENSITY;
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        let pixels = if world.settings().landscape.has_waterways() {
            channel::pixels(&world.map)
        } else {
            Self::island_pixels(width, height, world.seed)
        };
        let image = ImageData::new_with_u8_clamped_array(Clamped(&pixels), width)?;
        self.painter.put_image_data(&image, 0., 0.)
    }

    fn island_pixels(width: u32, height: u32, seed: u64) -> Vec<u8> {
        let samples = |length, side| {
            let size = (length as f32) / DENSITY as f32 - 2. * MARGIN as f32;
            (0..length)
                .map(|i| profile(tile(i), size, seed, side))
                .collect::<Vec<_>>()
        };
        let north = samples(width, 0);
        let east = samples(height, 1);
        let south = samples(width, 2);
        let west = samples(height, 3);
        let mut pixels = vec![0; (width * height * 4) as usize];
        for y in 0..height {
            let sides = (west[(height - y - 1) as usize], east[y as usize]);
            for x in 0..width {
                let horizontal = (tile(x) - sides.0).min(tile(width - x - 1) - sides.1);
                let vertical = (tile(y) - north[x as usize])
                    .min(tile(height - y - 1) - south[(width - x - 1) as usize]);
                let distance = horizontal.min(vertical);
                if !(-3. ..=1.1).contains(&distance) {
                    continue;
                }
                let offset = ((y * width + x) * 4) as usize;
                pixels[offset..offset + 4].copy_from_slice(&shore_color(x, y, distance));
            }
        }
        pixels
    }

    pub(super) fn glints(
        ctx: &CanvasRenderingContext2d,
        world: &World,
        viewer: rise_core::FactionId,
        (hw, hh): (f32, f32),
        time: super::AnimationTime,
    ) {
        let phase = time.angle(120);
        ctx.set_fill_style_str("rgba(218,255,247,.68)");
        if world.settings().landscape.has_waterways() {
            glint_channels(ctx, world, viewer, (hw, hh), phase);
        }
        for i in 0..world.map.width as u32 * 8 {
            let light = (phase * (1 + i % 3) as f32 + i as f32 * 2.3).cos();
            if light < 0.5 {
                continue;
            }
            let offset = hash(i, 12) * 3.5;
            let width = world.map.width as f32;
            let height = world.map.height as f32;
            let along = hash(i, 21);
            let (x, y) = match i % 4 {
                0 => (width * along, -offset),
                1 => (width + offset, height * along),
                2 => (width * along, height + offset),
                _ => (-offset, height * along),
            };
            let u = (x as i32).clamp(0, world.map.width - 1);
            let v = (y as i32).clamp(0, world.map.height - 1);
            if world.visibility_at(viewer, u, v) != rise_core::Visibility::Visible {
                continue;
            }
            let length = (light - 0.5) * 6.;
            ctx.fill_rect(
                ((x - y) * hw).into(),
                ((x + y) * hh).into(),
                length.into(),
                0.55,
            );
        }
    }
}

fn glint_channels(
    ctx: &CanvasRenderingContext2d,
    world: &World,
    viewer: rise_core::FactionId,
    (hw, hh): (f32, f32),
    phase: f32,
) {
    let map = &world.map;
    for i in 0..map.tiles.len() as u32 {
        let light = (phase * (1 + i % 3) as f32 + i as f32 * 1.77).cos();
        if light < 0.74 {
            continue;
        }
        let x = hash(i, 83) * map.width as f32;
        let y = hash(i, 97) * map.height as f32;
        if map.terrain_at(x as i32, y as i32) != rise_core::Terrain::Water
            || world.visibility_at(viewer, x as i32, y as i32) != rise_core::Visibility::Visible
        {
            continue;
        }
        let length = (light - 0.74) * 16.;
        let u = (x - y) * hw + (phase * 2.).sin() * 1.5;
        let v = (x + y) * hh;
        ctx.fill_rect(u.into(), v.into(), length.into(), 0.56);
    }
}

fn tile(pixel: u32) -> f32 {
    (pixel as f32 + 0.5) / DENSITY as f32 - MARGIN as f32
}

fn profile(along: f32, span: f32, seed: u64, side: u32) -> f32 {
    let t = along + (seed % 317) as f32 + side as f32 * 23.;
    let variation = (t * 0.63).sin() * 0.35 + (t * 1.57).cos() * 0.21 + (t * 4.24).sin() * 0.08;
    let corner = (along.min(span - along) - 1.).clamp(0., 1.);
    1. + variation * corner
}

fn shore_color(x: u32, y: u32, distance: f32) -> [u8; 4] {
    let grain = hash(x, y) - 0.5;
    let gravel = noise(x, y, 4) - 0.5;
    let cove = noise(x, y, 32);
    let d = distance + grain * 0.06 + gravel * 0.18;
    if d < -0.26 {
        return shallows(d, grain, gravel, cove);
    }
    let high = (0.7 - d + gravel * 0.34) * (0.45 + cove);
    let dry = (d * 5. + 1.1).clamp(0., 1.);
    let value = 40. * grain + 30. * gravel + 23. * dry - 70. * (d * 2.).clamp(0., 1.);
    [
        (203. + value) as u8,
        (176. + value * 0.76) as u8,
        (112. + value * 0.67) as u8,
        (255. * (high * 3.).clamp(0., 1.)) as u8,
    ]
}

fn shallows(d: f32, grain: f32, gravel: f32, cove: f32) -> [u8; 4] {
    let depth = ((d + 0.26) / (1.5 + cove * 1.1)).abs().min(1.);
    let crest = (d + 0.44 + gravel * 0.29 + cove * 0.12).abs();
    let foam = (1. - crest * 5.).max(0.) * (1. + grain) * 135.;
    let ripple = gravel * 30. + grain * 16.;
    [
        (117. - 105. * depth + foam + ripple) as u8,
        (205. - 88. * depth + foam * 0.55 + ripple) as u8,
        (181. - 34. * depth + foam * 0.67 + ripple) as u8,
        (238. * (1. - depth) + foam) as u8,
    ]
}
