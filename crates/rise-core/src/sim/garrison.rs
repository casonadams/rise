use super::{CityStatus, Unit, World};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::types::{
    BuildingKind, EntityId, FactionId, Order, ShelterOrder, UnitKind, WorkerAssignment,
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
    pub approaching: usize,
    pub capacity: usize,
}

impl GarrisonStatus {
    pub fn sheltering(self) -> usize {
        self.occupied + self.approaching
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
        self.secure_shelter(id).then(|| GarrisonStatus {
            occupied: self.sheltered_count(id),
            approaching: self.evacuees(id).count(),
            capacity: CAPACITY,
        })
    }

    pub fn town_bell_workers(&self, city: EntityId) -> Vec<EntityId> {
        let Some(status) = self.city_garrison(city) else {
            return Vec::new();
        };
        let slots = status.capacity.saturating_sub(status.sheltering());
        if slots == 0 {
            return Vec::new();
        }
        let shelter = &self.buildings[&city];
        let mut nearby = self
            .units
            .values()
            .filter(|u| u.kind == UnitKind::Citizen && u.owner == shelter.owner && u.hp > 0)
            .filter(|u| matches!(u.order, Order::Idle | Order::Gather(_) | Order::Work(_)))
            .filter(|u| self.nearby_city(u.owner, u.pos.to_tile()) == Some(city))
            .map(|u| (u.pos.distance_sq(shelter.center()), u.id))
            .collect::<Vec<_>>();
        nearby.sort_unstable();
        nearby.into_iter().take(slots).map(|(_, id)| id).collect()
    }

    fn secure_shelter(&self, city: EntityId) -> bool {
        self.city_status(city) == Some(CityStatus::Secure)
            && self
                .buildings
                .get(&city)
                .is_some_and(|b| b.kind == BuildingKind::City && b.hp > 0)
    }

    fn sheltered_count(&self, city: EntityId) -> usize {
        self.garrisons.get(&city).map_or(0, |units| units.len())
    }

    fn evacuees(
        &self,
        city: EntityId,
    ) -> impl Iterator<Item = (EntityId, Option<WorkerAssignment>)> {
        self.units.values().filter_map(move |u| {
            let Order::Garrison {
                city: target,
                resume,
            } = u.order
            else {
                return None;
            };
            (target == city).then_some((u.id, resume))
        })
    }

    fn friendly_shelter(&self, owner: FactionId, city: EntityId) -> bool {
        self.secure_shelter(city) && self.buildings[&city].owner == owner
    }

    fn order_garrison(&mut self, actor: FactionId, units: &[EntityId], city: EntityId) {
        if !self.friendly_shelter(actor, city) || self.sheltered_count(city) >= CAPACITY {
            return;
        }
        for id in units {
            if let Some(unit) = self.units.get(id)
                && unit.owner == actor
                && unit.kind == UnitKind::Citizen
                && unit.hp > 0
            {
                let order = Order::Garrison {
                    city,
                    resume: unit.order.saved_assignment(),
                };
                self.issue_order(*id, order, Some(self.buildings[&city].center()));
            }
        }
    }

    pub(super) fn step_garrison(
        &mut self,
        unit: &Unit,
        city: EntityId,
        resume: Option<WorkerAssignment>,
    ) {
        if unit.hp <= 0 {
            return;
        }
        if !self.friendly_shelter(unit.owner, city) {
            self.resume_assignment(unit.id, unit.owner, resume);
            return;
        }
        let center = self.buildings[&city].center();
        if unit.pos.distance_sq(center) > i64::from(FIXED_SCALE).pow(2) || self.embarked(unit) {
            self.advance_toward(unit, center);
            return;
        }
        if self.sheltered_count(city) >= CAPACITY {
            self.resume_assignment(unit.id, unit.owner, resume);
            return;
        }
        if let Some(mut worker) = self.units.remove(&unit.id) {
            worker.order = match resume {
                Some(WorkerAssignment::Work(id)) => Order::Work(id),
                Some(WorkerAssignment::Gather(id)) => Order::Gather(id),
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
            let returning = self.evacuees(city).collect::<Vec<_>>();
            for (id, job) in returning {
                if self.units[&id].owner == actor {
                    self.resume_assignment(id, actor, job);
                }
            }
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
        let center = Vec2::from_tile(origin.0, origin.1);
        for (_, mut unit) in units {
            unit.pos = self.deployment_position(unit.kind, center);
            let assignment = unit.order.saved_assignment();
            unit.order = Order::Idle;
            let id = unit.id;
            let owner = unit.owner;
            self.units.insert(id, unit);
            if mode == ReleaseMode::RestoreAssignment {
                self.resume_assignment(id, owner, assignment);
            }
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
    fn bell_prioritizes_local_workers_and_preserves_explicit_orders() {
        let (mut world, owner, city, worker) = setup();
        let center = world.buildings[&city].center();
        let mut ids = Vec::new();
        for u in world
            .units
            .values_mut()
            .filter(|u| u.kind == UnitKind::Citizen && u.id != worker)
        {
            u.pos = center;
            if u.owner == owner {
                ids.push(u.id);
            }
        }
        world.units.get_mut(&ids[0]).unwrap().order = Order::Construct;
        world.units.get_mut(&ids[1]).unwrap().order = Order::MoveTo(center);
        let loc = Vec2::from_tile(38, 38);
        world.units.get_mut(&ids[2]).unwrap().pos = loc;
        let mut expected = ids[3..].to_vec();
        expected.push(worker);
        let units = world.town_bell_workers(city);
        assert_eq!(units, expected);
        world.apply_command(
            owner,
            &Command::Shelter {
                city,
                order: ShelterOrder::Enter(units),
            },
        );
        assert_eq!(
            world.city_garrison(city).unwrap().approaching,
            expected.len()
        );
        assert!(world.town_bell_workers(city).is_empty());
        world.step(&[(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Release,
            },
        )]);
        assert_eq!(world.city_garrison(city).unwrap().sheltering(), 0);
    }

    #[test]
    fn calling_off_an_evacuation_also_restores_workers_still_on_the_way() {
        let (mut world, owner, city, worker) = setup();
        let job = world.units[&worker].order;
        world.apply_command(
            owner,
            &Command::Shelter {
                city,
                order: ShelterOrder::Enter(vec![worker]),
            },
        );
        assert!(matches!(world.units[&worker].order, Order::Garrison { .. }));
        let release = Command::Shelter {
            city,
            order: ShelterOrder::Release,
        };
        world.apply_command(FactionId(1), &release);
        assert!(matches!(world.units[&worker].order, Order::Garrison { .. }));
        world.apply_command(owner, &release);
        assert_eq!(world.units[&worker].order, job);
        assert_eq!(world.city_garrison(city).unwrap().occupied, 0);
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
