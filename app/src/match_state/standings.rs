use super::{MatchState, countdown};
use rise_core::{
    Age, FactionId, ResourceKind, World,
    sim::{AID_GOODS, Teams, Victory, VictoryBid, VictoryRule},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standings {
    pub(crate) nations: Vec<NationRecord>,
    pub(crate) map: Option<(rise_core::sim::Landscape, crate::skirmish::MapNumber)>,
    pub(crate) chapter: Option<rise_core::sim::Chapter>,
    pub(crate) expedition: Option<(u8, rise_core::crown::Province)>,
    pub(crate) zone_scouted: bool,
    pub(crate) alert: Option<super::alerts::Alert>,
    pub(crate) calls: Option<super::requests::Calls>,
    pub(crate) free_play: Option<rise_core::sim::FreePlayProgress>,
    pub(crate) objectives: Vec<rise_core::sim::Progress>,
    pub(crate) report: Option<MatchReport>,
    pub(crate) method: Option<Victory>,
    pub(crate) rules: VictoryRule,
    pub(crate) teams: Teams,
    pub(crate) cities: usize,
    pub(crate) score: Option<String>,
    pub(crate) defeated: bool,
    pub(crate) libraries: usize,
    pub(crate) territory: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MatchReport {
    pub(crate) player: FactionId,
    pub(crate) history: std::rc::Rc<rise_render::history::History>,
    pub(crate) replay_start: Option<rise_core::Tick>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Affiliation {
    Player,
    Ally,
    Rival,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NationRecord {
    pub(crate) id: FactionId,
    pub(crate) name: String,
    pub(crate) nation: rise_core::Nation,
    pub(crate) relation: Option<super::diplomacy::Relation>,
    pub(crate) age: Age,
    pub(crate) cities: usize,
    pub(crate) territory: u32,
    pub(crate) wonders: u16,
    pub(crate) occupation: Option<String>,
    pub(crate) bid: Option<VictoryBid>,
    pub(crate) prestige: Option<u32>,
    pub(crate) affiliation: Affiliation,
    pub(crate) gifts: Vec<ResourceKind>,
    pub(crate) need: Option<ResourceKind>,
    pub(crate) defeated: bool,
}

impl Standings {
    pub(crate) fn offers_goal(&self, goal: Victory) -> bool {
        if self.free_play.is_some() {
            return rise_core::sim::FreePlayProgress::GOALS.contains(&goal);
        }
        self.chapter.is_none() && self.rules.paths().any(|path| path == goal)
    }

    pub(crate) fn reached(&self, goal: Victory) -> bool {
        self.free_play
            .as_ref()
            .is_some_and(|progress| progress.reached(goal))
    }

    pub(crate) fn milestones_since<'a>(
        &'a self,
        before: &'a Self,
    ) -> impl Iterator<Item = Victory> + 'a {
        rise_core::sim::FreePlayProgress::GOALS
            .iter()
            .copied()
            .filter(move |&goal| {
                before.free_play.is_some() && self.reached(goal) && !before.reached(goal)
            })
    }

    pub(crate) fn leader(&self) -> Option<(&NationRecord, Victory)> {
        self.nations
            .iter()
            .filter_map(|nation| Some((nation, nation.bid?)))
            .min_by_key(|(nation, bid)| (bid.remaining, nation.id))
            .map(|(nation, bid)| (nation, bid.kind))
    }

    pub(crate) fn countdowns(&self) -> impl Iterator<Item = String> + '_ {
        self.score
            .iter()
            .cloned()
            .chain(self.nations.iter().filter_map(|entry| {
                let bid = entry.bid_label()?;
                Some(format!("{}  ·  {bid}", entry.name))
            }))
    }
}

impl NationRecord {
    pub(crate) fn bid_label(&self) -> Option<String> {
        let bid = self.bid?;
        Some(format!(
            "{} in {}",
            bid.kind.label(),
            countdown(u64::from(bid.remaining))
        ))
    }

    pub(crate) fn label(&self) -> String {
        let nation = self.nation.spec().name;
        if self.name == nation
            || self
                .name
                .strip_prefix(nation)
                .and_then(|suffix| suffix.strip_prefix(' '))
                .is_some_and(|suffix| suffix.parse::<u8>().is_ok())
        {
            self.name.clone()
        } else {
            format!("{}  ·  {nation}", self.name)
        }
    }

    fn gather(world: &World, player: FactionId, id: FactionId) -> Self {
        let f = &world.factions[&id];
        let siege = world.capital_sieges().find(|s| s.defender == id);
        let live = world.winner.is_none();
        let occupation = siege.map(|s| {
            let name = &world.factions[&s.occupier].name;
            let status = format!("Capital occupied by {name}");
            if live {
                format!("{status} · {}", countdown(s.remaining_ticks))
            } else {
                status
            }
        });
        let bid = world
            .victory_bids()
            .find_map(|(owner, bid)| (owner == id && live).then_some(bid));
        let affiliation = if id == player {
            Affiliation::Player
        } else if world.allied(player, id) {
            Affiliation::Ally
        } else {
            Affiliation::Rival
        };
        Self {
            id,
            occupation,
            name: if id == player {
                "You".into()
            } else {
                f.name.clone()
            },
            nation: f.nation,
            relation: super::diplomacy::Relation::current(world, player, id),
            age: f.age,
            cities: world.city_count(id),
            territory: world.territory_percent(id),
            wonders: world.wonder_points(id),
            defeated: f.defeated,
            prestige: (world.settings().victory == VictoryRule::Prestige)
                .then(|| world.prestige(id)),
            need: (affiliation == Affiliation::Ally)
                .then(|| world.urgent_need(id))
                .flatten(),
            affiliation,
            gifts: AID_GOODS
                .into_iter()
                .filter(|&resource| world.can_send_aid(player, id, resource))
                .collect(),
            bid,
        }
    }
}

fn rankings(world: &World, player: FactionId) -> Vec<NationRecord> {
    let mut nations: Vec<_> = world
        .factions
        .keys()
        .map(|&id| NationRecord::gather(world, player, id))
        .collect();
    nations.sort_by_key(|n| {
        (
            !world.won(n.id),
            n.defeated,
            n.bid.is_none(),
            std::cmp::Reverse(n.prestige),
            std::cmp::Reverse(n.territory),
            n.id,
        )
    });
    nations
}

impl MatchState {
    pub(super) fn standings(&self) -> Standings {
        let world = &self.world;
        let player = self.local_faction;
        Standings {
            nations: rankings(world, player),
            map: crate::skirmish::MapNumber::from_seed(world.seed)
                .filter(|_| world.chapter().is_none() && self.expedition.is_none())
                .map(|number| (world.settings().landscape, number)),
            chapter: world.chapter(),
            expedition: self
                .expedition
                .as_ref()
                .map(|e| (e.origin().season(), e.battle().target)),
            zone_scouted: world.mission_zone().is_some_and(|zone| {
                let (x, y) = zone.center.to_tile();
                world.visibility_at(player, x, y) != rise_core::Visibility::Unexplored
            }),
            alert: self.alert(),
            calls: self.calls(),
            objectives: world.objectives().collect(),
            free_play: world.free_play_progress(player),
            report: (world.winner.is_some() || world.is_free_play()).then(|| MatchReport {
                player,
                history: self.history.clone(),
                replay_start: self.replay_start(),
            }),
            method: world.victory_method(),
            defeated: world.factions[&player].defeated,
            libraries: world.library_count(player),
            territory: world.side_territory(player),
            cities: world.side_cities(player),
            rules: world.settings().victory,
            teams: world.settings().teams,
            score: world
                .prestige_time_left()
                .filter(|_| world.winner.is_none())
                .map(|ticks| {
                    let player_score = world.side_prestige(player);
                    let best = world
                        .factions
                        .keys()
                        .filter(|&&id| !world.allied(player, id))
                        .map(|&id| world.side_prestige(id))
                        .max()
                        .unwrap_or_default();
                    format!(
                        "Prestige   {player_score} vs {best}    ·    {} left",
                        countdown(ticks)
                    )
                }),
        }
    }

    pub(crate) fn rematch(&self) -> Self {
        let mut state = Self::from_world(
            self.world.rematch(),
            self.local_faction,
            self.ai_factions.clone(),
        );
        state.difficulty = self.difficulty;
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::SoloSetup;
    use rise_core::{
        Nation,
        ai::Difficulty,
        sim::{Landscape, Opening},
    };

    #[test]
    fn settled_results_stop_showing_live_victory_countdowns() {
        use rise_core::{
            Age, BuildingKind, EntityId, MAX_TECH_LEVEL, TICKS_PER_SECOND,
            sim::{SCIENCE_LIBRARIES, VICTORY_HOLD_SECONDS},
        };
        let mut game = MatchState::skirmish(10, "Home", SoloSetup::new(Nation::Greece));
        let world = &mut game.world;
        let owner = FactionId(0);
        let player = world.factions.get_mut(&owner).unwrap();
        player.age = Age::Information;
        player.tech.science = MAX_TECH_LEVEL;
        let library = world
            .buildings
            .values()
            .find(|b| b.owner == owner && b.kind == BuildingKind::Library)
            .unwrap()
            .clone();
        for i in 1..SCIENCE_LIBRARIES {
            let mut site = library.clone();
            site.id = EntityId(1000 + i as u32);
            site.tile.0 += 3 * i as i32;
            world.buildings.insert(site.id, site);
        }
        world.step(&[]);
        assert_eq!(game.hud().standings.countdowns().count(), 1);
        for _ in 0..VICTORY_HOLD_SECONDS * TICKS_PER_SECOND {
            game.world.step(&[]);
        }
        let result = game.hud().standings;
        assert_eq!(result.method, Some(Victory::Science));
        assert_eq!(result.countdowns().count(), 0);
    }

    #[test]
    fn standings_track_the_outcome_and_a_rematch_recreates_the_original_setup() {
        let mut game = SoloSetup::new(Nation::Persia);
        game.cycle_size();
        game.settings.landscape = Landscape::Woodlands;
        game.settings.opening = Opening::Industrial;
        game.difficulty = Difficulty::Relaxed;
        let mut state = MatchState::skirmish(24, "Local", game);
        let start = state.world.checksum();
        state.world.buildings.retain(|_, b| b.owner == FactionId(2));
        state.tick_solo();
        let report = state.hud().standings;
        assert_eq!(report.method, Some(Victory::Conquest));
        assert_eq!(report.nations[0].id, FactionId(2));
        assert!(report.defeated);
        let restart = state.rematch();
        assert_eq!(restart.world.checksum(), start);
        assert_eq!(restart.difficulty, Difficulty::Relaxed);
        assert_eq!(restart.ai_factions.len(), 2);
        assert!(!restart.hud().standings.defeated);
    }
}
