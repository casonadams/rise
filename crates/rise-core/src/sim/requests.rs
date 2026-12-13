use super::{Formation, March, MarchMode, Unit, World};
use crate::{
    Command, Duty, EntityId, FactionId, ManagementOrder, Order, TICKS_PER_SECOND, Tick, UnitKind,
    Vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const REQUEST_SECONDS: u32 = 45;
pub const REQUEST_INTERVAL: u32 = 12;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Scout,
    Defend,
    Advance,
}

impl RequestKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scout => "Scout",
            Self::Defend => "Defend",
            Self::Advance => "Advance",
        }
    }

    pub const fn limit(self) -> usize {
        match self {
            Self::Scout => 1,
            Self::Defend => 3,
            Self::Advance => 5,
        }
    }

    fn accepts(self, unit: &Unit) -> bool {
        match self {
            Self::Scout => {
                unit.kind == UnitKind::Scout
                    && matches!(unit.order, Order::Idle | Order::Duty(Duty::Exploring(_)))
            }
            Self::Defend | Self::Advance => {
                unit.kind.is_land_combatant() && unit.order == Order::Idle
            }
        }
    }

    fn response(self, destination: Vec2) -> March {
        let (mode, formation) = match self {
            Self::Scout => (MarchMode::Move, Formation::Block),
            Self::Defend => (MarchMode::AttackMove, Formation::Line),
            Self::Advance => (MarchMode::AttackMove, Formation::Wedge),
        };
        March {
            formation,
            ..March::new(destination, mode)
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId {
    pub sender: FactionId,
    sent: Tick,
}

impl RequestId {
    fn remaining(self, now: Tick, seconds: u32) -> u32 {
        let elapsed = now.0.saturating_sub(self.sent.0) / u64::from(TICKS_PER_SECOND);
        u64::from(seconds).saturating_sub(elapsed) as u32
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TeamRequest {
    pub id: RequestId,
    pub kind: RequestKind,
    pub tile: (i32, i32),
    replies: BTreeMap<FactionId, usize>,
}

impl TeamRequest {
    pub fn remaining(&self, now: Tick) -> u32 {
        self.id.remaining(now, REQUEST_SECONDS)
    }

    pub fn sent_by(&self, responder: FactionId) -> usize {
        self.replies.get(&responder).copied().unwrap_or_default()
    }

    pub fn dispatched(&self) -> usize {
        self.replies.values().sum()
    }

    pub fn destination(&self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamOrder {
    Request { kind: RequestKind, tile: (i32, i32) },
    Answer(RequestId),
}

impl TeamOrder {
    pub const fn command(self) -> Command {
        Command::Manage(ManagementOrder::Team(self))
    }
}

impl World {
    pub fn has_teammate(&self, owner: FactionId) -> bool {
        self.can_act(owner) && self.side_members(owner).any(|mate| mate != owner)
    }

    pub fn request_cooldown(&self, sender: FactionId) -> u32 {
        self.requests
            .get(&sender)
            .map_or(0, |call| call.id.remaining(self.tick, REQUEST_INTERVAL))
    }

    pub fn team_requests(&self, viewer: FactionId) -> impl Iterator<Item = &TeamRequest> + '_ {
        self.requests.values().filter(move |call| {
            self.allied(viewer, call.id.sender)
                && self.can_act(viewer)
                && self.can_act(call.id.sender)
                && call.remaining(self.tick) > 0
        })
    }

    pub fn response_force(&self, owner: FactionId, id: RequestId) -> Vec<EntityId> {
        let Some(call) = self
            .team_requests(owner)
            .find(|c| c.id == id && id.sender != owner && c.sent_by(owner) == 0)
        else {
            return Vec::new();
        };
        let point = call.destination();
        let mut units = self
            .units
            .values()
            .filter(|u| u.owner == owner && u.hp > 0 && call.kind.accepts(u))
            .map(|u| (u.pos.distance_sq(point), u.id))
            .collect::<Vec<_>>();
        units.sort_unstable();
        units
            .into_iter()
            .take(call.kind.limit())
            .map(|(_, id)| id)
            .collect()
    }

    pub(super) fn team_order(&mut self, owner: FactionId, order: TeamOrder) {
        match order {
            TeamOrder::Request { kind, tile } => {
                if !self.has_teammate(owner)
                    || self.request_cooldown(owner) > 0
                    || !self.map.in_bounds(tile.0, tile.1)
                {
                    return;
                }
                let id = RequestId {
                    sender: owner,
                    sent: self.tick,
                };
                self.requests.insert(
                    owner,
                    TeamRequest {
                        id,
                        kind,
                        tile,
                        replies: BTreeMap::new(),
                    },
                );
            }
            TeamOrder::Answer(id) => {
                let units = self.response_force(owner, id);
                if units.is_empty() {
                    return;
                }
                if let Some(call) = self.requests.get_mut(&id.sender) {
                    call.replies.insert(owner, units.len());
                    let plan = call.kind.response(call.destination());
                    self.march(owner, &units, plan);
                }
            }
        }
    }
}
