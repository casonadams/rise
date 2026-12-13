mod district;
mod monuments;
mod settlement;
use super::planner::{Planner, Purchase};
use crate::{BuildingKind, Command, FIXED_SCALE, Order, UnitKind, Vec2, Visibility, World};

impl Planner<'_> {
    fn safe_site(&self, kind: BuildingKind, tile: (i32, i32)) -> bool {
        self.world.can_place_building(self.faction.id, kind, tile)
            && !self
                .shelter
                .threats
                .exposed(Vec2::from_tile(tile.0, tile.1))
    }

    pub(super) fn build(&self, kind: BuildingKind) -> Option<Purchase> {
        let owner = self.faction.id;
        let home = self
            .world
            .buildings
            .values()
            .find(|b| b.owner == owner && b.kind == BuildingKind::City && b.hp > 0)?
            .center();
        let available = |tile| self.safe_site(kind, tile);
        let tile = match kind {
            BuildingKind::City | BuildingKind::Fort | BuildingKind::Watchtower => {
                self.frontier_site(kind, home)?
            }
            BuildingKind::Harbor => self
                .world
                .coastal_sites(owner)
                .filter(|&(x, y)| !self.shelter.threats.exposed(Vec2::from_tile(x, y)))
                .min_by_key(|&(x, y)| Vec2::from_tile(x, y).distance_sq(home))?,
            BuildingKind::OilWell => self
                .world
                .discovered_oil(owner)
                .flat_map(|(x, y)| nearby((x, y), 2))
                .find(|&tile| available(tile))?,
            BuildingKind::Barracks
            | BuildingKind::Airfield
            | BuildingKind::Library
            | BuildingKind::Market
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory
            | BuildingKind::Mine
            | BuildingKind::Granary
            | BuildingKind::Smelter
            | BuildingKind::LumberMill
            | BuildingKind::Farm
            | BuildingKind::Wonder
            | BuildingKind::Woodcutter => self.district_tile(kind)?,
        };
        let order = if kind.requires_builder() {
            Command::Construct {
                builder: self.builder_for(tile)?,
                kind,
                tile,
            }
        } else {
            Command::Build { kind, tile }
        };
        Some(Purchase {
            order,
            cost: self.world.site_cost(owner, kind, tile),
        })
    }

    fn builder_for(&self, tile: (i32, i32)) -> Option<crate::EntityId> {
        let pos = Vec2::from_tile(tile.0, tile.1);
        let owner = self.faction.id;
        self.world
            .units
            .values()
            .filter(|u| {
                u.owner == owner
                    && u.kind == UnitKind::Citizen
                    && !matches!(u.order, Order::Construct | Order::Garrison { .. })
                    && !self.shelter.evacuating(u.id)
            })
            .min_by_key(|u| {
                (
                    matches!(u.order, Order::Work(_)),
                    u.pos.distance_sq(pos),
                    u.id,
                )
            })
            .map(|u| u.id)
    }

    fn frontier_site(&self, kind: BuildingKind, home: Vec2) -> Option<(i32, i32)> {
        let owner = self.faction.id;
        if (self.world.city_count(owner) >= 2
            || self.world.settings().landscape == crate::sim::Landscape::Archipelago)
            && matches!(kind, BuildingKind::City | BuildingKind::Fort)
            && let Some(site) = self.settlement_site(kind)
        {
            return Some(site);
        }
        let middle = Vec2::from_tile(self.world.map.width / 2, self.world.map.height / 2);
        let distance = if kind == BuildingKind::Watchtower {
            4
        } else if kind == BuildingKind::Fort {
            13
        } else {
            11
        };
        let target = home.step_toward(middle, distance * FIXED_SCALE);
        let radius = if kind == BuildingKind::City { 16 } else { 6 };
        nearby(target.to_tile(), radius)
            .filter(|&(x, y)| self.world.visibility_at(owner, x, y) != Visibility::Unexplored)
            .filter(|&tile| self.safe_site(kind, tile))
            .min_by_key(|&(x, y)| {
                let pos = Vec2::from_tile(x, y);
                let cramped = kind == BuildingKind::City && close_to_city(self.world, owner, pos);
                (cramped, pos.distance_sq(target))
            })
    }
}

fn nearby((cx, cy): (i32, i32), radius: i32) -> impl Iterator<Item = (i32, i32)> {
    (cy - radius..=cy + radius).flat_map(move |y| (cx - radius..=cx + radius).map(move |x| (x, y)))
}

fn close_to_city(world: &World, owner: crate::FactionId, pos: Vec2) -> bool {
    world
        .buildings
        .values()
        .filter(|b| b.owner == owner && b.kind == BuildingKind::City)
        .any(|b| b.center().distance_sq(pos) < i64::from(10 * FIXED_SCALE).pow(2))
}
