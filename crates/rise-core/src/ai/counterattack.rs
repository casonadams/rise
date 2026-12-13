use crate::sim::{CapitalSiege, CityStatus, Unit, World, in_capture_range};
use crate::{Command, EntityId, Order, Vec2, Visibility};

#[derive(Clone, Copy)]
enum Objective {
    Attack(EntityId),
    Rally(Vec2),
}

impl Objective {
    fn needs_order(self, unit: &Unit) -> bool {
        match (self, unit.order) {
            (Self::Attack(target), order) => order != Order::Attack(target),
            (
                Self::Rally(center),
                Order::AttackMove { destination, .. } | Order::MoveTo(destination),
            ) => !in_capture_range(center, destination),
            (Self::Rally(center), Order::Idle) => !in_capture_range(center, unit.pos),
            (
                Self::Rally(_),
                Order::Attack(_)
                | Order::Duty(_)
                | Order::Construct
                | Order::Gather(_)
                | Order::Work(_)
                | Order::Garrison { .. }
                | Order::Trade(_)
                | Order::Fish(_)
                | Order::DeployMerchant { .. },
            ) => true,
        }
    }

    fn command(self, units: Vec<EntityId>) -> Command {
        match self {
            Self::Attack(target) => Command::Attack { units, target },
            Self::Rally(target) => Command::AttackMove { units, target },
        }
    }
}

pub(super) fn retake_capital(
    world: &World,
    responder: crate::FactionId,
    siege: CapitalSiege,
) -> Option<Command> {
    let city = world.buildings.get(&siege.city)?;
    let center = city.center();
    let guard = world
        .units
        .values()
        .filter(|u| {
            world.hostile(u.owner, siege.defender) && u.kind.is_land_combatant() && u.hp > 0
        })
        .filter(|u| in_capture_range(center, u.pos))
        .filter(|u| {
            let (x, y) = u.pos.to_tile();
            world.visibility_at(siege.defender, x, y) == Visibility::Visible
        })
        .min_by_key(|u| (u.pos.distance_sq(center), u.id));
    let objective = if let Some(guard) = guard {
        Objective::Attack(guard.id)
    } else if city.owner != siege.defender && world.city_status(city.id) == Some(CityStatus::Secure)
    {
        Objective::Attack(city.id)
    } else {
        Objective::Rally(center)
    };
    let units: Vec<_> = world
        .units
        .values()
        .filter(|u| u.owner == responder && u.kind.is_land_combatant() && u.hp > 0)
        .filter(|u| responder == siege.defender || u.order == Order::Idle)
        .filter(|unit| objective.needs_order(unit))
        .map(|unit| unit.id)
        .collect();
    (!units.is_empty()).then(|| objective.command(units))
}

#[cfg(test)]
mod tests;
