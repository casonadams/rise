use super::{MapNumber, Nation, OTHER_SEATS, Rivals, Seat, SoloSetup};
use nsh_core::storage::Storage;
use rise_core::{ai::Difficulty, sim::Skirmish};
use serde::{Deserialize, Serialize};

const KEY: &str = "rise.skirmish.v1";
const DAMAGED: &str = "Could not read the last skirmish. Default settings are in use.";

#[derive(Serialize, Deserialize)]
struct Previous {
    map: u64,
    #[serde(default)]
    player: u8,
    nation: Nation,
    settings: Skirmish,
    difficulty: Difficulty,
    seats: Vec<Option<Nation>>,
}

impl Previous {
    fn read(self) -> Result<SoloSetup, &'static str> {
        let players = self.seats.len() + 1;
        if usize::from(self.player) >= players
            || self.seats.len() > OTHER_SEATS
            || self.settings.teams.players_at_start(players) != players
        {
            return Err(DAMAGED);
        }
        let map = MapNumber::from_seed(self.map).ok_or(DAMAGED)?;
        let mut setup = SoloSetup {
            player: Seat(self.player),
            nation: self.nation,
            settings: self.settings,
            rivals: Rivals(self.seats.len() as u8),
            difficulty: self.difficulty,
            map: Some(map),
            choices: [None; rise_net::MAX_PLAYERS],
        };
        for (seat, choice) in setup.opponents().zip(self.seats) {
            setup.choices[seat.index()] = choice;
        }
        Ok(setup)
    }
}

impl SoloSetup {
    pub(crate) fn last_match() -> Result<Option<Self>, &'static str> {
        let Some(value) = Storage::get_item(KEY) else {
            return Ok(None);
        };
        let previous: Previous = serde_json::from_str(&value).map_err(|_| DAMAGED)?;
        previous.read().map(Some)
    }

    pub(crate) fn save(self, number: MapNumber) -> Result<(), &'static str> {
        let data = Previous {
            map: number.seed(),
            player: self.player.0,
            nation: self.nation,
            settings: self.settings,
            difficulty: self.difficulty,
            seats: self
                .opponents()
                .map(|seat| self.choices[seat.index()])
                .collect(),
        };
        let json =
            serde_json::to_string(&data).map_err(|_| "Could not encode skirmish settings.")?;
        Storage::set_item(KEY, json).map_err(|_| "Could not save skirmish settings on this device.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::sim::Teams;

    #[test]
    fn invalid_saved_lineups_cannot_start_a_solo_match() {
        for (teams, count, player, map) in [
            (Teams::TwoSides, 1, 0, 22),
            (Teams::TwoSides, 4, 0, 22),
            (Teams::FreeForAll, 0, 0, 22),
            (Teams::FreeForAll, OTHER_SEATS + 1, 0, 22),
            (Teams::FreeForAll, 1, 2, 22),
            (Teams::FreeForAll, 1, 0, 1_000_000),
        ] {
            let previous = Previous {
                map,
                player,
                seats: vec![None; count],
                nation: Nation::Japan,
                difficulty: Difficulty::Standard,
                settings: Skirmish {
                    teams,
                    ..Skirmish::default()
                },
            };
            assert_eq!(previous.read(), Err(DAMAGED));
        }
    }
}
