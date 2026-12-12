use serde::{Deserialize, Serialize};

use super::{Building, Unit, World};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::types::{
    BuildingKind, EntityId, FactionId, Order, Resources, TICKS_PER_SECOND, UnitKind,
};

const CITY_SPACING: i32 = 6 * FIXED_SCALE;
const CITY_ECONOMIC_RADIUS: i32 = 6 * FIXED_SCALE;
const CITY_BUILD_TICKS: u32 = 40 * TICKS_PER_SECOND;
const MARKET_BUILD_TICKS: u32 = 28 * TICKS_PER_SECOND;
const WATCHTOWER_BUILD_TICKS: u32 = 14 * TICKS_PER_SECOND;
const BUILD_REACH_SQ: i64 = (2 * FIXED_SCALE as i64).pow(2);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ConstructionSite {
    owner: FactionId,
    kind: BuildingKind,
    tile: (i32, i32),
    price: Resources,
    ticks_left: u32,
}

impl ConstructionSite {
    fn advance(&mut self, worker: &mut Unit, speed_pct: i32) -> bool {
        let target = Vec2::from_tile(self.tile.0, self.tile.1);
        if worker.pos.distance_sq(target) > BUILD_REACH_SQ {
            let speed = worker.kind.spec().speed_per_tick * speed_pct / 100;
            worker.pos = worker.pos.step_toward(target, speed.max(1));
            return false;
        }
        self.ticks_left -= 1;
        self.ticks_left == 0
    }
}

impl World {
    pub(super) fn cities(&self, owner: FactionId) -> impl Iterator<Item = &Building> {
        self.buildings.values().filter(move |b| {
            b.owner == owner && b.kind == BuildingKind::City && self.city_usable(b.id)
        })
    }

    pub fn city_limit(&self, owner: FactionId) -> usize {
        self.factions
            .get(&owner)
            .map_or(0, |f| 1 + usize::from(f.tech.civic))
    }

    pub fn city_count(&self, owner: FactionId) -> usize {
        self.cities(owner).count()
    }

    pub fn construction_sites(
        &self,
        owner: FactionId,
    ) -> impl Iterator<Item = (BuildingKind, (i32, i32), u32)> + '_ {
        self.construction
            .values()
            .filter(move |site| site.owner == owner)
            .map(|site| (site.kind, site.tile, site.ticks_left))
    }

    pub(super) fn construction_tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.construction.values().map(|site| site.tile)
    }

    fn reserved_count(&self, owner: FactionId, kind: BuildingKind) -> usize {
        self.buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == kind)
            .count()
            + self
                .construction_sites(owner)
                .filter(|(pending, _, _)| *pending == kind)
                .count()
    }

    pub(super) fn can_found_city(&self, owner: FactionId, tile: (i32, i32)) -> bool {
        if self.reserved_count(owner, BuildingKind::City) >= self.city_limit(owner) {
            return false;
        }
        let pos = Vec2::from_tile(tile.0, tile.1);
        let min_sq = i64::from(CITY_SPACING).pow(2);
        self.buildings
            .values()
            .filter(|b| b.kind == BuildingKind::City)
            .all(|city| city.center().distance_sq(pos) >= min_sq)
            && self
                .construction
                .values()
                .filter(|site| site.kind == BuildingKind::City)
                .all(|site| Vec2::from_tile(site.tile.0, site.tile.1).distance_sq(pos) >= min_sq)
    }

    pub(super) fn nearby_city(&self, owner: FactionId, tile: (i32, i32)) -> Option<EntityId> {
        let pos = Vec2::from_tile(tile.0, tile.1);
        self.cities(owner)
            .map(|b| (b.center().distance_sq(pos), b.id))
            .filter(|(distance, _)| *distance <= i64::from(CITY_ECONOMIC_RADIUS).pow(2))
            .min()
            .map(|(_, id)| id)
    }

    pub(super) fn can_build_market(&self, owner: FactionId, tile: (i32, i32)) -> bool {
        if self
            .factions
            .get(&owner)
            .is_none_or(|f| f.tech.commerce == 0)
        {
            return false;
        }
        let Some(city) = self.nearby_city(owner, tile) else {
            return false;
        };
        let built = self
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == BuildingKind::Market)
            .map(|b| b.tile);
        let reserved = self
            .construction_sites(owner)
            .filter(|(kind, _, _)| *kind == BuildingKind::Market)
            .map(|(_, tile, _)| tile);
        !built
            .chain(reserved)
            .any(|market| self.nearby_city(owner, market) == Some(city))
    }

    fn build_quote(
        &self,
        owner: FactionId,
        builder: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Option<(Resources, u32)> {
        let worker = self.units.get(&builder)?;
        if worker.owner != owner
            || worker.kind != UnitKind::Citizen
            || self.construction.contains_key(&builder)
            || !self.can_place_building(owner, kind, tile)
        {
            return None;
        }
        let count = self.reserved_count(owner, kind) as i32;
        let mut price = kind.spec().cost;
        let duration = match kind {
            BuildingKind::City => {
                price.food += 50 * count;
                price.timber += 50 * count;
                CITY_BUILD_TICKS
            }
            BuildingKind::Market => {
                price.timber += 30 * count;
                MARKET_BUILD_TICKS
            }
            BuildingKind::Watchtower => WATCHTOWER_BUILD_TICKS,
            BuildingKind::Farm
            | BuildingKind::Woodcutter
            | BuildingKind::Mine
            | BuildingKind::Barracks
            | BuildingKind::Library
            | BuildingKind::Wonder
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory => return None,
        };
        self.factions[&owner]
            .resources
            .can_afford(price)
            .then_some((price, duration))
    }

    pub fn can_start_construction(
        &self,
        owner: FactionId,
        builder: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> bool {
        self.build_quote(owner, builder, kind, tile).is_some()
    }

    pub(super) fn start_construction(
        &mut self,
        owner: FactionId,
        builder: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) {
        let Some((price, ticks_left)) = self.build_quote(owner, builder, kind, tile) else {
            return;
        };
        if let Some(faction) = self.factions.get_mut(&owner)
            && faction.resources.spend(price)
            && let Some(worker) = self.units.get_mut(&builder)
        {
            worker.order = Order::Construct;
            self.construction.insert(
                builder,
                ConstructionSite {
                    owner,
                    kind,
                    tile,
                    price,
                    ticks_left,
                },
            );
        }
    }

    pub(super) fn step_construction(&mut self) {
        let mut completed = Vec::new();
        self.construction.retain(|builder, site| {
            let Some(faction) = self.factions.get_mut(&site.owner) else {
                return false;
            };
            let worker = self
                .units
                .get_mut(builder)
                .filter(|u| u.order == Order::Construct);
            let friendly = self.map.owner_at(site.tile.0, site.tile.1) == Some(site.owner);
            match worker {
                Some(worker) if friendly => {
                    if !site.advance(worker, faction.nation.spec().speed_pct) {
                        return true;
                    }
                    worker.order = Order::Idle;
                    completed.push(*site);
                }
                worker => {
                    faction.resources.food += site.price.food;
                    faction.resources.timber += site.price.timber;
                    faction.resources.metal += site.price.metal;
                    faction.resources.wealth += site.price.wealth;
                    faction.resources.knowledge += site.price.knowledge;
                    faction.resources.oil += site.price.oil;
                    if let Some(worker) = worker {
                        worker.order = Order::Idle;
                    }
                }
            }
            false
        });
        let mut borders_changed = false;
        for site in completed {
            self.spawn_building(site.owner, site.kind, site.tile);
            borders_changed |= site.kind == BuildingKind::City;
            if site.kind == BuildingKind::Market
                && let Some(faction) = self.factions.get_mut(&site.owner)
            {
                faction.resources.wealth += 30;
            }
        }
        if borders_changed {
            self.recompute_borders();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, TechTrack};

    fn worker_at(world: &mut World, owner: FactionId, tile: (i32, i32)) -> EntityId {
        world.spawn_unit(owner, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1))
    }

    fn elapse(world: &mut World, ticks: u32) {
        for _ in 0..ticks {
            world.step(&[]);
        }
    }

    #[test]
    fn civic_unlocks_one_pending_city_and_only_completion_extends_borders() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let city = (14, 8);
        let builder = worker_at(&mut world, owner, city);
        let other = worker_at(&mut world, owner, (8, 14));
        let order = Command::Construct {
            builder,
            kind: BuildingKind::City,
            tile: city,
        };
        world.step(&[
            (owner, order.clone()),
            (owner, Command::research(TechTrack::Civic)),
        ]);
        assert_eq!(world.construction_sites(owner).count(), 0);
        elapse(&mut world, 266);
        assert_eq!(world.city_limit(owner), 2);
        assert!(!world.can_place_building(owner, BuildingKind::City, (11, 8)));
        let future_border = (26, 8);
        assert_eq!(world.map.owner_at(future_border.0, future_border.1), None);
        let before = world.factions[&owner].resources;
        world.step(&[
            (owner, order),
            (
                owner,
                Command::Construct {
                    builder: other,
                    kind: BuildingKind::City,
                    tile: (8, 14),
                },
            ),
        ]);
        assert_eq!(world.factions[&owner].resources.food, before.food - 60);
        assert_eq!(world.factions[&owner].resources.timber, before.timber - 60);
        assert_eq!(world.construction_sites(owner).count(), 1);
        elapse(&mut world, CITY_BUILD_TICKS - 2);
        assert_eq!(world.city_count(owner), 1);
        assert_eq!(world.map.owner_at(future_border.0, future_border.1), None);
        world.step(&[]);
        assert_eq!(world.city_count(owner), 2);
        assert_eq!(
            world.map.owner_at(future_border.0, future_border.1),
            Some(owner)
        );
    }

    #[test]
    fn market_requires_commerce_and_pays_only_after_construction() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let tile = (8, 11);
        let builder = worker_at(&mut world, owner, tile);
        let order = Command::Construct {
            builder,
            kind: BuildingKind::Market,
            tile,
        };
        world.step(&[
            (owner, order.clone()),
            (owner, Command::research(TechTrack::Commerce)),
        ]);
        assert_eq!(world.construction_sites(owner).count(), 0);
        elapse(&mut world, 266);
        assert!(!world.can_place_building(owner, BuildingKind::Market, (16, 8)));
        let mut control = world.clone();
        world.step(&[(owner, order)]);
        elapse(&mut world, MARKET_BUILD_TICKS - 2);
        elapse(&mut control, MARKET_BUILD_TICKS - 1);
        assert_eq!(
            world.factions[&owner].resources.wealth,
            control.factions[&owner].resources.wealth
        );
        assert!(!world.can_place_building(owner, BuildingKind::Market, (11, 8)));
        world.step(&[]);
        control.step(&[]);
        assert_eq!(
            world.factions[&owner].resources.wealth - control.factions[&owner].resources.wealth,
            30
        );
        elapse(&mut world, 30 * TICKS_PER_SECOND);
        elapse(&mut control, 30 * TICKS_PER_SECOND);
        assert_eq!(
            world.factions[&owner].resources.wealth - control.factions[&owner].resources.wealth,
            40
        );
    }

    #[test]
    fn reassigned_builder_releases_and_refunds_the_site() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let tile = (14, 8);
        let builder = worker_at(&mut world, owner, (8, 8));
        world.factions.get_mut(&owner).unwrap().tech.civic = 1;
        let before = world.factions[&owner].resources;
        world.step(&[(
            owner,
            Command::Construct {
                builder,
                kind: BuildingKind::City,
                tile,
            },
        )]);
        assert_eq!(
            world.construction_sites(owner).next().unwrap().2,
            CITY_BUILD_TICKS
        );
        assert!(world.units[&builder].pos.x > Vec2::from_tile(8, 8).x);
        world.step(&[(
            owner,
            Command::Move {
                units: vec![builder],
                target: Vec2::from_tile(5, 8),
            },
        )]);
        assert_eq!(world.construction_sites(owner).count(), 0);
        assert_eq!(world.factions[&owner].resources, before);
    }
}
