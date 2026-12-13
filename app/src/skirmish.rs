mod previous;
use rise_core::{
    FactionId, Nation, World,
    ai::Difficulty,
    sim::{
        PRESTIGE_SECONDS, Skirmish, TERRITORY_THRESHOLD, Teams, VICTORY_HOLD_SECONDS, VictoryRule,
    },
};

const OTHER_SEATS: usize = rise_net::MAX_PLAYERS - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MapNumber(u64);

impl MapNumber {
    pub(crate) const DIGITS: usize = 6;
    const LIMIT: u64 = 10u64.pow(Self::DIGITS as u32);

    pub(crate) fn from_seed(seed: u64) -> Option<Self> {
        (seed < Self::LIMIT).then_some(Self(seed))
    }

    pub(crate) fn roll() -> Result<Self, crate::identity::StoreError> {
        crate::identity::random_u64().map(|value| Self(value % Self::LIMIT))
    }

    pub(crate) fn read(raw: &str) -> Option<Self> {
        let digits = raw.trim();
        if digits.len() > Self::DIGITS || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Self::from_seed(digits.parse().ok()?)
    }

    pub(crate) fn label(self) -> String {
        format!("{:0width$}", self.0, width = Self::DIGITS)
    }

    pub(crate) const fn seed(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Seat(u8);

impl Seat {
    const FIRST: Self = Self(0);

    pub(crate) const fn id(self) -> FactionId {
        FactionId(self.0)
    }

    fn index(self) -> usize {
        usize::from(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rivals(u8);

impl Rivals {
    const DUEL: Self = Self(1);

    const fn count(self) -> u8 {
        self.0
    }

    const fn next(self) -> Self {
        Self(1 + self.0 % OTHER_SEATS as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SoloSetup {
    pub(crate) nation: Nation,
    pub(crate) settings: Skirmish,
    rivals: Rivals,
    pub(crate) difficulty: Difficulty,
    pub(crate) map: Option<MapNumber>,
    player: Seat,
    choices: [Option<Nation>; rise_net::MAX_PLAYERS],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FreePlay {
    map: MapNumber,
    nation: Nation,
    landscape: rise_core::sim::Landscape,
    opening: rise_core::sim::Opening,
}

impl FreePlay {
    pub(crate) fn start(self, name: &str) -> World {
        World::new_free_play(
            self.map.seed(),
            (name, self.nation),
            self.landscape,
            self.opening,
        )
    }
}

impl SoloSetup {
    pub(crate) fn free_play(self, map: MapNumber) -> FreePlay {
        FreePlay {
            map,
            nation: self.nation,
            landscape: self.settings.landscape,
            opening: self.settings.opening,
        }
    }

    pub(crate) fn new(nation: Nation) -> Self {
        Self {
            nation,
            settings: Skirmish::default(),
            rivals: Rivals::DUEL,
            difficulty: Difficulty::default(),
            map: None,
            player: Seat::FIRST,
            choices: [None; rise_net::MAX_PLAYERS],
        }
    }

    pub(crate) fn cycle_teams(&mut self) {
        self.settings.teams = self.settings.teams.next();
        let size = self
            .settings
            .teams
            .players_at_start(usize::from(self.rivals.count()) + 1);
        self.rivals = Rivals((size - 1) as u8);
    }

    pub(crate) fn cycle_size(&mut self) {
        let next = match self.settings.teams {
            Teams::FreeForAll => self.rivals.next(),
            Teams::TwoSides => Rivals(if usize::from(self.rivals.count()) >= OTHER_SEATS {
                3
            } else {
                self.rivals.count() + 2
            }),
        };
        if self.player.0 > next.count() {
            self.take_seat(Seat::FIRST);
        }
        self.rivals = next;
    }

    pub(crate) fn lineup(self) -> String {
        match self.settings.teams {
            Teams::FreeForAll => match self.rivals.count() {
                1 => "1 rival".into(),
                n => format!("{n} rivals"),
            },
            Teams::TwoSides => {
                let side = self.rivals.count().div_ceil(2);
                format!("{side} vs {side}")
            }
        }
    }

    pub(crate) fn summary(self) -> String {
        let mut summary = format!(
            "{}  ·  {}  ·  {}  ·  {} AI",
            self.settings.landscape.label(),
            self.settings.opening.age().label(),
            self.lineup(),
            self.difficulty.label()
        );
        if self.settings.victory != VictoryRule::Standard
            || self.map.is_some()
            || self.player != Seat::FIRST
        {
            summary.push('\n');
            summary.push_str(self.settings.victory.label());
        }
        if self.player != Seat::FIRST {
            summary.push_str(&format!("  ·  Seat {}", self.player.id().seat_number()));
        }
        if let Some(number) = self.map {
            summary.push_str("  ·  Map ");
            summary.push_str(&number.label());
        }
        summary
    }

    pub(crate) fn seats(self) -> impl Iterator<Item = Seat> {
        (0..=self.rivals.count()).map(Seat)
    }

    pub(crate) fn opponents(self) -> impl Iterator<Item = Seat> {
        self.seats().filter(move |&seat| seat != self.player)
    }

    pub(crate) const fn player(self) -> Seat {
        self.player
    }

    pub(crate) fn nation_for(self, seat: Seat) -> Nation {
        if seat == self.player {
            return self.nation;
        }
        self.choices[seat.index()].unwrap_or_else(|| {
            let offset = seat.index() + usize::from(seat.0 < self.player.0);
            Nation::by_index(self.nation as usize + offset)
        })
    }

    pub(crate) fn assign(&mut self, seat: Seat, nation: Nation) {
        if self.player == seat {
            self.nation = nation;
        } else {
            self.choices[seat.index()] = Some(nation);
        }
    }

    pub(crate) fn take_seat(&mut self, seat: Seat) {
        if self.player == seat || seat.0 > self.rivals.count() {
            return;
        }
        let displaced = self.nation_for(seat);
        for other in self.opponents() {
            self.choices[other.index()] = Some(self.nation_for(other));
        }
        self.choices[self.player.index()] = Some(displaced);
        self.choices[seat.index()] = None;
        self.player = seat;
    }

    pub(crate) fn rotate(&mut self) {
        self.choices = [None; rise_net::MAX_PLAYERS];
    }

    pub(crate) fn start(self, seed: u64, player_name: &str) -> World {
        let mut seats = vec![(player_name.to_owned(), self.nation)];
        for seat in self.opponents() {
            let nation = self.nation_for(seat);
            let mut name = nation.spec().name.to_owned();
            let mut suffix = 1;
            while seats.iter().any(|(other, _)| other == &name) {
                suffix += 1;
                name = format!("{} {suffix}", nation.spec().name);
            }
            seats.push((name, nation));
        }
        seats[..=self.player.index()].rotate_left(1);
        let entrants = seats
            .iter()
            .map(|(name, nation)| (name.as_str(), *nation))
            .collect::<Vec<_>>();
        World::new_game(seed, &entrants, self.settings)
    }
}

pub(crate) fn victory_hint(rule: VictoryRule) -> String {
    match rule {
        VictoryRule::Standard => "Win by conquest, wonders, territory or science.".into(),
        VictoryRule::Conquest => {
            "Take every rival capital and hold it until the rival falls.".into()
        }
        VictoryRule::Dominion => format!(
            "Win by conquest or hold {TERRITORY_THRESHOLD}% of land with {} cities for {} minutes.",
            rise_core::sim::CONTROL_CITIES,
            VICTORY_HOLD_SECONDS / 60
        ),
        VictoryRule::Prestige => format!(
            "Lead the score after {} minutes or eliminate every rival.",
            PRESTIGE_SECONDS / 60
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{Age, FactionId, sim::Opening};

    #[test]
    fn moving_a_commander_swaps_only_two_nations_and_changes_team_and_home() {
        let mut setup = SoloSetup::new(Nation::Japan);
        setup.cycle_teams();
        let original = setup.start(172, "Harbor");
        let home = setup.seats().nth(3).unwrap();
        setup.take_seat(home);
        let switched = setup.start(172, "Harbor");
        assert_eq!(switched.map.tiles, original.map.tiles);
        assert_eq!(setup.player(), home);
        assert_eq!(switched.factions[&home.id()].name, "Harbor");
        assert!(switched.allied(home.id(), FactionId(1)));
        for (next, first) in [(0, 3), (1, 1), (2, 2), (3, 0)] {
            assert_eq!(
                switched.factions[&FactionId(next)].nation,
                original.factions[&FactionId(first)].nation
            );
        }
        let third = setup.seats().nth(2).unwrap();
        setup.take_seat(third);
        let changed = setup.start(172, "Harbor");
        assert_eq!(changed.factions[&third.id()].nation, Nation::Japan);
        assert_eq!(
            changed.factions[&home.id()].nation,
            original.factions[&third.id()].nation
        );
        assert_eq!(
            changed.factions[&FactionId(0)].nation,
            switched.factions[&FactionId(0)].nation
        );
        setup.cycle_teams();
        for _ in 0..5 {
            setup.cycle_size();
        }
        assert_eq!(setup.player(), Seat::FIRST);
        assert_eq!(
            setup.start(172, "Harbor").factions[&FactionId(0)].nation,
            Nation::Japan
        );
    }

    #[test]
    fn duplicated_nations_have_distinct_in_game_names() {
        let mut setup = SoloSetup::new(Nation::Rome);
        setup.rivals = Rivals(7);
        let world = setup.start(72, "Home");
        let labels = world
            .factions
            .values()
            .map(|f| &f.name)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(labels.len(), world.factions.len());
    }

    #[test]
    fn map_numbers_round_trip_and_reject_invalid_text() {
        for (input, number) in [("000000", 0), ("31 ", 31), ("999999", 999999)] {
            let map = MapNumber::read(input).unwrap();
            assert_eq!(map.seed(), number);
            assert_eq!(MapNumber::read(&map.label()), Some(map));
        }
        for input in ["", "+12", "-1", "1e3", "1 2", "1000000", "0000001"] {
            assert_eq!(MapNumber::read(input), None);
        }
    }
    #[test]
    fn the_roster_controls_each_seat_and_resets_to_staggered_nations() {
        let mut setup = SoloSetup::new(Nation::Japan);
        setup.cycle_teams();
        for seat in setup.opponents() {
            setup.assign(seat, Nation::Egypt);
        }
        let w = setup.start(872, "Egyptians");
        assert_eq!(w.factions[&FactionId(1)].name, "Egyptians 2");
        assert_eq!(w.factions[&FactionId(3)].name, "Egyptians 4");
        assert!(w.allied(FactionId(0), FactionId(2)));
        setup.rotate();
        let reset = setup.start(872, "Egyptians");
        assert_eq!(reset.factions[&FactionId(2)].nation, Nation::Egypt);
        assert_eq!(reset.factions[&FactionId(1)].nation, Nation::Rome);
        assert_eq!(reset.map.tiles, w.map.tiles);
        assert_ne!(reset.map.owners, w.map.owners);
    }

    #[test]
    fn team_size_cycles_through_balanced_sides_and_restores_independent_seats() {
        let mut setup = SoloSetup::new(Nation::Japan);
        for _ in 0..7 {
            setup.cycle_teams();
            for _ in 0..3 {
                let world = setup.start(22, "Home");
                let allies = world.side_members(FactionId(0)).count();
                assert_eq!(allies * 2, world.factions.len());
                assert!((2..=4).contains(&allies));
                setup.cycle_size();
            }
            setup.cycle_teams();
            assert_eq!(setup.settings.teams, Teams::FreeForAll);
            setup.cycle_size();
        }
    }

    #[test]
    fn solo_settings_select_the_player_nation_rivals_and_opening_age() {
        let mut setup = SoloSetup::new(Nation::China);
        setup.settings.opening = Opening::Classical;
        for count in 1..=7 {
            let world = setup.start(15, "Han");
            assert_eq!(world.factions.len(), count + 1);
            assert!(world.factions.values().all(|f| f.age == Age::Classical));
            assert_eq!(world.factions[&FactionId(0)].nation, Nation::China);
            assert_eq!(world.factions[&FactionId(1)].nation, Nation::Persia);
            assert_eq!(world.factions[&FactionId(0)].name, "Han");
            setup.rivals = setup.rivals.next();
        }
        assert_eq!(setup.rivals, Rivals::DUEL);
    }
}
