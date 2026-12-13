use super::{
    Accord, EnvoyBlock, EnvoyOrder, Negotiation, PACT_NOTICE, PACT_SECONDS, PactEvent, PactPhase,
    Proposal, Response, World,
};
use crate::{
    Age, FactionId, Order, Resources, TICKS_PER_SECOND,
    sim::{CityStatus, Event, TickReport},
};

impl Proposal {
    fn announce(self, event: PactEvent, report: &mut TickReport) {
        let message = |partner| Event::Pact {
            partner,
            terms: self.terms,
            event,
        };
        report.events.push((self.sender, message(self.recipient)));
        report.events.push((self.recipient, message(self.sender)));
    }
}

impl Negotiation {
    fn advance(&mut self, report: &mut TickReport) -> bool {
        self.remaining = self.remaining.saturating_sub(1);
        if self.remaining == PACT_NOTICE * TICKS_PER_SECOND && self.phase == PactPhase::Signed {
            self.proposal.announce(PactEvent::Expiring, report);
        }
        if self.remaining > 0 {
            return false;
        }
        let expired = self.phase;
        match expired {
            PactPhase::Proposed => self.proposal.announce(PactEvent::Unanswered, report),
            PactPhase::Signed => self.proposal.announce(PactEvent::Ended, report),
            PactPhase::Cooling => return false,
        }
        self.close();
        expired == PactPhase::Proposed
    }
}

impl World {
    fn bilateral(&self, owner: FactionId, other: FactionId) -> Result<(), EnvoyBlock> {
        if !self.diplomacy_enabled()
            || self.allied(owner, other)
            || !self.can_act(owner)
            || !self.can_act(other)
        {
            return Err(EnvoyBlock::Unavailable);
        }
        if self.factions[&owner].age < Age::Classical {
            return Err(EnvoyBlock::Classical);
        }
        if self.factions[&other].age < Age::Classical {
            return Err(EnvoyBlock::PartnerNotReady);
        }
        let involved = |id| id == owner || id == other;
        if self.victory_bids().any(|(owner, _)| involved(owner)) {
            return Err(EnvoyBlock::VictoryBid);
        }
        if self.capital_sieges().any(|s|involved(s.defender) && involved(s.occupier))
            || self.city_statuses.iter().any(|(id,status)|{
                matches!(status,CityStatus::Occupied{occupier,..} if involved(*occupier) && self.buildings.get(id).is_some_and(|b|involved(b.owner)))
            }){
            return Err(EnvoyBlock::Conflict);
        }
        Ok(())
    }

    pub fn envoy_cost(&self, owner: FactionId, order: EnvoyOrder) -> Result<Resources, EnvoyBlock> {
        let price = match order {
            EnvoyOrder::Offer { recipient, terms } => {
                self.bilateral(owner, recipient)?;
                if let Some(n) = self
                    .negotiation(owner, recipient)
                    .filter(|n| n.phase == PactPhase::Cooling)
                {
                    return Err(EnvoyBlock::Cooling(n.seconds()));
                }
                if self.envoy(owner).is_some() || self.envoy(recipient).is_some() {
                    return Err(EnvoyBlock::Busy);
                }
                terms.deposit()
            }
            EnvoyOrder::Reply { proposal, response } => {
                let signer = match response {
                    Response::Accept | Response::Decline => proposal.recipient,
                    Response::Withdraw => proposal.sender,
                };
                if owner != signer
                    || !self.can_act(owner)
                    || !self
                        .envoy(owner)
                        .is_some_and(|n| n.phase == PactPhase::Proposed && n.proposal == proposal)
                {
                    return Err(EnvoyBlock::Expired);
                }
                if response != Response::Accept {
                    return Ok(Resources::default());
                }
                self.bilateral(owner, proposal.sender)?;
                proposal.terms.deposit()
            }
        };
        if !self.factions[&owner].resources.can_afford(price) {
            return Err(EnvoyBlock::TooExpensive);
        }
        Ok(price)
    }

    pub(in crate::sim) fn send_envoy(
        &mut self,
        owner: FactionId,
        order: EnvoyOrder,
        report: &mut TickReport,
    ) {
        let Ok(cost) = self.envoy_cost(owner, order) else {
            return;
        };
        if !self
            .factions
            .get_mut(&owner)
            .is_some_and(|f| f.resources.spend(cost))
        {
            return;
        }
        match order {
            EnvoyOrder::Offer { recipient, terms } => self.propose(owner, recipient, terms),
            EnvoyOrder::Reply { proposal, response } => self.reply(proposal, response, report),
        }
    }

    fn propose(&mut self, sender: FactionId, recipient: FactionId, terms: Accord) {
        let proposal = Proposal {
            sender,
            recipient,
            terms,
            sent: self.tick,
        };
        self.envoys
            .0
            .insert(proposal.pair(), Negotiation::new(proposal));
    }

    fn reply(&mut self, proposal: Proposal, response: Response, report: &mut TickReport) {
        let Some(meeting) = self.envoys.0.get_mut(&proposal.pair()) else {
            return;
        };
        let event = match response {
            Response::Accept => {
                meeting.phase = PactPhase::Signed;
                meeting.remaining = PACT_SECONDS * TICKS_PER_SECOND;
                self.halt_attacks(proposal);
                PactEvent::Signed
            }
            Response::Decline | Response::Withdraw => {
                meeting.close();
                refund(&mut self.factions, proposal);
                if response == Response::Decline {
                    PactEvent::Declined
                } else {
                    PactEvent::Withdrawn
                }
            }
        };
        proposal.announce(event, report);
    }

    fn halt_attacks(&mut self, proposal: Proposal) {
        let stand_down: Vec<_> = self
            .units
            .values()
            .filter_map(|u| {
                let partner = proposal.partner(u.owner)?;
                let Order::Attack(id) = u.order else {
                    return None;
                };
                let side = self
                    .units
                    .get(&id)
                    .map(|target| target.owner)
                    .or_else(|| self.buildings.get(&id).map(|target| target.owner));
                (side == Some(partner)).then_some(u.id)
            })
            .collect();
        for id in stand_down {
            self.issue_order(id, Order::Idle, None);
        }
    }

    fn credit_agreements(&mut self) {
        use crate::sim::{credit_income, rate_amount};
        for (&owner, &capital) in &self.capitals {
            if let Some((resource, rate)) = self.pact_income(owner, capital)
                && let Some(state) = self.factions.get_mut(&owner)
            {
                credit_income(
                    state,
                    &mut self.income,
                    resource,
                    rate_amount(rate, self.tick),
                    self.tick,
                );
            }
        }
    }

    pub(in crate::sim) fn advance_talks(&mut self, report: &mut TickReport) {
        if self.envoys.0.is_empty() {
            return;
        }
        // Settle the previous second before expirations and new signatures on this tick.
        if self.tick.0.is_multiple_of(crate::sim::ECONOMY_INTERVAL) {
            self.credit_agreements();
        }
        self.envoys.0.retain(|_, state| {
            if state.advance(report) {
                refund(&mut self.factions, state.proposal);
            }
            state.remaining > 0
        });
    }

    pub(in crate::sim) fn recall_envoys(&mut self, owner: FactionId) {
        self.envoys.0.retain(|_, state| {
            if state.proposal.partner(owner).is_none() {
                return true;
            }
            if state.phase == PactPhase::Proposed && state.proposal.sender != owner {
                refund(&mut self.factions, state.proposal);
            }
            false
        });
    }
}

fn refund(
    factions: &mut std::collections::BTreeMap<FactionId, crate::Faction>,
    proposal: Proposal,
) {
    if let Some(side) = factions.get_mut(&proposal.sender) {
        side.resources.refund(proposal.terms.deposit());
    }
}
