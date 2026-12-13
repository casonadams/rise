use super::Strike;
use crate::{BuildingKind, EntityId, FactionId, ResearchProject, ResourceKind};

#[derive(Default, Debug, PartialEq, Eq)]
pub struct TickReport {
    pub strikes: Vec<Strike>,
    pub events: Vec<(FactionId, Event)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Trained(EntityId),
    Surveyed {
        site: super::Landmark,
        reward: i32,
    },
    Flight {
        field: EntityId,
        event: super::FlightEvent,
    },
    Constructed(EntityId),
    Refunded(BuildingKind),
    Wonder(crate::WonderKind, super::WonderEvent),
    Discovered(ResearchProject),
    Adopted(super::Law),
    Pact {
        partner: FactionId,
        terms: super::Accord,
        event: super::PactEvent,
    },
    Aid {
        recipient: FactionId,
        resource: ResourceKind,
    },
}
