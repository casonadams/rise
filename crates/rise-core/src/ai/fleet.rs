use super::Difficulty;
use crate::{
    BuildingKind, Command, EntityId, FactionId, Order, UnitKind, Vec2, Visibility, World, sim::Unit,
};

pub(super) fn orders(world: &World, owner: FactionId, difficulty: Difficulty) -> Vec<Command> {
    if !world.settings().landscape.has_waterways()
        || world.tick.0 < u64::from(difficulty.opening_seconds() * crate::TICKS_PER_SECOND)
    {
        return Vec::new();
    }
    world
        .units
        .values()
        .filter(|ship| {
            ship.owner == owner && ship.kind == UnitKind::Warship && ship.order == Order::Idle
        })
        .filter_map(|ship| mission(world, ship))
        .collect()
}

fn mission(world: &World, ship: &Unit) -> Option<Command> {
    if let Some(target) = contact(world, ship) {
        return Some(Command::Attack {
            units: vec![ship.id],
            target,
        });
    }
    let target = world
        .known_buildings(ship.owner)
        .filter(|b| b.kind == BuildingKind::Harbor && world.hostile(ship.owner, b.owner))
        .filter_map(|b| world.map.landing(b.tile))
        .map(|(x, y)| Vec2::from_tile(x, y))
        .filter(|&p| ship.pos.distance(p) > crate::FIXED_SCALE)
        .min_by_key(|&p| ship.pos.distance_sq(p))
        .or_else(|| chart(world, ship))?;
    Some(Command::AttackMove {
        units: vec![ship.id],
        target,
    })
}

fn contact(world: &World, ship: &Unit) -> Option<EntityId> {
    world
        .units
        .values()
        .filter(|unit| {
            (unit.kind.is_vessel() || world.embarked(unit)) && world.hostile(ship.owner, unit.owner)
        })
        .filter(|u| {
            let (x, y) = u.pos.to_tile();
            world.visibility_at(ship.owner, x, y) == Visibility::Visible
        })
        .min_by_key(|u| (ship.pos.distance_sq(u.pos), u.id))
        .map(|u| u.id)
}

fn chart(world: &World, ship: &Unit) -> Option<Vec2> {
    let map = &world.map;
    (1..map.height - 1)
        .flat_map(|y| (1..map.width - 1).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            map.navigable(x, y) && world.visibility_at(ship.owner, x, y) == Visibility::Unexplored
        })
        .map(|(x, y)| Vec2::from_tile(x, y))
        .min_by_key(|&pos| ship.pos.distance_sq(pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Nation, TICKS_PER_SECOND,
        ai::decide_at_difficulty,
        sim::{Landscape, Opening, Skirmish},
    };

    const HOME: FactionId = FactionId(0);
    const RIVAL: FactionId = FactionId(1);

    fn channel() -> World {
        World::new_game(
            8,
            &[("Home", Nation::Rome), ("Rival", Nation::Egypt)],
            Skirmish::new(Landscape::Archipelago, Opening::Industrial),
        )
    }

    #[test]
    fn island_rulers_fish_establish_sea_trade_and_send_out_their_fleet() {
        let mut world = channel();
        let mut patrolled = false;
        for _ in 0..350 * TICKS_PER_SECOND {
            let orders = decide_at_difficulty(&world, HOME, Difficulty::Standard);
            patrolled|=orders.iter().any(|order|matches!(order,Command::AttackMove{units,..} if units.iter().any(|id|world.units[id].kind==UnitKind::Warship)));
            world.step(
                &orders
                    .into_iter()
                    .map(|order| (HOME, order))
                    .collect::<Vec<_>>(),
            );
        }
        let mut fleet = world
            .units
            .values()
            .filter(|u| u.owner == HOME && u.kind.is_vessel());
        assert!(patrolled);
        assert!(
            fleet
                .clone()
                .any(|u| matches!(u.order,Order::Fish(shoal) if shoal==u.pos))
        );
        assert!(fleet.any(
            |u| matches!(u.order,Order::Trade(route) if route.leg.established())
                && world.trade_output(u).is_some()
        ));
    }

    fn vessel(world: &mut World, owner: FactionId, kind: UnitKind, x: i32) -> EntityId {
        let unit = world
            .units
            .values_mut()
            .find(|u| u.owner == owner && u.kind == UnitKind::Scout)
            .unwrap();
        unit.kind = kind;
        unit.hp = kind.spec_in(world.factions[&owner].age).max_hp;
        unit.pos = Vec2::from_tile(x, 0);
        unit.order = Order::Idle;
        unit.id
    }

    #[test]
    fn the_fleet_only_intercepts_visible_rivals_after_the_opening() {
        let mut world = channel();
        let patrol = vessel(&mut world, HOME, UnitKind::Warship, 12);
        let transport = vessel(&mut world, RIVAL, UnitKind::TradeShip, 14);
        world.recompute_vision();
        let attack = Command::Attack {
            units: vec![patrol],
            target: transport,
        };
        let intercept =
            |w: &World| decide_at_difficulty(w, HOME, Difficulty::Standard).contains(&attack);
        assert!(!intercept(&world));
        world.tick.0 = u64::from(Difficulty::Standard.opening_seconds() * TICKS_PER_SECOND);
        assert!(intercept(&world));
        world.units.get_mut(&transport).unwrap().pos = Vec2::from_tile(53, 0);
        world.recompute_vision();
        assert!(!intercept(&world));
    }
}
