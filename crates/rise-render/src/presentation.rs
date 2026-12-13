use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    System,
    Full,
    Reduced,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthBars {
    #[default]
    Automatic,
    Always,
    Selected,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Identity {
    #[default]
    Colors,
    Numbered,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    pub motion: Motion,
    pub health: HealthBars,
    pub identity: Identity,
}

impl HealthBars {
    pub const fn unit(self, unit: &crate::scene::DrawableUnit) -> bool {
        match self {
            Self::Automatic => unit.hp_ratio < 1. || (unit.selected && unit.kind.is_combatant()),
            Self::Always => true,
            Self::Selected => unit.selected,
        }
    }

    pub fn building(self, building: &crate::scene::DrawableBuilding) -> bool {
        let Some(health) = building.hp_ratio else {
            return false;
        };
        match self {
            Self::Automatic => building.selected || health < 1.,
            Self::Always => true,
            Self::Selected => building.selected,
        }
    }
}

pub fn countdown(ticks: u64) -> String {
    let seconds = ticks.div_ceil(u64::from(rise_core::TICKS_PER_SECOND));
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn countdown_rounds_up_and_displays_minutes_on_both_sides_of_the_boundary() {
        let minute = u64::from(rise_core::TICKS_PER_SECOND) * 60;
        for (ticks, expected) in [
            (0, "0:00"),
            (1, "0:01"),
            (minute - 1, "1:00"),
            (minute, "1:00"),
            (minute + 1, "1:01"),
        ] {
            assert_eq!(super::countdown(ticks), expected);
        }
    }
}
