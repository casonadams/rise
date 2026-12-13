use rise_core::sim::CityStatus;
use rise_core::{
    BuildingKind, EntityId, FIXED_SCALE, FactionId, ResourceKind, Terrain, UnitKind, Visibility,
    World,
};

use crate::camera::IsoCamera;
use crate::mesh::Rgb;

pub const FACTION_RGB: [Rgb; 8] = [
    Rgb::new(45, 132, 218),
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

pub const fn terrain_rgb(terrain: Terrain) -> Rgb {
    match terrain {
        Terrain::Grass => Rgb::new(193, 183, 118),
        Terrain::Forest => Rgb::new(111, 148, 89),
        Terrain::Hill => Rgb::new(185, 150, 95),
        Terrain::Water => Rgb::new(33, 94, 110),
        Terrain::Bridge => Rgb::new(250, 197, 110),
    }
}

pub fn terrain_color(terrain: Terrain) -> String {
    terrain_rgb(terrain).to_css()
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
    pub sprite: crate::art::Sprite,
    pub tile: (i32, i32),
    pub valid: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Placement {
    Choosing(BuildingKind),
    Preview(PlacementGhost),
}

impl Placement {
    pub const fn kind(self) -> BuildingKind {
        match self {
            Self::Choosing(kind) => kind,
            Self::Preview(ghost) => ghost.kind,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RenderOverlay {
    pub viewer: FactionId,
    pub labels: crate::sites::SiteLabels,
    pub select_rect: Option<SelectRect>,
    pub march: Option<rise_core::sim::March>,
    pub flight: Option<FlightPreview>,
    pub placement: Option<Placement>,
}

#[derive(Clone, Copy, Debug)]
pub struct FlightPreview {
    pub airfield: EntityId,
    pub service: rise_core::sim::AirService,
    pub target: Option<(i32, i32)>,
}

pub struct DrawableBuilding {
    pub id: EntityId,
    pub center: rise_core::Vec2,
    pub kind: BuildingKind,
    pub owner: FactionId,
    pub tile_x: f32,
    pub tile_y: f32,
    pub sx: f32,
    pub sy: f32,
    pub hp_ratio: Option<f32>,
    pub selected: bool,
    pub city_status: Option<CityStatus>,
    pub is_capital: bool,
    pub city_name: Option<rise_core::sim::CityName>,
    pub sprite: crate::art::Sprite,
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
    pub sprite: crate::art::Sprite,
}

pub struct DrawableNode {
    pub kind: ResourceKind,
    pub remaining: Option<i32>,
    pub tile_x: f32,
    pub tile_y: f32,
    pub sx: f32,
    pub sy: f32,
}

pub enum Layer<'scene> {
    Building(&'scene DrawableBuilding),
    Unit(&'scene DrawableUnit),
    Obscured(&'scene DrawableUnit),
}

impl DrawableBuilding {
    fn covers(&self, unit: &DrawableUnit, zoom: f32) -> bool {
        let dx = (unit.sx - self.sx) / zoom;
        let dy = (unit.sy - self.sy) / zoom;
        let middle = dy - unit.sprite.actor_size(unit.kind) * 0.32;
        crate::art::Sprite::covers(self.kind, dx, middle)
    }
}

pub struct FrameScene {
    pub survey: Option<rise_core::sim::FrontierSurvey>,
    pub airspace: crate::aviation::Airspace,
    pub nodes: Vec<DrawableNode>,
    pub buildings: Vec<DrawableBuilding>,
    pub units: Vec<DrawableUnit>,
}

impl FrameScene {
    pub fn preview(mut self, world: &World, overlay: RenderOverlay) -> Self {
        self.survey = match overlay.placement {
            Some(Placement::Preview(site)) => {
                world.frontier_survey(overlay.viewer, site.kind, site.tile)
            }
            None | Some(Placement::Choosing(_)) => None,
        };
        self
    }

    pub fn layers(&self, cam: &IsoCamera) -> Vec<Layer<'_>> {
        let mut layers = Vec::with_capacity(self.units.len() + self.buildings.len());
        let mut hidden = Vec::new();
        let visible = |b: &&DrawableBuilding| cam.contains(b.sx, b.sy, 100. * cam.zoom);
        let mut front = self.buildings.as_slice();
        for unit in &self.units {
            if !cam.contains(unit.sx, unit.sy, 50. * cam.zoom) {
                continue;
            }
            let split = front.partition_point(|b| b.sy <= unit.sy);
            let (behind, ahead) = front.split_at(split);
            layers.extend(behind.iter().filter(visible).map(Layer::Building));
            front = ahead;
            layers.push(Layer::Unit(unit));
            if front
                .iter()
                .take_while(|b| b.sy - unit.sy < 100. * cam.zoom)
                .any(|b| b.covers(unit, cam.zoom))
            {
                hidden.push(Layer::Obscured(unit));
            }
        }
        layers.extend(front.iter().filter(visible).map(Layer::Building));
        layers.extend(hidden);
        layers
    }

    pub fn build(world: &World, viewer: FactionId, cam: &IsoCamera, selected: &[EntityId]) -> Self {
        Self::project(
            world,
            viewer,
            cam,
            selected,
            &crate::battle::BattleView::for_world(world, viewer),
        )
    }

    pub fn project(
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        selected: &[EntityId],
        battle: &crate::battle::BattleView,
    ) -> Self {
        Self {
            survey: None,
            airspace: crate::aviation::Airspace::project(world, viewer, cam, battle.phase()),
            nodes: collect_nodes(world, viewer, cam),
            buildings: collect_buildings(world, viewer, cam, selected),
            units: collect_units(world, viewer, cam, selected, battle),
        }
    }
}

fn collect_nodes(world: &World, viewer: FactionId, cam: &IsoCamera) -> Vec<DrawableNode> {
    let scale = FIXED_SCALE as f32;
    let mut nodes: Vec<DrawableNode> = world
        .known_deposits(viewer)
        .map(|n| {
            let (sx, sy) = cam.world_to_screen(n.pos);
            DrawableNode {
                kind: n.kind,
                remaining: n.remaining,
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
        .known_buildings(viewer)
        .map(|b| {
            let city_status = world.visible_city_status(viewer, b.id);
            let hp_ratio =
                b.hp.map(|hp| (hp as f32 / b.kind.spec().max_hp as f32).clamp(0., 1.));
            let center = b.center();
            let (sx, sy) = cam.world_to_screen(center);
            DrawableBuilding {
                id: b.id,
                center,
                kind: b.kind,
                owner: b.owner,
                tile_x: center.x as f32 / scale,
                tile_y: center.y as f32 / scale,
                sx,
                sy,
                hp_ratio,
                selected: selected.contains(&b.id),
                city_status,
                is_capital: b.capital,
                city_name: b.city_name,
                sprite: crate::art::Sprite::landmark(&b, world.factions[&b.owner].nation),
            }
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
    battle: &crate::battle::BattleView,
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
            let pos = battle.feet(u);
            let (sx, sy) = cam.world_to_screen(pos);
            DrawableUnit {
                id: u.id,
                kind: u.kind,
                owner: u.owner,
                tile_x: pos.x as f32 / scale,
                tile_y: pos.y as f32 / scale,
                sx,
                sy,
                hp_ratio: (u.hp as f32 / world.unit_spec(u).max_hp as f32).clamp(0.0, 1.0),
                selected: selected.contains(&u.id),
                sprite: battle.actor(world, u),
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
    fn each_nation_has_its_own_opening_library_and_farm() {
        use rise_core::Nation;
        let home = FactionId(0);
        let mut libraries = std::collections::BTreeSet::new();
        let mut farms = std::collections::BTreeSet::new();
        let cam = IsoCamera::new(1200., 720.);
        for nation in Nation::ALL {
            let world =
                World::new_skirmish_with_nations(9, &[("Home", nation), ("West", Nation::Greece)]);
            let scene = FrameScene::build(&world, home, &cam, &[]);
            let design = |kind| {
                scene
                    .buildings
                    .iter()
                    .find(|b| b.owner == home && b.kind == kind)
                    .unwrap()
                    .sprite
            };
            assert!(
                libraries.insert(design(BuildingKind::Library)),
                "{nation:?}"
            );
            assert!(farms.insert(design(BuildingKind::Farm)), "{nation:?}");
        }
    }

    #[test]
    fn roofs_mask_units_behind_them_but_leave_a_visible_silhouette() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let home = FactionId(0);
        let city = world
            .buildings
            .values()
            .find(|b| b.owner == home && b.kind == BuildingKind::City)
            .unwrap();
        let (capital, (x, y)) = (city.id, city.tile);
        let mut cam = IsoCamera::new(1200., 720.);
        cam.focus_tile(x, y);
        let id = world.units.values().find(|u| u.owner == home).unwrap().id;
        for (dx, dy, expected) in [
            (-1, -1, "unit city outline"),
            (1, 1, "city unit"),
            (-2, 1, "unit city"),
        ] {
            world.units.get_mut(&id).unwrap().pos = rise_core::Vec2::from_tile(x + dx, y + dy);
            let scene = FrameScene::build(&world, home, &cam, &[id]);
            let layers: Vec<_> = scene
                .layers(&cam)
                .into_iter()
                .filter_map(|layer| match layer {
                    Layer::Building(b) => (b.id == capital).then_some("city"),
                    Layer::Unit(u) => (u.id == id).then_some("unit"),
                    Layer::Obscured(u) => (u.id == id).then_some("outline"),
                })
                .collect();
            assert_eq!(layers.join(" "), expected);
        }
    }

    fn capital_in(scene: &FrameScene, owner: FactionId) -> crate::art::Sprite {
        scene
            .buildings
            .iter()
            .find(|b| b.owner == owner && b.is_capital)
            .unwrap()
            .sprite
    }

    #[test]
    fn scouting_records_but_does_not_stream_enemy_construction_or_damage() {
        use rise_core::{Age, Command, Vec2};
        let viewer = FactionId(0);
        let other = FactionId(1);
        let mut world = World::new_skirmish(71, &["Rome", "Egypt"]);
        let scout = world
            .units
            .values()
            .find(|u| u.owner == viewer && u.kind == UnitKind::Scout)
            .unwrap()
            .id;
        let home = world.units[&scout].pos;
        let library = world
            .buildings
            .values()
            .find(|b| b.owner == other && b.kind == BuildingKind::Library)
            .unwrap()
            .id;
        let camp = (36, 39);
        let center = Vec2::from_tile(39, 39);
        let cam = IsoCamera::new(1280., 720.);
        let scene = |w: &World| FrameScene::build(w, viewer, &cam, &[]);
        let visit = |w: &mut World, pos| {
            w.units.get_mut(&scout).unwrap().pos = pos;
            w.recompute_vision();
        };
        visit(&mut world, Vec2::from_tile(41, 41));
        visit(&mut world, center);
        visit(&mut world, home);
        world.buildings.get_mut(&library).unwrap().hp = 45;
        world.factions.get_mut(&other).unwrap().age = Age::Industrial;
        world.step(&[(
            other,
            Command::Build {
                kind: BuildingKind::Barracks,
                tile: camp,
            },
        )]);
        assert!(world.buildings.values().any(|b| b.tile == camp));
        let capital = |scene: &FrameScene| capital_in(scene, other);
        let palace = |age| crate::art::Sprite::capital(rise_core::Nation::Egypt, age);
        let distant = scene(&world);
        assert_eq!(capital(&distant), palace(Age::Ancient));
        let built = |s: &FrameScene| s.buildings.iter().any(|b| b.kind == BuildingKind::Barracks);
        assert!(!built(&distant));
        let remembered = distant.buildings.iter().find(|b| b.id == library).unwrap();
        assert_eq!(remembered.hp_ratio, None);
        assert_eq!(
            remembered.sprite,
            crate::art::Architecture::new(rise_core::Nation::Egypt, Age::Ancient)
                .building(BuildingKind::Library)
        );
        world.buildings.remove(&library);
        assert!(scene(&world).buildings.iter().any(|b| b.id == library));
        visit(&mut world, center);
        assert!(built(&scene(&world)));
        assert_eq!(capital(&scene(&world)), palace(Age::Industrial));
        visit(&mut world, Vec2::from_tile(41, 41));
        assert!(!scene(&world).buildings.iter().any(|b| b.id == library));
    }

    #[test]
    fn deposit_counts_are_only_current_in_sight() {
        let mut world = World::new_skirmish(11, &["Home", "Rival"]);
        let viewer = FactionId(0);
        let cam = IsoCamera::new(1280., 720.);
        let far = world
            .nodes
            .values()
            .find(|node| node.pos.to_tile().0 > 33)
            .unwrap()
            .clone();
        let scout = world
            .units
            .values()
            .find(|unit| unit.owner == viewer && unit.kind == UnitKind::Scout)
            .unwrap()
            .id;
        let home = world.units[&scout].pos;
        let point = cam.world_to_screen(far.pos);
        let deposit = |w: &World| {
            FrameScene::build(w, viewer, &cam, &[])
                .nodes
                .into_iter()
                .find(|n| (n.sx, n.sy) == point)
        };
        assert!(deposit(&world).is_none());
        world.units.get_mut(&scout).unwrap().pos = far.pos;
        world.recompute_vision();
        assert_eq!(deposit(&world).unwrap().remaining, Some(far.remaining));
        world.units.get_mut(&scout).unwrap().pos = home;
        world.recompute_vision();
        world.nodes.get_mut(&far.id).unwrap().remaining -= 50;
        assert_eq!(deposit(&world).unwrap().remaining, None);
    }

    #[test]
    fn enemy_units_outside_vision_are_hidden_in_frame_scene() {
        let world = World::new_skirmish(12, &["Rome", "Egypt"]);
        let cam = IsoCamera::new(1280.0, 720.0);
        let scene = FrameScene::build(&world, FactionId(0), &cam, &[]);
        assert!(scene.units.iter().all(|u| u.owner == FactionId(0)));
        assert!(scene.buildings.iter().all(|b| b.owner == FactionId(0)));
    }
}
