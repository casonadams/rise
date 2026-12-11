use std::collections::BTreeSet;

use super::{CityStatus, Unit, World};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::types::{
    BuildingKind, EntityId, FactionId, GarrisonAssignment, Order, ShelterOrder, UnitKind,
};

const CAPACITY: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReleaseMode {
    RestoreAssignment,
    Forced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GarrisonStatus {
    pub occupied: usize,
    pub capacity: usize,
}

fn saved_assignment(order: Order) -> Option<GarrisonAssignment> {
    match order {
        Order::Work(id) => Some(GarrisonAssignment::Work(id)),
        Order::Gather(id) => Some(GarrisonAssignment::Gather(id)),
        Order::Garrison { resume, .. } => resume,
        Order::Idle
        | Order::MoveTo(_)
        | Order::Attack(_)
        | Order::AttackMove { .. }
        | Order::Construct
        | Order::Trade(_)
        | Order::DeployMerchant { .. } => None,
    }
}

impl World {
    pub(super) fn apply_shelter_order(
        &mut self,
        actor: FactionId,
        city: EntityId,
        order: &ShelterOrder,
    ) {
        match order {
            ShelterOrder::Enter(units) => self.order_garrison(actor, units, city),
            ShelterOrder::Release => self.order_ungarrison(actor, city),
        }
    }

    pub fn city_garrison(&self, id: EntityId) -> Option<GarrisonStatus> {
        (self.city_status(id) == Some(CityStatus::Secure)
            && self.buildings.get(&id).is_some_and(|city| city.hp > 0))
        .then(|| GarrisonStatus {
            occupied: self.garrisons.get(&id).map_or(0, |units| units.len()),
            capacity: CAPACITY,
        })
    }

    fn friendly_shelter(&self, owner: FactionId, city: EntityId) -> bool {
        self.city_garrison(city).is_some()
            && self
                .buildings
                .get(&city)
                .is_some_and(|b| b.owner == owner && b.kind == BuildingKind::City)
    }

    fn order_garrison(&mut self, actor: FactionId, units: &[EntityId], city: EntityId) {
        if !self.friendly_shelter(actor, city)
            || self
                .city_garrison(city)
                .is_some_and(|status| status.occupied >= status.capacity)
        {
            return;
        }
        for id in units {
            if let Some(unit) = self.units.get_mut(id)
                && unit.owner == actor
                && unit.kind == UnitKind::Citizen
                && unit.hp > 0
            {
                unit.order = Order::Garrison {
                    city,
                    resume: saved_assignment(unit.order),
                };
            }
        }
    }

    pub(super) fn step_garrison(
        &mut self,
        unit: &Unit,
        city: EntityId,
        resume: Option<GarrisonAssignment>,
    ) {
        if unit.hp <= 0 {
            return;
        }
        if !self.friendly_shelter(unit.owner, city) {
            self.resume_garrison_assignment(unit.id, unit.owner, resume);
            return;
        }
        let center = self.buildings[&city].center();
        if unit.pos.distance_sq(center) > i64::from(FIXED_SCALE).pow(2) {
            let next = unit.pos.step_toward(center, self.effective_speed(unit));
            if let Some(worker) = self.units.get_mut(&unit.id) {
                worker.pos = next;
            }
            return;
        }
        if self
            .city_garrison(city)
            .is_some_and(|status| status.occupied >= status.capacity)
        {
            self.resume_garrison_assignment(unit.id, unit.owner, resume);
            return;
        }
        if let Some(mut worker) = self.units.remove(&unit.id) {
            worker.order = match resume {
                Some(GarrisonAssignment::Work(id)) => Order::Work(id),
                Some(GarrisonAssignment::Gather(id)) => Order::Gather(id),
                None => Order::Idle,
            };
            self.garrisons
                .entry(city)
                .or_default()
                .insert(worker.id, worker);
        }
    }

    fn order_ungarrison(&mut self, actor: FactionId, city: EntityId) {
        if self.friendly_shelter(actor, city) {
            self.eject_garrison(city, ReleaseMode::RestoreAssignment);
        }
    }

    pub(super) fn eject_garrison(&mut self, city: EntityId, mode: ReleaseMode) {
        let Some(units) = self.garrisons.remove(&city) else {
            return;
        };
        let origin = self.buildings.get(&city).map_or_else(
            || {
                units
                    .values()
                    .next()
                    .map_or((0, 0), |unit| unit.pos.to_tile())
            },
            |building| building.tile,
        );
        let mut occupied: BTreeSet<_> = self
            .buildings
            .values()
            .map(|b| b.tile)
            .chain(self.units.values().map(|u| u.pos.to_tile()))
            .collect();
        for (_, mut unit) in units {
            let max_radius = self.map.width.max(self.map.height);
            let tile = (0..=max_radius)
                .find_map(|radius| {
                    let (ox, oy) = origin;
                    (oy - radius..=oy + radius)
                        .flat_map(|y| {
                            (ox - radius..=ox + radius).filter_map(move |x| {
                                ((x - ox).abs().max((y - oy).abs()) == radius).then_some((x, y))
                            })
                        })
                        .find(|&(x, y)| self.map.is_passable(x, y) && !occupied.contains(&(x, y)))
                })
                .unwrap_or(origin);
            occupied.insert(tile);
            unit.pos = Vec2::from_tile(tile.0, tile.1);
            let assignment = saved_assignment(unit.order);
            unit.order = Order::Idle;
            let id = unit.id;
            let owner = unit.owner;
            self.units.insert(id, unit);
            if mode == ReleaseMode::RestoreAssignment {
                self.resume_garrison_assignment(id, owner, assignment);
            }
        }
    }

    fn resume_garrison_assignment(
        &mut self,
        id: EntityId,
        owner: FactionId,
        assignment: Option<GarrisonAssignment>,
    ) {
        if let Some(unit) = self.units.get_mut(&id) {
            unit.order = Order::Idle;
        }
        match assignment {
            Some(GarrisonAssignment::Work(building)) => self.order_work(owner, &[id], building),
            Some(GarrisonAssignment::Gather(node))
                if self.nodes.get(&node).is_some_and(|n| n.remaining > 0) =>
            {
                self.order_gather(owner, &[id], node)
            }
            _ => {}
        }
    }

    pub(super) fn remove_faction_garrisons(&mut self, owner: FactionId) {
        self.garrisons.retain(|_, units| {
            units.retain(|_, unit| unit.owner != owner);
            !units.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Command;

    fn setup() -> (World, FactionId, EntityId, EntityId) {
        let world = World::new_skirmish(123, &["A", "B"]);
        let owner = FactionId(0);
        let city = world.capitals[&owner];
        let worker = world
            .units
            .values()
            .find(|u| u.owner == owner && matches!(u.order, Order::Work(_)))
            .unwrap()
            .id;
        (world, owner, city, worker)
    }

    fn shelter(world: &mut World, owner: FactionId, city: EntityId, worker: EntityId) {
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(vec![worker]),
            },
        )]);
        for _ in 0..500 {
            if !world.units.contains_key(&worker) {
                return;
            }
            world.step(&[]);
        }
        assert!(
            !world.units.contains_key(&worker),
            "worker did not reach city"
        );
    }

    #[test]
    fn walks_shelters_without_work_and_resumes_with_population_unchanged() {
        let (mut world, owner, city, worker) = setup();
        let original = world.units[&worker].order;
        let start = world.units[&worker].pos;
        let population = world.population_used(owner);
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(vec![worker]),
            },
        )]);
        assert!(world.units.contains_key(&worker));
        assert_ne!(world.units[&worker].pos, start);
        for _ in 0..500 {
            if !world.units.contains_key(&worker) {
                break;
            }
            world.step(&[]);
        }
        assert!(!world.units.contains_key(&worker));
        assert_eq!(world.city_garrison(city).unwrap().occupied, 1);
        assert_eq!(world.population_used(owner), population);
        let mut baseline = world.clone();
        baseline.garrisons.clear();
        for _ in 0..40 {
            world.step(&[]);
            baseline.step(&[]);
        }
        assert_eq!(
            world.factions[&owner].resources,
            baseline.factions[&owner].resources
        );
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Release,
            },
        )]);
        assert_eq!(world.units[&worker].order, original);
        assert_eq!(world.population_used(owner), population);
        assert_eq!(world.city_garrison(city).unwrap().occupied, 0);
    }

    #[test]
    fn breach_ejects_idle_before_capture_and_never_transfers_workers() {
        let (mut world, owner, city, worker) = setup();
        shelter(&mut world, owner, city, worker);
        let center = world.buildings[&city].center();
        world.buildings.get_mut(&city).unwrap().hp = 1;
        let enemy = FactionId(1);
        let attacker = world.spawn_unit(enemy, UnitKind::Hoplite, center);
        world.step(&[(
            enemy,
            Command::Attack {
                units: vec![attacker],
                target: city,
            },
        )]);
        assert_eq!(world.units[&worker].owner, owner);
        assert_eq!(world.units[&worker].order, Order::Idle);
        assert!(world.city_garrison(city).is_none());
        assert!(!world.garrisons.contains_key(&city));
    }

    #[test]
    fn capacity_is_deterministic_and_invalid_actors_cannot_issue_orders() {
        let (mut world, owner, city, _) = setup();
        let center = world.buildings[&city].center();
        let ids: Vec<_> = (0..9)
            .map(|_| world.spawn_unit(owner, UnitKind::Citizen, center))
            .collect();
        let scout = world.spawn_unit(owner, UnitKind::Scout, center);
        let foreign = world.spawn_unit(FactionId(1), UnitKind::Citizen, center);
        let mut reversed = world.clone();
        let mut selection = ids.clone();
        selection.extend([scout, foreign, ids[0]]);
        let mut reverse_selection = selection.clone();
        reverse_selection.reverse();
        world.step(&[(
            FactionId(1),
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(selection.clone()),
            },
        )]);
        assert_eq!(world.city_garrison(city).unwrap().occupied, 0);
        reversed.step(&[]);
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(selection),
            },
        )]);
        reversed.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(reverse_selection),
            },
        )]);
        assert_eq!(world.city_garrison(city).unwrap().occupied, CAPACITY);
        assert_eq!(world.garrisons, reversed.garrisons);
        assert!(world.units.contains_key(&ids[8]));
        assert!(world.units.contains_key(&scout));
        assert!(world.units.contains_key(&foreign));
        world.step(&[(
            FactionId(1),
            Command::Shelter {
                city,
                order: ShelterOrder::Release,
            },
        )]);
        assert_eq!(world.city_garrison(city).unwrap().occupied, CAPACITY);
    }

    #[test]
    fn unavailable_work_and_full_city_restore_only_eligible_assignments() {
        let (mut world, owner, city, worker) = setup();
        let Order::Work(workplace) = world.units[&worker].order else {
            unreachable!("starting worker should have an assignment");
        };
        shelter(&mut world, owner, city, worker);
        world.buildings.remove(&workplace);
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Release,
            },
        )]);
        assert_eq!(world.units[&worker].order, Order::Idle);

        let center = world.buildings[&city].center();
        let occupants: Vec<_> = (0..8)
            .map(|_| world.spawn_unit(owner, UnitKind::Citizen, center))
            .collect();
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(occupants),
            },
        )]);
        let node = *world.nodes.keys().next().unwrap();
        world.units.get_mut(&worker).unwrap().pos = center;
        world.units.get_mut(&worker).unwrap().order = Order::Gather(node);
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(vec![worker]),
            },
        )]);
        assert_eq!(world.units[&worker].order, Order::Gather(node));
    }

    #[test]
    fn lost_shelter_restores_walking_worker_and_defeat_removes_sheltered_population() {
        let (mut world, owner, city, worker) = setup();
        let original = world.units[&worker].order;
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(vec![worker]),
            },
        )]);
        world.buildings.get_mut(&city).unwrap().owner = FactionId(1);
        world.step(&[]);
        assert_eq!(world.units[&worker].order, original);

        let (mut world, owner, city, worker) = setup();
        shelter(&mut world, owner, city, worker);
        world.buildings.remove(&city);
        world.step(&[]);
        assert!(!world.garrisons.contains_key(&city));
        assert!(!world.units.contains_key(&worker));
    }
}
