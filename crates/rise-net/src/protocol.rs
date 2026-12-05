use rise_core::{Command, FactionId, World};
use serde::{Deserialize, Serialize};

pub const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;
pub const TICKS_PER_TURN: u64 = 4;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId(pub [u8; 32]);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum SeatKind {
    Human { player: PlayerId, connected: bool },
    Ai,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SeatInfo {
    pub faction: FactionId,
    pub name: String,
    pub kind: SeatKind,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongCode,
    RoomFull,
    AlreadyStarted,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TurnBatch {
    pub turn: u64,
    pub commands: Vec<(FactionId, Command)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToHost {
    Hello {
        name: String,
        proof: [u8; 32],
    },
    TurnInput {
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
    },
    Leave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToGuest {
    Welcome {
        faction: FactionId,
        seats: Vec<SeatInfo>,
    },
    LobbyUpdate {
        seats: Vec<SeatInfo>,
    },
    MatchStart {
        seed: u64,
        seats: Vec<SeatInfo>,
    },
    TurnCommit(TurnBatch),
    Resync(Box<World>),
    Refused(Refusal),
    RoomClosed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    TooLarge { len: usize },
    Codec(String),
}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let bytes = postcard::to_allocvec(value).map_err(|e| FrameError::Codec(e.to_string()))?;
    if bytes.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: bytes.len() });
    }
    Ok(bytes)
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, FrameError> {
    if bytes.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: bytes.len() });
    }
    postcard::from_bytes(bytes).map_err(|e| FrameError::Codec(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::TechTrack;

    #[test]
    fn resynced_research_keeps_its_remaining_time() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        world.step(&[(owner, Command::Research(TechTrack::Science))]);
        for _ in 1..250 {
            world.step(&[]);
        }
        let bytes = encode(&ToGuest::Resync(Box::new(world))).unwrap();
        let ToGuest::Resync(mut restored) = decode(&bytes).unwrap() else {
            unreachable!("expected resync frame");
        };
        for _ in 0..16 {
            restored.step(&[]);
        }
        assert_eq!(restored.factions[&owner].tech.science, 0);
        restored.step(&[]);
        assert_eq!(restored.factions[&owner].tech.science, 1);
    }
}
