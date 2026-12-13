mod crews;
pub use crews::CREW_LIMIT;
use crews::{Builder, Effort};

use serde::{Deserialize, Serialize};

use super::{Building, Unit, World};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::types::{BuildingKind, EntityId, FactionId, Order, Resources, UnitKind};

const CITY_SPACING: i32 = 6 * FIXED_SCALE;
pub const CITY_ECONOMIC_RADIUS: i32 = 6 * FIXED_SCALE;
const BUILD_REACH_SQ: i64 = (2 * FIXED_SCALE as i64).pow(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingWork {
    pub builder: EntityId,
    pub kind: BuildingKind,
    pub tile: (i32, i32),
    pub ticks_left: u32,
    pub solo_ticks: u32,
    pub assigned: usize,
    pub on_site: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(super) struct ConstructionSite {
    pub(super) owner: FactionId,
    kind: BuildingKind,
    tile: (i32, i32),
    price: Resources,
    city: Option<EntityId>,
    effort: Effort,
    crew: Vec<Builder>,
}

impl ConstructionSite {
    fn friendly(&self, world: &World) -> bool {
        super::frontier::within_reach(&world.map, self.owner, self.kind, self.tile)
            && self.city.is_none_or(|id| {
                world
                    .buildings
                    .get(&id)
                    .is_some_and(|city| city.owner == self.owner)
            })
    }

    pub(super) fn center(&self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }

    pub(super) fn in_reach(&self, world: &World, worker: &Unit) -> bool {
        worker.pos.distance_sq(self.center()) <= BUILD_REACH_SQ
            && world.map.overland_connection(worker.pos, self.center())
    }
}

impl crate::TechLevels {
    pub fn city_limit(self, council: &super::Council) -> usize {
        1 + usize::from(self.civic)
            + if council.has(super::Law::FreeCities) {
                super::Law::CITY_BONUS
            } else {
                0
            }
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
            .map_or(0, |f| f.tech.city_limit(&f.council))
    }

    pub fn city_count(&self, owner: FactionId) -> usize {
        self.cities(owner).count()
    }

    fn projects(&self, owner: FactionId) -> impl Iterator<Item = &ConstructionSite> {
        self.construction
            .iter()
            .filter(move |site| site.owner == owner)
    }

    pub fn construction_sites(
        &self,
        owner: FactionId,
    ) -> impl Iterator<Item = (BuildingKind, (i32, i32), u32)> + '_ {
        self.projects(owner)
            .map(|site| (site.kind, site.tile, site.effort.ticks(1)))
    }

    pub fn building_work(&self, owner: FactionId) -> impl Iterator<Item = BuildingWork> + '_ {
        self.projects(owner)
            .filter_map(move |site| site.status(self))
    }

    pub(super) fn construction_tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.construction
            .iter()
            .map(|site| site.tile)
            .chain(self.commissions.values().map(|job| job.tile))
    }

    pub(super) fn pending_wells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.construction
            .iter()
            .filter(|s| s.kind == BuildingKind::OilWell)
            .map(|s| s.tile)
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

    pub(super) fn city_site(
        &self,
        owner: FactionId,
        tile: (i32, i32),
    ) -> Result<(), super::PlacementBlock> {
        if self.reserved_count(owner, BuildingKind::City) >= self.city_limit(owner) {
            return Err(super::PlacementBlock::CityLimit);
        }
        let pos = Vec2::from_tile(tile.0, tile.1);
        let min_sq = i64::from(CITY_SPACING).pow(2);
        let clear = self
            .buildings
            .values()
            .filter(|b| b.kind == BuildingKind::City)
            .all(|city| city.center().distance_sq(pos) >= min_sq)
            && self
                .construction
                .iter()
                .filter(|site| site.kind == BuildingKind::City)
                .all(|site| Vec2::from_tile(site.tile.0, site.tile.1).distance_sq(pos) >= min_sq);
        clear
            .then_some(())
            .ok_or(super::PlacementBlock::CitySpacing {
                tiles: CITY_SPACING / FIXED_SCALE,
            })
    }

    pub(super) fn nearby_city(&self, owner: FactionId, tile: (i32, i32)) -> Option<EntityId> {
        let pos = Vec2::from_tile(tile.0, tile.1);
        self.cities(owner)
            .filter(|b| self.map.same_landmass(tile, b.tile))
            .map(|b| (b.center().distance_sq(pos), b.id))
            .filter(|(distance, _)| *distance <= i64::from(CITY_ECONOMIC_RADIUS).pow(2))
            .min()
            .map(|(_, id)| id)
    }

    pub(super) fn district_reserved(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        city: EntityId,
    ) -> bool {
        self.buildings
            .values()
            .any(|b| b.owner == owner && b.kind == kind && b.economic_city == Some(city))
            || self
                .construction
                .iter()
                .any(|s| s.owner == owner && s.kind == kind && s.city == Some(city))
    }

    pub fn building_cost(&self, owner: FactionId, kind: BuildingKind) -> Resources {
        let mut price = kind.spec().cost;
        if kind == BuildingKind::City {
            let added = 50 * self.reserved_count(owner, kind) as i32;
            price.food += added;
            price.timber += added;
        } else if kind == BuildingKind::Market {
            price.timber += 30 * self.reserved_count(owner, kind) as i32;
        }
        let Some(faction) = self.factions.get(&owner) else {
            return price;
        };
        if kind == BuildingKind::City && faction.council.has(super::Law::FreeCities) {
            price = price.scaled_percent(100 - super::Law::CITY_DISCOUNT);
        }
        if faction.council.has(super::Law::PublicWorks) && kind != BuildingKind::Wonder {
            price = price.scaled_percent(100 - super::Law::BUILD_DISCOUNT);
        }
        price
    }

    fn build_quote(
        &self,
        owner: FactionId,
        builder: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Option<(Resources, u32, Builder)> {
        let worker = self.builder_candidate(owner, builder)?;
        if !self.can_place_building(owner, kind, tile) {
            return None;
        }
        let duration = kind.construction_ticks()?;
        let price = self.site_cost(owner, kind, tile);
        self.factions[&owner]
            .resources
            .can_afford(price)
            .then_some((price, duration, Builder::new(worker)))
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
        let Some((price, ticks_left, lead)) = self.build_quote(owner, builder, kind, tile) else {
            return;
        };
        let city = self.economic_city_for(owner, kind, tile);
        if let Some(faction) = self.factions.get_mut(&owner)
            && faction.resources.spend(price)
        {
            self.issue_order(
                builder,
                Order::Construct,
                Some(Vec2::from_tile(tile.0, tile.1)),
            );
            self.construction.push(ConstructionSite {
                owner,
                kind,
                tile,
                price,
                city,
                effort: Effort::from_ticks(ticks_left),
                crew: vec![lead],
            });
        }
    }

    pub(super) fn step_construction(&mut self, report: &mut super::TickReport) {
        let mut sites = std::mem::take(&mut self.construction);
        let mut changed = false;
        sites.retain_mut(|site| {
            site.retain_builders(self);
            if site.crew.is_empty() || !site.friendly(self) {
                if let Some(faction) = self.factions.get_mut(&site.owner) {
                    faction.resources.refund(site.price);
                    report
                        .events
                        .push((site.owner, super::Event::Refunded(site.kind)));
                }
            } else if site.advance(self) {
                self.complete_site(site, report);
                changed = true;
            } else {
                return true;
            }
            site.release(self);
            false
        });
        self.construction = sites;
        if changed {
            self.recompute_borders();
        }
    }

    fn complete_site(&mut self, site: &ConstructionSite, report: &mut super::TickReport) {
        let id = self.spawn_building(site.owner, site.kind, site.tile);
        report
            .events
            .push((site.owner, super::Event::Constructed(id)));
        if let Some(building) = self.buildings.get_mut(&id) {
            building.economic_city = site.city;
        }
        if site.kind == BuildingKind::Market
            && let Some(faction) = self.factions.get_mut(&site.owner)
        {
            faction.resources.wealth += 30;
        }
    }
}

#[cfg(test)]
mod tests {
    mod crews;
    use super::*;
    use crate::{Command, TICKS_PER_SECOND, TechTrack};
    const CITY_BUILD_TICKS: u32 = BuildingKind::City.construction_ticks().unwrap();
    const MARKET_BUILD_TICKS: u32 = BuildingKind::Market.construction_ticks().unwrap();

    fn worker_at(world: &mut World, owner: FactionId, tile: (i32, i32)) -> EntityId {
        world.spawn_unit(owner, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1))
    }

    fn elapse(world: &mut World, ticks: u32) {
        for _ in 0..ticks {
            world.step(&[]);
        }
    }

    #[test]
    fn work_reports_travel_without_spending_build_ticks_and_only_shows_owned_projects() {
        let mut world = World::new_skirmish(7, &["Rome", "Shore"]);
        let owner = FactionId(0);
        let builder = worker_at(&mut world, owner, (8, 8));
        let kind = BuildingKind::Market;
        world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
        let tile = (11, 9);
        let command = Command::Construct {
            builder,
            kind,
            tile,
        };
        world.apply_command(owner, &command);
        let work = |w: &World| w.building_work(owner).next().unwrap();
        assert_eq!(
            work(&world),
            BuildingWork {
                builder,
                kind,
                ticks_left: MARKET_BUILD_TICKS,
                tile,
                solo_ticks: MARKET_BUILD_TICKS,
                assigned: 1,
                on_site: 0
            }
        );
        assert!(world.building_work(FactionId(1)).next().is_none());
        for _ in 0..10 * TICKS_PER_SECOND {
            if work(&world).on_site == 1 {
                break;
            }
            world.step(&[]);
        }
        assert_eq!(work(&world).on_site, 1);
        assert_eq!(work(&world).ticks_left, MARKET_BUILD_TICKS);
        elapse(&mut world, MARKET_BUILD_TICKS);
        assert!(world.building_work(owner).next().is_none());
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
