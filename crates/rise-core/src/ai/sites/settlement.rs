use super::{BuildingKind, Planner, Vec2, Visibility};
use crate::{FactionId, Map, sim::CITY_ECONOMIC_RADIUS};
use std::cmp::Reverse;

impl Planner<'_> {
    pub(super) fn settlement_site(&self, kind: BuildingKind) -> Option<(i32, i32)> {
        let owner = self.faction.id;
        let cities: Vec<_> = self
            .world
            .buildings
            .values()
            .filter(|b| b.kind == BuildingKind::City && b.owner == owner)
            .map(|b| b.center())
            .chain(
                self.world
                    .construction_sites(owner)
                    .filter(|(kind, _, _)| *kind == BuildingKind::City)
                    .map(|(_, (x, y), _)| Vec2::from_tile(x, y)),
            )
            .collect();
        let resources: Vec<_> = self
            .world
            .discovered_oil(owner)
            .map(|(x, y)| Vec2::from_tile(x, y))
            .chain(self.world.discovered_rares(owner).map(|site| site.pos))
            .chain(self.world.known_landmarks(owner).map(|(site, _)| site.pos))
            .filter(|pos| {
                let (x, y) = pos.to_tile();
                self.world.map.owner_at(x, y) != Some(owner)
            })
            .collect();
        let map = &self.world.map;
        let middle = Vec2::from_tile(map.width / 2, map.height / 2);
        let room = i64::from(CITY_ECONOMIC_RADIUS * 2).pow(2);
        let radius = self.faction.claim_radius(kind);
        (2..map.height - 2)
            .step_by(2)
            .flat_map(|y| (2..map.width - 2).step_by(2).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                map.owner_at(x, y) == Some(owner)
                    || self.world.visibility_at(owner, x, y) != Visibility::Unexplored
            })
            .filter(|&tile| self.safe_site(kind, tile))
            .min_by_key(|&(x, y)| {
                let pos = Vec2::from_tile(x, y);
                let proximity = cities
                    .iter()
                    .map(|c| c.distance_sq(pos))
                    .min()
                    .unwrap_or_default();
                let crowded = kind == BuildingKind::City && proximity < room;
                let nearby = resources
                    .iter()
                    .filter(|p| pos.distance_sq(**p) <= room / 4)
                    .count();
                let reach = land_gain(map, owner, (x, y), radius);
                (
                    crowded,
                    Reverse(reach + 2 * nearby),
                    pos.distance_sq(middle),
                    proximity,
                )
            })
    }
}

fn land_gain(map: &Map, owner: FactionId, (x, y): (i32, i32), radius: i32) -> usize {
    let step = (radius / 3).max(1);
    (-3..=3)
        .flat_map(|v| (-3..=3).map(move |u| (u, v)))
        .filter(|(u, v)| u * u + v * v <= 9)
        .map(|(u, v)| (x + u * step, y + v * step))
        .filter(|&(tx, ty)| {
            map.owner_at(tx, ty) != Some(owner) && map.same_landmass((x, y), (tx, ty))
        })
        .count()
}
