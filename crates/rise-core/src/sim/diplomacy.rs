mod orders;
#[cfg(test)]
mod tests;

use super::{Teams, World};
use crate::{FactionId, ResourceKind, Resources, TICKS_PER_SECOND, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PACT_SECONDS: u32 = 90;
pub const ANSWER_SECONDS: u32 = 30;
pub const PACT_NOTICE: u32 = 15;
const RENEW_SECONDS: u32 = 120;
const RETRY_SECONDS: u32 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accord {
    Truce,
    Trade,
    Scholars,
}

impl Accord {
    pub const ALL: [Self; 3] = [Self::Truce, Self::Trade, Self::Scholars];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Truce => "Truce",
            Self::Trade => "Trade pact",
            Self::Scholars => "Scholar exchange",
        }
    }

    pub const fn deposit(self) -> Resources {
        match self {
            Self::Truce => Resources::new(0, 0, 0, 0, 0, 0),
            Self::Trade => Resources::new(60, 0, 0, 0, 0, 0),
            Self::Scholars => Resources::new(0, 0, 0, 80, 0, 0),
        }
    }

    pub const fn output(self) -> Option<(ResourceKind, i32)> {
        match self {
            Self::Truce => None,
            Self::Trade => Some((ResourceKind::Wealth, 60)),
            Self::Scholars => Some((ResourceKind::Knowledge, 45)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub sender: FactionId,
    pub recipient: FactionId,
    pub terms: Accord,
    sent: Tick,
}

impl Proposal {
    pub fn partner(self, owner: FactionId) -> Option<FactionId> {
        if self.sender == owner {
            Some(self.recipient)
        } else if self.recipient == owner {
            Some(self.sender)
        } else {
            None
        }
    }

    fn pair(self) -> Pair {
        Pair::between(self.sender, self.recipient)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Response {
    Accept,
    Decline,
    Withdraw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EnvoyOrder {
    Offer {
        recipient: FactionId,
        terms: Accord,
    },
    Reply {
        proposal: Proposal,
        response: Response,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvoyBlock {
    Unavailable,
    Classical,
    PartnerNotReady,
    Conflict,
    VictoryBid,
    Busy,
    Cooling(u32),
    Expired,
    TooExpensive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PactEvent {
    Signed,
    Declined,
    Withdrawn,
    Unanswered,
    Expiring,
    Ended,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PactPhase {
    Proposed,
    Signed,
    Cooling,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Negotiation {
    pub proposal: Proposal,
    pub phase: PactPhase,
    pub remaining: u32,
}

impl Negotiation {
    fn new(proposal: Proposal) -> Self {
        Self {
            proposal,
            phase: PactPhase::Proposed,
            remaining: ANSWER_SECONDS * TICKS_PER_SECOND,
        }
    }

    fn close(&mut self) {
        let delay = match self.phase {
            PactPhase::Signed => RENEW_SECONDS,
            PactPhase::Proposed | PactPhase::Cooling => RETRY_SECONDS,
        };
        self.phase = PactPhase::Cooling;
        self.remaining = delay * TICKS_PER_SECOND;
    }

    pub const fn seconds(self) -> u32 {
        self.remaining.div_ceil(TICKS_PER_SECOND)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
struct Pair(FactionId, FactionId);

impl Pair {
    fn between(a: FactionId, b: FactionId) -> Self {
        Self(a.min(b), a.max(b))
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Envoys(BTreeMap<Pair, Negotiation>);

#[derive(Clone, Copy)]
pub(super) struct Relations<'a> {
    pub(super) teams: Teams,
    pub(super) envoys: &'a Envoys,
}

impl Relations<'_> {
    pub(super) fn hostile(self, a: FactionId, b: FactionId) -> bool {
        !self.teams.allied(a, b) && !self.envoys.at_peace(a, b)
    }
}

impl Envoys {
    pub(super) fn relations(&self, teams: Teams) -> Relations<'_> {
        Relations {
            teams,
            envoys: self,
        }
    }

    fn at_peace(&self, a: FactionId, b: FactionId) -> bool {
        !self.0.is_empty()
            && self
                .0
                .get(&Pair::between(a, b))
                .is_some_and(|t| t.phase == PactPhase::Signed)
    }
}

impl World {
    pub fn diplomacy_enabled(&self) -> bool {
        self.settings.teams == Teams::FreeForAll && self.campaign.is_none()
    }

    pub fn negotiation(&self, a: FactionId, b: FactionId) -> Option<Negotiation> {
        self.envoys.0.get(&Pair::between(a, b)).copied()
    }

    pub fn envoy(&self, owner: FactionId) -> Option<Negotiation> {
        self.envoys
            .0
            .values()
            .copied()
            .find(|n| n.phase != PactPhase::Cooling && n.proposal.partner(owner).is_some())
    }

    pub(super) fn pact_income(
        &self,
        owner: FactionId,
        city: crate::EntityId,
    ) -> Option<(ResourceKind, i32)> {
        if self.capitals.get(&owner) != Some(&city)
            || !self.city_usable(city)
            || self.buildings.get(&city)?.owner != owner
        {
            return None;
        }
        self.envoy(owner)
            .filter(|n| n.phase == PactPhase::Signed)?
            .proposal
            .terms
            .output()
    }

    pub fn hostile(&self, a: FactionId, b: FactionId) -> bool {
        self.envoys.relations(self.settings.teams).hostile(a, b)
    }

    pub fn at_peace(&self, a: FactionId, b: FactionId) -> bool {
        self.envoys.at_peace(a, b)
    }
}
