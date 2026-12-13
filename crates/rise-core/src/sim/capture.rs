use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::World;
use crate::fixed::FIXED_SCALE;
use crate::types::{BuildingKind, EntityId, FactionId, TICKS_PER_SECOND, UnitKind};

pub const CAPTURE_RADIUS: i32 = 5 * FIXED_SCALE;
pub(super) const ASSIMILATION_TICKS: u64 = 120 * TICKS_PER_SECOND as u64;
const CAPITAL_HOLD_TICKS: u64 = 180 * TICKS_PER_SECOND as u64;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityStatus {
    Secure,
    Breached,
    Occupied {
        occupier: FactionId,
        remaining_ticks: u64,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapitalSiege {
    pub city: EntityId,
    pub defender: FactionId,
    pub occupier: FactionId,
    pub remaining_ticks: u64,
}

impl CapitalSiege {
    const fn new(city: EntityId, defender: FactionId, occupier: FactionId) -> Self {
        Self {
            city,
            defender,
            occupier,
            remaining_ticks: CAPITAL_HOLD_TICKS,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptureReport {
    pub status: CityStatus,
    pub troops: usize,
    pub infantry: usize,
    pub strongest_rival: usize,
    pub eligible: bool,
}

impl UnitKind {
    pub const fn can_capture(self) -> bool {
        matches!(self, Self::Hoplite | Self::Slinger)
    }
}

pub(crate) fn in_capture_range(center: crate::Vec2, position: crate::Vec2) -> bool {
    position.distance(center) <= CAPTURE_RADIUS
}

#[derive(Default)]
struct Contingent {
    count: usize,
    infantry: BTreeMap<FactionId, usize>,
}

impl Contingent {
    fn add(&mut self, unit: &super::Unit) {
        self.count += 1;
        if unit.kind.can_capture() {
            *self.infantry.entry(unit.owner).or_default() += 1;
        }
    }

    fn lead(&self) -> Option<FactionId> {
        self.infantry
            .iter()
            .max_by_key(|&(&id, &count)| (count, std::cmp::Reverse(id)))
            .map(|(&owner, _)| owner)
    }
}

impl World {
    pub fn city_status(&self, id: EntityId) -> Option<CityStatus> {
        self.buildings
            .get(&id)
            .filter(|b| b.kind == BuildingKind::City)
            .map(|_| {
                self.city_statuses
                    .get(&id)
                    .copied()
                    .unwrap_or(CityStatus::Secure)
            })
    }

    pub fn visible_city_status(&self, viewer: FactionId, id: EntityId) -> Option<CityStatus> {
        let city = self.buildings.get(&id)?;
        let status = self.city_status(id)?;
        (self.allied(city.owner,viewer)
            || matches!(status, CityStatus::Occupied { occupier, .. } if self.allied(occupier,viewer))
            || self.visibility_at(viewer, city.tile.0, city.tile.1) == crate::Visibility::Visible)
            .then_some(status)
    }

    pub(super) fn active_capitals(&self) -> impl Iterator<Item = (FactionId, EntityId)> + '_ {
        self.capitals.iter().filter_map(|(&owner, &city)| {
            (!self.factions[&owner].defeated).then_some((owner, city))
        })
    }

    pub fn is_capital(&self, id: EntityId) -> bool {
        self.active_capitals().any(|(_, capital)| capital == id)
    }

    pub fn capital_sieges(&self) -> impl Iterator<Item = CapitalSiege> + '_ {
        self.sieges.values().copied()
    }

    pub(super) fn city_usable(&self, id: EntityId) -> bool {
        !self.city_statuses.contains_key(&id)
    }

    pub(super) fn breach_city(&mut self, id: EntityId) {
        self.eject_garrison(id, super::garrison::ReleaseMode::Forced);
        if let Some(city) = self.buildings.get_mut(&id) {
            city.hp = 0;
            city.reset_production();
            self.city_statuses.insert(id, CityStatus::Breached);
        }
        self.recompute_borders();
        self.recompute_vision();
    }

    pub(super) fn step_captures(&mut self) {
        let cities: Vec<_> = self.city_statuses.keys().copied().collect();
        let mut started_sieges = Vec::new();
        let mut changed = false;
        for id in cities {
            changed |= self.resolve_city_capture(id, &mut started_sieges);
        }
        let siege_ids: Vec<_> = self.sieges.keys().copied().collect();
        for id in siege_ids {
            if !started_sieges.contains(&id) {
                changed |= self.advance_capital_siege(id);
            }
        }
        self.inherit_capital_sieges();
        if changed {
            self.recompute_borders();
            self.recompute_vision();
        }
    }

    fn inherit_capital_sieges(&mut self) {
        for (&defender, &city) in &self.capitals {
            if let Some(capital) = self.buildings.get(&city)
                && !self.allied(capital.owner, defender)
                && !self.factions[&defender].defeated
            {
                self.sieges
                    .entry(city)
                    .or_insert_with(|| CapitalSiege::new(city, defender, capital.owner));
            }
        }
    }

    fn protected_city(&self, owner: FactionId, state: CityStatus, contender: FactionId) -> bool {
        self.at_peace(owner, contender)
            || matches!(state,CityStatus::Occupied{occupier,..} if self.at_peace(occupier,contender))
    }

    fn contenders(
        &self,
        city: &super::Building,
        status: CityStatus,
        include: impl Fn(&super::Unit) -> bool,
    ) -> BTreeMap<super::teams::Side, Contingent> {
        let mut strength = BTreeMap::<super::teams::Side, Contingent>::new();
        for unit in self.units.values().filter(|u| {
            u.hp > 0
                && u.kind.is_land_combatant()
                && !self.embarked(u)
                && in_capture_range(city.center(), u.pos)
                && !self.protected_city(city.owner, status, u.owner)
                && self.factions.get(&u.owner).is_some_and(|f| !f.defeated)
                && include(u)
        }) {
            strength
                .entry(self.settings.teams.side(unit.owner))
                .or_default()
                .add(unit);
        }
        strength
    }

    pub fn capture_report(&self, viewer: FactionId, id: EntityId) -> Option<CaptureReport> {
        let status = self.visible_city_status(viewer, id)?;
        if status == CityStatus::Secure {
            return None;
        }
        let city = self.buildings.get(&id)?;
        let mut sides = self.contenders(city, status, |unit| {
            let (x, y) = unit.pos.to_tile();
            unit.owner == viewer || self.visibility_at(viewer, x, y) == crate::Visibility::Visible
        });
        let ours = sides
            .remove(&self.settings.teams.side(viewer))
            .unwrap_or_default();
        Some(CaptureReport {
            status,
            troops: ours.count,
            infantry: ours.infantry.values().sum(),
            strongest_rival: sides
                .values()
                .map(|side| side.count)
                .max()
                .unwrap_or_default(),
            eligible: !self.protected_city(city.owner, status, viewer),
        })
    }

    fn strongest_city_contender(
        &self,
        city: &super::Building,
        status: CityStatus,
    ) -> Option<FactionId> {
        let strength = self.contenders(city, status, |_| true);
        let max = strength.values().map(|side| side.count).max()?;
        let mut strongest = strength.values().filter(|side| side.count == max);
        let winner = strongest.next()?;
        if strongest.next().is_some() {
            return None;
        }
        winner.lead()
    }

    fn resolve_city_capture(&mut self, id: EntityId, started_sieges: &mut Vec<EntityId>) -> bool {
        let Some(city) = self.buildings.get(&id) else {
            return false;
        };
        let owner = city.owner;
        let status = self.city_statuses[&id];
        let contender = self.strongest_city_contender(city, status);
        let can_secure = match status {
            CityStatus::Occupied { occupier, .. } => {
                contender.is_some_and(|id| !self.allied(id, occupier))
            }
            CityStatus::Breached => true,
            CityStatus::Secure => false,
        };
        if let Some(faction) = contender
            && can_secure
        {
            self.secure_city(id, owner, faction, started_sieges);
            return true;
        }
        if let CityStatus::Occupied {
            occupier,
            remaining_ticks,
        } = status
        {
            if remaining_ticks <= 1 {
                return self.restore_city(id, occupier);
            }
            self.city_statuses.insert(
                id,
                CityStatus::Occupied {
                    occupier,
                    remaining_ticks: remaining_ticks - 1,
                },
            );
        }
        false
    }

    fn secure_city(
        &mut self,
        id: EntityId,
        owner: FactionId,
        faction: FactionId,
        started_sieges: &mut Vec<EntityId>,
    ) {
        let original = self
            .active_capitals()
            .find_map(|(f, capital)| (capital == id).then_some(f));
        if let Some(defender) = original.filter(|&id| self.allied(id, faction)) {
            self.restore_city(id, defender);
            self.sieges.remove(&id);
        } else if self.allied(faction, owner) {
            self.restore_city(id, owner);
        } else {
            self.city_statuses.insert(
                id,
                CityStatus::Occupied {
                    occupier: faction,
                    remaining_ticks: ASSIMILATION_TICKS,
                },
            );
            if let Some(defender) = original {
                started_sieges.push(id);
                self.sieges
                    .insert(id, CapitalSiege::new(id, defender, faction));
            }
        }
    }

    fn restore_city(&mut self, id: EntityId, owner: FactionId) -> bool {
        let Some(city) = self.buildings.get_mut(&id) else {
            return false;
        };
        city.owner = owner;
        city.hp = BuildingKind::City.spec().max_hp / 4;
        self.city_statuses.remove(&id);
        true
    }

    fn advance_capital_siege(&mut self, id: EntityId) -> bool {
        let Some(siege) = self.sieges.get_mut(&id) else {
            return false;
        };
        if siege.remaining_ticks > 1 {
            siege.remaining_ticks -= 1;
            return false;
        }
        let siege = *siege;
        for city in self
            .buildings
            .values_mut()
            .filter(|b| b.kind == BuildingKind::City && b.owner == siege.defender)
        {
            city.owner = siege.occupier;
            city.reset_production();
        }
        self.eliminate(siege.defender);
        for status in self.city_statuses.values_mut() {
            if matches!(*status, CityStatus::Occupied { occupier, .. } if occupier == siege.defender)
            {
                *status = CityStatus::Breached;
            }
        }
        self.sieges.retain(|_, other| {
            other.defender != siege.defender && other.occupier != siege.defender
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Command, Order};

    fn setup() -> (World, EntityId) {
        let mut world = World::new_skirmish(123, &["A", "B", "C"]);
        let city = world.capitals[&FactionId(1)];
        world.units.clear();
        (world, city)
    }

    #[test]
    fn a_relief_force_can_reclaim_an_unoccupied_breach() {
        let (mut world, city) = setup();
        let owner = world.buildings[&city].owner;
        let position = world.buildings[&city].center();
        world.breach_city(city);
        world.step(&[]);
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        world.spawn_unit(owner, UnitKind::Hoplite, position);
        world.step(&[]);
        assert_eq!(world.city_status(city), Some(CityStatus::Secure));
        assert!(world.buildings[&city].hp > 0);
        let (x, y) = position.to_tile();
        assert_eq!(world.map.owner_at(x, y), Some(owner));
    }

    #[test]
    fn a_capture_report_counts_only_contending_troops_in_sight_and_at_the_gate() {
        let (mut world, city) = setup();
        let home = FactionId(0);
        let rival = FactionId(1);
        let third = FactionId(2);
        let pos = world.buildings[&city].center();
        let edge = crate::Vec2::new(pos.x - CAPTURE_RADIUS, pos.y);
        let outside = crate::Vec2::new(edge.x - 1, pos.y);
        world.breach_city(city);
        world.spawn_unit(home, UnitKind::Hoplite, pos);
        world.spawn_unit(home, UnitKind::Cavalry, pos);
        world.spawn_unit(home, UnitKind::Slinger, outside);
        world.spawn_unit(home, UnitKind::Citizen, pos);
        world.spawn_unit(rival, UnitKind::Slinger, pos);
        world.spawn_unit(rival, UnitKind::Cavalry, edge);
        world.spawn_unit(third, UnitKind::Hoplite, pos);
        let (x, y) = pos.to_tile();
        let reveal = |w: &mut World, radius| {
            w.vision
                .get_mut(&home)
                .unwrap()
                .reveal_circle(&w.map, x, y, radius)
        };
        assert_eq!(world.capture_report(home, city), None);
        reveal(&mut world, 1);
        let report = world.capture_report(home, city).unwrap();
        assert_eq!(
            (report.troops, report.infantry, report.strongest_rival),
            (2, 1, 1)
        );
        reveal(&mut world, CAPTURE_RADIUS / FIXED_SCALE);
        assert_eq!(world.capture_report(home, city).unwrap().strongest_rival, 2);
        world.step_captures();
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        world.spawn_unit(home, UnitKind::Hoplite, edge);
        world.step_captures();
        assert!(matches!(world.capture_report(home,city).unwrap().status,
            CityStatus::Occupied{occupier,..} if occupier==home));
    }

    #[test]
    fn strongest_requires_infantry_and_ties_block_capture() {
        let (mut world, city) = setup();
        let pos = world.buildings[&city].center();
        world.breach_city(city);
        let siege = world.spawn_unit(FactionId(0), UnitKind::Siege, pos);
        world.step_captures();
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        let infantry = world.spawn_unit(FactionId(2), UnitKind::Hoplite, pos);
        world.step_captures();
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        let cavalry = world.spawn_unit(FactionId(0), UnitKind::Cavalry, pos);
        world.step_captures();
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        world.units.remove(&cavalry);
        world.units.remove(&siege);
        world.step_captures();
        assert_eq!(
            world.city_status(city),
            Some(CityStatus::Occupied {
                occupier: FactionId(2),
                remaining_ticks: ASSIMILATION_TICKS
            })
        );
        world.units.remove(&infantry);
        world.spawn_unit(FactionId(1), UnitKind::Slinger, pos);
        world.step_captures();
        assert_eq!(world.city_status(city), Some(CityStatus::Secure));
        assert_eq!(world.capital_sieges().count(), 0);
        assert_eq!(world.buildings[&city].owner, FactionId(1));
    }

    #[test]
    fn assimilation_restores_border_but_capital_deadline_defeats_later() {
        let (mut world, city) = setup();
        let pos = world.buildings[&city].center();
        let tile = world.buildings[&city].tile;
        world.breach_city(city);
        assert_ne!(world.map.owner_at(tile.0, tile.1), Some(FactionId(1)));
        world.spawn_unit(FactionId(0), UnitKind::Hoplite, pos);
        world.step_captures();
        for _ in 0..ASSIMILATION_TICKS {
            world.step_captures();
        }
        assert_eq!(world.buildings[&city].owner, FactionId(0));
        assert_eq!(world.city_status(city), Some(CityStatus::Secure));
        assert_eq!(world.map.owner_at(tile.0, tile.1), Some(FactionId(0)));
        world.update_victory();
        assert!(!world.factions[&FactionId(1)].defeated);
        for _ in 0..(CAPITAL_HOLD_TICKS - ASSIMILATION_TICKS) {
            world.step_captures();
        }
        assert!(world.factions[&FactionId(1)].defeated);
    }

    #[test]
    fn post_assimilation_breach_does_not_cancel_siege_but_recapture_does() {
        let (mut world, city) = setup();
        let pos = world.buildings[&city].center();
        world.breach_city(city);
        let invader = world.spawn_unit(FactionId(0), UnitKind::Hoplite, pos);
        world.step_captures();
        for _ in 0..ASSIMILATION_TICKS {
            world.step_captures();
        }
        world.units.remove(&invader);
        world.breach_city(city);
        world.step_captures();
        assert_eq!(world.capital_sieges().count(), 1);
        world.spawn_unit(FactionId(1), UnitKind::Hoplite, pos);
        world.step_captures();
        assert_eq!(world.buildings[&city].owner, FactionId(1));
        assert_eq!(world.city_status(city), Some(CityStatus::Secure));
        assert_eq!(world.capital_sieges().count(), 0);
    }

    #[test]
    fn a_retired_capital_stops_promising_another_conquest() {
        let (mut world, city) = setup();
        let observer = FactionId(2);
        let pos = world.buildings[&city].center();
        let scout = world.spawn_unit(observer, UnitKind::Scout, pos);
        world.recompute_vision();
        world.units.remove(&scout);
        world.recompute_vision();
        assert!(
            world
                .known_buildings(observer)
                .any(|b| b.id == city && b.capital)
        );
        world.breach_city(city);
        world.spawn_unit(FactionId(0), UnitKind::Hoplite, pos);
        world.step_captures();
        for _ in 0..CAPITAL_HOLD_TICKS {
            world.step_captures();
        }
        assert!(world.factions[&FactionId(1)].defeated);
        assert!(!world.is_capital(city));
        for viewer in [FactionId(0), observer] {
            assert!(
                world
                    .known_buildings(viewer)
                    .any(|b| b.id == city && !b.capital)
            );
        }
    }

    #[test]
    fn third_party_restarts_siege_and_attack_order_approaches_breach() {
        let (mut world, city) = setup();
        let pos = world.buildings[&city].center();
        world.breach_city(city);
        let first = world.spawn_unit(FactionId(0), UnitKind::Hoplite, pos);
        world.step_captures();
        world.step_captures();
        world.units.remove(&first);
        let second = world.spawn_unit(FactionId(2), UnitKind::Slinger, pos);
        world.step_captures();
        let siege = world.capital_sieges().next().unwrap();
        assert_eq!(
            (siege.occupier, siege.remaining_ticks),
            (FactionId(2), CAPITAL_HOLD_TICKS)
        );
        world.units.get_mut(&second).unwrap().pos.x += 7 * FIXED_SCALE;
        world.recompute_vision();
        world.apply_command(
            FactionId(2),
            &Command::Attack {
                units: vec![second],
                target: city,
            },
        );
        let before = world.units[&second].pos.distance(pos);
        world.step_single_unit(second, &mut crate::sim::TickReport::default());
        assert!(world.units[&second].pos.distance(pos) < before);
        assert_eq!(world.units[&second].order, Order::Attack(city));
    }
}

#[cfg(test)]
mod concurrency_tests {
    use super::*;

    #[test]
    fn annexation_preserves_third_party_claim_and_clears_defeated_army() {
        let mut world = World::new_skirmish(435, &["A", "B", "C"]);
        world.units.clear();
        let defender = FactionId(1);
        let capital = world.capitals[&defender];
        let extra = world.spawn_building(defender, BuildingKind::City, (20, 20));
        world.breach_city(extra);
        let pos = world.buildings[&extra].center();
        world.spawn_unit(FactionId(2), UnitKind::Hoplite, pos);
        world.step_captures();
        let claim = world.city_status(extra);
        world.spawn_unit(defender, UnitKind::Hoplite, pos);
        world.sieges.insert(
            capital,
            CapitalSiege {
                city: capital,
                defender,
                occupier: FactionId(0),
                remaining_ticks: 1,
            },
        );
        world.advance_capital_siege(capital);
        assert_eq!(world.buildings[&extra].owner, FactionId(0));
        assert_eq!(world.city_status(extra), claim);
        assert!(world.units.values().all(|unit| unit.owner != defender));
    }

    #[test]
    fn annexing_an_occupier_gives_the_original_defender_a_new_deadline() {
        let mut world = World::new_skirmish(413, &["A", "B", "C"]);
        let original = FactionId(0);
        let occupier = FactionId(1);
        let conqueror = FactionId(2);
        let home = world.capitals[&original];
        world.buildings.get_mut(&home).unwrap().owner = occupier;
        for (defender, occupier, remaining_ticks) in
            [(original, occupier, 5), (occupier, conqueror, 1)]
        {
            let city = world.capitals[&defender];
            world.sieges.insert(
                city,
                CapitalSiege {
                    city,
                    defender,
                    occupier,
                    remaining_ticks,
                },
            );
        }
        world.step(&[]);
        assert!(!world.factions[&original].defeated);
        assert_eq!(world.buildings[&home].owner, conqueror);
        let siege = world.capital_sieges().next().unwrap();
        assert_eq!(
            (siege.defender, siege.occupier, siege.remaining_ticks),
            (original, conqueror, CAPITAL_HOLD_TICKS)
        );
        assert_eq!(world.winner, None);
    }

    #[test]
    fn breached_city_tile_stays_neutral_with_overlapping_border() {
        let mut world = World::new_skirmish(436, &["A", "B"]);
        let city = world.capitals[&FactionId(1)];
        let (x, y) = world.buildings[&city].tile;
        world.spawn_building(FactionId(0), BuildingKind::City, (x + 2, y));
        world.breach_city(city);
        assert_eq!(world.map.owner_at(x, y), None);
    }
}
