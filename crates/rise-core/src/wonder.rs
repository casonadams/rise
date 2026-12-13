use serde::{Deserialize, Serialize};

use crate::types::{Age, BuildingKind, ResourceKind, Resources};

pub const WONDER_VICTORY_POINTS: u16 = 8;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WonderKind {
    Pyramids,
    Colossus,
    Colosseum,
    TerraCottaArmy,
    SilkCourt,
    MeridianClock,
    Conservatory,
    HallOfReason,
    IronArcade,
    GreatLift,
    SunTower,
    OrbitalPort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patronage {
    pub building: BuildingKind,
    pub resource: ResourceKind,
    pub bonus: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WonderSpec {
    pub label: &'static str,
    pub min_age: Age,
    pub cost: Resources,
    pub points: u16,
    pub border_bonus: i32,
    pub pop_cap_bonus: u16,
    pub attack_pct_bonus: i32,
    pub passive_wealth: i32,
    pub patronage: Option<Patronage>,
}

const WONDER_SPECS: [WonderSpec; WonderKind::ALL.len()] = [
    WonderSpec {
        label: "Pyramids",
        min_age: Age::Ancient,
        cost: Resources::new(200, 250, 100, 150, 0, 0),
        points: 2,
        border_bonus: 3,
        pop_cap_bonus: 5,
        attack_pct_bonus: 0,
        passive_wealth: 4,
        patronage: None,
    },
    WonderSpec {
        label: "Colossus",
        min_age: Age::Classical,
        cost: Resources::new(150, 200, 250, 250, 0, 0),
        points: 3,
        border_bonus: 2,
        pop_cap_bonus: 15,
        attack_pct_bonus: 0,
        passive_wealth: 10,
        patronage: None,
    },
    WonderSpec {
        label: "Colosseum",
        min_age: Age::Classical,
        cost: Resources::new(200, 250, 200, 200, 0, 0),
        points: 3,
        border_bonus: 4,
        pop_cap_bonus: 5,
        attack_pct_bonus: 15,
        passive_wealth: 4,
        patronage: None,
    },
    WonderSpec {
        label: "Terra Cotta Army",
        min_age: Age::Medieval,
        cost: Resources::new(250, 300, 300, 250, 100, 0),
        points: 4,
        border_bonus: 2,
        pop_cap_bonus: 10,
        attack_pct_bonus: 10,
        passive_wealth: 4,
        patronage: None,
    },
    WonderSpec {
        label: "Silk Court",
        min_age: Age::Medieval,
        cost: Resources::new(260, 350, 240, 380, 160, 0),
        points: 3,
        border_bonus: 3,
        pop_cap_bonus: 10,
        attack_pct_bonus: 0,
        passive_wealth: 12,
        patronage: Some(Patronage {
            building: BuildingKind::Market,
            resource: ResourceKind::Wealth,
            bonus: 24,
        }),
    },
    WonderSpec {
        label: "Meridian Clock",
        min_age: Age::Gunpowder,
        cost: Resources::new(320, 340, 380, 380, 380, 0),
        points: 4,
        border_bonus: 4,
        pop_cap_bonus: 10,
        attack_pct_bonus: 5,
        passive_wealth: 10,
        patronage: Some(Patronage {
            building: BuildingKind::Watchtower,
            resource: ResourceKind::Knowledge,
            bonus: 18,
        }),
    },
    WonderSpec {
        label: "Royal Conservatory",
        min_age: Age::Enlightenment,
        cost: Resources::new(460, 240, 250, 320, 640, 0),
        points: 4,
        border_bonus: 2,
        pop_cap_bonus: 20,
        attack_pct_bonus: 0,
        passive_wealth: 10,
        patronage: Some(Patronage {
            building: BuildingKind::Granary,
            resource: ResourceKind::Food,
            bonus: 40,
        }),
    },
    WonderSpec {
        label: "Hall of Reason",
        min_age: Age::Enlightenment,
        cost: Resources::new(240, 220, 240, 340, 800, 0),
        points: 4,
        border_bonus: 4,
        pop_cap_bonus: 10,
        attack_pct_bonus: 0,
        passive_wealth: 10,
        patronage: Some(Patronage {
            building: BuildingKind::Library,
            resource: ResourceKind::Knowledge,
            bonus: 30,
        }),
    },
    WonderSpec {
        label: "Iron Arcade",
        min_age: Age::Industrial,
        cost: Resources::new(260, 310, 370, 390, 720, 80),
        points: 4,
        border_bonus: 3,
        pop_cap_bonus: 20,
        attack_pct_bonus: 5,
        passive_wealth: 15,
        patronage: Some(Patronage {
            building: BuildingKind::LumberMill,
            resource: ResourceKind::Timber,
            bonus: 48,
        }),
    },
    WonderSpec {
        label: "Great Lift",
        min_age: Age::Industrial,
        cost: Resources::new(300, 260, 460, 360, 650, 90),
        points: 4,
        border_bonus: 4,
        pop_cap_bonus: 10,
        attack_pct_bonus: 10,
        passive_wealth: 10,
        patronage: Some(Patronage {
            building: BuildingKind::Smelter,
            resource: ResourceKind::Metal,
            bonus: 42,
        }),
    },
    WonderSpec {
        label: "Sun Tower",
        min_age: Age::Modern,
        cost: Resources::new(380, 340, 490, 430, 1000, 140),
        points: 5,
        border_bonus: 4,
        pop_cap_bonus: 20,
        attack_pct_bonus: 0,
        passive_wealth: 20,
        patronage: Some(Patronage {
            building: BuildingKind::Mine,
            resource: ResourceKind::Oil,
            bonus: 30,
        }),
    },
    WonderSpec {
        label: "Orbital Port",
        min_age: Age::Information,
        cost: Resources::new(300, 340, 580, 500, 1350, 300),
        points: 5,
        border_bonus: 5,
        pop_cap_bonus: 20,
        attack_pct_bonus: 5,
        passive_wealth: 20,
        patronage: Some(Patronage {
            building: BuildingKind::Airfield,
            resource: ResourceKind::Knowledge,
            bonus: 80,
        }),
    },
];

impl WonderKind {
    pub const ALL: [Self; 12] = [
        Self::Pyramids,
        Self::Colossus,
        Self::Colosseum,
        Self::TerraCottaArmy,
        Self::SilkCourt,
        Self::MeridianClock,
        Self::Conservatory,
        Self::HallOfReason,
        Self::IronArcade,
        Self::GreatLift,
        Self::SunTower,
        Self::OrbitalPort,
    ];

    pub const fn spec(self) -> WonderSpec {
        WONDER_SPECS[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wonder_specs_have_positive_points_and_costs() {
        for kind in WonderKind::ALL {
            let spec = kind.spec();
            assert!(spec.points > 0);
            assert!(spec.cost.timber > 0);
        }
    }
}
