use rise_core::{BuildingKind, EntityId, FactionId, ResourceKind, Terrain, UnitKind, World};

use crate::camera::IsoCamera;

pub const FACTION_COLORS: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#06b6d4", "#f97316", "#ec4899",
];

pub fn faction_color(id: FactionId) -> &'static str {
    FACTION_COLORS[usize::from(id.0) % FACTION_COLORS.len()]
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
    pub sx: f32,
    pub sy: f32,
    pub hp_ratio: f32,
    pub selected: bool,
}

pub struct DrawableUnit {
    pub id: EntityId,
    pub kind: UnitKind,
    pub owner: FactionId,
    pub sx: f32,
    pub sy: f32,
    pub hp_ratio: f32,
    pub selected: bool,
}

pub struct DrawableNode {
    pub kind: ResourceKind,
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
        let mut nodes: Vec<DrawableNode> = world
            .nodes
            .values()
            .map(|n| {
                let (sx, sy) = cam.world_to_screen(n.pos);
                DrawableNode {
                    kind: n.kind,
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
                let (sx, sy) = cam.world_to_screen(b.center());
                DrawableBuilding {
                    id: b.id,
                    kind: b.kind,
                    owner: b.owner,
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
