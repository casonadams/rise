mod districts;
pub(crate) mod roads;
mod scenery;
use districts::District;
#[cfg(target_arch = "wasm32")]
pub(crate) use {districts::Neighborhood, scenery::Prop};

use crate::IsoCamera;
use rise_core::{FactionId, Map, Visibility, World, sim::Landscape};
use std::collections::BTreeSet;

use roads::Road;

#[derive(PartialEq)]
pub(super) struct TerrainFrame {
    camera: IsoCamera,
    resolution: (u32, u32),
    viewer: FactionId,
    seed: u64,
    climate: Landscape,
    map: Map,
    sight: Vec<Visibility>,
    pub(super) roads: Vec<Road>,
    pub(super) districts: Vec<District>,
    reserved: BTreeSet<(i32, i32)>,
}

impl TerrainFrame {
    pub(super) fn capture(
        world: &World,
        viewer: FactionId,
        camera: IsoCamera,
        resolution: (u32, u32),
    ) -> Self {
        let reserved = world
            .known_buildings(viewer)
            .map(|b| b.tile)
            .chain(world.known_deposits(viewer).map(|n| n.pos.to_tile()))
            .chain(world.discovered_rares(viewer).map(|s| s.pos.to_tile()))
            .chain(
                world
                    .known_landmarks(viewer)
                    .map(|(site, _)| site.pos.to_tile()),
            )
            .chain(world.discovered_oil(viewer))
            .chain(world.discovered_shoals(viewer).map(|point| point.to_tile()))
            .chain(crate::sites::Worksite::visible(world, viewer).map(|site| site.tile))
            .collect();
        let roads = Road::network(world, viewer);
        let sight = (0..world.map.height)
            .flat_map(|y| (0..world.map.width).map(move |x| world.visibility_at(viewer, x, y)))
            .collect();
        Self {
            camera,
            resolution,
            viewer,
            seed: world.seed,
            climate: world.settings().landscape,
            map: world.map.clone(),
            sight,
            roads,
            districts: District::visible(world, viewer),
            reserved,
        }
    }
}

pub(crate) fn scramble(x: u32, y: u32, seed: u32) -> u32 {
    let bits = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b) ^ seed;
    let mixed = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    mixed ^ (mixed >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{BuildingKind, Command, UnitKind, Vec2};

    #[test]
    fn terrain_changes_with_sight_sites_and_view_but_ignores_motion_within_current_sight() {
        let mut world = World::new_skirmish(7, &["West", "East"]);
        let viewer = FactionId(0);
        let cam = IsoCamera::new(600., 400.);
        let frame = |w: &World| TerrainFrame::capture(w, viewer, cam, (600, 400));
        let initial = frame(&world);
        let scout = world
            .units
            .values_mut()
            .find(|u| u.owner == viewer && u.kind == UnitKind::Scout)
            .unwrap();
        scout.pos = Vec2::from_tile(27, 27);
        assert!(initial == frame(&world));
        world.recompute_vision();
        let revealed = frame(&world);
        assert!(initial != revealed);
        world.apply_command(
            viewer,
            &Command::Build {
                kind: BuildingKind::Mine,
                tile: (11, 8),
            },
        );
        let built = frame(&world);
        assert!(revealed != built);
        assert_eq!(built.roads.len(), revealed.roads.len() + 1);
        assert!(built != TerrainFrame::capture(&world, FactionId(1), cam, (600, 400)));
        assert!(built != TerrainFrame::capture(&world, viewer, cam, (1200, 800)));
        let mut pan = cam;
        pan.center_x += 0.125;
        assert!(built != TerrainFrame::capture(&world, viewer, pan, (600, 400)));
        world.map.owners[0] = Some(viewer);
        assert!(built != frame(&world));
    }
}
