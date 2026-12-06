use super::World;
use crate::fixed::{FIXED_SCALE, Vec2, isqrt_u64};
use crate::types::{EntityId, FactionId, Order};

impl World {
    pub(super) fn order_move(&mut self, actor: FactionId, units: &[EntityId], target: Vec2) {
        let target = self.clamp_pos(target);
        if let [id] = units {
            if let Some(unit) = self.units.get_mut(id).filter(|unit| unit.owner == actor) {
                unit.order = Order::MoveTo(target);
            }
            return;
        }
        let mut squad: Vec<_> = units
            .iter()
            .filter_map(|id| self.units.get(id))
            .filter(|unit| unit.owner == actor)
            .map(|unit| (unit.pos.y, unit.pos.x, unit.id))
            .collect();
        if squad.is_empty() {
            return;
        }
        squad.sort_unstable();
        squad.dedup();

        let cols = 1 + isqrt_u64((squad.len() - 1) as u64) as usize;
        let rows = squad.len().div_ceil(cols);
        let max = self.clamp_pos(Vec2::new(i32::MAX, i32::MAX));
        let (left, dx) = formation_axis(target.x, max.x, cols);
        let (top, dy) = formation_axis(target.y, max.y, rows);
        for (row, rank) in squad.chunks_mut(cols).enumerate() {
            rank.sort_unstable_by_key(|&(y, x, id)| (x, y, id));
            let inset = (cols - rank.len()) as i32 * dx / 2;
            for (col, &(_, _, id)) in rank.iter().enumerate() {
                if let Some(unit) = self.units.get_mut(&id) {
                    unit.order = Order::MoveTo(Vec2::new(
                        left + inset + col as i32 * dx,
                        top + row as i32 * dy,
                    ));
                }
            }
        }
    }
}

fn formation_axis(target: i32, max: i32, count: usize) -> (i32, i32) {
    let gaps = (count - 1) as i32;
    let spacing = FIXED_SCALE.min((max - FIXED_SCALE) / gaps.max(1));
    let span = spacing * gaps;
    ((target - span / 2).clamp(FIXED_SCALE, max - span), spacing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Command;
    use std::collections::BTreeSet;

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
