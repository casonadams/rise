use super::{Event, Faction, Offer, TickReport, World};
use crate::{Age, FactionId, Resources, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    Charter,
    Reform,
}

impl Seat {
    pub const ALL: [Self; 2] = [Self::Charter, Self::Reform];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Charter => "Charter",
            Self::Reform => "Reform",
        }
    }

    pub const fn requirements(self) -> (Age, u8) {
        match self {
            Self::Charter => (Age::Classical, 1),
            Self::Reform => (Age::Industrial, 3),
        }
    }

    pub const fn options(self) -> [Law; 4] {
        match self {
            Self::Charter => [
                Law::FreeCities,
                Law::MerchantLeague,
                Law::ScholarsCourt,
                Law::RoyalGuard,
            ],
            Self::Reform => [
                Law::RailNetwork,
                Law::TradeBanks,
                Law::PublicWorks,
                Law::PublicSchools,
            ],
        }
    }

    const fn terms(self) -> Offer {
        let (wealth, knowledge, seconds) = match self {
            Self::Charter => (80, 60, 20),
            Self::Reform => (150, 120, 30),
        };
        Offer {
            cost: Resources::new(0, 0, 0, wealth, knowledge, 0),
            ticks: seconds * TICKS_PER_SECOND,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Law {
    FreeCities,
    MerchantLeague,
    ScholarsCourt,
    RoyalGuard,
    RailNetwork,
    TradeBanks,
    PublicWorks,
    PublicSchools,
}

impl Law {
    pub const CITY_BONUS: usize = 1;
    pub const BORDER_BONUS: i32 = 1;
    pub const CITY_DISCOUNT: i32 = 40;
    pub const CAP_BONUS: i32 = 6;
    pub const STUDY_REDUCTION: u32 = 20;
    pub const POPULATION_BONUS: u16 = 10;
    pub const RECRUIT_DISCOUNT: i32 = 10;
    pub const TRAINING_REDUCTION: i32 = 25;
    pub const RAIL_BONUS: i32 = 50;
    pub const TRADE_BONUS: i32 = 50;
    pub const BUILD_DISCOUNT: i32 = 25;
    pub const STUDY_DISCOUNT: i32 = 20;

    pub const fn seat(self) -> Seat {
        match self {
            Self::FreeCities | Self::MerchantLeague | Self::ScholarsCourt | Self::RoyalGuard => {
                Seat::Charter
            }
            Self::RailNetwork | Self::TradeBanks | Self::PublicWorks | Self::PublicSchools => {
                Seat::Reform
            }
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FreeCities => "Free Cities",
            Self::MerchantLeague => "Merchant League",
            Self::ScholarsCourt => "Scholars’ Court",
            Self::RoyalGuard => "Royal Guard",
            Self::RailNetwork => "Rail Network",
            Self::TradeBanks => "Trade Banks",
            Self::PublicWorks => "Public Works",
            Self::PublicSchools => "Public Schools",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CouncilOrder {
    Propose(Law),
    Withdraw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bill {
    pub law: Law,
    pub remaining: u32,
    pub price: Resources,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Council {
    laws: [Option<Law>; 2],
    bill: Option<Bill>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CouncilBlock {
    Capital,
    Locked,
    NoCharter,
    Active,
    InSession,
}

impl Council {
    pub const fn active(&self, seat: Seat) -> Option<Law> {
        self.laws[seat as usize]
    }

    pub const fn pending(&self) -> Option<Bill> {
        self.bill
    }

    pub fn has(&self, law: Law) -> bool {
        self.active(law.seat()) == Some(law)
    }

    pub fn price(&self, seat: Seat) -> Offer {
        let mut terms = seat.terms();
        if self.active(seat).is_some() {
            terms.cost = terms.cost.scaled_percent(200);
            terms.ticks *= 2;
        }
        terms
    }

    fn vote(&mut self) -> Option<Law> {
        let bill = self.bill.as_mut()?;
        bill.remaining = bill.remaining.saturating_sub(1);
        if bill.remaining > 0 {
            return None;
        }
        let law = bill.law;
        self.laws[law.seat() as usize] = Some(law);
        self.bill = None;
        Some(law)
    }
}

impl Faction {
    fn can_debate(&self, seat: Seat) -> Result<Offer, CouncilBlock> {
        let (age, level) = seat.requirements();
        if self.age < age || self.tech.civic < level {
            return Err(CouncilBlock::Locked);
        }
        if seat == Seat::Reform && self.council.active(Seat::Charter).is_none() {
            return Err(CouncilBlock::NoCharter);
        }
        if self.council.pending().is_some() {
            return Err(CouncilBlock::InSession);
        }
        Ok(self.council.price(seat))
    }
}

impl World {
    pub fn council_seated(&self, owner: FactionId) -> bool {
        self.capitals
            .get(&owner)
            .is_some_and(|&id| self.producer(owner, id).is_some())
            && self.factions.get(&owner).is_some_and(|f| !f.defeated)
    }

    pub fn session_offer(&self, owner: FactionId, seat: Seat) -> Result<Offer, CouncilBlock> {
        if !self.council_seated(owner) {
            return Err(CouncilBlock::Capital);
        }
        self.factions[&owner].can_debate(seat)
    }

    pub fn council_offer(&self, owner: FactionId, law: Law) -> Result<Offer, CouncilBlock> {
        if self
            .factions
            .get(&owner)
            .is_some_and(|f| f.council.has(law))
        {
            return Err(CouncilBlock::Active);
        }
        self.session_offer(owner, law.seat())
    }

    pub(super) fn council_order(&mut self, owner: FactionId, order: CouncilOrder) {
        match order {
            CouncilOrder::Withdraw => {
                if let Some(f) = self.factions.get_mut(&owner)
                    && let Some(bill) = f.council.bill.take()
                {
                    f.resources.refund(bill.price);
                }
            }
            CouncilOrder::Propose(law) => {
                let Ok(offer) = self.council_offer(owner, law) else {
                    return;
                };
                if let Some(f) = self.factions.get_mut(&owner)
                    && f.resources.spend(offer.cost)
                {
                    f.council.bill = Some(Bill {
                        law,
                        remaining: offer.ticks,
                        price: offer.cost,
                    });
                }
            }
        }
    }

    pub(super) fn step_councils(&mut self, report: &mut TickReport) {
        let mut redraw = false;
        for &owner in self.capitals.keys() {
            if self.factions[&owner].council.pending().is_none() || !self.council_seated(owner) {
                continue;
            }
            let Some(faction) = self.factions.get_mut(&owner) else {
                continue;
            };
            let before = faction.council.has(Law::FreeCities);
            if let Some(law) = faction.council.vote() {
                redraw |= before != faction.council.has(Law::FreeCities);
                report.events.push((owner, Event::Adopted(law)));
            }
        }
        if redraw {
            self.recompute_borders();
        }
    }
}

#[cfg(test)]
mod tests;
