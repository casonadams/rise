use crate::{Lobby, MAX_PLAYERS, PlayerId, RoomRules, SeatInfo, SeatKind};
use rise_core::{FactionId, Nation, World, sim::Teams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyChange {
    Rules(RoomRules),
    SwitchSide(FactionId),
    CycleNation(FactionId),
    RemoveAi(FactionId),
}

impl Lobby {
    pub fn world(&self, seed: u64) -> World {
        let players: Vec<_> = self
            .seats
            .iter()
            .map(|s| (s.name.as_str(), s.nation))
            .collect();
        World::new_game(seed, &players, self.rules.settings)
    }

    pub fn faction_of(&self, id: PlayerId) -> Option<FactionId> {
        self.seats
            .iter()
            .find(|s| matches!(s.kind,SeatKind::Human{player,..} if player==id))
            .map(|s| s.faction)
    }

    pub fn players_at_start(&self) -> usize {
        self.rules.settings.teams.players_at_start(self.seats.len())
    }

    pub fn ready(&self) -> bool {
        self.players_at_start() == self.seats.len()
            && self.seats.len() <= MAX_PLAYERS
            && self.seats.iter().enumerate().all(|(i, s)| {
                s.faction == FactionId(i as u8)
                    && match s.kind {
                        SeatKind::Human { player, connected } => {
                            connected && self.faction_of(player) == Some(s.faction)
                        }
                        SeatKind::Ai => i > 0,
                    }
            })
    }

    pub(crate) fn fill_empty_seats(&mut self) {
        for seat in &mut self.seats {
            if matches!(
                seat.kind,
                SeatKind::Human {
                    connected: false,
                    ..
                }
            ) {
                seat.kind = SeatKind::Ai;
            }
        }
        while self.seats.len() < self.players_at_start() {
            self.add_empire();
        }
    }

    pub(crate) fn add_ai(&mut self, name: String) {
        let index = self.seats.len();
        let nation = Nation::ALL
            .into_iter()
            .find(|&nation| !self.seats.iter().any(|s| s.nation == nation))
            .unwrap_or_else(|| Nation::by_index(index));
        self.seats.push(SeatInfo {
            faction: FactionId(index as u8),
            name,
            nation,
            kind: SeatKind::Ai,
        });
    }

    fn add_empire(&mut self) {
        self.add_ai(format!("AI Empire {}", self.seats.len() + 1));
    }

    pub(crate) fn change(&mut self, change: LobbyChange) {
        match change {
            LobbyChange::Rules(rules) => self.rules = rules,
            LobbyChange::RemoveAi(id) => {
                self.seats
                    .retain(|s| s.faction != id || s.kind != SeatKind::Ai);
                self.reindex();
            }
            LobbyChange::CycleNation(id) => {
                if let Some(s) = self
                    .seats
                    .iter_mut()
                    .find(|s| s.faction == id && (id == FactionId(0) || s.kind == SeatKind::Ai))
                {
                    s.nation = s.nation.next();
                }
            }
            LobbyChange::SwitchSide(id) => self.switch_side(id),
        }
    }

    fn reindex(&mut self) {
        for (index, seat) in self.seats.iter_mut().enumerate() {
            seat.faction = FactionId(index as u8);
        }
    }

    fn opponent_slot(&self, id: FactionId) -> Option<usize> {
        let teams = self.rules.settings.teams;
        self.seats
            .iter()
            .position(|s| s.kind == SeatKind::Ai && !teams.allied(id, s.faction))
    }

    pub fn can_switch(&self, id: FactionId) -> bool {
        self.rules.settings.teams == Teams::TwoSides
            && id != FactionId(0)
            && self
                .seats
                .get(usize::from(id.0))
                .is_some_and(|s| matches!(s.kind, SeatKind::Human { .. }))
            && (self.opponent_slot(id).is_some()
                || (self.seats.len()..MAX_PLAYERS)
                    .any(|i| !self.rules.settings.teams.allied(id, FactionId(i as u8))))
    }

    fn switch_side(&mut self, id: FactionId) {
        if !self.can_switch(id) {
            return;
        }
        while self.opponent_slot(id).is_none() && self.seats.len() < MAX_PLAYERS {
            self.add_empire();
        }
        if let Some(other) = self.opponent_slot(id) {
            self.seats.swap(usize::from(id.0), other);
            self.reindex();
        }
    }
}
