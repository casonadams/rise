use super::{BuildingKind, FactionId, Tile, World, suggested_sites};
use rise_core::{Vec2, sim::CITY_ECONOMIC_RADIUS};
use std::{cmp::Reverse, collections::BTreeSet};

pub fn next_site(
    world: &World,
    owner: FactionId,
    kind: BuildingKind,
    center: Tile,
) -> Option<Tile> {
    let sites = if matches!(kind, BuildingKind::City | BuildingKind::Fort)
        && world.mission_site(kind).is_none()
    {
        frontier(world, owner, kind)
    } else {
        let mut sites = suggested_sites(world, owner, kind);
        sites.sort_by_cached_key(|&tile| {
            let producers = world
                .economic_city_for(owner, kind, tile)
                .and_then(|id| world.projected_district(id, kind))
                .map_or(0, |effect| effect.producers);
            Reverse(producers)
        });
        sites
    };
    sites
        .iter()
        .position(|&t| t == center)
        .and_then(|i| sites.get(i + 1))
        .or_else(|| sites.first())
        .copied()
}

const CELL: i32 = 4;
const MAX_SITES: usize = 10;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Prospect {
    new_island: bool,
    available: usize,
    discoveries: usize,
    space: usize,
    unseen: usize,
}

fn frontier(world: &World, owner: FactionId, kind: BuildingKind) -> Vec<Tile> {
    let blocked: BTreeSet<_> = world
        .known_deposits(owner)
        .map(|site| site.pos.to_tile())
        .chain(world.discovered_oil(owner))
        .collect();
    let mut ranked = Vec::new();
    for y in (0..world.map.height).step_by(CELL as usize) {
        for x in (0..world.map.width).step_by(CELL as usize) {
            let sample = sample_cell((x, y))
                .filter(|t| !blocked.contains(t))
                .find_map(|tile| {
                    let survey = world.frontier_survey(owner, kind, tile)?;
                    let rank = Prospect {
                        new_island: survey.first_on_island,
                        available: survey.open_tiles().len(),
                        discoveries: survey.rare_goods + survey.landmarks + survey.oil,
                        space: room(world, owner, tile),
                        unseen: survey.unseen,
                    };
                    Some((Reverse(rank), tile))
                });
            ranked.extend(sample);
        }
    }
    ranked.sort_unstable();
    let mut sites = Vec::new();
    for (_, tile) in ranked {
        if sites.iter().all(|&other| separate(world, tile, other)) {
            sites.push(tile);
        }
        if sites.len() >= MAX_SITES {
            break;
        }
    }
    sites
}

fn sample_cell((x, y): Tile) -> impl Iterator<Item = Tile> {
    const FROM_MIDDLE: [i32; CELL as usize] = [2, 1, 3, 0];
    FROM_MIDDLE
        .into_iter()
        .flat_map(move |dy| FROM_MIDDLE.into_iter().map(move |dx| (x + dx, y + dy)))
}

fn room(world: &World, owner: FactionId, (x, y): Tile) -> usize {
    (-2..=2)
        .flat_map(|dy| (-2..=2).map(move |dx| (x + dx, y + dy)))
        .filter(|&(i, j)| {
            world.visibility_at(owner, i, j) != rise_core::Visibility::Unexplored
                && world.map.same_landmass((x, y), (i, j))
        })
        .count()
}

fn separate(world: &World, a: Tile, b: Tile) -> bool {
    let distance = Vec2::from_tile(a.0, a.1).distance_sq(Vec2::from_tile(b.0, b.1));
    !world.map.same_landmass(a, b) || distance >= i64::from(CITY_ECONOMIC_RADIUS).pow(2)
}
