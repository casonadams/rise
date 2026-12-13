use super::{Landscape, Opening, Skirmish, World};
use crate::{
    Age, BuildingKind, FactionId, MAX_TECH_LEVEL, TICKS_PER_SECOND, Terrain, WONDER_VICTORY_POINTS,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PRESTIGE_SECONDS: u32 = 15 * 60;
pub const LAND_SCORE: u32 = 4;
pub const CITY_SCORE: u32 = 50;
pub const WONDER_SCORE: u32 = 25;
pub const RESEARCH_SCORE: u32 = 10;
pub const AGE_SCORE: u32 = 25;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VictoryRule {
    #[default]
    Standard,
    Conquest,
    Dominion,
    Prestige,
}

impl VictoryRule {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Conquest => "Conquest",
            Self::Dominion => "Dominion",
            Self::Prestige => "Prestige",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Standard => Self::Conquest,
            Self::Conquest => Self::Dominion,
            Self::Dominion => Self::Prestige,
            Self::Prestige => Self::Standard,
        }
    }

    pub fn paths(self) -> impl Iterator<Item = Victory> {
        std::iter::once(Victory::Conquest)
            .chain(self.claims().iter().copied())
            .chain((self == Self::Prestige).then_some(Victory::Prestige))
    }

    const fn claims(self) -> &'static [Victory] {
        match self {
            Self::Standard => &[Victory::Wonders, Victory::Science, Victory::Territory],
            Self::Dominion => &[Victory::Territory],
            Self::Conquest | Self::Prestige => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreePlayProgress {
    reached: Vec<Victory>,
    pub roads: usize,
}

impl FreePlayProgress {
    pub const GOALS: &'static [Victory] = VictoryRule::Standard.claims();

    pub fn reached(&self, goal: Victory) -> bool {
        self.reached.contains(&goal)
    }
}

pub const VICTORY_HOLD_SECONDS: u32 = 120;
pub const TERRITORY_THRESHOLD: u32 = 60;
pub const CONTROL_CITIES: usize = 3;
pub const SCIENCE_LIBRARIES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Victory {
    Conquest,
    Wonders,
    Territory,
    Science,
    Mission,
    Prestige,
}

impl Victory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Conquest => "Conquest",
            Self::Wonders => "Wonders",
            Self::Territory => "Territory",
            Self::Science => "Science",
            Self::Mission => "Mission objectives",
            Self::Prestige => "Prestige",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VictoryBid {
    pub kind: Victory,
    pub remaining: u32,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct VictoryState {
    method: Option<Victory>,
    bids: BTreeMap<FactionId, VictoryBid>,
    territory: BTreeMap<FactionId, u32>,
    land: u32,
}

impl VictoryState {
    pub(super) fn update_territory(&mut self, map: &crate::Map) {
        let mut area = 0;
        self.territory.clear();
        for (&tile, owner) in map.tiles.iter().zip(&map.owners) {
            if tile != Terrain::Water {
                area += 1;
                if let Some(owner) = owner {
                    *self.territory.entry(*owner).or_default() += 1;
                }
            }
        }
        self.land = area;
    }
}

impl World {
    pub fn new_free_play(
        seed: u64,
        player: (&str, crate::Nation),
        landscape: Landscape,
        opening: Opening,
    ) -> Self {
        // Conquest needs a rival and has no timed claims. A single seat stays open-ended across saves.
        let settings = Skirmish {
            victory: VictoryRule::Conquest,
            ..Skirmish::new(landscape, opening)
        };
        Self::new_game(seed, &[player], settings)
    }

    pub fn is_free_play(&self) -> bool {
        self.factions.len() == 1
            && self.settings.victory == VictoryRule::Conquest
            && self.chapter().is_none()
    }

    pub fn free_play_progress(&self, owner: FactionId) -> Option<FreePlayProgress> {
        (self.is_free_play() && self.factions.contains_key(&owner)).then(|| FreePlayProgress {
            reached: FreePlayProgress::GOALS
                .iter()
                .copied()
                .filter(|&goal| self.meets_goal(owner, goal))
                .collect(),
            roads: self.trade_roads(owner).count(),
        })
    }

    pub fn victory_method(&self) -> Option<Victory> {
        self.victory.method
    }

    pub fn victory_bids(&self) -> impl Iterator<Item = (FactionId, VictoryBid)> + '_ {
        self.victory.bids.iter().map(|(&owner, &bid)| (owner, bid))
    }

    pub fn territory_percent(&self, owner: FactionId) -> u32 {
        self.claimed(owner) * 100 / self.victory.land.max(1)
    }

    fn claimed(&self, owner: FactionId) -> u32 {
        self.victory
            .territory
            .get(&owner)
            .copied()
            .unwrap_or_default()
    }

    pub fn side_territory(&self, owner: FactionId) -> u32 {
        if self.settings.teams == super::Teams::FreeForAll {
            return self.territory_percent(owner);
        }
        let tiles = self
            .side_members(owner)
            .map(|id| self.claimed(id))
            .sum::<u32>();
        tiles * 100 / self.victory.land.max(1)
    }

    pub fn side_cities(&self, owner: FactionId) -> usize {
        if self.settings.teams == super::Teams::FreeForAll {
            return self.city_count(owner);
        }
        self.side_members(owner).map(|id| self.city_count(id)).sum()
    }

    pub fn prestige(&self, owner: FactionId) -> u32 {
        let Some(faction) = self.factions.get(&owner).filter(|f| !f.defeated) else {
            return 0;
        };
        let levels = crate::TechTrack::ALL
            .iter()
            .map(|&track| u32::from(faction.tech.level(track)))
            .sum::<u32>();
        self.territory_percent(owner) * LAND_SCORE
            + self.city_count(owner) as u32 * CITY_SCORE
            + u32::from(self.wonder_points(owner)) * WONDER_SCORE
            + levels * RESEARCH_SCORE
            + faction.age as u32 * AGE_SCORE
    }

    pub fn side_prestige(&self, owner: FactionId) -> u32 {
        self.side_members(owner).map(|id| self.prestige(id)).sum()
    }

    pub fn prestige_time_left(&self) -> Option<u64> {
        (self.settings.victory == VictoryRule::Prestige)
            .then(|| u64::from(PRESTIGE_SECONDS * TICKS_PER_SECOND).saturating_sub(self.tick.0))
    }

    pub fn library_count(&self, owner: FactionId) -> usize {
        self.buildings
            .values()
            .filter(|b| b.kind == BuildingKind::Library && b.owner == owner && b.hp > 0)
            .count()
    }

    pub(super) fn eliminate(&mut self, owner: FactionId) {
        if let Some(f) = self.factions.get_mut(&owner) {
            f.defeated = true;
        }
        self.recall_envoys(owner);
        self.commissions.remove(&owner);
        self.remove_faction_garrisons(owner);
        self.flights.retain(|_, f| f.owner() != owner);
        self.units.retain(|_, u| u.owner != owner);
        self.buildings.retain(|_, b| b.owner != owner);
        self.construction.retain(|site| site.owner != owner);
        self.research
            .retain(|id, _| self.buildings.contains_key(id));
        self.victory.bids.remove(&owner);
        self.recompute_borders();
        self.recompute_vision();
    }

    fn record_defeats(&mut self) {
        let defeated: Vec<_> = self
            .factions
            .values()
            .filter(|f| !f.defeated)
            .filter(|f| !self.sieges.values().any(|s| s.defender == f.id))
            .filter(|f| {
                !self
                    .buildings
                    .values()
                    .any(|b| b.owner == f.id && b.kind == BuildingKind::City)
            })
            .map(|f| f.id)
            .collect();
        for owner in defeated {
            self.eliminate(owner);
        }
    }

    pub(super) fn update_victory(&mut self) {
        self.record_defeats();
        let alive: Vec<_> = self
            .factions
            .values()
            .filter(|f| !f.defeated)
            .map(|f| f.id)
            .collect();
        if let Some(&last) = alive.first()
            && self.factions.len() > 1
            && alive.iter().all(|&other| self.allied(last, other))
        {
            self.win(last, Victory::Conquest);
            return;
        }
        if self.prestige_time_left() == Some(0)
            && let Some(&leader) = alive.iter().max_by_key(|&&id| {
                (
                    self.side_prestige(id),
                    self.side_territory(id),
                    self.prestige(id),
                    std::cmp::Reverse(id),
                )
            })
        {
            self.win(leader, Victory::Prestige);
            return;
        }
        for owner in alive {
            if let Some(kind) = self.advance_bid(owner) {
                self.win(owner, kind);
                return;
            }
        }
    }

    fn win(&mut self, owner: FactionId, kind: Victory) {
        self.winner = Some(owner);
        self.victory.method = Some(kind);
    }

    fn has_capital(&self, owner: FactionId) -> bool {
        self.capitals
            .get(&owner)
            .is_some_and(|id| self.city_usable(*id) && !self.sieges.contains_key(id))
    }

    fn advance_bid(&mut self, owner: FactionId) -> Option<Victory> {
        if !self.has_capital(owner) {
            self.victory.bids.remove(&owner);
            return None;
        }
        if self.mission_active(owner) {
            return self
                .objectives()
                .all(|goal| goal.complete())
                .then_some(Victory::Mission);
        }
        let current = self.victory.bids.get(&owner).copied();
        let target = current
            .map(|bid| bid.kind)
            .filter(|&kind| self.meets_goal(owner, kind))
            .or_else(|| {
                self.settings
                    .victory
                    .claims()
                    .iter()
                    .copied()
                    .find(|&kind| self.meets_goal(owner, kind))
            });
        let Some(kind) = target else {
            self.victory.bids.remove(&owner);
            return None;
        };
        let remaining = current
            .filter(|bid| bid.kind == kind)
            .map_or(VICTORY_HOLD_SECONDS * TICKS_PER_SECOND, |bid| bid.remaining)
            .saturating_sub(1);
        self.victory
            .bids
            .insert(owner, VictoryBid { kind, remaining });
        (remaining == 0).then_some(kind)
    }

    fn meets_goal(&self, owner: FactionId, kind: Victory) -> bool {
        let faction = &self.factions[&owner];
        match kind {
            Victory::Wonders => {
                self.wonder_points(owner) >= WONDER_VICTORY_POINTS && self.has_world_project(owner)
            }
            Victory::Territory => {
                self.side_territory(owner) >= TERRITORY_THRESHOLD
                    && self.side_cities(owner) >= CONTROL_CITIES
                    && (self.settings.teams == super::Teams::FreeForAll
                        || self.side_members(owner).find(|id| self.has_capital(*id)) == Some(owner))
            }
            Victory::Science => {
                faction.age == Age::Information
                    && faction.tech.science == MAX_TECH_LEVEL
                    && self.library_count(owner) >= SCIENCE_LIBRARIES
            }
            Victory::Conquest | Victory::Mission | Victory::Prestige => false,
        }
    }

    pub(super) fn attack_bonus(&self, owner: FactionId) -> i32 {
        self.buildings
            .values()
            .filter(|b| b.owner == owner && b.hp > 0)
            .filter_map(|b| b.wonder)
            .map(|wonder| wonder.spec().attack_pct_bonus)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::MAX_TECH_LEVEL;
    const ONE: FactionId = FactionId(0);
    const TWO: FactionId = FactionId(1);

    #[test]
    fn free_play_keeps_the_chosen_country_and_starting_economy_on_every_map() {
        for terrain in [
            Landscape::Heartland,
            Landscape::Highlands,
            Landscape::Woodlands,
            Landscape::Riverlands,
            Landscape::Archipelago,
        ] {
            for era in [Opening::Ancient, Opening::Classical, Opening::Industrial] {
                let world = World::new_free_play(42, ("Hen", Nation::Persia), terrain, era);
                let nation = &world.factions[&ONE];
                assert_eq!(world.factions.len(), 1);
                assert_eq!(nation.nation, Nation::Persia);
                assert_eq!(nation.age, era.age());
                assert_eq!(nation.resources, era.treasury());
                assert_eq!(world.settings().landscape, terrain);
                assert!(world.is_free_play());
                assert!(world.free_play_progress(TWO).is_none());
                assert_eq!(world, world.rematch());
            }
        }
        assert!(!World::new_skirmish(42, &["A"]).is_free_play());
        let game = World::new_game(
            42,
            &[("A", Nation::Rome), ("B", Nation::Persia)],
            Skirmish {
                victory: VictoryRule::Conquest,
                ..Skirmish::default()
            },
        );
        assert!(game.free_play_progress(ONE).is_none());
    }

    #[test]
    fn free_play_uses_standard_goals_as_optional_milestones_without_ending_the_game() {
        let mut world = World::new_free_play(
            42,
            ("Hen", Nation::Rome),
            Landscape::Heartland,
            Opening::Industrial,
        );
        let f = world.factions.get_mut(&ONE).unwrap();
        f.age = Age::Information;
        f.tech.science = MAX_TECH_LEVEL;
        assert!(
            !world
                .free_play_progress(ONE)
                .unwrap()
                .reached(Victory::Science)
        );
        for x in 0..(SCIENCE_LIBRARIES - world.library_count(ONE)) {
            world.spawn_building(ONE, BuildingKind::Library, (18 + 4 * x as i32, 10));
        }
        for _ in 0..=VICTORY_HOLD_SECONDS * TICKS_PER_SECOND {
            world.step(&[]);
        }
        let progress = world.free_play_progress(ONE).unwrap();
        assert!(progress.reached(Victory::Science));
        assert!(!progress.reached(Victory::Conquest));
        assert!(!progress.reached(Victory::Wonders));
        assert_eq!(world.victory_bids().count(), 0);
        assert_eq!(world.winner, None);
        assert_eq!(world.victory_method(), None);
    }

    #[test]
    fn skirmish_paths_include_only_wins_offered_by_the_rules() {
        use Victory::{Conquest, Prestige, Science, Territory, Wonders};
        for (rule, paths) in [
            (
                VictoryRule::Standard,
                vec![Conquest, Wonders, Science, Territory],
            ),
            (VictoryRule::Conquest, vec![Conquest]),
            (VictoryRule::Dominion, vec![Conquest, Territory]),
            (VictoryRule::Prestige, vec![Conquest, Prestige]),
        ] {
            assert_eq!(rule.paths().collect::<Vec<_>>(), paths);
        }
    }

    fn fixture() -> World {
        let mut world = World::new_skirmish(41, &["A", "B"]);
        let owner = world.factions.get_mut(&ONE).unwrap();
        owner.age = Age::Classical;
        owner.resources = Resources::new(2000, 2000, 2000, 2000, 2000, 0);
        world
    }

    #[test]
    fn building_a_colosseum_increases_wealth_and_strength() {
        let mut world = fixture();
        let pos = Vec2::from_tile(20, 20);
        let id = world.spawn_unit(ONE, UnitKind::Hoplite, pos);
        let enemy = world.spawn_unit(TWO, UnitKind::Hoplite, pos);
        let mut improved = world.clone();
        let attack = Command::Attack {
            units: vec![id],
            target: enemy,
        };
        world.step(&[(ONE, attack.clone())]);
        improved.step(&[
            (
                ONE,
                Command::BuildWonder {
                    kind: WonderKind::Colosseum,
                    tile: (11, 8),
                },
            ),
            (ONE, attack),
        ]);
        assert!(improved.units[&enemy].hp < world.units[&enemy].hp);
        for _ in 1..10 * TICKS_PER_SECOND {
            world.step(&[]);
            improved.step(&[]);
        }
        assert!(
            improved.commerce_income(ONE)[ResourceKind::Wealth as usize].earned
                > world.commerce_income(ONE)[ResourceKind::Wealth as usize].earned
        );
    }

    #[test]
    fn rival_research_requires_three_libraries_and_an_uninterrupted_hold() {
        let mut world = fixture();
        for owner in [ONE, TWO] {
            let f = world.factions.get_mut(&owner).unwrap();
            f.age = Age::Information;
            f.tech.science = MAX_TECH_LEVEL;
            world.spawn_building(
                owner,
                BuildingKind::Library,
                (18, 10 + i32::from(owner.0) * 5),
            );
        }
        world.step(&[]);
        assert_eq!(world.victory_bids().count(), 0);
        for owner in [ONE, TWO] {
            world.spawn_building(
                owner,
                BuildingKind::Library,
                (24, 10 + i32::from(owner.0) * 5),
            );
        }
        world.step(&[]);
        let full = VICTORY_HOLD_SECONDS * TICKS_PER_SECOND;
        assert_eq!(world.victory_bids().count(), 2);
        assert!(world.victory_bids().all(|(_, b)| b.remaining == full - 1));
        world.breach_city(world.capitals[&ONE]);
        world.step(&[]);
        assert_eq!(
            world.victory_bids().map(|(f, _)| f).collect::<Vec<_>>(),
            vec![TWO]
        );
        for _ in 2..full - 1 {
            world.step(&[]);
        }
        assert_eq!(world.winner, None);
        world.step(&[]);
        assert_eq!(world.winner, Some(TWO));
        assert_eq!(world.victory_method(), Some(Victory::Science));
        let checksum = world.checksum();
        world.step(&[]);
        assert_eq!(world.checksum(), checksum);
    }

    #[test]
    fn territory_needs_secure_cities_and_a_fresh_hold_after_losing_one() {
        let mut world = fixture();
        world.factions.get_mut(&ONE).unwrap().tech.civic = MAX_TECH_LEVEL;
        let outpost = world.spawn_building(ONE, BuildingKind::City, (34, 11));
        for tile in [(10, 34), (22, 23)] {
            world.spawn_building(ONE, BuildingKind::Fort, tile);
        }
        world.recompute_borders();
        world.step(&[]);
        assert_eq!(world.victory_bids().count(), 0);
        world.spawn_building(ONE, BuildingKind::City, (10, 30));
        world.recompute_borders();
        assert!(world.territory_percent(ONE) >= TERRITORY_THRESHOLD);
        world.step(&[]);
        let first = world.victory_bids().next().unwrap();
        assert_eq!(first.1.kind, Victory::Territory);
        world.breach_city(outpost);
        world.step(&[]);
        assert_eq!(world.victory_bids().count(), 0);
        world.spawn_building(ONE, BuildingKind::City, (33, 16));
        world.recompute_borders();
        world.step(&[]);
        assert_eq!(world.victory_bids().next(), Some(first));
    }

    #[test]
    fn losing_the_last_city_retires_the_defeated_army_and_infrastructure() {
        let mut world = World::new_skirmish(42, &["A", "B", "C"]);
        world.buildings.remove(&world.capitals[&TWO]);
        world.step(&[]);
        assert!(world.factions[&TWO].defeated);
        assert!(world.units.values().all(|u| u.owner != TWO));
        assert!(world.buildings.values().all(|b| b.owner != TWO));
        assert!(!world.map.owners.contains(&Some(TWO)));
        assert_eq!(world.winner, None);
    }
}
