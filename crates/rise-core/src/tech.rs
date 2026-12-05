use serde::{Deserialize, Serialize};

use crate::types::Resources;

pub const MAX_TECH_LEVEL: u8 = 7;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TechTrack {
    Military,
    Civic,
    Commerce,
    Science,
}

impl TechTrack {
    pub const ALL: [Self; 4] = [Self::Military, Self::Civic, Self::Commerce, Self::Science];

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Military => "Mil",
            Self::Civic => "Civ",
            Self::Commerce => "Com",
            Self::Science => "Sci",
        }
    }

    pub const fn base_cost(self, next_level: u8) -> Resources {
        if next_level == 1 {
            return match self {
                Self::Military | Self::Civic => Resources::new(120, 0, 0, 0, 0, 0),
                Self::Commerce => Resources::new(60, 60, 0, 0, 0, 0),
                Self::Science => Resources::new(0, 120, 0, 50, 0, 0),
            };
        }
        let k = (next_level as i32) * 50;
        match self {
            Self::Military => Resources::new(k, 0, k / 2, 0, k, 0),
            Self::Civic => Resources::new(0, k, 0, k / 2, k, 0),
            Self::Commerce => Resources::new(0, k / 2, 0, k, k, 0),
            Self::Science => Resources::new(0, 0, 0, k / 2, k + 30, 0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TechLevels {
    pub military: u8,
    pub civic: u8,
    pub commerce: u8,
    pub science: u8,
}

impl TechLevels {
    pub const CLASSICAL_TECH_REQUIREMENT: u16 = 2;

    pub const fn classical_techs_missing(self) -> u16 {
        let completed =
            self.military as u16 + self.civic as u16 + self.commerce as u16 + self.science as u16;
        Self::CLASSICAL_TECH_REQUIREMENT.saturating_sub(completed)
    }

    pub const fn level(self, track: TechTrack) -> u8 {
        match track {
            TechTrack::Military => self.military,
            TechTrack::Civic => self.civic,
            TechTrack::Commerce => self.commerce,
            TechTrack::Science => self.science,
        }
    }

    pub fn next_cost(self, track: TechTrack) -> Option<Resources> {
        let current = self.level(track);
        if current >= MAX_TECH_LEVEL {
            return None;
        }
        let raw = track.base_cost(current + 1);
        Some(self.discount(raw))
    }

    pub fn discount(self, cost: Resources) -> Resources {
        let pct = (100 - i32::from(self.science) * 8).max(44);
        Resources::new(
            (cost.food * pct) / 100,
            (cost.timber * pct) / 100,
            (cost.metal * pct) / 100,
            (cost.wealth * pct) / 100,
            (cost.knowledge * pct) / 100,
            (cost.oil * pct) / 100,
        )
    }

    pub fn increment(&mut self, track: TechTrack) -> bool {
        let slot = match track {
            TechTrack::Military => &mut self.military,
            TechTrack::Civic => &mut self.civic,
            TechTrack::Commerce => &mut self.commerce,
            TechTrack::Science => &mut self.science,
        };
        if *slot >= MAX_TECH_LEVEL {
            return false;
        }
        *slot += 1;
        true
    }

    pub const fn attack_percent(self) -> i32 {
        100 + (self.military as i32) * 15
    }

    pub const fn economy_percent(self) -> i32 {
        100 + (self.commerce as i32) * 20
    }

    pub const fn border_bonus(self) -> i32 {
        (self.civic as i32) * 2
    }

    pub const fn pop_cap_bonus(self) -> u16 {
        (self.military as u16) * 5
    }

    pub const fn vision_bonus(self) -> i32 {
        self.science as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn science_discounts_costs_and_tracks_cap_at_max_level() {
        let mut tech = TechLevels::default();
        let base = tech.next_cost(TechTrack::Military).unwrap();
        assert!(tech.increment(TechTrack::Science));
        let discounted = tech.next_cost(TechTrack::Military).unwrap();
        assert!(discounted.food < base.food);

        for _ in 0..MAX_TECH_LEVEL {
            assert!(tech.increment(TechTrack::Military));
        }
        assert!(!tech.increment(TechTrack::Military));
        assert!(tech.next_cost(TechTrack::Military).is_none());
    }
}
