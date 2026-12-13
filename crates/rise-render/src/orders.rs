use rise_core::{BuildingKind, Duty, EntityId, FactionId, Order, Vec2, Visibility, World};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent {
    Move,
    Advance,
    Attack,
    Work,
    Support,
    Patrol,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Marker {
    Ground,
    Actor(EntityId),
    Structure(BuildingKind),
    Resource,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Destination {
    pub point: Vec2,
    pub intent: Intent,
    pub marker: Marker,
}

impl Destination {
    pub fn for_unit(world: &World, viewer: FactionId, id: EntityId) -> Option<Self> {
        let unit = world.units.get(&id).filter(|u| u.owner == viewer)?;
        match unit.order {
            Order::Idle => None,
            Order::MoveTo(p) => Some(Self::ground(p, Intent::Move)),
            Order::AttackMove { destination, .. } => {
                Some(Self::ground(destination, Intent::Advance))
            }
            Order::Attack(target) => Self::actor(world, viewer, target, Intent::Attack)
                .or_else(|| Self::structure(world, viewer, target, Intent::Attack)),
            Order::Duty(duty) => Self::duty(world, viewer, duty),
            Order::Construct => Some(Self::ground(world.construction_target(unit)?, Intent::Work)),
            Order::Trade(_) => Some(Self::ground(world.trade_destination(unit)?, Intent::Work)),
            Order::Fish(point) => Some(Self::resource(point)),
            Order::Work(site) => Self::structure(world, viewer, site, Intent::Work),
            Order::Garrison { city, .. } => Self::structure(world, viewer, city, Intent::Support),
            Order::Gather(id) => world
                .known_deposits(viewer)
                .find(|d| d.id == id)
                .map(|d| Self::resource(d.pos)),
            Order::DeployMerchant { site, .. } => world
                .discovered_rares(viewer)
                .find(|d| d.id == site)
                .map(|d| Self::resource(d.pos)),
        }
    }

    fn duty(world: &World, viewer: FactionId, duty: Duty) -> Option<Self> {
        match duty {
            Duty::Holding => None,
            Duty::Exploring(p) | Duty::Patrolling { destination: p, .. } => {
                Some(Self::ground(p, Intent::Patrol))
            }
            Duty::Escorting(id) => Self::actor(world, viewer, id, Intent::Support),
            Duty::Repairing(id) | Duty::Recovering(id) => {
                Self::structure(world, viewer, id, Intent::Support)
            }
        }
    }

    fn actor(world: &World, viewer: FactionId, id: EntityId, intent: Intent) -> Option<Self> {
        let unit = world.units.get(&id)?;
        let (x, y) = unit.pos.to_tile();
        (unit.owner == viewer || world.visibility_at(viewer, x, y) == Visibility::Visible)
            .then_some(Self {
                point: unit.pos,
                intent,
                marker: Marker::Actor(unit.id),
            })
    }

    fn structure(world: &World, viewer: FactionId, id: EntityId, intent: Intent) -> Option<Self> {
        let site = world.known_buildings(viewer).find(|site| site.id == id)?;
        Some(Self {
            point: site.center(),
            intent,
            marker: Marker::Structure(site.kind),
        })
    }

    pub(crate) fn path(self, world: &World, id: EntityId) -> impl Iterator<Item = Vec2> + '_ {
        let mut path = world.waypoints(id).peekable();
        let direct = path.peek().is_none().then_some(self.point);
        path.chain(direct)
    }

    fn ground(point: Vec2, intent: Intent) -> Self {
        Self {
            point,
            intent,
            marker: Marker::Ground,
        }
    }

    fn resource(point: Vec2) -> Self {
        Self {
            point,
            intent: Intent::Work,
            marker: Marker::Resource,
        }
    }
}

pub fn route(world: &World, viewer: FactionId, id: EntityId) -> impl Iterator<Item = Vec2> + '_ {
    Destination::for_unit(world, viewer, id)
        .into_iter()
        .flat_map(move |destination| destination.path(world, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::Command;

    const HOME: FactionId = FactionId(0);
    const AWAY: FactionId = FactionId(1);

    #[test]
    fn a_workers_line_follows_their_job_and_cannot_expose_a_rivals_orders() {
        let mut w = World::new_skirmish(17, &["One", "Two"]);
        let farm = w
            .buildings
            .values()
            .find(|b| b.owner == HOME && b.kind == BuildingKind::Farm)
            .unwrap();
        let center = farm.center();
        let citizen = w
            .units
            .values()
            .find(|u| u.order == Order::Work(farm.id))
            .unwrap()
            .id;
        let path = |world: &World, viewer| route(world, viewer, citizen).collect::<Vec<_>>();
        assert_eq!(path(&w, HOME), [center]);
        assert!(path(&w, AWAY).is_empty());
        let deposit = w.known_deposits(HOME).next().unwrap();
        w.apply_command(
            HOME,
            &Command::Gather {
                units: vec![citizen],
                node: deposit.id,
            },
        );
        assert_eq!(path(&w, HOME), [deposit.pos]);
        let job = Destination::for_unit(&w, HOME, citizen).unwrap();
        assert_eq!(job.marker, Marker::Resource);
        assert_eq!(job.intent, Intent::Work);
    }

    #[test]
    fn a_focused_target_moves_within_sight_and_disappears_into_the_fog() {
        let mut w = World::new_skirmish(31, &["Home", "Rival"]);
        let first = w.units.values().find(|u| u.owner == HOME).unwrap().id;
        let second = w.units.values().find(|u| u.owner == AWAY).unwrap().id;
        w.units.get_mut(&first).unwrap().order = Order::Attack(second);
        let destination = |world: &World| Destination::for_unit(world, HOME, first);
        assert!(destination(&w).is_none());
        for point in [Vec2::from_tile(9, 10), Vec2::from_tile(11, 8)] {
            w.units.get_mut(&second).unwrap().pos = point;
            let mark = destination(&w).unwrap();
            assert_eq!(mark.intent, Intent::Attack);
            assert_eq!(mark.point, point);
            assert_eq!(route(&w, HOME, first).last(), Some(point));
        }
        w.units.get_mut(&second).unwrap().pos = Vec2::from_tile(39, 39);
        assert!(destination(&w).is_none());
        assert!(route(&w, HOME, first).next().is_none());
    }
}
