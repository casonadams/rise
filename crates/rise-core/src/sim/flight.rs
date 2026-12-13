mod dispatch;
mod operations;
pub use operations::FlightEvent;
#[cfg(test)]
mod tests;

use super::Unit;
use crate::{Age, EntityId, FIXED_SCALE, FactionId, Resources, TICKS_PER_SECOND, Tick, Vec2};
use serde::{Deserialize, Serialize};

pub const BOARDING_RADIUS: i32 = 5 * FIXED_SCALE;
pub const AIRLIFT_CAPACITY: usize = 8;
pub const SURVEY_RADIUS: i32 = 9;
pub const RELIEF_HEAL: i32 = 3;
const TURNAROUND_SECONDS: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirService {
    Survey,
    Relief,
    Airlift,
}

impl AirService {
    pub const ALL: [Self; 3] = [Self::Survey, Self::Relief, Self::Airlift];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Survey => "Survey",
            Self::Relief => "Relief",
            Self::Airlift => "Airlift",
        }
    }

    pub const fn price(self) -> Resources {
        match self {
            Self::Survey => Resources::new(0, 0, 0, 0, 0, 20),
            Self::Relief => Resources::new(65, 0, 0, 0, 0, 35),
            Self::Airlift => Resources::new(0, 0, 0, 30, 0, 45),
        }
    }

    pub const fn active_seconds(self) -> u32 {
        match self {
            Self::Survey => 20,
            Self::Relief => 30,
            Self::Airlift => 0,
        }
    }

    pub const fn range(age: Age) -> i32 {
        let tiles = match age {
            Age::Ancient | Age::Classical | Age::Medieval | Age::Gunpowder | Age::Enlightenment => {
                0
            }
            Age::Industrial => 26,
            Age::Modern => 38,
            Age::Information => 56,
        };
        tiles * FIXED_SCALE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightPlan {
    pub airfield: EntityId,
    pub service: AirService,
    pub tile: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightBlock {
    Unavailable,
    Disconnected,
    Busy,
    OutsideMap,
    OutOfRange,
    InsufficientResources,
    Unseen,
    NeedLand,
    NoReserves,
    NoLandingSite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightOffer {
    pub origin: Vec2,
    pub range: i32,
    pub price: Resources,
    pub reserves: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightRoute {
    pub origin: Vec2,
    pub destination: Vec2,
    pub travel_ticks: u32,
    pub airfield: EntityId,
    pub service: AirService,
    landing: Option<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightPhase {
    Outbound,
    Surveying,
    Returning,
    Refueling,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flight {
    owner: FactionId,
    service: AirService,
    origin: Vec2,
    target: Vec2,
    landing: Option<EntityId>,
    passengers: Vec<Unit>,
    started: Tick,
    travel_ticks: u32,
}

impl Flight {
    pub const fn owner(&self) -> FactionId {
        self.owner
    }
    pub const fn service(&self) -> AirService {
        self.service
    }
    pub const fn origin(&self) -> Vec2 {
        self.origin
    }
    pub const fn destination(&self) -> Vec2 {
        self.target
    }
    pub fn carries(&self, id: EntityId) -> bool {
        self.passengers.iter().any(|unit| unit.id == id)
    }
    pub fn passenger_count(&self) -> usize {
        self.passengers.len()
    }

    pub const fn travel_ticks(&self) -> u32 {
        self.travel_ticks
    }

    fn elapsed(&self, now: Tick) -> u32 {
        now.0
            .saturating_sub(self.started.0)
            .min(u64::from(u32::MAX)) as u32
    }

    fn departure(&self) -> u32 {
        let loiter = if self.service == AirService::Survey {
            self.service.active_seconds()
        } else {
            0
        };
        self.travel_ticks + loiter * TICKS_PER_SECOND
    }

    fn return_tick(&self) -> u32 {
        self.departure() + self.travel_ticks
    }

    pub fn remaining(&self, now: Tick) -> u32 {
        let rest = self.return_tick() + TURNAROUND_SECONDS * TICKS_PER_SECOND;
        let end = self.travel_ticks + self.service.active_seconds() * TICKS_PER_SECOND;
        rest.max(end).saturating_sub(self.elapsed(now))
    }

    pub fn phase(&self, now: Tick) -> FlightPhase {
        let elapsed = self.elapsed(now);
        if elapsed < self.travel_ticks {
            FlightPhase::Outbound
        } else if elapsed < self.departure() {
            FlightPhase::Surveying
        } else if elapsed < self.return_tick() {
            FlightPhase::Returning
        } else {
            FlightPhase::Refueling
        }
    }

    pub fn phase_ticks(&self, now: Tick) -> u32 {
        let next = match self.phase(now) {
            FlightPhase::Outbound => self.travel_ticks,
            FlightPhase::Surveying => self.departure(),
            FlightPhase::Returning => self.return_tick(),
            FlightPhase::Refueling => return self.remaining(now),
        };
        next.saturating_sub(self.elapsed(now))
    }

    pub fn position(&self, now: Tick) -> Option<Vec2> {
        let elapsed = self.elapsed(now);
        let travel = match self.phase(now) {
            FlightPhase::Outbound => elapsed,
            FlightPhase::Surveying => return Some(self.target),
            FlightPhase::Returning => self.return_tick() - elapsed,
            FlightPhase::Refueling => return None,
        };
        let step = i64::from(self.origin.distance(self.target)) * i64::from(travel)
            / i64::from(self.travel_ticks);
        Some(self.origin.step_toward(self.target, step as i32))
    }

    pub fn relief_ticks(&self, now: Tick) -> u32 {
        let elapsed = self.elapsed(now);
        if self.service != AirService::Relief || elapsed < self.travel_ticks {
            return 0;
        }
        (self.travel_ticks + self.service.active_seconds() * TICKS_PER_SECOND)
            .saturating_sub(elapsed)
    }
}
