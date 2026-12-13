mod expedition;
pub use expedition::{BRIDGE_GUARDS, ExpeditionGoal, MissionZone};

use super::{AllegianceStatus, Landscape, Opening, Skirmish, World};
use crate::{Age, BuildingKind, FactionId, Nation, TICKS_PER_SECOND, ai::Difficulty};
use serde::{Deserialize, Serialize};

pub const CAMPAIGN_PLAYER: FactionId = FactionId(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Chapter {
    Landfall,
    Crossroads,
    Lifeline,
    LongWatch,
    Foundries,
    Bridgehead,
    Reckoning,
    Assembly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenario {
    pub seed: u64,
    pub settings: Skirmish,
    pub difficulty: Difficulty,
    pub nations: &'static [Nation],
    pub objectives: &'static [Objective],
    pub gold_minutes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Objective {
    Expedition(ExpeditionGoal),
    Cities(u32),
    Age(Age),
    Harvest(u32),
    Markets(u32),
    Trade,
    Rare,
    Fort,
    Allegiance,
    Survive(u32),
    Oil,
    Smelting(u32),
    Capital,
    Wonders(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub objective: Objective,
    pub amount: u32,
}

impl Progress {
    pub const fn complete(self) -> bool {
        self.amount >= self.objective.target()
    }
}

impl Objective {
    pub const fn target(self) -> u32 {
        match self {
            Self::Expedition(goal) => goal.target(),
            Self::Cities(n)
            | Self::Markets(n)
            | Self::Harvest(n)
            | Self::Survive(n)
            | Self::Smelting(n)
            | Self::Wonders(n) => n,
            Self::Age(_)
            | Self::Trade
            | Self::Rare
            | Self::Fort
            | Self::Allegiance
            | Self::Oil
            | Self::Capital => 1,
        }
    }
}

impl Chapter {
    pub const ALL: [Self; 8] = [
        Self::Landfall,
        Self::Crossroads,
        Self::Lifeline,
        Self::LongWatch,
        Self::Foundries,
        Self::Bridgehead,
        Self::Reckoning,
        Self::Assembly,
    ];

    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self as usize + 1).copied()
    }

    pub const fn scenario(self) -> Scenario {
        SCENARIOS[self as usize]
    }
}

const SCENARIOS: [Scenario; Chapter::ALL.len()] = [
    Scenario {
        seed: 1813,
        settings: Skirmish::new(Landscape::Heartland, Opening::Ancient),
        difficulty: Difficulty::Relaxed,
        nations: &[Nation::China, Nation::Persia],
        objectives: &[
            Objective::Age(Age::Classical),
            Objective::Cities(2),
            Objective::Harvest(3),
        ],
        gold_minutes: 4,
    },
    Scenario {
        seed: 479,
        settings: Skirmish::new(Landscape::Woodlands, Opening::Classical),
        difficulty: Difficulty::Relaxed,
        nations: &[Nation::Persia, Nation::Japan],
        objectives: &[Objective::Markets(2), Objective::Trade, Objective::Rare],
        gold_minutes: 4,
    },
    Scenario {
        seed: 8,
        settings: Skirmish::new(Landscape::Archipelago, Opening::Classical),
        difficulty: Difficulty::Relaxed,
        nations: &[Nation::China, Nation::Egypt],
        objectives: &[
            Objective::Expedition(ExpeditionGoal::Fishing(2)),
            Objective::Expedition(ExpeditionGoal::Settlement),
            Objective::Expedition(ExpeditionGoal::Shipping),
        ],
        gold_minutes: 5,
    },
    Scenario {
        seed: 2981,
        settings: Skirmish::new(Landscape::Highlands, Opening::Classical),
        difficulty: Difficulty::Standard,
        nations: &[Nation::Japan, Nation::Greece, Nation::Egypt],
        objectives: &[
            Objective::Fort,
            Objective::Allegiance,
            Objective::Survive(360),
        ],
        gold_minutes: 8,
    },
    Scenario {
        seed: 9019,
        settings: Skirmish::new(Landscape::Highlands, Opening::Industrial),
        difficulty: Difficulty::Standard,
        nations: &[Nation::Egypt, Nation::Rome, Nation::China],
        objectives: &[
            Objective::Oil,
            Objective::Smelting(2),
            Objective::Age(Age::Modern),
        ],
        gold_minutes: 7,
    },
    Scenario {
        seed: 414,
        settings: Skirmish::new(Landscape::Riverlands, Opening::Industrial),
        difficulty: Difficulty::Standard,
        nations: &[Nation::Persia, Nation::Japan],
        objectives: &[
            Objective::Expedition(ExpeditionGoal::Settlement),
            Objective::Expedition(ExpeditionGoal::Fort),
            Objective::Expedition(ExpeditionGoal::Hold(75)),
        ],
        gold_minutes: 7,
    },
    Scenario {
        seed: 1361,
        settings: Skirmish::new(Landscape::Woodlands, Opening::Classical),
        difficulty: Difficulty::Standard,
        nations: &[Nation::Rome, Nation::Greece, Nation::Persia],
        objectives: &[
            Objective::Cities(3),
            Objective::Capital,
            Objective::Wonders(3),
        ],
        gold_minutes: 14,
    },
    Scenario {
        seed: 14057,
        settings: Skirmish::new(Landscape::Heartland, Opening::Industrial),
        difficulty: Difficulty::Veteran,
        nations: &[
            Nation::Greece,
            Nation::Egypt,
            Nation::Japan,
            Nation::China,
            Nation::Rome,
            Nation::Persia,
        ],
        objectives: &[],
        gold_minutes: 18,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Run {
    chapter: Chapter,
    held_ticks: u32,
}

impl World {
    pub fn new_campaign(chapter: Chapter, player: &str) -> Self {
        let spec = chapter.scenario();
        let entrants: Vec<_> = spec
            .nations
            .iter()
            .enumerate()
            .map(|(index, &nation)| {
                (
                    if index == 0 {
                        player
                    } else {
                        nation.spec().name
                    },
                    nation,
                )
            })
            .collect();
        let mut world = Self::new_game(spec.seed, &entrants, spec.settings);
        world.campaign = Some(Run {
            chapter,
            held_ticks: 0,
        });
        world
    }

    pub const fn chapter(&self) -> Option<Chapter> {
        match self.campaign {
            Some(run) => Some(run.chapter),
            None => None,
        }
    }

    pub fn objectives(&self) -> impl Iterator<Item = Progress> + '_ {
        self.chapter()
            .into_iter()
            .flat_map(|c| c.scenario().objectives)
            .map(|&objective| Progress {
                objective,
                amount: self.objective_amount(objective),
            })
    }

    pub(super) fn mission_active(&self, owner: FactionId) -> bool {
        owner == CAMPAIGN_PLAYER
            && self
                .chapter()
                .is_some_and(|c| !c.scenario().objectives.is_empty())
    }

    fn objective_amount(&self, objective: Objective) -> u32 {
        let owner = CAMPAIGN_PLAYER;
        match objective {
            Objective::Expedition(goal) => self.expedition_progress(goal),
            Objective::Age(age) => u32::from(self.factions[&owner].age >= age),
            Objective::Cities(_) => self.city_count(owner) as u32,
            Objective::Harvest(_) => self.improved_production(BuildingKind::Granary),
            Objective::Markets(_) => self
                .working_sites(BuildingKind::Market)
                .filter(|b| {
                    b.economic_city
                        .is_some_and(|id| self.cities(owner).any(|city| city.id == id))
                })
                .count() as u32,
            Objective::Trade => self.active_routes(crate::UnitKind::Caravan).count() as u32,
            Objective::Rare => self.connected_rares(owner).count() as u32,
            Objective::Fort => self.working_sites(BuildingKind::Fort).count() as u32,
            Objective::Allegiance => {
                u32::from(self.allegiance(owner) == AllegianceStatus::Complete)
            }
            Objective::Survive(seconds) => {
                (self.tick.0 / u64::from(TICKS_PER_SECOND)).min(u64::from(seconds)) as u32
            }
            Objective::Oil => self.working_sites(BuildingKind::OilWell).count() as u32,
            Objective::Smelting(_) => self.improved_production(BuildingKind::Smelter),
            Objective::Capital => self
                .cities(owner)
                .filter(|city| {
                    self.capitals
                        .iter()
                        .any(|(&founder, &id)| founder != owner && id == city.id)
                        && !self.sieges.contains_key(&city.id)
                })
                .count() as u32,
            Objective::Wonders(_) => u32::from(self.wonder_points(owner)),
        }
    }

    fn working_sites(&self, kind: BuildingKind) -> impl Iterator<Item = &super::Building> {
        self.buildings
            .values()
            .filter(move |b| b.kind == kind && b.owner == CAMPAIGN_PLAYER && b.hp > 0)
    }

    fn improved_production(&self, kind: BuildingKind) -> u32 {
        self.working_sites(kind)
            .filter_map(|b| self.district_effect(b.id))
            .filter(|e| e.active)
            .map(|e| e.producers as u32)
            .sum()
    }
}

#[cfg(test)]
mod tests;
