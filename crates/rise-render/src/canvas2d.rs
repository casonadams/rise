use std::f64::consts::TAU;

use rise_core::{BuildingKind, EntityId, World};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::camera::IsoCamera;
use crate::scene::{FrameScene, faction_color, resource_color, terrain_color};

pub struct Canvas2dRenderer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
}

impl Canvas2dRenderer {
    pub fn attach(canvas_id: &str) -> Option<Self> {
        let document = web_sys::window()?.document()?;
        let canvas = document
            .get_element_by_id(canvas_id)?
            .dyn_into::<HtmlCanvasElement>()
            .ok()?;
        let ctx = canvas
            .get_context("2d")
            .ok()??
            .dyn_into::<CanvasRenderingContext2d>()
            .ok()?;
        Some(Self { canvas, ctx })
    }

    pub fn sync_size(&self, cam: &mut IsoCamera) {
        let rect = self.canvas.get_bounding_client_rect();
        let w = rect.width().max(1.0) as u32;
        let h = rect.height().max(1.0) as u32;
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        cam.viewport_w = w as f32;
        cam.viewport_h = h as f32;
    }

    pub fn render(&self, world: &World, cam: &IsoCamera, selected: &[EntityId]) {
        let ctx = &self.ctx;
        let w = f64::from(cam.viewport_w);
        let h = f64::from(cam.viewport_h);

        ctx.set_fill_style_str("#142433");
        ctx.fill_rect(0.0, 0.0, w, h);

        self.draw_tiles(world, cam);

        let scene = FrameScene::build(world, cam, selected);
        self.draw_nodes(&scene, cam.zoom);
        self.draw_buildings(&scene, cam.zoom);
        self.draw_units(&scene, cam.zoom);
    }

    fn draw_tiles(&self, world: &World, cam: &IsoCamera) {
        let ctx = &self.ctx;
        let (hw, hh) = cam.tile_half_size();
        let margin = f64::from(hw * 2.0);

        for y in 0..world.map.height {
            for x in 0..world.map.width {
                let (sx, sy) = cam.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
                if sx < -margin as f32
                    || sx > cam.viewport_w + margin as f32
                    || sy < -margin as f32
                    || sy > cam.viewport_h + margin as f32
                {
                    continue;
                }
                let terrain = world.map.terrain_at(x, y);
                ctx.begin_path();
                ctx.move_to(f64::from(sx), f64::from(sy - hh));
                ctx.line_to(f64::from(sx + hw), f64::from(sy));
                ctx.line_to(f64::from(sx), f64::from(sy + hh));
                ctx.line_to(f64::from(sx - hw), f64::from(sy));
                ctx.close_path();
                ctx.set_fill_style_str(terrain_color(terrain));
                ctx.fill();

                if let Some(owner) = world.map.owner_at(x, y) {
                    let is_edge = [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
                        .into_iter()
                        .any(|(nx, ny)| world.map.owner_at(nx, ny) != Some(owner));
                    if is_edge {
                        ctx.set_stroke_style_str(faction_color(owner));
                        ctx.set_line_width(f64::from((2.0 * cam.zoom).max(1.0)));
                        ctx.stroke();
                    }
                }
            }
        }
    }

    fn draw_nodes(&self, scene: &FrameScene, zoom: f32) {
        let ctx = &self.ctx;
        let r = f64::from(6.0 * zoom);
        for node in &scene.nodes {
            ctx.begin_path();
            let _ = ctx.arc(f64::from(node.sx), f64::from(node.sy), r, 0.0, TAU);
            ctx.set_fill_style_str(resource_color(node.kind));
            ctx.fill();
        }
    }

    fn draw_buildings(&self, scene: &FrameScene, zoom: f32) {
        let ctx = &self.ctx;
        for b in &scene.buildings {
            let size = match b.kind {
                BuildingKind::City => 24.0 * zoom,
                _ => 15.0 * zoom,
            };
            let x = f64::from(b.sx - size * 0.5);
            let y = f64::from(b.sy - size * 0.8);
            ctx.set_fill_style_str(faction_color(b.owner));
            ctx.fill_rect(x, y, f64::from(size), f64::from(size * 0.9));
            ctx.set_stroke_style_str(if b.selected { "#ffffff" } else { "#111827" });
            ctx.set_line_width(if b.selected { 2.5 } else { 1.2 });
            ctx.stroke_rect(x, y, f64::from(size), f64::from(size * 0.9));
            draw_hp_bar(ctx, b.sx, b.sy - size, size, b.hp_ratio);
        }
    }

    fn draw_units(&self, scene: &FrameScene, zoom: f32) {
        let ctx = &self.ctx;
        let r = f64::from(6.5 * zoom);
        for u in &scene.units {
            if u.selected {
                ctx.begin_path();
                let _ = ctx.arc(f64::from(u.sx), f64::from(u.sy), r + 3.0, 0.0, TAU);
                ctx.set_stroke_style_str("#ffffff");
                ctx.set_line_width(1.8);
                ctx.stroke();
            }
            ctx.begin_path();
            let _ = ctx.arc(f64::from(u.sx), f64::from(u.sy), r, 0.0, TAU);
            ctx.set_fill_style_str(faction_color(u.owner));
            ctx.fill();
            ctx.set_stroke_style_str("#0f172a");
            ctx.set_line_width(1.2);
            ctx.stroke();
            if u.hp_ratio < 0.99 {
                draw_hp_bar(ctx, u.sx, u.sy - 11.0 * zoom, 16.0 * zoom, u.hp_ratio);
            }
        }
    }
}

fn draw_hp_bar(ctx: &CanvasRenderingContext2d, cx: f32, y: f32, width: f32, ratio: f32) {
    let x = f64::from(cx - width * 0.5);
    let y = f64::from(y);
    let w = f64::from(width);
    ctx.set_fill_style_str("#111827");
    ctx.fill_rect(x, y, w, 3.5);
    ctx.set_fill_style_str(if ratio > 0.5 { "#22c55e" } else { "#ef4444" });
    ctx.fill_rect(x, y, w * f64::from(ratio), 3.5);
}
