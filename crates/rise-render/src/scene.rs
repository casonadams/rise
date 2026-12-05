use rise_core::{
    BuildingKind, EntityId, FIXED_SCALE, FactionId, ResourceKind, Terrain, UnitKind, World,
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
        Terrain::Grass => "#4f7a3d",
        Terrain::Forest => "#2f5d32",
        Terrain::Hill => "#7c745c",
        Terrain::Water => "#255d87",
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
    pub fn build(world: &World, cam: &IsoCamera, selected: &[EntityId]) -> Self {
        let scale = FIXED_SCALE as f32;
        let mut nodes: Vec<DrawableNode> = world
            .nodes
            .values()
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

        let mut buildings: Vec<DrawableBuilding> = world
            .buildings
            .values()
            .map(|b| {
                let center = b.center();
                let (sx, sy) = cam.world_to_screen(center);
                DrawableBuilding {
                    id: b.id,
                    kind: b.kind,
                    owner: b.owner,
                    tile_x: center.x as f32 / scale,
                    tile_y: center.y as f32 / scale,
                    sx,
                    sy,
                    hp_ratio: (b.hp as f32 / b.kind.spec().max_hp as f32).clamp(0.0, 1.0),
                    selected: selected.contains(&b.id),
                }
            })
            .collect();
        buildings.sort_by(|a, b| a.sy.total_cmp(&b.sy));

        let mut units: Vec<DrawableUnit> = world
            .units
            .values()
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

        Self {
            nodes,
            buildings,
            units,
        }
    }
}
