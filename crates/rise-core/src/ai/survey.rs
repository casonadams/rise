use crate::{
    BuildingKind, Command, FIXED_SCALE, FactionId, Order, UnitKind, Vec2, Visibility, World,
    sim::{CITY_ECONOMIC_RADIUS, Victory, VictoryBid},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Search {
    Routine,
    Frontier,
    District(Vec2),
}

pub(super) fn leader(world: &World) -> Option<(FactionId, VictoryBid)> {
    world
        .victory_bids()
        .min_by_key(|(id, bid)| (bid.remaining, *id))
}

pub(super) fn objective(kind: Victory) -> BuildingKind {
    match kind {
        Victory::Science => BuildingKind::Library,
        Victory::Wonders => BuildingKind::Wonder,
        Victory::Territory | Victory::Conquest | Victory::Mission | Victory::Prestige => {
            BuildingKind::City
        }
    }
}

impl Search {
    pub(super) fn plan(world: &World, viewer: FactionId) -> Self {
        let Some((rival, bid)) = leader(world).filter(|(owner, _)| world.hostile(viewer, *owner))
        else {
            return Self::Routine;
        };
        let target = objective(bid.kind);
        let reports = || world.known_buildings(viewer).filter(|b| b.owner == rival);
        if reports().any(|b| b.kind == target && b.hp != Some(0)) {
            return Self::Routine;
        }
        let next = reports()
            .filter(|b| b.kind == BuildingKind::City)
            .filter_map(|b| {
                let spot = district(world, viewer, b.center())?;
                Some(((!b.capital, b.id), spot))
            })
            .min_by_key(|(key, _)| *key);
        next.map_or(Self::Frontier, |(_, spot)| Self::District(spot))
    }

    pub(super) fn scout(self, world: &World, owner: FactionId) -> Option<Command> {
        let scout = world
            .units
            .values()
            .find(|u| u.owner == owner && u.kind == UnitKind::Scout && u.order == Order::Idle)?;
        let target = match self {
            Self::Routine => {
                if !super::strategy::contested(world.settings().victory) {
                    return None;
                }
                world.scout_target(owner, scout.pos)?;
                return Some(Command::assign(vec![scout.id], crate::Maneuver::Explore));
            }
            Self::Frontier => world.exploration_target(owner, scout.pos)?,
            Self::District(point) => point,
        };
        Some(Command::Move {
            units: vec![scout.id],
            target,
        })
    }
}

fn district(world: &World, viewer: FactionId, center: Vec2) -> Option<Vec2> {
    let (x, y) = center.to_tile();
    if world.visibility_at(viewer, x, y) == Visibility::Explored {
        return Some(center);
    }
    let r = CITY_ECONOMIC_RADIUS / FIXED_SCALE;
    (y - r..=y + r)
        .flat_map(|ty| (x - r..=x + r).map(move |tx| (tx, ty)))
        .filter(|&(tx, ty)| {
            world.map.is_passable(tx, ty)
                && world.visibility_at(viewer, tx, ty) == Visibility::Unexplored
        })
        .map(|(tx, ty)| Vec2::from_tile(tx, ty))
        .filter(|p| p.within(center, CITY_ECONOMIC_RADIUS))
        .min_by_key(|p| p.distance_sq(center))
}
