use super::{Unit, World};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::types::Order;
impl World {
    pub(super) fn deployment_position(&self, kind: crate::UnitKind, target: Vec2) -> Vec2 {
        let center = self.clamp_pos(target);
        let origin = center.to_tile();
        let mut occupied: std::collections::BTreeSet<_> = self
            .buildings
            .values()
            .map(|b| b.tile)
            .chain(self.construction_tiles())
            .collect();
        for unit in self.units.values() {
            occupied.insert(unit.pos.to_tile());
            if let Order::MoveTo(end)
            | Order::AttackMove {
                destination: end, ..
            } = unit.order
            {
                occupied.insert(end.to_tile());
            }
        }
        let available =
            |&tile: &(i32, i32)| self.can_stand(kind, tile) && !occupied.contains(&tile);
        if available(&origin) {
            return center;
        }
        (1..=self.map.width.max(self.map.height))
            .find_map(|radius| ring(origin, radius).find(available))
            .map_or_else(
                || self.move_destination(kind, center),
                |(x, y)| Vec2::from_tile(x, y),
            )
    }

    pub(super) fn can_stand(&self, kind: crate::UnitKind, (x, y): (i32, i32)) -> bool {
        if kind.is_vessel() {
            self.map.navigable(x, y)
        } else {
            self.map.is_passable(x, y)
        }
    }

    pub(super) fn in_attack_range(&self, unit: &Unit, target: Vec2) -> bool {
        !self.embarked(unit) && unit.pos.distance(target) <= self.unit_spec(unit).range
    }

    pub fn attack_position(&self, unit: &Unit, target: Vec2) -> Option<Vec2> {
        if self.can_stand(unit.kind, target.to_tile()) {
            return Some(target);
        }
        if self.in_attack_range(unit, target) {
            return Some(unit.pos);
        }
        let reach = self.unit_spec(unit).range;
        let tiles = (reach + FIXED_SCALE - 1) / FIXED_SCALE;
        let (cx, cy) = target.to_tile();
        (cy - tiles..=cy + tiles)
            .flat_map(|y| (cx - tiles..=cx + tiles).map(move |x| (x, y)))
            .filter(|&tile| self.can_stand(unit.kind, tile))
            .map(|(x, y)| Vec2::from_tile(x, y))
            .filter(|p| p.distance_sq(target) <= i64::from(reach).pow(2))
            .min_by_key(|p| p.distance_sq(unit.pos))
    }

    pub(super) fn approach_target(&mut self, unit: &Unit, target: Vec2, reach: i32) {
        let approaching = !unit.pos.within(target, reach);
        if !unit.pos.within(target, reach + 2 * FIXED_SCALE) || self.embarked(unit) {
            self.advance_toward(unit, target);
            return;
        }
        let projected = target.step_toward(unit.pos, reach);
        let shares_space = |ally: &Unit| {
            if matches!(unit.order, Order::Work(_) | Order::Gather(_)) {
                ally.order == unit.order
            } else {
                ally.kind.is_combatant()
            }
        };
        let nearby = self
            .units
            .values()
            .filter(|ally| {
                ally.owner == unit.owner
                    && ally.hp > 0
                    && shares_space(ally)
                    && (ally.id < unit.id || (approaching && ally.id != unit.id))
                    && ally.pos.within(target, reach + FIXED_SCALE / 4)
            })
            .map(|ally| ally.pos);
        let crowded = nearby
            .clone()
            .any(|p| p.distance_sq(projected) < i64::from(FIXED_SCALE * 2 / 3).pow(2));
        if crowded {
            let front = nearby.collect::<Vec<_>>();
            let destination = self.approach_position(unit, target, reach, &front);
            self.advance_toward(unit, destination);
        } else if approaching {
            self.advance_toward(unit, target);
        }
    }

    fn approach_position(&self, unit: &Unit, target: Vec2, reach: i32, front: &[Vec2]) -> Vec2 {
        let spacing = i64::from(FIXED_SCALE * 4 / 5).pow(2);
        let clearance = |pos: Vec2| {
            front
                .iter()
                .fold(spacing, |gap, &ally| gap.min(pos.distance_sq(ally)))
        };
        ring((0, 0), 4)
            .map(|(dx, dy)| Vec2::new(target.x + dx * reach, target.y + dy * reach))
            .map(|point| target.step_toward(point, reach - 2))
            .chain(std::iter::once(target.step_toward(unit.pos, reach)))
            .filter(|p| self.can_stand(unit.kind, p.to_tile()))
            .max_by_key(|&p| (clearance(p), std::cmp::Reverse(unit.pos.distance_sq(p))))
            .unwrap_or(target)
    }
}

pub(super) fn ring((ox, oy): (i32, i32), radius: i32) -> impl Iterator<Item = (i32, i32)> {
    (oy - radius..=oy + radius).flat_map(move |y| {
        (ox - radius..=ox + radius)
            .filter_map(move |x| ((x - ox).abs().max((y - oy).abs()) == radius).then_some((x, y)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Command, EntityId, FactionId};
    use std::collections::BTreeSet;

    #[test]
    fn fresh_recruits_do_not_stack_at_the_gate_or_the_rally_point() {
        for rally in [
            None,
            Some(Vec2::from_tile(22, 20)),
            Some(Vec2::from_tile(0, 0)),
        ] {
            let mut world = World::new_skirmish(17, &["Rome", "Egypt"]);
            let owner = FactionId(0);
            let gate = world
                .buildings
                .values()
                .find(|b| b.owner == owner && b.kind == crate::BuildingKind::City)
                .unwrap()
                .id;
            let mut orders = Vec::new();
            if let Some(target) = rally {
                orders.push((
                    owner,
                    Command::SetRally {
                        building: gate,
                        target,
                    },
                ));
            }
            orders.extend(vec![
                (
                    owner,
                    Command::Train {
                        building: gate,
                        kind: crate::UnitKind::Citizen
                    }
                );
                5
            ]);
            world.step(&orders);
            for _ in 0..30 * crate::TICKS_PER_SECOND {
                world.step(&[]);
            }
            let troops: Vec<_> = world
                .units
                .values()
                .filter(|u| u.owner == owner && u.order == Order::Idle)
                .collect();
            assert_eq!(troops.len(), 6);
            let positions: BTreeSet<_> = troops.iter().map(|u| u.pos).collect();
            assert_eq!(positions.len(), troops.len(), "{rally:?} {positions:?}");
            assert!(positions.iter().all(|p| {
                let (x, y) = p.to_tile();
                world.map.is_passable(x, y) && world.buildings.values().all(|b| b.tile != (x, y))
            }));
        }
    }

    #[test]
    fn attack_move_formation_excludes_noncombatants_and_foreign_units() {
        let mut world = World::new_skirmish(18, &["Rome", "Egypt"]);
        let owner = FactionId(0);
        let start = Vec2::from_tile(20, 20);
        let a = world.spawn_unit(owner, crate::types::UnitKind::Hoplite, start);
        let b = world.spawn_unit(owner, crate::types::UnitKind::Hoplite, start);
        let citizen = world.spawn_unit(owner, crate::types::UnitKind::Citizen, start);
        let foreign = world.spawn_unit(FactionId(1), crate::types::UnitKind::Hoplite, start);
        let target = Vec2::from_tile(30, 30);
        world.step(&[(
            owner,
            Command::AttackMove {
                units: vec![a, citizen, foreign, b, a],
                target,
            },
        )]);
        let destinations: BTreeSet<_> = [a, b]
            .into_iter()
            .filter_map(|id| {
                let Order::AttackMove {
                    destination,
                    target: None,
                } = world.units[&id].order
                else {
                    return None;
                };
                Some(destination)
            })
            .collect();
        assert_eq!(
            destinations,
            BTreeSet::from([
                Vec2::new(target.x - FIXED_SCALE / 2, target.y),
                Vec2::new(target.x + FIXED_SCALE / 2, target.y),
            ])
        );
        assert_eq!(world.units[&citizen].order, Order::Idle);
        assert_eq!(world.units[&foreign].order, Order::Idle);
    }

    fn travel(world: &mut World, units: Vec<EntityId>, target: Vec2) {
        world.step(&[(FactionId(0), Command::Move { units, target })]);
        for _ in 0..200 {
            world.step(&[]);
        }
    }

    #[test]
    fn three_units_form_two_centered_ranks_at_the_destination() {
        let mut world = World::new_skirmish(17, &["Rome"]);
        let units: Vec<_> = world.units.keys().take(3).copied().collect();
        let target = Vec2::from_tile(14, 14);
        travel(&mut world, units.clone(), target);
        let half = FIXED_SCALE / 2;
        let expected = [(-half, -half), (half, -half), (0, half)]
            .map(|(x, y)| Vec2::new(target.x + x, target.y + y));
        let positions: BTreeSet<_> = units.iter().map(|id| world.units[id].pos).collect();
        assert_eq!(positions, BTreeSet::from(expected));
    }

    #[test]
    fn an_edge_order_keeps_slots_separate_and_is_independent_of_selection_order() {
        let mut world = World::new_skirmish(17, &["Rome", "Egypt"]);
        let mut replay = world.clone();
        let mut units: Vec<_> = world
            .units
            .values()
            .filter(|unit| unit.owner == FactionId(0))
            .map(|unit| unit.id)
            .collect();
        let target = Vec2::new(i32::MIN, i32::MIN);
        travel(&mut world, units.clone(), target);
        let positions: BTreeSet<_> = units.iter().map(|id| world.units[id].pos).collect();
        assert_eq!(positions.len(), units.len());
        assert!(positions.iter().all(|p| {
            let (x, y) = p.to_tile();
            x <= 3 && y <= 3 && world.map.is_passable(x, y)
        }));

        units.reverse();
        units.push(units[0]);
        units.push(
            world
                .units
                .values()
                .find(|u| u.owner == FactionId(1))
                .unwrap()
                .id,
        );
        travel(&mut replay, units, target);
        assert_eq!(world.checksum(), replay.checksum());
    }
}
