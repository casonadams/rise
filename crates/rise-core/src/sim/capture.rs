use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::World;
use crate::fixed::FIXED_SCALE;
use crate::types::{BuildingKind, EntityId, FactionId, TICKS_PER_SECOND, UnitKind};

const CAPTURE_RADIUS: i32 = 5 * FIXED_SCALE;
const ASSIMILATION_TICKS: u64 = 120 * TICKS_PER_SECOND as u64;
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

pub(super) const fn is_capture_infantry(kind: UnitKind) -> bool {
    matches!(kind, UnitKind::Hoplite | UnitKind::Slinger)
}

pub(crate) fn in_capture_range(center: crate::Vec2, position: crate::Vec2) -> bool {
    position.distance(center) <= CAPTURE_RADIUS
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
        (city.owner == viewer
            || matches!(status, CityStatus::Occupied { occupier, .. } if occupier == viewer)
            || self.visibility_at(viewer, city.tile.0, city.tile.1) == crate::Visibility::Visible)
            .then_some(status)
    }

    pub fn is_capital(&self, id: EntityId) -> bool {
        self.capitals.values().any(|&capital| capital == id)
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
            city.queue.clear();
            city.rally_point = None;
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
        if changed {
            self.recompute_borders();
            self.recompute_vision();
        }
    }

    fn strongest_city_contender(&self, pos: crate::fixed::Vec2) -> Option<FactionId> {
        let mut strength = BTreeMap::<FactionId, (u32, bool)>::new();
        for unit in self.units.values().filter(|u| {
            u.hp > 0
                && u.kind.is_combatant()
                && in_capture_range(pos, u.pos)
                && self.factions.get(&u.owner).is_some_and(|f| !f.defeated)
        }) {
            let entry = strength.entry(unit.owner).or_default();
            entry.0 += 1;
            entry.1 |= is_capture_infantry(unit.kind);
        }
        let max = strength.values().map(|s| s.0).max()?;
        let mut strongest = strength.iter().filter(|(_, s)| s.0 == max);
        let (&faction, &(_, infantry)) = strongest.next()?;
        (infantry && strongest.next().is_none()).then_some(faction)
    }

    fn resolve_city_capture(&mut self, id: EntityId, started_sieges: &mut Vec<EntityId>) -> bool {
        let Some(city) = self.buildings.get(&id) else {
            return false;
        };
        let owner = city.owner;
        let contender = self.strongest_city_contender(city.center());
        let status = self.city_statuses[&id];
        let can_secure = match status {
            CityStatus::Occupied { occupier, .. } => contender != Some(occupier),
            CityStatus::Breached => contender != Some(owner),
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
            .capitals
            .iter()
            .find_map(|(&f, &capital)| (capital == id && !self.factions[&f].defeated).then_some(f));
        if faction == owner || original == Some(faction) {
            self.restore_city(id, faction);
            if original == Some(faction) {
                self.sieges.remove(&id);
            }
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
                self.sieges.insert(
                    id,
                    CapitalSiege {
                        city: id,
                        defender,
                        occupier: faction,
                        remaining_ticks: CAPITAL_HOLD_TICKS,
                    },
                );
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
            city.queue.clear();
            city.rally_point = None;
        }
        if let Some(faction) = self.factions.get_mut(&siege.defender) {
            faction.defeated = true;
        }
        self.remove_faction_garrisons(siege.defender);
        self.units.retain(|_, unit| unit.owner != siege.defender);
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
        world.step_single_unit(second);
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
    fn breached_city_tile_stays_neutral_with_overlapping_border() {
        let mut world = World::new_skirmish(436, &["A", "B"]);
        let city = world.capitals[&FactionId(1)];
        let (x, y) = world.buildings[&city].tile;
        world.spawn_building(FactionId(0), BuildingKind::City, (x + 2, y));
        world.breach_city(city);
        assert_eq!(world.map.owner_at(x, y), None);
    }
}
