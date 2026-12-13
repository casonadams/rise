use crate::{Lobby, LobbyChange, RoomRules};
use rise_core::{Command, FactionId, Nation, World};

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
    lobby: Lobby,
    coordinator: Option<LockstepCoordinator>,
}

impl HostRoom {
    pub fn new(
        code: RoomCode,
        host_id: PlayerId,
        host_name: String,
        nation: Nation,
        rules: RoomRules,
    ) -> Self {
        let host_faction = FactionId(0);
        let seats = vec![SeatInfo {
            faction: host_faction,
            name: host_name,
            nation,
            kind: SeatKind::Human {
                player: host_id,
                connected: true,
            },
        }];
        Self {
            code,
            host_id,
            stage: HostStage::Lobby,
            lobby: Lobby { rules, seats },
            coordinator: None,
        }
    }

    pub const fn code(&self) -> RoomCode {
        self.code
    }

    pub const fn stage(&self) -> HostStage {
        self.stage
    }

    pub const fn lobby(&self) -> &Lobby {
        &self.lobby
    }

    pub fn seats(&self) -> &[SeatInfo] {
        &self.lobby.seats
    }

    pub fn guests(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.seats().iter().skip(1).filter_map(|s| match s.kind {
            SeatKind::Human {
                player,
                connected: true,
            } => Some(player),
            SeatKind::Human {
                connected: false, ..
            }
            | SeatKind::Ai => None,
        })
    }

    pub fn faction_of(&self, player: PlayerId) -> Option<FactionId> {
        self.lobby.faction_of(player)
    }

    fn update(&self) -> Delivery {
        Delivery::Broadcast(ToGuest::LobbyUpdate(self.lobby.clone()))
    }

    pub fn configure(&mut self, change: LobbyChange) -> Vec<Delivery> {
        if self.stage != HostStage::Lobby {
            return Vec::new();
        }
        self.lobby.change(change);
        vec![self.update()]
    }

    pub fn add_ai(&mut self, name: String) -> Vec<Delivery> {
        if self.stage != HostStage::Lobby || self.seats().len() >= MAX_PLAYERS {
            return Vec::new();
        }
        self.lobby.add_ai(name);
        vec![self.update()]
    }

    pub fn start_match(&mut self, seed: u64) -> Option<Vec<Delivery>> {
        if self.stage != HostStage::Lobby {
            return None;
        }
        self.lobby.fill_empty_seats();
        let humans = self.lobby.seats.iter().filter_map(|s| match s.kind {
            SeatKind::Human { .. } => Some(s.faction),
            SeatKind::Ai => None,
        });
        self.coordinator = Some(LockstepCoordinator::new(humans));
        self.stage = HostStage::Playing;
        Some(vec![Delivery::Broadcast(ToGuest::MatchStart {
            seed,
            lobby: self.lobby.clone(),
        })])
    }

    pub fn handle_message(
        &mut self,
        from: PlayerId,
        msg: ToHost,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        match msg {
            ToHost::Hello {
                name,
                nation,
                proof,
            } => self.handle_hello(from, name, nation, proof),
            ToHost::TurnInput {
                turn,
                commands,
                checksum,
            } => self.handle_turn_input(from, turn, commands, checksum, authoritative_world),
            ToHost::Leave => self.handle_disconnect(from, authoritative_world),
        }
    }

    pub fn handle_disconnect(
        &mut self,
        player: PlayerId,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        let Some(faction) = self.faction_of(player) else {
            return Vec::new();
        };
        let seat = &mut self.lobby.seats[usize::from(faction.0)];
        if player == self.host_id
            || !matches!(
                seat.kind,
                SeatKind::Human {
                    connected: true,
                    ..
                }
            )
        {
            return Vec::new();
        }
        seat.kind = SeatKind::Human {
            player,
            connected: false,
        };
        let mut out = vec![self.update()];
        if let Some(coord) = &mut self.coordinator {
            let status = coord.disconnect(faction);
            out.extend(turn_deliveries(coord, status, authoritative_world));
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

    fn handle_hello(
        &mut self,
        from: PlayerId,
        name: String,
        nation: Nation,
        proof: [u8; 32],
    ) -> Vec<Delivery> {
        let expected = self.code.join_proof(&self.host_id.0, &from.0);
        if proof != expected {
            return vec![Delivery::To(from, ToGuest::Refused(Refusal::WrongCode))];
        }
        if self.stage != HostStage::Lobby {
            return vec![Delivery::To(
                from,
                ToGuest::Refused(Refusal::AlreadyStarted),
            )];
        }
        let human = SeatKind::Human {
            player: from,
            connected: true,
        };
        let faction = if let Some(id) = self.faction_of(from) {
            self.lobby.seats[usize::from(id.0)].kind = human;
            id
        } else {
            if self.seats().len() >= MAX_PLAYERS {
                return vec![Delivery::To(from, ToGuest::Refused(Refusal::RoomFull))];
            }
            let id = FactionId(self.seats().len() as u8);
            self.lobby.seats.push(SeatInfo {
                faction: id,
                name,
                nation,
                kind: human,
            });
            id
        };
        vec![
            Delivery::To(
                from,
                ToGuest::Welcome {
                    faction,
                    lobby: self.lobby.clone(),
                },
            ),
            self.update(),
        ]
    }

    fn handle_turn_input(
        &mut self,
        from: PlayerId,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
        authoritative_world: Option<&World>,
    ) -> Vec<Delivery> {
        let Some(faction) = self.faction_of(from) else {
            return Vec::new();
        };
        let Some(coord) = &mut self.coordinator else {
            return Vec::new();
        };
        let status = coord.submit(faction, turn, commands, checksum);
        turn_deliveries(coord, status, authoritative_world)
    }
}

fn turn_deliveries(
    coord: &mut LockstepCoordinator,
    status: TurnStatus,
    world: Option<&World>,
) -> Vec<Delivery> {
    match status {
        TurnStatus::Waiting => Vec::new(),
        TurnStatus::Ready(batch) => vec![Delivery::Broadcast(ToGuest::TurnCommit(batch))],
        TurnStatus::DesyncDetected { .. } => {
            let (Some(snapshot), TurnStatus::Ready(batch)) = (world, coord.try_commit()) else {
                return vec![Delivery::Broadcast(ToGuest::RoomClosed)];
            };
            vec![
                Delivery::Broadcast(ToGuest::Resync(Box::new(snapshot.clone()))),
                Delivery::Broadcast(ToGuest::TurnCommit(batch)),
            ]
        }
    }
}

pub fn batch_commands(batch: &TurnBatch) -> &[(FactionId, Command)] {
    &batch.commands
}
