use rise_core::sim::CityStatus;
use rise_core::{
    BuildingKind, EntityId, FIXED_SCALE, FactionId, ResourceKind, Terrain, UnitKind, Visibility,
    World,
};

use crate::camera::IsoCamera;
use crate::mesh::Rgb;

pub const FACTION_RGB: [Rgb; 8] = [
    Rgb::new(59, 130, 246),
    Rgb::new(239, 68, 68),
    Rgb::new(34, 197, 94),
    Rgb::new(234, 179, 8),
    Rgb::new(168, 85, 247),
    Rgb::new(6, 182, 212),
    Rgb::new(249, 115, 22),
    Rgb::new(236, 72, 153),
];

pub fn faction_rgb(id: FactionId) -> Rgb {
    FACTION_RGB[usize::from(id.0) % FACTION_RGB.len()]
}

pub fn faction_color(id: FactionId) -> String {
    faction_rgb(id).to_css()
}

pub fn terrain_color(terrain: Terrain) -> &'static str {
    match terrain {
        Terrain::Grass => "#688b4d",
        Terrain::Forest => "#426f43",
        Terrain::Hill => "#92866a",
        Terrain::Water => "#34769a",
    }
}

pub fn resource_color(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Food => "#e4c24f",
        ResourceKind::Timber => "#214726",
        ResourceKind::Metal => "#9aa4b2",
        ResourceKind::Wealth => "#f59e0b",
        ResourceKind::Knowledge => "#60a5fa",
        ResourceKind::Oil => "#1f2937",
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SelectRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl SelectRect {
    pub fn normalized(self) -> (f32, f32, f32, f32) {
        (
            self.x0.min(self.x1),
            self.y0.min(self.y1),
            self.x0.max(self.x1),
            self.y0.max(self.y1),
        )
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        let (min_x, min_y, max_x, max_y) = self.normalized();
        x >= min_x && x <= max_x && y >= min_y && y <= max_y
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlacementGhost {
    pub kind: BuildingKind,
    pub tile: (i32, i32),
    pub valid: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct RenderOverlay {
    pub viewer: FactionId,
    pub select_rect: Option<SelectRect>,
    pub placement: Option<PlacementGhost>,
}

pub struct DrawableBuilding {
    pub id: EntityId,
    pub kind: BuildingKind,
    pub owner: FactionId,
    pub tile_x: f32,
    pub tile_y: f32,
    pub sx: f32,
    pub sy: f32,
    pub hp_ratio: f32,
    pub selected: bool,
    pub city_status: Option<CityStatus>,
    pub is_capital: bool,
}

pub struct DrawableUnit {
    pub id: EntityId,
    pub kind: UnitKind,
    pub owner: FactionId,
    pub tile_x: f32,
    pub tile_y: f32,
    pub sx: f32,
    pub sy: f32,
    pub hp_ratio: f32,
    pub selected: bool,
}

pub struct DrawableNode {
    pub kind: ResourceKind,
    pub tile_x: f32,
    pub tile_y: f32,
    pub sx: f32,
    pub sy: f32,
}

pub struct FrameScene {
    pub nodes: Vec<DrawableNode>,
    pub buildings: Vec<DrawableBuilding>,
    pub units: Vec<DrawableUnit>,
}

impl FrameScene {
    pub fn build(world: &World, viewer: FactionId, cam: &IsoCamera, selected: &[EntityId]) -> Self {
        Self {
            nodes: collect_nodes(world, viewer, cam),
            buildings: collect_buildings(world, viewer, cam, selected),
            units: collect_units(world, viewer, cam, selected),
        }
    }
}

fn collect_nodes(world: &World, viewer: FactionId, cam: &IsoCamera) -> Vec<DrawableNode> {
    let scale = FIXED_SCALE as f32;
    let mut nodes: Vec<DrawableNode> = world
        .nodes
        .values()
        .filter(|n| {
            let (tx, ty) = n.pos.to_tile();
            world.visibility_at(viewer, tx, ty) != Visibility::Unexplored
        })
        .map(|n| {
            let (sx, sy) = cam.world_to_screen(n.pos);
            DrawableNode {
                kind: n.kind,
                tile_x: n.pos.x as f32 / scale,
                tile_y: n.pos.y as f32 / scale,
                sx,
                sy,
            }
        })
        .collect();
    nodes.sort_by(|a, b| a.sy.total_cmp(&b.sy));
    nodes
}

fn collect_buildings(
    world: &World,
    viewer: FactionId,
    cam: &IsoCamera,
    selected: &[EntityId],
) -> Vec<DrawableBuilding> {
    let scale = FIXED_SCALE as f32;
    let mut buildings: Vec<DrawableBuilding> = world
        .buildings
        .values()
        .filter_map(|b| {
            let visibility = world.visibility_at(viewer, b.tile.0, b.tile.1);
            let city_status = world.visible_city_status(viewer, b.id);
            if b.owner != viewer && city_status.is_none() && visibility == Visibility::Unexplored {
                return None;
            }
            let hp_ratio = if b.kind == BuildingKind::City && city_status.is_none() {
                1.0
            } else {
                (b.hp as f32 / b.kind.spec().max_hp as f32).clamp(0.0, 1.0)
            };
            let center = b.center();
            let (sx, sy) = cam.world_to_screen(center);
            Some(DrawableBuilding {
                id: b.id,
                kind: b.kind,
                owner: b.owner,
                tile_x: center.x as f32 / scale,
                tile_y: center.y as f32 / scale,
                sx,
                sy,
                hp_ratio,
                selected: selected.contains(&b.id),
                city_status,
                is_capital: world.is_capital(b.id),
            })
        })
        .collect();
    buildings.sort_by(|a, b| a.sy.total_cmp(&b.sy));
    buildings
}

fn collect_units(
    world: &World,
    viewer: FactionId,
    cam: &IsoCamera,
    selected: &[EntityId],
) -> Vec<DrawableUnit> {
    let scale = FIXED_SCALE as f32;
    let mut units: Vec<DrawableUnit> = world
        .units
        .values()
        .filter(|u| {
            let (tx, ty) = u.pos.to_tile();
            u.owner == viewer || world.visibility_at(viewer, tx, ty) == Visibility::Visible
        })
        .map(|u| {
            let (sx, sy) = cam.world_to_screen(u.pos);
            DrawableUnit {
                id: u.id,
                kind: u.kind,
                owner: u.owner,
                tile_x: u.pos.x as f32 / scale,
                tile_y: u.pos.y as f32 / scale,
                sx,
                sy,
                hp_ratio: (u.hp as f32 / u.kind.spec().max_hp as f32).clamp(0.0, 1.0),
                selected: selected.contains(&u.id),
            }
        })
        .collect();
    units.sort_by(|a, b| a.sy.total_cmp(&b.sy));
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enemy_units_outside_vision_are_hidden_in_frame_scene() {
        let world = World::new_skirmish(12, &["Rome", "Egypt"]);
        let cam = IsoCamera::new(1280.0, 720.0);
        let scene = FrameScene::build(&world, FactionId(0), &cam, &[]);
        assert!(scene.units.iter().all(|u| u.owner == FactionId(0)));
        assert!(scene.buildings.iter().all(|b| b.owner == FactionId(0)));
    }
}
