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
    ai_takeovers: BTreeSet<FactionId>,
    pending: BTreeMap<FactionId, Vec<Command>>,
    checksums: BTreeMap<FactionId, [u8; 32]>,
}

impl LockstepCoordinator {
    pub fn new(humans: impl IntoIterator<Item = FactionId>) -> Self {
        Self {
            next_turn: 0,
            ai_takeovers: BTreeSet::new(),
            active_humans: humans.into_iter().collect(),
            pending: BTreeMap::new(),
            checksums: BTreeMap::new(),
        }
    }

    pub const fn next_turn(&self) -> u64 {
        self.next_turn
    }

    pub fn disconnect(&mut self, faction: FactionId) -> TurnStatus {
        if !self.active_humans.remove(&faction) {
            return TurnStatus::Waiting;
        }
        self.pending.remove(&faction);
        self.checksums.remove(&faction);
        self.ai_takeovers.insert(faction);
        self.try_commit()
    }

    pub fn submit(
        &mut self,
        faction: FactionId,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
    ) -> TurnStatus {
        if turn != self.next_turn || !self.active_humans.contains(&faction) {
            return TurnStatus::Waiting;
        }
        let entry = self.pending.entry(faction);
        let std::collections::btree_map::Entry::Vacant(slot) = entry else {
            return TurnStatus::Waiting;
        };
        slot.insert(commands);
        if let Some(hash) = checksum {
            self.checksums.insert(faction, hash);
        }
        self.try_commit()
    }

    pub fn try_commit(&mut self) -> TurnStatus {
        let turn = self.next_turn;
        if self.active_humans.is_empty()
            || !self
                .active_humans
                .iter()
                .all(|f| self.pending.contains_key(f))
        {
            return TurnStatus::Waiting;
        }
        let hashes = std::mem::take(&mut self.checksums);
        if let Some(first) = hashes.values().next()
            && let Some((&offender, _)) = hashes.iter().find(|(_, hash)| *hash != first)
        {
            return TurnStatus::DesyncDetected { turn, offender };
        }
        let by_faction = std::mem::take(&mut self.pending);
        self.next_turn += 1;

        let mut commands = Vec::new();
        for (faction, list) in by_faction {
            for cmd in list {
                commands.push((faction, cmd));
            }
        }
        TurnStatus::Ready(TurnBatch {
            turn,
            commands,
            ai_takeovers: self.ai_takeovers.iter().copied().collect(),
        })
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
                ai_takeovers: Vec::new(),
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
