mod guide;
pub use guide::next_site;

use rise_core::{
    BuildingKind, EntityId, FactionId, Vec2, Visibility, World,
    sim::{CityStatus, DistrictSite, Improvement},
};
use std::collections::BTreeSet;

type Tile = (i32, i32);

pub fn suggests_sites_for(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::Fort | BuildingKind::City | BuildingKind::Library
    ) || kind.one_per_city()
}

pub fn suggested_sites(world: &World, owner: FactionId, kind: BuildingKind) -> Vec<Tile> {
    let mut tiles = BTreeSet::new();
    if let Some(zone) = world.mission_site(kind) {
        let (x, y) = zone.center.to_tile();
        let reach = zone.radius / rise_core::FIXED_SCALE;
        let goal = (x - reach..=x + reach)
            .flat_map(|i| (y - reach..=y + reach).map(move |j| (i, j)))
            .filter(|&(i, j)| zone.contains(Vec2::from_tile(i, j)))
            .filter(|&tile| open_plot(world, owner, kind, tile))
            .min_by_key(|&(i, j)| zone.center.distance_sq(Vec2::from_tile(i, j)));
        return goal.into_iter().collect();
    }
    if !suggests_sites_for(kind) || kind == BuildingKind::Fort {
        return Vec::new();
    }
    for city in world.buildings.values().filter(|b| {
        b.owner == owner
            && b.kind == BuildingKind::City
            && world.city_status(b.id) == Some(CityStatus::Secure)
    }) {
        if kind == BuildingKind::City {
            tiles.extend(frontier(world, owner, city.tile));
        } else if Improvement::for_building(kind).is_none()
            || world
                .projected_district(city.id, kind)
                .is_some_and(|e| e.producers > 0)
        {
            tiles.extend(district(world, owner, kind, city.id, city.tile));
        }
    }
    tiles.into_iter().collect()
}

fn open_plot(world: &World, owner: FactionId, kind: BuildingKind, tile: Tile) -> bool {
    world.visibility_at(owner, tile.0, tile.1) == Visibility::Visible
        && world.can_place_building(owner, kind, tile)
        && !world.nodes.values().any(|node| node.pos.to_tile() == tile)
        && !world.discovered_oil(owner).any(|site| site == tile)
}

fn frontier(world: &World, owner: FactionId, (x, y): Tile) -> impl Iterator<Item = Tile> + '_ {
    [
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, -1),
        (-1, 1),
        (1, -1),
    ]
    .into_iter()
    .filter_map(move |(dx, dy)| {
        let diagonal = dx != 0 && dy != 0;
        let range = if diagonal { 5..=8 } else { 8..=11 };
        range
            .rev()
            .map(|r| (x + dx * r, y + dy * r))
            .filter(|&(i, j)| i > 2 && j > 2 && i < world.map.width - 3 && j < world.map.height - 3)
            .find(|&tile| open_plot(world, owner, BuildingKind::City, tile))
    })
}

fn district(
    world: &World,
    owner: FactionId,
    kind: BuildingKind,
    city: EntityId,
    (x, y): Tile,
) -> Option<Tile> {
    [
        (3, 0),
        (0, 3),
        (-3, 0),
        (0, -3),
        (2, 2),
        (-2, -2),
        (-2, 2),
        (2, -2),
        (4, 1),
        (1, 4),
        (-4, -1),
        (-1, -4),
        (1, -4),
        (4, -1),
        (-1, 4),
        (-4, 1),
    ]
    .into_iter()
    .map(|(dx, dy)| (x + dx, y + dy))
    .find(|&tile| {
        open_plot(world, owner, kind, tile)
            && world.district_site(owner, kind, tile) == DistrictSite::Available(city)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{
        Age, Command, Nation, UnitKind,
        sim::{Chapter, Landscape, Opening, Skirmish},
    };

    const HOME: FactionId = FactionId(0);

    #[test]
    fn highlighted_settlements_use_current_sight_and_disappear_when_the_slot_is_taken() {
        for map in [
            Landscape::Heartland,
            Landscape::Riverlands,
            Landscape::Highlands,
            Landscape::Woodlands,
            Landscape::Archipelago,
        ] {
            let mut world = World::new_game(
                918,
                &[("Home", Nation::Greece), ("West", Nation::China)],
                Skirmish::new(map, Opening::Classical),
            );
            let kind = BuildingKind::City;
            let choices = suggested_sites(&world, HOME, kind);
            assert!(!choices.is_empty(), "{map:?}");
            for &(x, y) in &choices {
                assert_eq!(world.visibility_at(HOME, x, y), Visibility::Visible);
                assert!(world.can_place_building(HOME, kind, (x, y)));
            }
            let builder = unit(&world, UnitKind::Citizen);
            world.step(&[(
                HOME,
                Command::Construct {
                    builder,
                    kind,
                    tile: choices[0],
                },
            )]);
            assert!(suggested_sites(&world, HOME, kind).is_empty(), "{map:?}");
        }
    }

    fn unit(world: &World, kind: UnitKind) -> EntityId {
        world
            .units
            .values()
            .find(|u| u.owner == HOME && u.kind == kind)
            .unwrap()
            .id
    }

    fn cycle_visible_sites(world: &World, kind: BuildingKind) -> BTreeSet<Tile> {
        let mut sites = BTreeSet::new();
        let first = next_site(world, HOME, kind, (0, 0)).unwrap();
        let mut tile = first;
        while sites.insert(tile) {
            assert_eq!(
                world.visibility_at(HOME, tile.0, tile.1),
                Visibility::Visible
            );
            assert!(world.can_place_building(HOME, kind, tile));
            tile = next_site(world, HOME, kind, tile).unwrap();
        }
        assert_eq!(tile, first);
        sites
    }

    #[test]
    fn frontier_suggestions_cycle_distinct_legal_sites_and_respect_sight() {
        for landscape in [
            Landscape::Heartland,
            Landscape::Highlands,
            Landscape::Woodlands,
            Landscape::Riverlands,
            Landscape::Archipelago,
        ] {
            let world = World::new_game(
                127,
                &[("Me", Nation::Greece), ("Alia", Nation::Rome)],
                Skirmish::new(landscape, Opening::Industrial),
            );
            for kind in [BuildingKind::City, BuildingKind::Fort] {
                let seen = cycle_visible_sites(&world, kind);
                assert!(seen.len() >= 2, "{landscape:?} {kind:?}");
            }
        }
    }

    #[test]
    fn scouting_reveals_the_marked_landing_and_completed_goals_release_the_site_finder() {
        for chapter in [Chapter::Lifeline, Chapter::Bridgehead] {
            let mut world = World::new_campaign(chapter, "Me");
            let zone = world.mission_zone().unwrap();
            let scout = unit(&world, UnitKind::Scout);
            let builder = unit(&world, UnitKind::Citizen);
            let city = BuildingKind::City;
            let fort = BuildingKind::Fort;
            assert_eq!(next_site(&world, HOME, city, (0, 0)), None);
            world.step(&[(
                HOME,
                Command::Move {
                    units: vec![scout],
                    target: zone.center,
                },
            )]);
            for _ in 0..30 * rise_core::TICKS_PER_SECOND {
                world.step(&[]);
            }
            let mut goals = vec![city];
            if chapter == Chapter::Bridgehead {
                goals.push(fort);
            }
            for kind in goals {
                let tile = next_site(&world, HOME, kind, (0, 0)).expect("site after scouting");
                assert!(zone.contains(Vec2::from_tile(tile.0, tile.1)));
                assert!(world.can_place_building(HOME, kind, tile));
                world.step(&[(
                    HOME,
                    Command::Construct {
                        builder,
                        kind,
                        tile,
                    },
                )]);
                for _ in 0..65 * rise_core::TICKS_PER_SECOND {
                    world.step(&[]);
                }
                assert!(
                    world
                        .buildings
                        .values()
                        .any(|b| b.owner == HOME && b.kind == kind && b.tile == tile),
                    "{chapter:?} {kind:?}"
                );
                assert_eq!(world.mission_site(kind), None);
            }
            if chapter == Chapter::Bridgehead {
                let forts = cycle_visible_sites(&world, fort);
                assert!(
                    forts
                        .iter()
                        .any(|&(x, y)| !zone.contains(Vec2::from_tile(x, y))),
                    "fort search is stuck inside the finished objective"
                );
            }
        }
    }

    #[test]
    fn a_granary_marker_requires_the_technology_and_active_local_farms() {
        let mut world = World::new_campaign(Chapter::Landfall, "Home");
        let sites = |w: &World| suggested_sites(w, HOME, BuildingKind::Granary);
        assert!(sites(&world).is_empty());
        let home = world.factions.get_mut(&HOME).unwrap();
        home.age = Age::Classical;
        home.tech.science = 1;
        assert_eq!(sites(&world).len(), 1);
        for worker in world.units.values_mut().filter(|u| u.owner == HOME) {
            worker.order = rise_core::Order::Idle;
        }
        assert!(sites(&world).is_empty());
    }
}
