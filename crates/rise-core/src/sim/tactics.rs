use super::{March, MarchMode};
use super::{TickReport, Unit, World};
use crate::{
    Duty, EntityId, FIXED_SCALE, FactionId, Maneuver, Order, TICKS_PER_SECOND, UnitKind, Vec2,
    Visibility,
};

pub const REPAIR_PER_TIMBER: i32 = 12;
const FOLLOW_DISTANCE: i32 = FIXED_SCALE * 3 / 2;
const REPAIR_RANGE: i32 = 2 * FIXED_SCALE;

impl World {
    pub(crate) fn scout_target(&self, faction: FactionId, pos: Vec2) -> Option<Vec2> {
        self.next_landmark(faction, pos)
            .or_else(|| self.exploration_target(faction, pos))
    }

    pub(crate) fn exploration_target(&self, faction: FactionId, pos: Vec2) -> Option<Vec2> {
        let vision = self.vision.get(&faction)?;
        let center = (self.map.width / 2, self.map.height / 2);
        if vision.at(center.0, center.1) == Visibility::Unexplored {
            return Some(Vec2::from_tile(center.0, center.1));
        }
        (1..self.map.height - 1)
            .flat_map(|y| (1..self.map.width - 1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                self.map.is_passable(x, y) && vision.at(x, y) == Visibility::Unexplored
            })
            .map(|(x, y)| Vec2::from_tile(x, y))
            .min_by_key(|&tile| pos.distance_sq(tile))
    }

    pub fn can_explore(&self, unit: &Unit) -> bool {
        self.valid_duty(unit, Maneuver::Explore).is_some()
    }

    pub fn idle_explorer(&self, owner: FactionId) -> Option<&Unit> {
        self.units.values().find(|u| {
            u.owner == owner
                && u.hp > 0
                && u.order == Order::Idle
                && self.surveying(u).is_none()
                && self.can_explore(u)
        })
    }

    pub fn can_repair(&self, owner: FactionId, target: EntityId) -> bool {
        self.city_usable(target)
            && self
                .buildings
                .get(&target)
                .is_some_and(|b| b.owner == owner && b.hp > 0 && b.hp < b.kind.spec().max_hp)
    }

    pub(super) fn assign_maneuver(
        &mut self,
        actor: FactionId,
        units: &[EntityId],
        maneuver: Maneuver,
    ) {
        if let Maneuver::Patrol(target) = maneuver {
            self.march(actor, units, March::new(target, MarchMode::Patrol));
            return;
        }
        for id in units {
            let Some(unit) = self.units.get(id).filter(|u| u.owner == actor && u.hp > 0) else {
                continue;
            };
            if let Some(duty) = self.valid_duty(unit, maneuver) {
                self.set_duty(*id, Some(duty));
            }
        }
    }

    fn valid_duty(&self, unit: &Unit, maneuver: Maneuver) -> Option<Duty> {
        let owner = unit.owner;
        match maneuver {
            Maneuver::Recover => self.recovery_site(unit).map(Duty::Recovering),
            Maneuver::Hold if unit.kind.is_combatant() => Some(Duty::Holding),
            Maneuver::Explore if unit.kind == UnitKind::Scout => {
                self.scout_target(owner, unit.pos).map(Duty::Exploring)
            }
            Maneuver::Repair(id)
                if unit.kind == UnitKind::Citizen && self.can_repair(owner, id) =>
            {
                Some(Duty::Repairing(id))
            }
            Maneuver::Escort(id) if id != unit.id && unit.kind.can_escort() => self
                .units
                .get(&id)
                .filter(|u| self.allied(u.owner, owner) && u.hp > 0)
                .map(|_| Duty::Escorting(id)),
            Maneuver::Hold
            | Maneuver::Explore
            | Maneuver::Repair(_)
            | Maneuver::Escort(_)
            | Maneuver::Patrol(_) => None,
        }
    }

    pub(super) fn set_duty(&mut self, id: EntityId, duty: Option<Duty>) {
        self.issue_order(id, duty.map_or(Order::Idle, Order::Duty), None);
    }

    pub(super) fn step_duty(&mut self, unit: &Unit, duty: Duty, report: &mut TickReport) {
        match duty {
            Duty::Holding => {
                self.defend_position(unit, report);
            }
            Duty::Patrolling { home, destination } => {
                if !self.defend_position(unit, report) && self.advance_toward(unit, destination) {
                    self.set_duty(
                        unit.id,
                        Some(Duty::Patrolling {
                            home: destination,
                            destination: home,
                        }),
                    );
                }
            }
            Duty::Exploring(pos) => {
                if self.tick.0.is_multiple_of(4)
                    && let Some(site) = self.next_landmark(unit.owner, unit.pos)
                    && site != pos
                {
                    self.set_duty(unit.id, Some(Duty::Exploring(site)));
                } else if self.advance_toward(unit, pos) {
                    let next = self.scout_target(unit.owner, pos).map(Duty::Exploring);
                    self.set_duty(unit.id, next);
                }
            }
            Duty::Escorting(target) => self.step_escort(unit, target, report),
            Duty::Repairing(target) => self.step_repair(unit, target),
            Duty::Recovering(site) => self.return_to_safety(unit, site),
        }
    }

    fn defend_position(&mut self, unit: &Unit, report: &mut TickReport) -> bool {
        if !unit.kind.is_combatant() || self.embarked(unit) {
            return false;
        }
        let range_sq = i64::from(self.unit_spec(unit).range).pow(2);
        let enemy = self
            .units
            .values()
            .filter(|u| {
                self.hostile(u.owner, unit.owner)
                    && u.hp > 0
                    && unit.pos.distance_sq(u.pos) <= range_sq
                    && self.sees_target(unit, u.pos)
            })
            .min_by_key(|u| (unit.pos.distance_sq(u.pos), u.id));
        if let Some(target) = enemy {
            self.step_attack(unit, target.id, report);
            return true;
        }
        false
    }

    fn step_escort(&mut self, unit: &Unit, target: EntityId, report: &mut TickReport) {
        let Some(leader) = self
            .units
            .get(&target)
            .filter(|u| self.allied(u.owner, unit.owner) && u.hp > 0)
        else {
            self.set_duty(unit.id, None);
            return;
        };
        let point = leader.pos;
        let distance = unit.pos.distance(point);
        if distance <= 2 * FOLLOW_DISTANCE && self.defend_position(unit, report) {
            return;
        }
        if distance > FOLLOW_DISTANCE {
            self.advance_toward(unit, point);
        }
    }

    pub(super) fn in_repair_range(&self, unit: &Unit, pos: Vec2) -> bool {
        unit.pos.distance(pos) <= REPAIR_RANGE && !self.embarked(unit)
    }

    fn step_repair(&mut self, unit: &Unit, target: EntityId) {
        if !self.can_repair(unit.owner, target) {
            self.set_duty(unit.id, None);
            return;
        }
        let pos = self.buildings[&target].center();
        if !self.in_repair_range(unit, pos) {
            self.advance_toward(unit, pos);
            return;
        }
        if unit.cooldown > 0 {
            return;
        }
        let Some(f) = self
            .factions
            .get_mut(&unit.owner)
            .filter(|f| f.resources.timber > 0)
        else {
            self.set_duty(unit.id, None);
            return;
        };
        if let Some(site) = self.buildings.get_mut(&target) {
            f.resources.timber -= 1;
            site.hp = (site.hp + REPAIR_PER_TIMBER).min(site.kind.spec().max_hp);
        }
        if let Some(worker) = self.units.get_mut(&unit.id) {
            worker.cooldown = TICKS_PER_SECOND as u16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildingKind, Command};
    const OWNER: FactionId = FactionId(0);
    const RIVAL: FactionId = FactionId(1);

    fn setup() -> World {
        let mut world = World::new_skirmish(61, &["South", "North"]);
        world.units.clear();
        world
    }

    fn assign(world: &mut World, id: EntityId, maneuver: Maneuver) {
        world.apply_command(OWNER, &Command::assign(vec![id], maneuver));
    }

    #[test]
    fn orders_only_apply_to_living_units_of_a_suitable_kind_and_owner() {
        let mut w = setup();
        let pos = Vec2::from_tile(19, 19);
        let citizen = w.spawn_unit(OWNER, UnitKind::Citizen, pos);
        let foreign = w.spawn_unit(RIVAL, UnitKind::Scout, pos);
        let wagon = w.spawn_unit(OWNER, UnitKind::SupplyWagon, pos);
        let fallen = w.spawn_unit(OWNER, UnitKind::Hoplite, pos);
        w.units.get_mut(&fallen).unwrap().hp = 0;
        for action in [
            Maneuver::Hold,
            Maneuver::Explore,
            Maneuver::Patrol(pos),
            Maneuver::Escort(foreign),
            Maneuver::Escort(wagon),
            Maneuver::Repair(w.capitals[&RIVAL]),
        ] {
            let ids = vec![citizen, foreign, wagon, fallen];
            w.apply_command(OWNER, &Command::assign(ids.clone(), action));
            for id in ids {
                assert_eq!(w.units[&id].order, Order::Idle, "{id:?} {action:?}");
            }
        }
    }

    #[test]
    fn hold_only_fights_in_reach_and_never_pursues() {
        let mut w = setup();
        let pos = Vec2::from_tile(21, 21);
        let guard = w.spawn_unit(OWNER, UnitKind::Hoplite, pos);
        let target = w.spawn_unit(RIVAL, UnitKind::Citizen, Vec2::from_tile(22, 21));
        assign(&mut w, guard, Maneuver::Hold);
        w.step(&[]);
        assert!(w.units[&target].hp < UnitKind::Citizen.spec().max_hp);
        w.units.get_mut(&target).unwrap().pos = Vec2::from_tile(24, 21);
        for _ in 0..50 {
            w.step(&[]);
        }
        assert_eq!(w.units[&guard].pos, pos);
        assert_eq!(w.units[&guard].order, Order::Duty(Duty::Holding));
    }

    #[test]
    fn patrol_returns_after_a_skirmish_and_keeps_the_formation() {
        let mut w = setup();
        let pos = Vec2::from_tile(21, 21);
        let end = Vec2::from_tile(26, 21);
        let left = w.spawn_unit(OWNER, UnitKind::Hoplite, pos);
        let right = w.spawn_unit(OWNER, UnitKind::Hoplite, Vec2::from_tile(22, 21));
        let opponent = w.spawn_unit(RIVAL, UnitKind::Citizen, Vec2::from_tile(24, 21));
        w.units.get_mut(&opponent).unwrap().hp = 1;
        w.step(&[(
            OWNER,
            Command::assign(vec![left, right], Maneuver::Patrol(end)),
        )]);
        let mut crossed = [false; 2];
        let mut returned = [false; 2];
        for _ in 0..120 {
            w.step(&[]);
            for (i, id) in [left, right].into_iter().enumerate() {
                let x_offset = if id == left {
                    -FIXED_SCALE / 2
                } else {
                    FIXED_SCALE / 2
                };
                let position = w.units[&id].pos;
                crossed[i] |= position == Vec2::new(end.x + x_offset, end.y);
                returned[i] |=
                    crossed[i] && position == Vec2::new(pos.x + x_offset + FIXED_SCALE / 2, pos.y);
            }
        }
        assert_eq!(crossed, [true, true]);
        assert_eq!(returned, [true, true]);
        assert!(!w.units.contains_key(&opponent));
    }

    #[test]
    fn exploration_updates_chart_and_stops_when_no_uncharted_land_remains() {
        let mut w = setup();
        let id = w.spawn_unit(OWNER, UnitKind::Scout, Vec2::from_tile(8, 8));
        w.recompute_vision();
        let mut replica = w.clone();
        for world in [&mut w, &mut replica] {
            assign(world, id, Maneuver::Explore);
            for _ in 0..9000 {
                world.step(&[]);
                if world.units[&id].order == Order::Idle {
                    break;
                }
            }
        }
        assert_eq!(w.checksum(), replica.checksum());
        assert_eq!(w.units[&id].order, Order::Idle);
        assert!(w.idle_explorer(OWNER).is_none());
        assert!((1..w.map.height - 1).all(|y| {
            (1..w.map.width - 1).all(|x| w.visibility_at(OWNER, x, y) != Visibility::Unexplored)
        }));
    }

    #[test]
    fn escort_follows_friendly_units_until_lost() {
        let mut w = setup();
        let start = Vec2::from_tile(20, 21);
        let leader = w.spawn_unit(OWNER, UnitKind::Hoplite, Vec2::from_tile(25, 21));
        let wagon = w.spawn_unit(OWNER, UnitKind::SupplyWagon, start);
        assign(&mut w, wagon, Maneuver::Escort(leader));
        for _ in 0..60 {
            w.step(&[]);
        }
        assert!(w.units[&wagon].pos.x > start.x);
        assert!(w.units[&wagon].pos.distance(w.units[&leader].pos) <= FOLLOW_DISTANCE);
        w.units.remove(&leader);
        w.step(&[]);
        assert_eq!(w.units[&wagon].order, Order::Idle);
    }

    #[test]
    fn repair_spends_timber_on_site_until_complete_and_stops_on_capture() {
        let mut w = setup();
        let site = w.spawn_building(OWNER, BuildingKind::Library, (21, 21));
        let max = BuildingKind::Library.spec().max_hp;
        let damage = REPAIR_PER_TIMBER + 1;
        w.buildings.get_mut(&site).unwrap().hp = max - damage;
        let builder = w.spawn_unit(OWNER, UnitKind::Citizen, Vec2::from_tile(17, 21));
        let timber = w.factions[&OWNER].resources.timber;
        assign(&mut w, builder, Maneuver::Repair(site));
        w.step(&[]);
        assert_eq!(w.factions[&OWNER].resources.timber, timber);
        for _ in 0..(2 * TICKS_PER_SECOND + 10) {
            w.step(&[]);
        }
        assert_eq!(w.units[&builder].order, Order::Idle);
        assert_eq!(w.factions[&OWNER].resources.timber, timber - 2);
        assert_eq!(w.buildings[&site].hp, max);
        for (owner, supply) in [(OWNER, 0), (RIVAL, 20)] {
            w.buildings.get_mut(&site).unwrap().hp = max - damage;
            w.factions.get_mut(&OWNER).unwrap().resources.timber = supply;
            w.units.get_mut(&builder).unwrap().cooldown = 0;
            assign(&mut w, builder, Maneuver::Repair(site));
            w.buildings.get_mut(&site).unwrap().owner = owner;
            let mut control = w.clone();
            control.units.get_mut(&builder).unwrap().order = Order::Idle;
            for _ in 0..=TICKS_PER_SECOND {
                w.step(&[]);
                control.step(&[]);
            }
            assert_eq!(w.units[&builder].order, Order::Idle);
            assert_eq!(w.buildings[&site].hp, max - damage);
            assert_eq!(
                w.factions[&OWNER].resources,
                control.factions[&OWNER].resources
            );
        }
    }
}
