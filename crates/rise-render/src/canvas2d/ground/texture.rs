use crate::canvas2d::picture::Picture;
use rise_core::sim::Landscape;
use std::{cell::OnceCell, rc::Rc};
use wasm_bindgen::{Clamped, JsCast};
use web_sys::HtmlImageElement;
use web_sys::{CanvasPattern, CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

const SIDE: u32 = 256;

pub(in crate::canvas2d) struct GroundTextures {
    meadow: Material,
    moor: Material,
    moss: Material,
    tropical: Material,
    floodplain: Material,
    water: Material,
    blades: CanvasPattern,
    shadow: HtmlCanvasElement,
    undergrowth: HtmlCanvasElement,
    foothills: HtmlCanvasElement,
}

impl GroundTextures {
    pub(in crate::canvas2d) fn new(ctx: &CanvasRenderingContext2d, doc: &Document) -> Option<Self> {
        let grass = pattern(ctx, doc, land_pixel)?;
        let atlas = Rc::new(Picture::new("art/biomes.webp")?);
        let patch = |cell| Material::new(atlas.clone(), grass.clone(), Some(cell));
        Some(Self {
            meadow: Material::new(
                Rc::new(Picture::new("art/meadow.webp")?),
                grass.clone(),
                None,
            ),
            moor: patch((0, 0)),
            moss: patch((1, 0)),
            tropical: patch((0, 1)),
            floodplain: patch((1, 1)),
            blades: super::blades::patch(ctx, doc)?,
            water: Material::new(
                Rc::new(Picture::new("art/sea.webp")?),
                pattern(ctx, doc, water_pixel)?,
                None,
            ),
            shadow: wash(doc, ["#12191099", "#13201766", "#15241200"])?,
            undergrowth: wash(doc, ["#143e2d4a", "#22472133", "#0c502700"])?,
            foothills: wash(doc, ["#74533464", "#76513030", "#6c492500"])?,
        })
    }

    pub(in crate::canvas2d) fn ocean(&self, ctx: &CanvasRenderingContext2d) {
        ctx.set_fill_style_canvas_pattern(self.water.pattern(ctx));
    }

    pub(in crate::canvas2d) fn fill_land(
        &self,
        ctx: &CanvasRenderingContext2d,
        climate: Landscape,
    ) {
        ctx.set_fill_style_canvas_pattern(self.material(climate).pattern(ctx));
        ctx.fill();
        super::blades::fill(ctx, &self.blades);
    }

    pub(in crate::canvas2d) fn ready(&self, climate: Landscape) -> bool {
        self.material(climate).painted.get().is_some() && self.water.painted.get().is_some()
    }

    fn material(&self, climate: Landscape) -> &Material {
        match climate {
            Landscape::Heartland => &self.meadow,
            Landscape::Highlands => &self.moor,
            Landscape::Woodlands => &self.moss,
            Landscape::Archipelago => &self.tropical,
            Landscape::Riverlands => &self.floodplain,
        }
    }

    pub(in crate::canvas2d) fn shadow(
        &self,
        ctx: &CanvasRenderingContext2d,
        x: f32,
        y: f32,
        radius: f32,
    ) {
        stamp(
            ctx,
            &self.shadow,
            (x - radius * 1.07, y - radius * 0.49),
            (radius * 2.6, radius * 1.2),
        );
    }

    pub(in crate::canvas2d) fn soil(
        &self,
        ctx: &CanvasRenderingContext2d,
        tile: &crate::canvas2d::TileStamp,
        terrain: rise_core::Terrain,
    ) {
        use rise_core::Terrain;
        let brush = match terrain {
            Terrain::Forest => &self.undergrowth,
            Terrain::Hill => &self.foothills,
            Terrain::Grass | Terrain::Bridge | Terrain::Water => return,
        };
        let (w, h) = (tile.hw * 2.25, tile.hh * 2.25);
        stamp(ctx, brush, (tile.sx - w, tile.sy - h), (w * 2., h * 2.));
    }
}

fn stamp(
    ctx: &CanvasRenderingContext2d,
    brush: &HtmlCanvasElement,
    (x, y): (f32, f32),
    (w, h): (f32, f32),
) {
    if let Err(err) = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(
        brush,
        x.into(),
        y.into(),
        w.into(),
        h.into(),
    ) {
        web_sys::console::error_1(&err);
    }
}

struct Material {
    cell: Option<(u8, u8)>,
    image: Rc<Picture>,
    base: CanvasPattern,
    painted: OnceCell<CanvasPattern>,
}

impl Material {
    fn new(image: Rc<Picture>, base: CanvasPattern, cell: Option<(u8, u8)>) -> Self {
        Self {
            image,
            base,
            cell,
            painted: OnceCell::new(),
        }
    }

    fn pattern(&self, ctx: &CanvasRenderingContext2d) -> &CanvasPattern {
        let Some((image, _)) = self.image.get() else {
            return &self.base;
        };
        self.painted.get_or_init(|| match self.paint(ctx, image) {
            Ok(Some(pattern)) => pattern,
            Ok(None) => self.base.clone(),
            Err(error) => {
                web_sys::console::error_1(&error);
                self.base.clone()
            }
        })
    }

    fn paint(
        &self,
        ctx: &CanvasRenderingContext2d,
        image: &HtmlImageElement,
    ) -> Result<Option<CanvasPattern>, wasm_bindgen::JsValue> {
        let Some(doc) = image.owner_document() else {
            return Ok(None);
        };
        let width = SIDE * 4;
        let height = width / 2;
        let Some((canvas, surface)) = surface(&doc, width, height) else {
            return Ok(None);
        };
        let (w, h) = (f64::from(width), f64::from(height));
        surface.set_fill_style_canvas_pattern(&self.base);
        surface.fill_rect(0., 0., w, h);
        surface.set_global_alpha(0.72);
        if let Some(cell) = self.cell {
            Self::paint_cell(image, &surface, cell, (w, h))?;
        } else {
            surface.draw_image_with_html_image_element_and_dw_and_dh(image, 0., 0., w, h)?;
        }
        ctx.create_pattern_with_html_canvas_element(&canvas, "repeat")
    }

    fn paint_cell(
        image: &HtmlImageElement,
        ctx: &CanvasRenderingContext2d,
        (col, row): (u8, u8),
        (w, h): (f64, f64),
    ) -> Result<(), wasm_bindgen::JsValue> {
        let (sw, sh) = (
            f64::from(image.natural_width()) / 2.,
            f64::from(image.natural_height()) / 2.,
        );
        let (sx, sy) = (f64::from(col) * sw + 3., f64::from(row) * sh + 3.);
        for (a, b) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
            ctx.set_transform(a, 0., 0., b, w / 2., h / 2.)?;
            ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                image,
                sx,
                sy,
                sw - 6.,
                sh - 6.,
                0.,
                0.,
                w / 2.,
                h / 2.,
            )?;
        }
        Ok(())
    }
}

fn wash(doc: &Document, colors: [&str; 3]) -> Option<HtmlCanvasElement> {
    let (canvas, ctx) = surface(doc, 128, 128)?;
    let gradient = ctx
        .create_radial_gradient(64., 64., 0., 64., 64., 64.)
        .ok()?;
    for (stop, color) in [0., 0.48, 1.].into_iter().zip(colors) {
        gradient.add_color_stop(stop, color).ok()?;
    }
    ctx.set_fill_style_canvas_gradient(&gradient);
    ctx.fill_rect(0., 0., 128., 128.);
    Some(canvas)
}

pub(in crate::canvas2d) fn surface(
    doc: &Document,
    w: u32,
    h: u32,
) -> Option<(HtmlCanvasElement, CanvasRenderingContext2d)> {
    let canvas: HtmlCanvasElement = doc.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(w);
    canvas.set_height(h);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    Some((canvas, ctx))
}

fn pattern(
    ctx: &CanvasRenderingContext2d,
    doc: &Document,
    pixel: fn(u32, u32) -> [u8; 4],
) -> Option<CanvasPattern> {
    let (canvas, surface) = surface(doc, SIDE, SIDE)?;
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

pub(in crate::canvas2d) fn noise(x: u32, y: u32, step: u32) -> f32 {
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

pub(in crate::canvas2d) fn hash(x: u32, y: u32) -> f32 {
    (crate::terrain::scramble(x, y, 0) >> 24) as f32 / 255.
}
