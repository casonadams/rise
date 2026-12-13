use super::{Canvas2dRenderer, IsoCamera, ground, shore::Shore};
use crate::terrain::TerrainFrame;
use rise_core::{FactionId, World};
use std::cell::RefCell;
use wasm_bindgen::JsValue;
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Finish {
    Loading,
    Textured,
}

pub(super) struct Backdrop {
    canvas: HtmlCanvasElement,
    brush: CanvasRenderingContext2d,
    last: RefCell<Option<TerrainFrame>>,
}

impl Backdrop {
    pub(super) fn new(doc: &Document) -> Option<Self> {
        let (canvas, brush) = ground::surface(doc, 1, 1)?;
        Some(Self {
            canvas,
            brush,
            last: RefCell::default(),
        })
    }

    fn restore(&self, ctx: &CanvasRenderingContext2d, frame: &TerrainFrame) -> bool {
        if self.last.borrow().as_ref() != Some(frame) {
            return false;
        }
        ctx.save();
        let result = ctx
            .set_transform(1., 0., 0., 1., 0., 0.)
            .and_then(|()| ctx.draw_image_with_html_canvas_element(&self.canvas, 0., 0.));
        ctx.restore();
        match result {
            Ok(()) => true,
            Err(error) => {
                web_sys::console::error_1(&error);
                false
            }
        }
    }

    fn store(&self, screen: &HtmlCanvasElement, frame: TerrainFrame) -> Result<(), JsValue> {
        *self.last.borrow_mut() = None;
        if self.canvas.width() != screen.width() || self.canvas.height() != screen.height() {
            self.canvas.set_width(screen.width());
            self.canvas.set_height(screen.height());
        }
        self.brush
            .draw_image_with_html_canvas_element(screen, 0., 0.)?;
        *self.last.borrow_mut() = Some(frame);
        Ok(())
    }
}

impl Canvas2dRenderer {
    pub(super) fn background(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        time: super::AnimationTime,
    ) {
        let resolution = (self.canvas.width(), self.canvas.height());
        let frame = TerrainFrame::capture(world, viewer, *cam, resolution);
        if !self.backdrop.restore(&self.ctx, &frame) {
            let props = frame.scenery();
            let lots = frame.neighborhoods();
            let backgrounds = props
                .iter()
                .map(|p| p.sprite)
                .chain(lots.iter().map(|p| p.sprite));
            let finish = if self.atlas.prepare(backgrounds) {
                Finish::Textured
            } else {
                Finish::Loading
            };
            self.draw_tiles(world, viewer, cam, finish);
            self.draw_roads(&frame.roads, cam);
            self.draw_landscape(&props);
            self.draw_settlements(&lots, cam);
            if finish == Finish::Textured
                && self.ground.ready(world.settings().landscape)
                && let Err(error) = self.backdrop.store(&self.canvas, frame)
            {
                web_sys::console::error_1(&error);
            }
        }
        if let Some(frame) = self.backdrop.last.borrow().as_ref() {
            self.road_traffic(&frame.roads, cam, time);
        }
        let (ox, oy) = cam.tile_to_screen(0., 0.);
        let z = cam.zoom;
        let (hw, hh) = cam.tile_half_size();
        self.ctx.save();
        match self
            .ctx
            .transform(z.into(), 0., 0., z.into(), ox.into(), oy.into())
        {
            Ok(()) => Shore::glints(&self.ctx, world, viewer, (hw / z, hh / z), time),
            Err(error) => web_sys::console::error_1(&error),
        }
        self.ctx.restore();
    }
}
