use std::f64::consts::TAU;

use rise_core::{BuildingKind, EntityId, World};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::camera::IsoCamera;
use crate::mesh::{Mesh, Rgb, Vec3};
use crate::primitives::{MeshKey, MeshLibrary};
use crate::scene::{FrameScene, faction_color, faction_rgb, terrain_color};

const SUN_DIR: Vec3 = Vec3::new(0.45, 0.85, 0.25);

pub struct Canvas2dRenderer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    meshes: MeshLibrary,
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
        Some(Self {
            canvas,
            ctx,
            meshes: MeshLibrary::default(),
        })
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
        ctx.set_fill_style_str("#142433");
        ctx.fill_rect(
            0.0,
            0.0,
            f64::from(cam.viewport_w),
            f64::from(cam.viewport_h),
        );

        self.draw_tiles(world, cam);

        let scene = FrameScene::build(world, cam, selected);
        self.draw_nodes(&scene, cam);
        self.draw_buildings(&scene, cam);
        self.draw_units(&scene, cam);
    }

    fn draw_tiles(&self, world: &World, cam: &IsoCamera) {
        let ctx = &self.ctx;
        let (hw, hh) = cam.tile_half_size();
        let margin = hw * 2.0;

        for y in 0..world.map.height {
            for x in 0..world.map.width {
                let (sx, sy) = cam.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
                if sx < -margin
                    || sx > cam.viewport_w + margin
                    || sy < -margin
                    || sy > cam.viewport_h + margin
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

                if let Some(owner) = world.map.owner_at(x, y)
                    && is_border_edge(world, x, y, owner)
                {
                    ctx.set_stroke_style_str(&faction_color(owner));
                    ctx.set_line_width(f64::from((2.0 * cam.zoom).max(1.0)));
                    ctx.stroke();
                }
            }
        }
    }

    fn draw_nodes(&self, scene: &FrameScene, cam: &IsoCamera) {
        for node in &scene.nodes {
            if let Some(mesh) = self.meshes.get(MeshKey::Resource(node.kind)) {
                self.draw_mesh(mesh, node.tile_x, node.tile_y, None, cam);
            }
        }
    }

    fn draw_buildings(&self, scene: &FrameScene, cam: &IsoCamera) {
        for b in &scene.buildings {
            if b.selected {
                let r = if b.kind == BuildingKind::City {
                    22.0
                } else {
                    15.0
                } * cam.zoom;
                self.draw_selection_ring(b.sx, b.sy, r);
            }
            if let Some(mesh) = self.meshes.get(MeshKey::Building(b.kind)) {
                let tint = faction_rgb(b.owner);
                self.draw_mesh(mesh, b.tile_x, b.tile_y, Some(tint), cam);
            }
            let bar_w = if b.kind == BuildingKind::City {
                32.0
            } else {
                22.0
            } * cam.zoom;
            draw_hp_bar(&self.ctx, b.sx, b.sy - 32.0 * cam.zoom, bar_w, b.hp_ratio);
        }
    }

    fn draw_units(&self, scene: &FrameScene, cam: &IsoCamera) {
        for u in &scene.units {
            if u.selected {
                self.draw_selection_ring(u.sx, u.sy, 9.0 * cam.zoom);
            }
            if let Some(mesh) = self.meshes.get(MeshKey::Unit(u.kind)) {
                let tint = faction_rgb(u.owner);
                self.draw_mesh(mesh, u.tile_x, u.tile_y, Some(tint), cam);
            }
            if u.hp_ratio < 0.99 {
                draw_hp_bar(
                    &self.ctx,
                    u.sx,
                    u.sy - 20.0 * cam.zoom,
                    16.0 * cam.zoom,
                    u.hp_ratio,
                );
            }
        }
    }

    fn draw_selection_ring(&self, sx: f32, sy: f32, radius: f32) {
        let ctx = &self.ctx;
        ctx.begin_path();
        let _ = ctx.ellipse(
            f64::from(sx),
            f64::from(sy),
            f64::from(radius),
            f64::from(radius * 0.5),
            0.0,
            0.0,
            TAU,
        );
        ctx.set_stroke_style_str("#ffffff");
        ctx.set_line_width(1.8);
        ctx.stroke();
    }

    fn draw_mesh(
        &self,
        mesh: &Mesh,
        tile_x: f32,
        tile_y: f32,
        team_tint: Option<Rgb>,
        cam: &IsoCamera,
    ) {
        let mut tris: Vec<(f32, [(f32, f32); 3], Rgb)> = mesh
            .triangles
            .iter()
            .map(|tri| {
                let p0 = cam.project_3d(
                    tile_x,
                    tile_y,
                    tri.verts[0].x,
                    tri.verts[0].y,
                    tri.verts[0].z,
                );
                let p1 = cam.project_3d(
                    tile_x,
                    tile_y,
                    tri.verts[1].x,
                    tri.verts[1].y,
                    tri.verts[1].z,
                );
                let p2 = cam.project_3d(
                    tile_x,
                    tile_y,
                    tri.verts[2].x,
                    tri.verts[2].y,
                    tri.verts[2].z,
                );
                let depth = (tri.verts[0].x + tri.verts[1].x + tri.verts[2].x)
                    + (tri.verts[0].z + tri.verts[1].z + tri.verts[2].z)
                    + (tri.verts[0].y + tri.verts[1].y + tri.verts[2].y) * 0.5;
                let base = tri.paint.resolve(team_tint);
                (depth, [p0, p1, p2], base.shaded(tri.normal, SUN_DIR))
            })
            .collect();
        tris.sort_by(|a, b| a.0.total_cmp(&b.0));

        let ctx = &self.ctx;
        for (_, pts, color) in tris {
            ctx.begin_path();
            ctx.move_to(f64::from(pts[0].0), f64::from(pts[0].1));
            ctx.line_to(f64::from(pts[1].0), f64::from(pts[1].1));
            ctx.line_to(f64::from(pts[2].0), f64::from(pts[2].1));
            ctx.close_path();
            ctx.set_fill_style_str(&color.to_css());
            ctx.fill();
        }
    }
}

fn is_border_edge(world: &World, x: i32, y: i32, owner: rise_core::FactionId) -> bool {
    [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
        .into_iter()
        .any(|(nx, ny)| world.map.owner_at(nx, ny) != Some(owner))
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
