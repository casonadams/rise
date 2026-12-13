use super::{AirService, Flight, RELIEF_HEAL, SURVEY_RADIUS};
use crate::sim::{Event, SUPPLY_RANGE, TickReport};
use crate::{EntityId, FactionId, TICKS_PER_SECOND, UnitKind, Vec2, World};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlightEvent {
    Surveying,
    SuppliesLanded,
    Deployed(Vec<EntityId>),
    Returned(Vec<EntityId>),
}

impl World {
    pub fn flights(&self) -> impl Iterator<Item = (EntityId, &Flight)> {
        self.flights.iter().map(|(&id, f)| (id, f))
    }

    pub fn flight(&self, airfield: EntityId) -> Option<&Flight> {
        self.flights.get(&airfield)
    }

    pub(in crate::sim) fn in_transit(&self, owner: FactionId) -> impl Iterator<Item = UnitKind> {
        self.flights
            .values()
            .filter(move |flight| flight.owner == owner)
            .flat_map(|f| &f.passengers)
            .map(|u| u.kind)
    }

    pub(in crate::sim) fn reveal_surveys(&mut self) {
        for flight in self
            .flights
            .values()
            .filter(|f| f.service == AirService::Survey)
        {
            let Some(pos) = flight.position(self.tick) else {
                continue;
            };
            let (x, y) = pos.to_tile();
            let radius = if pos == flight.target {
                SURVEY_RADIUS
            } else {
                SURVEY_RADIUS / 2
            };
            for (viewer, grid) in &mut self.vision {
                if self.settings.teams.allied(*viewer, flight.owner) {
                    grid.reveal_circle(&self.map, x, y, radius);
                }
            }
        }
    }

    pub(in crate::sim) fn relief_sites(&self) -> impl Iterator<Item = (FactionId, Vec2)> {
        self.flights
            .values()
            .filter(|f| f.relief_ticks(self.tick) > 0)
            .map(|f| (f.owner, f.target))
    }

    pub(in crate::sim) fn step_flights(&mut self, report: &mut TickReport) {
        if self.flights.is_empty() {
            return;
        }
        let mut flights = std::mem::take(&mut self.flights);
        flights.retain(|&field, flight| {
            if let Some(event) = self.land_flight(flight) {
                report
                    .events
                    .push((flight.owner, Event::Flight { field, event }));
            }
            flight.remaining(self.tick) > 0
        });
        self.flights = flights;
        if self.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            self.distribute_relief();
        }
    }

    fn land_flight(&mut self, flight: &mut Flight) -> Option<FlightEvent> {
        if flight.elapsed(self.tick) == flight.travel_ticks {
            match flight.service {
                AirService::Survey => return Some(FlightEvent::Surveying),
                AirService::Relief => return Some(FlightEvent::SuppliesLanded),
                AirService::Airlift => {
                    let airport = flight.landing.and_then(|id| self.buildings.get(&id))?;
                    if self.accepts_airlift(flight.owner, airport) {
                        let party = self.unload(flight, flight.target);
                        return Some(FlightEvent::Deployed(party));
                    }
                }
            }
        }
        if flight.elapsed(self.tick) == flight.return_tick() && !flight.passengers.is_empty() {
            let party = self.unload(flight, flight.origin);
            return Some(FlightEvent::Returned(party));
        }
        None
    }

    fn unload(&mut self, flight: &mut Flight, at: Vec2) -> Vec<EntityId> {
        let mut party = Vec::with_capacity(flight.passengers.len());
        for mut unit in flight.passengers.drain(..) {
            party.push(unit.id);
            unit.pos = self.deployment_position(unit.kind, at);
            self.units.insert(unit.id, unit);
        }
        party
    }

    fn distribute_relief(&mut self) {
        let sites: Vec<_> = self.relief_sites().collect();
        if sites.is_empty() {
            return;
        }
        let healing: Vec<_> = self
            .units
            .values()
            .filter(|u| u.hp > 0 && !u.kind.is_vessel() && !self.embarked(u))
            .filter(|u| {
                sites.iter().any(|&(owner, pos)| {
                    self.allied(u.owner, owner) && u.pos.within(pos, SUPPLY_RANGE)
                })
            })
            .map(|unit| unit.id)
            .collect();
        for id in healing {
            self.restore_health(id, RELIEF_HEAL);
        }
    }
}
