use rise_core::FactionId;
use std::{
    cell::RefCell,
    collections::{BTreeMap, btree_map::Entry},
};
use wasm_bindgen::{Clamped, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

use crate::art::{Sheet, Sprite};

use super::picture::Picture;

pub(super) struct Atlas {
    sheets: BTreeMap<Sheet, Picture>,
    paint: RefCell<BTreeMap<(Sprite, FactionId), HtmlCanvasElement>>,
}

impl Atlas {
    pub(super) fn new() -> Option<Self> {
        let mut sheets = BTreeMap::new();
        for sheet in Sheet::ALL {
            sheets.insert(sheet, Picture::new(sheet.path())?);
        }
        Some(Self {
            sheets,
            paint: RefCell::default(),
        })
    }

    pub(super) fn prepare(&self, sprites: impl Iterator<Item = Sprite>) -> bool {
        let mut ready = true;
        for sprite in sprites {
            ready &= self.ready(sprite);
        }
        ready
    }

    pub(super) fn ready(&self, sprite: Sprite) -> bool {
        self.sheets[&sprite.sheet].get().is_some()
    }

    pub(super) fn draw_actor(
        &self,
        ctx: &CanvasRenderingContext2d,
        sprite: Sprite,
        team: FactionId,
        point: (f32, f32),
        size: f32,
    ) -> bool {
        if sprite.sheet != Sheet::Landscape {
            match self.painted(sprite, team) {
                Ok(Some(canvas)) => {
                    let x = point.0 - size * 0.5;
                    let y = point.1 - size * Sprite::UNIT_ANCHOR;
                    match ctx.draw_image_with_html_canvas_element_and_dw_and_dh(
                        &canvas,
                        x.into(),
                        y.into(),
                        size.into(),
                        size.into(),
                    ) {
                        Ok(()) => return true,
                        Err(error) => web_sys::console::error_1(&error),
                    }
                }
                Ok(None) => return false,
                Err(error) => web_sys::console::error_1(&error),
            }
        }
        self.draw(ctx, sprite, point, (size, size), Sprite::UNIT_ANCHOR)
    }

    fn painted(
        &self,
        sprite: Sprite,
        team: FactionId,
    ) -> Result<Option<HtmlCanvasElement>, JsValue> {
        let resolution: u32 = if sprite.sheet == Sheet::Naval {
            224
        } else {
            128
        };
        let mut paint = self.paint.borrow_mut();
        let slot = match paint.entry((sprite, team)) {
            Entry::Occupied(entry) => return Ok(Some(entry.get().clone())),
            Entry::Vacant(entry) => entry,
        };
        let Some((image, _)) = self.sheets[&sprite.sheet].get() else {
            return Ok(None);
        };
        let doc = image.owner_document().ok_or("Atlas document unavailable")?;
        let (surface, brush) = super::ground::surface(&doc, resolution, resolution)
            .ok_or("Unit canvas unavailable")?;
        let side = resolution as f32;
        if !self.draw(&brush, sprite, (side * 0.5, 0.), (side, side), 0.) {
            return Ok(None);
        }
        let mut pixels = brush
            .get_image_data(0., 0., resolution.into(), resolution.into())?
            .data()
            .0;
        sprite.apply_team_color(&mut pixels, crate::faction_rgb(team));
        let painted = ImageData::new_with_u8_clamped_array(Clamped(&pixels), resolution)?;
        brush.put_image_data(&painted, 0., 0.)?;
        Ok(Some(slot.insert(surface).clone()))
    }

    pub(super) fn draw(
        &self,
        ctx: &CanvasRenderingContext2d,
        sprite: Sprite,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
        anchor: f32,
    ) -> bool {
        let Some((image, pixels)) = self.sheets[&sprite.sheet].get() else {
            return false;
        };
        let size = f64::from(pixels) / 4.;
        let left = f64::from(sprite.cell % 4) * size;
        let top = f64::from(sprite.cell / 4) * size;
        let crop = if sprite.sheet == Sheet::Late && sprite.cell == 8 {
            0.91
        } else {
            1.
        };
        let result = ctx
            .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                image,
                left + 2.0,
                top + 2.0,
                size - 4.0,
                (size - 4.0) * crop,
                (x - width * 0.5).into(),
                (y - height * anchor).into(),
                width.into(),
                f64::from(height) * crop,
            );
        if let Err(error) = result {
            web_sys::console::error_1(&error);
            return false;
        }
        true
    }
}
