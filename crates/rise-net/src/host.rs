use std::collections::BTreeMap;

use rise_core::{Command, FactionId, World};

use crate::code::RoomCode;
use crate::lockstep::{LockstepCoordinator, TurnStatus};
use crate::protocol::{PlayerId, Refusal, SeatInfo, SeatKind, ToGuest, ToHost, TurnBatch};

pub const MAX_PLAYERS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    To(PlayerId, ToGuest),
    Broadcast(ToGuest),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostStage {
    Lobby,
    Playing,
}

#[derive(Clone, Debug)]
pub struct HostRoom {
    code: RoomCode,
    host_id: PlayerId,
    stage: HostStage,
    seats: Vec<SeatInfo>,
    by_player: BTreeMap<PlayerId, FactionId>,
    coordinator: Option<LockstepCoordinator>,
}

impl HostRoom {
    pub fn new(code: RoomCode, host_id: PlayerId, host_name: String) -> Self {
        let host_faction = FactionId(0);
        let seats = vec![SeatInfo {
            faction: host_faction,
            name: host_name,
            kind: SeatKind::Human {
                player: host_id,
                connected: true,
            },
        }];
        let mut by_player = BTreeMap::new();
        by_player.insert(host_id, host_faction);
        Self {
            code,
            host_id,
            stage: HostStage::Lobby,
            seats,
            by_player,
            coordinator: None,
        }
    }

    pub const fn code(&self) -> RoomCode {
        self.code
    }

    pub const fn stage(&self) -> HostStage {
        self.stage
    }

    pub fn seats(&self) -> &[SeatInfo] {
        &self.seats
    }

    pub fn faction_of(&self, player: PlayerId) -> Option<FactionId> {
        self.by_player.get(&player).copied()
    }

    pub fn add_ai(&mut self, name: String) -> Vec<Delivery> {
        if self.stage != HostStage::Lobby || self.seats.len() >= MAX_PLAYERS {
            return Vec::new();
        }
        let faction = FactionId(self.seats.len() as u8);
        self.seats.push(SeatInfo {
            faction,
            name,
            kind: SeatKind::Ai,
        });
        vec![Delivery::Broadcast(ToGuest::LobbyUpdate {
            seats: self.seats.clone(),
        })]
    }

    pub fn start_match(&mut self, seed: u64) -> Option<Vec<Delivery>> {
        if self.stage != HostStage::Lobby {
            return None;
        }
        if self.seats.len() < 2 {
            self.seats.push(SeatInfo {
                faction: FactionId(1),
                name: "Rival Empire".into(),
                kind: SeatKind::Ai,
            });
        }
        let humans = self.seats.iter().filter_map(|s| match s.kind {
            SeatKind::Human {
                connected: true, ..
            } => Some(s.faction),
            SeatKind::Human {
                connected: false, ..
            }
            | SeatKind::Ai => None,
        });
        self.coordinator = Some(LockstepCoordinator::new(humans));
        self.stage = HostStage::Playing;
        Some(vec![Delivery::Broadcast(ToGuest::MatchStart {
            seed,
            seats: self.seats.clone(),
        })])
    }

    pub fn handle_message(
        &mut self,
        from: PlayerId,
        msg: ToHost,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        match msg {
            ToHost::Hello { name, proof } => self.handle_hello(from, name, proof),
            ToHost::TurnInput {
                turn,
                commands,
                checksum,
            } => self.handle_turn_input(from, turn, commands, checksum, authoritative_world),
            ToHost::Leave => self.handle_disconnect(from),
        }
    }

    pub fn handle_disconnect(&mut self, player: PlayerId) -> Vec<Delivery> {
        let Some(faction) = self.by_player.get(&player).copied() else {
            return Vec::new();
        };
        for seat in &mut self.seats {
            if let SeatKind::Human {
                player: p,
                connected,
            } = &mut seat.kind
                && *p == player
            {
                *connected = false;
            }
        }
        let mut out = vec![Delivery::Broadcast(ToGuest::LobbyUpdate {
            seats: self.seats.clone(),
        })];
        if let Some(coord) = &mut self.coordinator {
            coord.set_human_connected(faction, false);
            if let TurnStatus::Ready(batch) = coord.try_commit() {
                out.push(Delivery::Broadcast(ToGuest::TurnCommit(batch)));
            }
        }
        out
    }

    pub fn submit_host_turn(
        &mut self,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        self.handle_turn_input(self.host_id, turn, commands, checksum, authoritative_world)
    }

    fn handle_hello(&mut self, from: PlayerId, name: String, proof: [u8; 32]) -> Vec<Delivery> {
        let expected = self.code.join_proof(&self.host_id.0, &from.0);
        if proof != expected {
            return vec![Delivery::To(from, ToGuest::Refused(Refusal::WrongCode))];
        }
        if let Some(&existing) = self.by_player.get(&from) {
            self.mark_connected(from, true);
            return vec![
                Delivery::To(
                    from,
                    ToGuest::Welcome {
                        faction: existing,
                        seats: self.seats.clone(),
                    },
                ),
                Delivery::Broadcast(ToGuest::LobbyUpdate {
                    seats: self.seats.clone(),
                }),
            ];
        }
        if self.stage != HostStage::Lobby {
            return vec![Delivery::To(
                from,
                ToGuest::Refused(Refusal::AlreadyStarted),
            )];
        }
        if self.seats.len() >= MAX_PLAYERS {
            return vec![Delivery::To(from, ToGuest::Refused(Refusal::RoomFull))];
        }
        let faction = FactionId(self.seats.len() as u8);
        self.by_player.insert(from, faction);
        self.seats.push(SeatInfo {
            faction,
            name,
            kind: SeatKind::Human {
                player: from,
                connected: true,
            },
        });
        vec![
            Delivery::To(
                from,
                ToGuest::Welcome {
                    faction,
                    seats: self.seats.clone(),
                },
            ),
            Delivery::Broadcast(ToGuest::LobbyUpdate {
                seats: self.seats.clone(),
            }),
        ]
    }

    fn mark_connected(&mut self, player: PlayerId, is_connected: bool) {
        for seat in &mut self.seats {
            if let SeatKind::Human {
                player: p,
                connected,
            } = &mut seat.kind
                && *p == player
            {
                *connected = is_connected;
            }
        }
    }

    fn handle_turn_input(
        &mut self,
        from: PlayerId,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        let Some(faction) = self.by_player.get(&from).copied() else {
            return Vec::new();
        };
        let Some(coord) = &mut self.coordinator else {
            return Vec::new();
        };
        match coord.submit(faction, turn, commands, checksum) {
            TurnStatus::Waiting => Vec::new(),
            TurnStatus::Ready(batch) => vec![Delivery::Broadcast(ToGuest::TurnCommit(batch))],
            TurnStatus::DesyncDetected { .. } => authoritative_world
                .map(|w| vec![Delivery::Broadcast(ToGuest::Resync(Box::new(w.clone())))])
                .unwrap_or_default(),
        }
    }
}

pub fn build_world_from_seats(seed: u64, seats: &[SeatInfo]) -> World {
    let names: Vec<&str> = seats.iter().map(|s| s.name.as_str()).collect();
    World::new_skirmish(seed, &names)
}

pub fn batch_commands(batch: &TurnBatch) -> &[(FactionId, Command)] {
    &batch.commands
}

#[cfg(test)]
mod tests {
    use rise_core::Rng;

    use super::*;

    fn test_room() -> (HostRoom, PlayerId, PlayerId, RoomCode) {
        let mut rng = Rng::from_seed(77);
        let code = RoomCode::generate(&mut rng);
        let host = PlayerId([1; 32]);
        let guest = PlayerId([2; 32]);
        let room = HostRoom::new(code, host, "Rome".into());
        (room, host, guest, code)
    }

    #[test]
    fn guest_joins_with_valid_proof_and_is_refused_with_bad_proof() {
        let (mut room, host, guest, code) = test_room();
        let bad = room.handle_message(
            guest,
            ToHost::Hello {
                name: "Egypt".into(),
                proof: [0; 32],
            },
            None,
        );
        assert_eq!(
            bad,
            vec![Delivery::To(guest, ToGuest::Refused(Refusal::WrongCode))]
        );

        let proof = code.join_proof(&host.0, &guest.0);
        let ok = room.handle_message(
            guest,
            ToHost::Hello {
                name: "Egypt".into(),
                proof,
            },
            None,
        );
        assert!(matches!(
            ok.first(),
            Some(Delivery::To(p, ToGuest::Welcome { faction: FactionId(1), .. })) if *p == guest
        ));
        assert_eq!(room.seats().len(), 2);
    }

    #[test]
    fn match_start_and_lockstep_turn_commit_across_host_and_guest() {
        let (mut room, host, guest, code) = test_room();
        let proof = code.join_proof(&host.0, &guest.0);
        room.handle_message(
            guest,
            ToHost::Hello {
                name: "Egypt".into(),
                proof,
            },
            None,
        );
        let start = room.start_match(99).expect("lobby should start");
        assert!(matches!(
            start.as_slice(),
            [Delivery::Broadcast(ToGuest::MatchStart { seed: 99, .. })]
        ));

        let waiting = room.submit_host_turn(0, vec![Command::AdvanceAge], Some([5; 32]), None);
        assert!(waiting.is_empty());

        let committed = room.handle_message(
            guest,
            ToHost::TurnInput {
                turn: 0,
                commands: vec![],
                checksum: Some([5; 32]),
            },
            None,
        );
        assert!(matches!(
            committed.as_slice(),
            [Delivery::Broadcast(ToGuest::TurnCommit(TurnBatch {
                turn: 0,
                ..
            }))]
        ));
    }
}
