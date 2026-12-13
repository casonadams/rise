use super::Difficulty;
use crate::sim::{Law, Seat, VictoryRule};
use crate::{Age, BuildingKind as Site, Nation, TechTrack as Track, UnitKind as Unit};

#[derive(Clone, Copy)]
pub(super) enum Goal {
    Build(Site, usize),
    Legislate(Seat),
    Train(Unit, usize),
    Army(usize),
    Research(Track, u8),
    Advance(Age),
    Allegiance,
    Wonder,
    Patronage,
}

use Goal::{Advance, Allegiance, Army, Build, Research, Train, Wonder};

const FOUNDATION: &[Goal] = &[
    Research(Track::Civic, 1),
    Train(Unit::Citizen, 6),
    Build(Site::Barracks, 1),
    Build(Site::Library, 1),
    Build(Site::City, 2),
    Train(Unit::Citizen, 7),
    Research(Track::Military, 1),
    Army(2),
    Research(Track::Commerce, 1),
    Build(Site::Market, 1),
    Army(3),
    Advance(Age::Classical),
];

const TRADE: &[Goal] = &[
    Build(Site::Mine, 1),
    Train(Unit::Citizen, 8),
    Train(Unit::Caravan, 1),
    Train(Unit::Merchant, 1),
    Goal::Legislate(Seat::Charter),
    Research(Track::Science, 1),
    Build(Site::Stable, 1),
    Train(Unit::Cavalry, 1),
    Train(Unit::Slinger, 1),
    Advance(Age::Medieval),
];

const FISHERIES: &[Goal] = &[Build(Site::Harbor, 1), Train(Unit::FishingBoat, 1)];

const SHIPPING: &[Goal] = &[
    Train(Unit::Warship, 1),
    Build(Site::Harbor, 2),
    Train(Unit::TradeShip, 1),
    Train(Unit::FishingBoat, 2),
];

const DEFENSE: &[Goal] = &[
    Research(Track::Commerce, 2),
    Research(Track::Military, 2),
    Build(Site::Watchtower, 1),
    Build(Site::Granary, 1),
    Build(Site::Farm, 4),
    Build(Site::Woodcutter, 2),
    Army(6),
    Build(Site::SiegeFactory, 1),
    Train(Unit::Siege, 1),
    Train(Unit::SupplyWagon, 1),
];

const THIRD_CITY: &[Goal] = &[
    Research(Track::Science, 2),
    Research(Track::Civic, 2),
    Build(Site::City, 3),
    Train(Unit::Citizen, 10),
    Build(Site::Fort, 1),
    Allegiance,
];

const INDUSTRY: &[Goal] = &[
    Build(Site::OilWell, 1),
    Goal::Legislate(Seat::Reform),
    Build(Site::Mine, 2),
    Build(Site::Smelter, 1),
    Build(Site::Airfield, 1),
    Research(Track::Science, 5),
    Advance(Age::Modern),
];

const GROWTH: &[Goal] = &[
    Build(Site::Market, 2),
    Train(Unit::Caravan, 2),
    Build(Site::LumberMill, 1),
    Build(Site::Farm, 5),
    Train(Unit::Citizen, 12),
    Build(Site::Mine, 2),
    Build(Site::Smelter, 1),
    Research(Track::Commerce, 3),
    Research(Track::Military, 3),
    Research(Track::Science, 3),
    Advance(Age::Gunpowder),
    Build(Site::Library, 2),
    Army(9),
    Research(Track::Science, 4),
    Research(Track::Commerce, 4),
    Advance(Age::Enlightenment),
    Research(Track::Military, 4),
    Research(Track::Civic, 3),
    Advance(Age::Industrial),
];

const SCIENCE: &[Goal] = &[
    Research(Track::Science, 6),
    Build(Site::Library, 3),
    Research(Track::Science, crate::MAX_TECH_LEVEL),
    Advance(Age::Information),
];

const CORE_CITIES: usize = 5;

const CAMPAIGN: &[Goal] = &[
    Research(Track::Military, crate::MAX_TECH_LEVEL),
    Research(Track::Commerce, 4),
    Research(Track::Civic, 4),
    Build(Site::City, CORE_CITIES),
    Build(Site::Barracks, 2),
    Train(Unit::Citizen, 13),
    Train(Unit::Scout, 1),
    Build(Site::Farm, 6),
    Build(Site::Woodcutter, 3),
    Build(Site::Market, 3),
    Train(Unit::Caravan, 4),
    Train(Unit::Siege, 3),
    Research(Track::Commerce, crate::MAX_TECH_LEVEL),
];

pub(super) fn contested(rule: VictoryRule) -> bool {
    match rule {
        VictoryRule::Standard | VictoryRule::Prestige => false,
        VictoryRule::Dominion | VictoryRule::Conquest => true,
    }
}

pub(super) fn policy(seat: Seat, nation: Nation, rule: VictoryRule) -> Law {
    match seat {
        Seat::Charter if rule == VictoryRule::Dominion => Law::FreeCities,
        Seat::Charter => match nation {
            Nation::Rome | Nation::Japan => Law::RoyalGuard,
            Nation::Egypt | Nation::Persia => Law::MerchantLeague,
            Nation::Greece => Law::ScholarsCourt,
            Nation::China => Law::FreeCities,
        },
        Seat::Reform if rule == VictoryRule::Dominion => Law::PublicWorks,
        Seat::Reform if rule == VictoryRule::Conquest => Law::RailNetwork,
        Seat::Reform => match nation {
            Nation::Greece | Nation::China => Law::PublicSchools,
            Nation::Egypt => Law::PublicWorks,
            Nation::Persia => Law::TradeBanks,
            Nation::Japan | Nation::Rome => Law::RailNetwork,
        },
    }
}

fn ambition(nation: Nation, rule: VictoryRule) -> &'static [Goal] {
    match nation {
        Nation::Egypt if contested(rule) => &[Build(Site::Barracks, 2), Train(Unit::Citizen, 11)],
        Nation::Egypt => &[Wonder],
        Nation::Persia if rule == VictoryRule::Conquest => {
            &[Build(Site::Market, 2), Train(Unit::Caravan, 2)]
        }
        Nation::China if rule == VictoryRule::Conquest => &[Build(Site::Barracks, 2)],
        Nation::Persia | Nation::China => &[
            Research(Track::Civic, 3),
            Build(Site::City, 4),
            Build(Site::Fort, 2),
            Research(Track::Civic, 4),
            Build(Site::City, CORE_CITIES),
        ],
        Nation::Rome | Nation::Japan if rule == VictoryRule::Standard => &[
            Research(Track::Military, 3),
            Research(Track::Civic, 3),
            Build(Site::City, 4),
            Build(Site::Fort, 2),
            Research(Track::Military, 4),
        ],
        Nation::Rome | Nation::Japan => &[Research(Track::Military, 4)],
        Nation::Greece => &[Research(Track::Science, 4), Build(Site::Library, 2)],
    }
}

pub(super) fn mobilization(world: &crate::World, faction: &crate::Faction) -> Option<usize> {
    if !contested(world.settings().victory)
        || faction.age < Age::Industrial
        || faction.tech.military < 6
    {
        return None;
    }
    let additional = world.city_count(faction.id).saturating_sub(CORE_CITIES);
    Some(additional.min(6) * 2)
}

struct CulturalGoals {
    early: &'static [Goal],
    after_defense: &'static [Goal],
}

fn culture(nation: Nation, rule: VictoryRule, age: Age, rivals: usize) -> CulturalGoals {
    if contested(rule)
        || (nation == Nation::Egypt && (age < Age::Industrial || rivals > 1))
        || (rule == VictoryRule::Standard && matches!(nation, Nation::Rome | Nation::Japan))
    {
        CulturalGoals {
            early: &[],
            after_defense: &[],
        }
    } else if nation == Nation::Egypt {
        CulturalGoals {
            early: &[Goal::Patronage],
            after_defense: &[Wonder],
        }
    } else {
        CulturalGoals {
            early: &[],
            after_defense: &[Goal::Patronage],
        }
    }
}

pub(super) fn plan(
    world: &crate::World,
    faction: &crate::Faction,
    difficulty: Difficulty,
) -> impl Iterator<Item = Goal> {
    let settings = world.settings();
    let age = faction.age;
    let nation = faction.nation;
    let rule = settings.victory;
    let coastal = settings.landscape.has_waterways();
    let modern = if age >= Age::Industrial {
        INDUSTRY
    } else {
        &[]
    };
    let ambition = ambition(nation, rule);
    let rivals = world
        .factions
        .values()
        .filter(|other| !other.defeated && !world.allied(faction.id, other.id))
        .count();
    let culture = culture(nation, rule, age, rivals);
    let strength = match difficulty {
        Difficulty::Relaxed => 12,
        Difficulty::Standard => 13,
        Difficulty::Veteran => 20,
    };
    let campaign = if contested(rule) && age >= Age::Gunpowder {
        CAMPAIGN
    } else {
        &[]
    };
    let target = if contested(rule) {
        strength + 8 + mobilization(world, faction).unwrap_or_default()
    } else {
        strength
    };
    [
        FOUNDATION,
        TRADE,
        culture.early,
        modern,
        if coastal { FISHERIES } else { &[] },
        DEFENSE,
        culture.after_defense,
        THIRD_CITY,
        if coastal { SHIPPING } else { &[] },
        ambition,
        campaign,
        GROWTH,
        SCIENCE,
        if coastal {
            &[Train(Unit::Warship, 3)]
        } else {
            &[]
        },
    ]
    .into_iter()
    .flatten()
    .copied()
    .chain([
        Army(target),
        Wonder,
        Research(Track::Military, crate::MAX_TECH_LEVEL),
    ])
}
