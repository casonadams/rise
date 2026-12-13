use crate::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, Faction, FactionId, ManagementOrder,
    UnitKind, Vec2, Visibility, World,
    sim::{AirService, FlightOffer, FlightPlan, SUPPLY_RANGE},
};
use std::cmp::Reverse;

pub(super) fn dispatch(world: &World, owner: &Faction) -> Option<Command> {
    if owner.age < Age::Industrial {
        return None;
    }
    world
        .buildings
        .values()
        .filter(|b| b.owner == owner.id && b.kind == BuildingKind::Airfield)
        .find_map(|b| departure(world, owner, b.id))
        .map(|plan| Command::Manage(ManagementOrder::Dispatch(plan)))
}

fn departure(world: &World, owner: &Faction, airfield: EntityId) -> Option<FlightPlan> {
    let reserve = 2 * UnitKind::Cavalry.spec_in(owner.age).cost.oil;
    for service in [AirService::Airlift, AirService::Relief, AirService::Survey] {
        let price = service.price();
        if !owner.resources.can_afford(price) || owner.resources.oil - price.oil < reserve {
            continue;
        }
        let Ok(offer) = world.flight_offer(owner.id, airfield, service) else {
            continue;
        };
        let target = match service {
            AirService::Airlift => reinforce(world, owner.id, offer),
            AirService::Relief => relief(world, owner.id, offer),
            AirService::Survey => survey(world, owner.id, offer),
        };
        if let Some(position) = target {
            let plan = FlightPlan {
                airfield,
                service,
                tile: position.to_tile(),
            };
            if world.flight_route(owner.id, plan).is_ok() {
                return Some(plan);
            }
        }
    }
    None
}

fn reinforce(world: &World, owner: FactionId, offer: FlightOffer) -> Option<Vec2> {
    if offer.reserves < 2 {
        return None;
    }
    let threat = world.border_threat(owner)?;
    if threat.pos.within(offer.origin, 12 * FIXED_SCALE) {
        return None;
    }
    world
        .landing_sites(owner)
        .map(|b| b.center())
        .filter(|p| p.within(threat.pos, 7 * FIXED_SCALE) && p.within(offer.origin, offer.range))
        .min_by_key(|&p| p.distance_sq(threat.pos))
}

fn relief(world: &World, owner: FactionId, offer: FlightOffer) -> Option<Vec2> {
    let injured: Vec<_> = world
        .units
        .values()
        .filter(|u| {
            u.kind.is_land_combatant() && world.allied(owner, u.owner) && !world.embarked(u)
        })
        .filter_map(|u| {
            let loss = world.unit_spec(u).max_hp - u.hp;
            (loss > 0).then_some((u.pos, loss))
        })
        .collect();
    injured
        .iter()
        .map(|(point, _)| {
            let (x, y) = point.to_tile();
            Vec2::from_tile(x, y)
        })
        .filter(|p| p.within(offer.origin, offer.range))
        .map(|p| {
            let total: i32 = injured
                .iter()
                .filter(|(u, _)| u.within(p, SUPPLY_RANGE))
                .map(|(_, hp)| hp)
                .sum();
            (total, p)
        })
        .filter(|(hp, _)| *hp >= 45)
        .max_by_key(|(hp, p)| (*hp, Reverse(p.distance_sq(offer.origin))))
        .map(|(_, p)| p)
}

fn survey(world: &World, owner: FactionId, offer: FlightOffer) -> Option<Vec2> {
    let missing = |p: Vec2| {
        let (x, y) = p.to_tile();
        world.visibility_at(owner, x, y)
    };
    let remembered = world
        .known_buildings(owner)
        .filter(|b| b.kind == BuildingKind::City && world.hostile(owner, b.owner))
        .filter(|b| missing(b.center()) == Visibility::Explored)
        .min_by_key(|b| (!b.capital, b.center().distance_sq(offer.origin)));
    if let Some(city) = remembered {
        let ahead = offer
            .origin
            .step_toward(city.center(), offer.range - FIXED_SCALE);
        if missing(ahead) != Visibility::Visible {
            return Some(ahead);
        }
    }
    let middle = Vec2::from_tile(world.map.width / 2, world.map.height / 2);
    (3..world.map.height)
        .step_by(5)
        .flat_map(|y| {
            (3..world.map.width)
                .step_by(5)
                .map(move |x| Vec2::from_tile(x, y))
        })
        .filter(|&p| p.within(offer.origin, offer.range) && missing(p) == Visibility::Unexplored)
        .min_by_key(|p| p.distance_sq(middle))
}
