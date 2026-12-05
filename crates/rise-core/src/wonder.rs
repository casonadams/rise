use serde::{Deserialize, Serialize};

use crate::types::{Age, Resources};

pub const WONDER_VICTORY_POINTS: u16 = 8;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WonderKind {
    Pyramids,
    Colossus,
    Colosseum,
    TerraCottaArmy,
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
}

const WONDER_SPECS: [WonderSpec; 4] = [
    WonderSpec {
        label: "Pyramids",
        min_age: Age::Ancient,
        cost: Resources::new(200, 250, 100, 150, 0, 0),
        points: 2,
        border_bonus: 3,
        pop_cap_bonus: 5,
        attack_pct_bonus: 0,
        passive_wealth: 4,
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
    },
];

impl WonderKind {
    pub const ALL: [Self; 4] = [
        Self::Pyramids,
        Self::Colossus,
        Self::Colosseum,
        Self::TerraCottaArmy,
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
