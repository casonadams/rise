use std::collections::{BTreeMap, BTreeSet};

use rise_core::{Command, FactionId};

use crate::protocol::TurnBatch;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnStatus {
    Waiting,
    Ready(TurnBatch),
    DesyncDetected { turn: u64, offender: FactionId },
}

#[derive(Clone, Debug)]
pub struct LockstepCoordinator {
    next_turn: u64,
    active_humans: BTreeSet<FactionId>,
    pending: BTreeMap<u64, BTreeMap<FactionId, Vec<Command>>>,
    checksums: BTreeMap<u64, BTreeMap<FactionId, [u8; 32]>>,
}

impl LockstepCoordinator {
    pub fn new(humans: impl IntoIterator<Item = FactionId>) -> Self {
        Self {
            next_turn: 0,
            active_humans: humans.into_iter().collect(),
            pending: BTreeMap::new(),
            checksums: BTreeMap::new(),
        }
    }

    pub const fn next_turn(&self) -> u64 {
        self.next_turn
    }

    pub fn set_human_connected(&mut self, faction: FactionId, connected: bool) {
        if connected {
            self.active_humans.insert(faction);
        } else {
            self.active_humans.remove(&faction);
        }
    }

    pub fn submit(
        &mut self,
        faction: FactionId,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
    ) -> TurnStatus {
        if turn < self.next_turn {
            return TurnStatus::Waiting;
        }
        self.pending
            .entry(turn)
            .or_default()
            .insert(faction, commands);

        if let Some(hash) = checksum {
            let entry = self.checksums.entry(turn).or_default();
            if let Some((_, &first_hash)) = entry.iter().next()
                && first_hash != hash
            {
                return TurnStatus::DesyncDetected {
                    turn,
                    offender: faction,
                };
            }
            entry.insert(faction, hash);
        }

        self.try_commit()
    }

    pub fn try_commit(&mut self) -> TurnStatus {
        let turn = self.next_turn;
        let ready = self.active_humans.iter().all(|f| {
            self.pending
                .get(&turn)
                .is_some_and(|map| map.contains_key(f))
        });
        if !ready {
            return TurnStatus::Waiting;
        }
        let by_faction = self.pending.remove(&turn).unwrap_or_default();
        self.checksums.remove(&turn);
        self.next_turn += 1;

        let mut commands = Vec::new();
        for (faction, list) in by_faction {
            for cmd in list {
                commands.push((faction, cmd));
            }
        }
        TurnStatus::Ready(TurnBatch { turn, commands })
    }
}

#[cfg(test)]
mod tests {
    use rise_core::{EntityId, Vec2};

    use super::*;

    #[test]
    fn commits_turn_only_when_all_humans_submit() {
        let mut coord = LockstepCoordinator::new([FactionId(0), FactionId(1)]);
        let cmd0 = Command::Move {
            units: vec![EntityId(1)],
            target: Vec2::from_tile(5, 5),
        };
        assert_eq!(
            coord.submit(FactionId(0), 0, vec![cmd0.clone()], Some([1; 32])),
            TurnStatus::Waiting
        );
        let status = coord.submit(FactionId(1), 0, vec![], Some([1; 32]));
        assert_eq!(
            status,
            TurnStatus::Ready(TurnBatch {
                turn: 0,
                commands: vec![(FactionId(0), cmd0)],
            })
        );
        assert_eq!(coord.next_turn(), 1);
    }

    #[test]
    fn detects_checksum_mismatch_as_desync() {
        let mut coord = LockstepCoordinator::new([FactionId(0), FactionId(1)]);
        coord.submit(FactionId(0), 0, vec![], Some([1; 32]));
        assert_eq!(
            coord.submit(FactionId(1), 0, vec![], Some([2; 32])),
            TurnStatus::DesyncDetected {
                turn: 0,
                offender: FactionId(1),
            }
        );
    }
}
