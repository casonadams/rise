mod ground;
mod orders;

use std::f64::consts::TAU;

use rise_core::sim::{AttritionState, CityStatus};
use rise_core::{EntityId, FactionId, MerchantDeployment, UnitKind, Visibility, World};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::camera::{IsoCamera, MINIMAP_MARGIN, MINIMAP_SIZE};
use crate::mesh::{Mesh, Rgb, Vec3};
use crate::primitives::{MeshKey, MeshLibrary};
use crate::scene::{
    DrawableBuilding, FrameScene, PlacementGhost, RenderOverlay, SelectRect, faction_color,
    faction_rgb, terrain_color,
};

const SUN_DIR: Vec3 = Vec3::new(-0.35, 0.86, 0.48);
const RARE_MARKER: &str = "#7dd3fc";

pub struct Canvas2dRenderer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    meshes: MeshLibrary,
    ground: ground::GroundTextures,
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
        let ground = ground::GroundTextures::new(&ctx, &document)?;
        Some(Self {
            canvas,
            ctx,
            meshes: MeshLibrary::default(),
            ground,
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

    pub fn render(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        overlay: RenderOverlay,
    ) {
        let ctx = &self.ctx;
        ctx.set_fill_style_str("#111613");
        ctx.fill_rect(
            0.0,
            0.0,
            f64::from(cam.viewport_w),
            f64::from(cam.viewport_h),
        );

        self.draw_tiles(world, overlay.viewer, cam);
        self.draw_destinations(world, cam, selected, overlay.viewer);
        let (hw, hh) = cam.tile_half_size();
        ctx.set_fill_style_str("#a18859");
        for (_, (x, y), _) in world.construction_sites(overlay.viewer) {
            let (sx, sy) = cam.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
            trace_diamond(ctx, sx, sy, hw, hh);
            ctx.fill();
        }

        let scene = FrameScene::build(world, overlay.viewer, cam, selected);
        for building in &scene.buildings {
            if building.owner == overlay.viewer && building.selected {
                if let Some(attack) = building.kind.attack_spec() {
                    let radius = attack.range as f32 / rise_core::FIXED_SCALE as f32;
                    let (hw, hh) = cam.tile_half_size();
                    trace_ellipse(
                        ctx,
                        building.sx,
                        building.sy,
                        radius * hw * 2.0_f32.sqrt(),
                        radius * hh * 2.0_f32.sqrt(),
                    );
                    ctx.set_stroke_style_str("rgba(250,204,107,0.45)");
                    ctx.set_line_width(1.5);
                    ctx.stroke();
                }
            }
        }
        self.draw_nodes(&scene, cam);
        self.draw_rare_markers(world, overlay.viewer, cam);
        self.draw_buildings(&scene, cam);
        self.draw_units(world, &scene, cam, overlay.viewer);
        if let Some(ghost) = overlay.placement {
            self.draw_placement_ghost(ghost, cam);
        }
        if let Some(rect) = overlay.select_rect {
            self.draw_select_rect(rect);
        }
        self.draw_minimap(world, overlay.viewer, cam);
    }

    fn draw_tiles(&self, world: &World, viewer: FactionId, cam: &IsoCamera) {
        let ctx = &self.ctx;
        let (ox, oy) = cam.tile_to_screen(0.0, 0.0);
        let zoom = cam.zoom;
        let (hw, hh) = cam.tile_half_size();
        let margin = hw * 2.0;
        ctx.save();
        if ctx
            .set_transform(zoom.into(), 0.0, 0.0, zoom.into(), ox.into(), oy.into())
            .is_err()
        {
            ctx.restore();
            return;
        }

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
                self.draw_single_tile(
                    world,
                    viewer,
                    &TileStamp {
                        x,
                        y,
                        sx: (sx - ox) / zoom,
                        sy: (sy - oy) / zoom,
                        hw: hw / zoom,
                        hh: hh / zoom,
                    },
                );
            }
        }
        ctx.restore();
    }

    fn draw_single_tile(&self, world: &World, viewer: FactionId, tile: &TileStamp) {
        let vis = world.visibility_at(viewer, tile.x, tile.y);
        let ctx = &self.ctx;
        if vis == Visibility::Unexplored {
            return;
        }
        let terrain = world.map.terrain_at(tile.x, tile.y);
        let in_fog = vis == Visibility::Explored;
        trace_diamond(ctx, tile.sx, tile.sy, tile.hw + 0.45, tile.hh + 0.22);
        if in_fog {
            ctx.set_global_alpha(0.48);
        }
        self.ground.apply(ctx, terrain);
        ctx.fill();
        ground::detail(ctx, tile, terrain);
        if in_fog {
            ctx.set_global_alpha(1.0);
        } else if let Some(owner) = world.map.owner_at(tile.x, tile.y) {
            self.draw_border(world, owner, tile);
        }
    }

    fn draw_border(&self, world: &World, owner: FactionId, tile: &TileStamp) {
        let ctx = &self.ctx;
        let TileStamp {
            x,
            y,
            sx,
            sy,
            hw,
            hh,
        } = *tile;
        let mut has_edge = false;
        for (nx, ny, ax, ay, bx, by) in [
            (x + 1, y, hw, 0.0, 0.0, hh),
            (x, y + 1, 0.0, hh, -hw, 0.0),
            (x - 1, y, -hw, 0.0, 0.0, -hh),
            (x, y - 1, 0.0, -hh, hw, 0.0),
        ] {
            if world.map.owner_at(nx, ny) == Some(owner) {
                continue;
            }
            if !has_edge {
                ctx.begin_path();
                has_edge = true;
            }
            ctx.move_to(f64::from(sx + ax), f64::from(sy + ay));
            ctx.line_to(f64::from(sx + bx), f64::from(sy + by));
        }
        if has_edge {
            ctx.set_stroke_style_str(&faction_color(owner));
            ctx.set_line_width(2.0);
            ctx.stroke();
        }
    }

    fn draw_nodes(&self, scene: &FrameScene, cam: &IsoCamera) {
        for node in &scene.nodes {
            if let Some(mesh) = self.meshes.get(MeshKey::Resource(node.kind)) {
                self.draw_mesh(mesh, node.tile_x, node.tile_y, None, cam);
            }
        }
    }

    fn draw_rare_markers(&self, world: &World, viewer: FactionId, cam: &IsoCamera) {
        let ctx = &self.ctx;
        ctx.set_fill_style_str(RARE_MARKER);
        ctx.set_stroke_style_str("#082f49");
        ctx.set_line_width(1.5);
        let (hw, hh) = cam.tile_half_size();
        for site in world.discovered_rares(viewer) {
            let (x, y) = cam.world_to_screen(site.pos);
            trace_diamond(ctx, x, y, hw * 0.35, hh * 0.65);
            ctx.fill();
            ctx.stroke();
        }
    }

    fn draw_buildings(&self, scene: &FrameScene, cam: &IsoCamera) {
        for b in &scene.buildings {
            let footprint = b.kind.spec().footprint as f32 * cam.zoom;
            self.draw_shadow(b.sx, b.sy, 8.5 * footprint);
            if b.selected {
                self.draw_selection_ring(b.sx, b.sy, 7.5 * footprint);
            }
            if let Some(mesh) = self.meshes.get(MeshKey::Building(b.kind)) {
                let tint = faction_rgb(b.owner);
                self.draw_mesh(mesh, b.tile_x, b.tile_y, Some(tint), cam);
            }
            if b.selected || b.hp_ratio < 1.0 {
                draw_hp_bar(
                    &self.ctx,
                    b.sx,
                    b.sy + 15.0 * cam.zoom,
                    11.0 * footprint,
                    b.hp_ratio,
                );
            }
            self.draw_city_status(b, cam);
        }
    }

    fn draw_city_status(&self, building: &DrawableBuilding, cam: &IsoCamera) {
        if !building.is_capital
            && !matches!(
                building.city_status,
                Some(CityStatus::Breached | CityStatus::Occupied { .. })
            )
        {
            return;
        }
        let ctx = &self.ctx;
        let y = building.sy - 32.0 * cam.zoom;
        ctx.set_font(&format!("bold {}px sans-serif", (11.0 * cam.zoom).max(9.0)));
        ctx.set_text_align("center");
        if building.is_capital {
            ctx.set_fill_style_str("#facc15");
            let _ = ctx.fill_text("★", f64::from(building.sx), f64::from(y - 13.0 * cam.zoom));
        }
        match building.city_status {
            Some(CityStatus::Breached) => {
                ctx.set_fill_style_str("#fb923c");
                let _ = ctx.fill_text("BREACHED", f64::from(building.sx), f64::from(y));
            }
            Some(CityStatus::Occupied {
                occupier,
                remaining_ticks,
            }) => {
                let seconds = remaining_ticks.div_ceil(u64::from(rise_core::TICKS_PER_SECOND));
                let label = format!("OCCUPIED {seconds}s");
                ctx.set_fill_style_str("#111827");
                let width = (label.len() as f32 * 6.5 * cam.zoom).max(64.0);
                ctx.fill_rect(
                    f64::from(building.sx - width * 0.5),
                    f64::from(y - 11.0 * cam.zoom),
                    f64::from(width),
                    f64::from(14.0 * cam.zoom),
                );
                ctx.set_fill_style_str(&faction_color(occupier));
                let _ = ctx.fill_text(&label, f64::from(building.sx), f64::from(y));
            }
            _ => {}
        }
    }

    fn draw_units(&self, world: &World, scene: &FrameScene, cam: &IsoCamera, viewer: FactionId) {
        let attrition = world.attrition_field();
        for u in &scene.units {
            self.draw_shadow(u.sx, u.sy, 5.0 * cam.zoom);
            if u.owner == viewer {
                self.draw_attrition_marker(
                    attrition.status(&world.units[&u.id]),
                    (u.sx, u.sy),
                    cam.zoom,
                );
            }
            self.ctx.begin_path();
            let _ = self.ctx.ellipse(
                f64::from(u.sx),
                f64::from(u.sy),
                f64::from(5.0 * cam.zoom),
                f64::from(2.5 * cam.zoom),
                0.0,
                0.0,
                TAU,
            );
            self.ctx.set_fill_style_str(&faction_color(u.owner));
            self.ctx.fill();
            if u.selected {
                self.draw_selection_ring(u.sx, u.sy, 9.0 * cam.zoom);
            }
            let key = if u.kind == UnitKind::Merchant
                && world
                    .merchant_assignment(u.id)
                    .is_some_and(|(_, stage)| stage == MerchantDeployment::Trading)
            {
                MeshKey::TradePost
            } else {
                MeshKey::Unit(u.kind)
            };
            if let Some(mesh) = self.meshes.get(key) {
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

    fn draw_attrition_marker(&self, status: AttritionState, (x, y): (f32, f32), zoom: f32) {
        let color = match status {
            AttritionState::Safe => return,
            AttritionState::Exposed => "#f05a45",
            AttritionState::Supplied => "#73d9bd",
        };
        trace_ellipse(&self.ctx, x, y, 11.0 * zoom, 5.5 * zoom);
        self.ctx.set_stroke_style_str(color);
        self.ctx.set_line_width(3.0 * f64::from(zoom));
        self.ctx.stroke();
    }

    fn draw_placement_ghost(&self, ghost: PlacementGhost, cam: &IsoCamera) {
        let (sx, sy) = cam.tile_to_screen(ghost.tile.0 as f32 + 0.5, ghost.tile.1 as f32 + 0.5);
        let (hw, hh) = cam.tile_half_size();
        let ctx = &self.ctx;
        trace_diamond(ctx, sx, sy, hw * 1.4, hh * 1.4);
        ctx.set_fill_style_str(if ghost.valid {
            "rgba(34,197,94,0.35)"
        } else {
            "rgba(239,68,68,0.4)"
        });
        ctx.fill();
        if let Some(mesh) = self.meshes.get(MeshKey::Building(ghost.kind)) {
            let tint = if ghost.valid {
                Rgb::new(74, 222, 128)
            } else {
                Rgb::new(248, 113, 113)
            };
            self.draw_mesh(
                mesh,
                ghost.tile.0 as f32 + 0.5,
                ghost.tile.1 as f32 + 0.5,
                Some(tint),
                cam,
            );
        }
    }

    fn draw_select_rect(&self, rect: SelectRect) {
        let (x0, y0, x1, y1) = rect.normalized();
        let ctx = &self.ctx;
        ctx.set_fill_style_str("rgba(59,130,246,0.18)");
        ctx.fill_rect(
            f64::from(x0),
            f64::from(y0),
            f64::from(x1 - x0),
            f64::from(y1 - y0),
        );
        ctx.set_stroke_style_str("#60a5fa");
        ctx.set_line_width(1.5);
        ctx.stroke_rect(
            f64::from(x0),
            f64::from(y0),
            f64::from(x1 - x0),
            f64::from(y1 - y0),
        );
    }

    fn draw_minimap(&self, world: &World, viewer: FactionId, cam: &IsoCamera) {
        let ctx = &self.ctx;
        let map_size = f64::from(MINIMAP_SIZE);
        let ox = f64::from(MINIMAP_MARGIN);
        let oy = f64::from(cam.viewport_h) - map_size - ox;
        let cell_w = map_size / f64::from(world.map.width);
        let cell_h = map_size / f64::from(world.map.height);

        ctx.set_fill_style_str("#09111a");
        ctx.fill_rect(ox - 2.0, oy - 2.0, map_size + 4.0, map_size + 4.0);

        for y in 0..world.map.height {
            for x in 0..world.map.width {
                let vis = world.visibility_at(viewer, x, y);
                if vis == Visibility::Unexplored {
                    continue;
                }
                let color = world
                    .map
                    .owner_at(x, y)
                    .map(faction_color)
                    .unwrap_or_else(|| terrain_color(world.map.terrain_at(x, y)).to_owned());
                ctx.set_fill_style_str(&color);
                ctx.fill_rect(
                    ox + f64::from(x) * cell_w,
                    oy + f64::from(y) * cell_h,
                    cell_w.ceil(),
                    cell_h.ceil(),
                );
            }
        }
        ctx.set_fill_style_str(RARE_MARKER);
        for site in world.discovered_rares(viewer) {
            let (x, y) = site.pos.to_tile();
            ctx.fill_rect(
                ox + f64::from(x) * cell_w,
                oy + f64::from(y) * cell_h,
                4.0,
                4.0,
            );
        }

        let cx = ox + f64::from(cam.center_x) * cell_w;
        let cy = oy + f64::from(cam.center_y) * cell_h;
        ctx.set_stroke_style_str("#ffffff");
        ctx.set_line_width(1.2);
        ctx.stroke_rect(cx - 10.0, cy - 8.0, 20.0, 16.0);
        ctx.set_stroke_style_str("#475569");
        ctx.stroke_rect(ox - 2.0, oy - 2.0, map_size + 4.0, map_size + 4.0);
    }

    fn draw_shadow(&self, sx: f32, sy: f32, radius: f32) {
        let ctx = &self.ctx;
        trace_ellipse(
            ctx,
            sx + radius * 0.18,
            sy + radius * 0.12,
            radius,
            radius * 0.45,
        );
        ctx.set_fill_style_str("rgba(13, 25, 23, 0.36)");
        ctx.fill();
    }

    fn draw_selection_ring(&self, sx: f32, sy: f32, radius: f32) {
        let ctx = &self.ctx;
        trace_ellipse(ctx, sx, sy, radius, radius * 0.5);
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

struct TileStamp {
    x: i32,
    y: i32,
    sx: f32,
    sy: f32,
    hw: f32,
    hh: f32,
}

fn trace_diamond(ctx: &CanvasRenderingContext2d, sx: f32, sy: f32, hw: f32, hh: f32) {
    ctx.begin_path();
    ctx.move_to(f64::from(sx), f64::from(sy - hh));
    ctx.line_to(f64::from(sx + hw), f64::from(sy));
    ctx.line_to(f64::from(sx), f64::from(sy + hh));
    ctx.line_to(f64::from(sx - hw), f64::from(sy));
    ctx.close_path();
}

fn trace_ellipse(ctx: &CanvasRenderingContext2d, sx: f32, sy: f32, rx: f32, ry: f32) {
    ctx.begin_path();
    let _ = ctx.ellipse(
        f64::from(sx),
        f64::from(sy),
        f64::from(rx),
        f64::from(ry),
        0.0,
        0.0,
        TAU,
    );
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
