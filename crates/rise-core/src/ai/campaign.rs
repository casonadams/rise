use crate::sim::World;
use crate::types::{BuildingKind, Command, FactionId, Order, UnitKind};
use crate::{Vec2, Visibility};

pub(super) fn expedition(world: &World, faction: FactionId) -> Option<Command> {
    let objective = world.buildings.values().find(|b| {
        b.owner != faction
            && b.kind == BuildingKind::City
            && world.visibility_at(faction, b.tile.0, b.tile.1) != Visibility::Unexplored
    });
    let army = world.units.values().filter(|u| u.owner == faction);
    if objective.is_none()
        && let Some(scout) = army.clone().find(|u| u.kind == UnitKind::Scout)
    {
        if scout.order != Order::Idle {
            return None;
        }
        return Some(Command::Move {
            target: explore_from(world, faction, scout.pos)?,
            units: vec![scout.id],
        });
    }

    let mut ready = army.filter(|u| u.kind.is_combatant() && u.order == Order::Idle);
    let leader = ready.next()?;
    let second = ready.next()?;
    let third = ready.next()?;
    let mut units = vec![leader.id, second.id, third.id];
    units.extend(ready.map(|u| u.id));
    match objective {
        Some(city) => Some(Command::Attack {
            units,
            target: city.id,
        }),
        None => Some(Command::Move {
            units,
            target: explore_from(world, faction, leader.pos)?,
        }),
    }
}

fn explore_from(world: &World, faction: FactionId, pos: Vec2) -> Option<Vec2> {
    let vision = world.vision.get(&faction)?;
    let center = (world.map.width / 2, world.map.height / 2);
    if vision.at(center.0, center.1) == Visibility::Unexplored {
        return Some(Vec2::from_tile(center.0, center.1));
    }
    (1..world.map.height - 1)
        .flat_map(|y| (1..world.map.width - 1).map(move |x| (x, y)))
        .filter(|&(x, y)| vision.at(x, y) == Visibility::Unexplored)
        .map(|(x, y)| Vec2::from_tile(x, y))
        .min_by_key(|&tile| pos.distance_sq(tile))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::decide_commands;

    #[test]
    fn losing_the_scout_does_not_strand_the_rival_army() {
        let rival = FactionId(1);
        let mut world = World::new_skirmish(17, &["Player", "Rival"]);
        world
            .units
            .retain(|_, u| u.owner != rival || u.kind != UnitKind::Scout);
        let city = world
            .buildings
            .values()
            .find(|b| b.owner != rival && b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let attacked = (0..360 * crate::TICKS_PER_SECOND).any(|_| {
            let orders: Vec<_> = decide_commands(&world, rival)
                .into_iter()
                .map(|cmd| (rival, cmd))
                .collect();
            let attacking = orders
                .iter()
                .any(|(_, cmd)| matches!(cmd, Command::Attack { target, .. } if *target == city));
            world.step(&orders);
            attacking
        });
        assert!(attacked);
        let (x, y) = world.buildings[&city].tile;
        assert_ne!(world.visibility_at(rival, x, y), Visibility::Unexplored);
    }

    #[test]
    fn ready_army_waits_for_recon_before_attacking_a_city() {
        let mut world = World::new_skirmish(17, &["Player", "Rival"]);
        let rival = FactionId(1);
        let city = world
            .buildings
            .values()
            .find(|b| b.owner != rival && b.kind == BuildingKind::City)
            .unwrap()
            .clone();
        let scout = world
            .units
            .values()
            .find(|u| u.owner == rival && u.kind == UnitKind::Scout)
            .unwrap()
            .id;
        for unit in world
            .units
            .values_mut()
            .filter(|u| u.owner == rival && u.kind == UnitKind::Citizen)
            .take(3)
        {
            unit.kind = UnitKind::Hoplite;
            unit.order = Order::Idle;
        }
        let opening = decide_commands(&world, rival);
        assert!(
            opening
                .iter()
                .all(|cmd| !matches!(cmd, Command::Attack { .. }))
        );
        let target = opening
            .iter()
            .find_map(|cmd| {
                let Command::Move { units, target } = cmd else {
                    return None;
                };
                (units == &[scout]).then(|| target.to_tile())
            })
            .unwrap();
        assert_eq!(
            world.visibility_at(rival, target.0, target.1),
            Visibility::Unexplored
        );

        world.units.get_mut(&scout).unwrap().pos = city.center();
        world.recompute_vision();
        assert!(decide_commands(&world, rival).iter().any(|cmd| {
            matches!(cmd, Command::Attack { units, target } if units.len() == 3 && *target == city.id)
        }));
    }
}
