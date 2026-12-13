use super::Standings;
use rise_core::{
    FactionId, World,
    sim::{Accord, EnvoyBlock, EnvoyOrder, PactPhase, Proposal, Response},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    Rival(Option<EnvoyBlock>),
    Offered(Proposal, u32),
    Incoming(Proposal, u32, Option<EnvoyBlock>),
    Peace(Accord, u32),
}

impl Relation {
    pub(super) fn current(world: &World, owner: FactionId, other: FactionId) -> Option<Self> {
        if owner == other
            || !world.diplomacy_enabled()
            || world.winner.is_some()
            || world.factions[&owner].defeated
            || world.factions[&other].defeated
        {
            return None;
        }
        let Some(talk) = world.negotiation(owner, other) else {
            let quote = world.envoy_cost(
                owner,
                EnvoyOrder::Offer {
                    recipient: other,
                    terms: Accord::Truce,
                },
            );
            return Some(Self::Rival(quote.err()));
        };
        let proposal = talk.proposal;
        let seconds = talk.seconds();
        Some(match talk.phase {
            PactPhase::Signed => Self::Peace(proposal.terms, seconds),
            PactPhase::Cooling => Self::Rival(Some(EnvoyBlock::Cooling(seconds))),
            PactPhase::Proposed if proposal.sender == owner => Self::Offered(proposal, seconds),
            PactPhase::Proposed => {
                let quote = world.envoy_cost(
                    owner,
                    EnvoyOrder::Reply {
                        proposal,
                        response: Response::Accept,
                    },
                );
                Self::Incoming(proposal, seconds, quote.err())
            }
        })
    }

    pub(crate) fn badge(self) -> Option<String> {
        match self {
            Self::Rival(_) => None,
            Self::Peace(terms, left) => Some(format!("{} · {left}s", terms.label())),
            Self::Incoming(_, left, _) => Some(format!("Invitation · {left}s")),
            Self::Offered(_, left) => Some(format!("Offer sent · {left}s")),
        }
    }
}

impl Standings {
    pub(crate) fn can_negotiate(&self) -> bool {
        self.nations.iter().any(|n| n.relation.is_some())
    }
    pub(crate) fn active_talks(&self) -> Option<(&super::NationRecord, Relation)> {
        self.nations.iter().find_map(|n| {
            n.relation
                .filter(|r| !matches!(r, Relation::Rival(_)))
                .map(|r| (n, r))
        })
    }
}

pub(crate) fn problem(reason: EnvoyBlock) -> String {
    match reason {
        EnvoyBlock::Unavailable => "These nations cannot negotiate.",
        EnvoyBlock::Classical => "Reach the Classical Age to send an envoy.",
        EnvoyBlock::PartnerNotReady => "This rival has yet to reach the Classical Age.",
        EnvoyBlock::Busy => "Both nations need a free envoy.",
        EnvoyBlock::Conflict => "Resolve the occupation between these nations first.",
        EnvoyBlock::VictoryBid => "Neither side can be counting down to victory.",
        EnvoyBlock::Cooling(seconds) => return format!("Negotiations reopen in {seconds}s."),
        EnvoyBlock::TooExpensive => "You need more resources to agree to these terms.",
        EnvoyBlock::Expired => "This offer is no longer open.",
    }
    .into()
}
