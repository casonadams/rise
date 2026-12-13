use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ECONOMY_INTERVAL, Faction, GATHER_AMOUNT, INCOME_SECONDS, World};
use crate::types::{FactionId, ResourceKind, TICKS_PER_SECOND, Tick};

const LIMITS: [i32; crate::MAX_TECH_LEVEL as usize + 1] = [70, 100, 150, 200, 260, 320, 400, 500];
const WINDOW_TICKS: u64 = INCOME_SECONDS * TICKS_PER_SECOND as u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncomeReading {
    pub earned: i32,
    pub withheld: i32,
    pub limit: Option<i32>,
    pub capped: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Receipt {
    earned: i32,
    withheld: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(super) struct IncomeLedger {
    bins: [Receipt; INCOME_SECONDS as usize],
    second: u64,
    tokens: i64,
    updated: u64,
    denied: Option<u64>,
}

impl Default for IncomeLedger {
    fn default() -> Self {
        Self {
            bins: [Receipt::default(); INCOME_SECONDS as usize],
            second: 0,
            tokens: i64::from(GATHER_AMOUNT) * WINDOW_TICKS as i64,
            updated: 0,
            denied: None,
        }
    }
}

impl IncomeLedger {
    fn earned(&self, tick: u64) -> i32 {
        self.recent(tick).map(|entry| entry.earned).sum()
    }

    fn recent(&self, tick: u64) -> impl Iterator<Item = &Receipt> {
        let now = tick.saturating_sub(1) / ECONOMY_INTERVAL;
        self.bins
            .iter()
            .enumerate()
            .filter_map(move |(index, amount)| {
                let age =
                    (self.second % INCOME_SECONDS + INCOME_SECONDS - index as u64) % INCOME_SECONDS;
                let second = self.second.checked_sub(age)?;
                (second <= now && now - second < INCOME_SECONDS).then_some(amount)
            })
    }

    fn available_tokens(&self, tick: u64, limit: i32) -> i64 {
        let burst = GATHER_AMOUNT.max((limit + 9) / 10);
        (self.tokens
            + tick.saturating_sub(self.updated).min(WINDOW_TICKS) as i64 * i64::from(limit))
        .min(i64::from(burst) * WINDOW_TICKS as i64)
    }

    fn credit(&mut self, tick: u64, amount: i32, limit: Option<i32>) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let paid = if let Some(limit) = limit {
            self.tokens = self.available_tokens(tick, limit);
            self.updated = tick;
            let paid = amount
                .min((limit - self.earned(tick)).max(0))
                .min((self.tokens / WINDOW_TICKS as i64) as i32);
            self.tokens -= i64::from(paid) * WINDOW_TICKS as i64;
            if paid < amount {
                self.denied = Some(tick);
            }
            paid
        } else {
            amount
        };
        let second = tick.saturating_sub(1) / ECONOMY_INTERVAL;
        let elapsed = second.saturating_sub(self.second);
        if elapsed >= INCOME_SECONDS {
            self.bins = [Receipt::default(); INCOME_SECONDS as usize];
        } else {
            for offset in 1..=elapsed {
                self.bins[((self.second + offset) % INCOME_SECONDS) as usize] = Receipt::default();
            }
        }
        self.second = second;
        let receipt = &mut self.bins[(second % INCOME_SECONDS) as usize];
        receipt.earned += paid;
        receipt.withheld += amount - paid;
        paid
    }
}

fn commerce_limit(faction: &Faction, kind: ResourceKind) -> Option<i32> {
    (kind != ResourceKind::Knowledge).then(|| faction.tech.commerce_limit(&faction.council))
}

impl crate::TechLevels {
    pub fn commerce_limit(self, council: &super::Council) -> i32 {
        let base = LIMITS[usize::from(self.commerce).min(LIMITS.len() - 1)];
        if council.has(super::Law::MerchantLeague) {
            base * (100 + super::Law::CAP_BONUS) / 100
        } else {
            base
        }
    }
}

pub(super) fn credit_income(
    faction: &mut Faction,
    ledgers: &mut BTreeMap<FactionId, [IncomeLedger; 6]>,
    kind: ResourceKind,
    amount: i32,
    tick: Tick,
) -> i32 {
    let limit = commerce_limit(faction, kind);
    let ledger = &mut ledgers.entry(faction.id).or_default()[kind as usize];
    let paid = ledger.credit(tick.0, amount, limit);
    faction.resources.add_kind(kind, paid);
    paid
}

impl World {
    pub fn next_commerce_limit(&self, owner: FactionId) -> Option<i32> {
        let faction = self.factions.get(&owner)?;
        let mut tech = faction.tech;
        tech.increment(crate::TechTrack::Commerce)
            .then(|| tech.commerce_limit(&faction.council))
    }

    pub fn commerce_income(&self, owner: FactionId) -> [IncomeReading; 6] {
        let Some(faction) = self.factions.get(&owner) else {
            return [IncomeReading::default(); 6];
        };
        std::array::from_fn(|index| {
            let kind = ResourceKind::ALL[index];
            let limit = commerce_limit(faction, kind);
            let Some(ledger) = self.income.get(&owner).map(|ledgers| &ledgers[index]) else {
                return IncomeReading {
                    earned: 0,
                    withheld: 0,
                    limit,
                    capped: false,
                };
            };
            let earned = ledger.earned(self.tick.0);
            let capped = limit.is_some_and(|limit| {
                earned >= limit
                    || (ledger
                        .denied
                        .is_some_and(|tick| self.tick.0.saturating_sub(tick) < ECONOMY_INTERVAL)
                        && ledger.available_tokens(self.tick.0, limit) < WINDOW_TICKS as i64)
            });
            IncomeReading {
                earned,
                withheld: ledger.recent(self.tick.0).map(|entry| entry.withheld).sum(),
                limit,
                capped,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_track_output_held_back_by_commerce_until_it_leaves_the_window() {
        use crate::BuildingKind;
        let owner = FactionId(0);
        let mut world = World::new_skirmish(14, &["A", "B"]);
        let mine = world.spawn_building(owner, BuildingKind::Mine, (8, 10));
        let before = world.factions[&owner].resources.metal;
        for _ in 0..WINDOW_TICKS {
            world.step(&[]);
        }
        let metal = ResourceKind::Metal as usize;
        let reading = world.commerce_income(owner)[metal];
        assert_eq!(
            reading.earned,
            world.factions[&owner].resources.metal - before
        );
        assert!(reading.withheld > 0);
        assert_eq!(reading.earned + reading.withheld, 120);
        world.buildings.remove(&mine);
        for _ in 0..WINDOW_TICKS {
            world.step(&[]);
        }
        let expired = world.commerce_income(owner)[metal];
        assert_eq!((expired.earned, expired.withheld), (0, 0));
    }

    #[test]
    fn national_wealth_counts_fractional_city_and_market_income_before_the_cap() {
        use crate::{BuildingKind, Nation};
        for (nation, expected) in [(Nation::Rome, 70), (Nation::Persia, 87)] {
            let mut world =
                World::new_game(7, &[("Home", nation)], super::super::Skirmish::default());
            let owner = FactionId(0);
            world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
            world.spawn_building(owner, BuildingKind::Market, (8, 11));
            let before = world.factions[&owner].resources.wealth;
            for _ in 0..WINDOW_TICKS {
                world.step(&[]);
            }
            assert_eq!(
                world.factions[&owner].resources.wealth - before,
                expected,
                "{nation:?}"
            );
            assert_eq!(
                world.commerce_income(owner)[ResourceKind::Wealth as usize].earned,
                expected
            );
        }
    }

    #[test]
    fn pacing_obeys_rolling_cap_without_long_stalls() {
        let mut ledger = IncomeLedger::default();
        let mut total = 0;
        for tick in 1..=2 * WINDOW_TICKS {
            total += ledger.credit(tick, GATHER_AMOUNT, Some(70));
            assert!(ledger.earned(tick) <= 70);
        }
        assert!((130..=147).contains(&total));
    }

    #[test]
    fn high_commerce_supports_synchronized_producers() {
        let mut ledger = IncomeLedger::default();
        let mut paid = 0;
        for second in 1..=60 {
            let tick = second * ECONOMY_INTERVAL;
            if second % 3 == 0 {
                paid += ledger.credit(tick, 50, Some(500));
            }
        }
        assert!(paid >= 950);
        assert!(ledger.earned(60 * ECONOMY_INTERVAL) <= 500);
    }

    #[test]
    fn independent_modest_producers_are_not_starved() {
        let mut ledger = IncomeLedger::default();
        let mut paid = 0;
        for second in 1..=30 {
            if second % 3 == 0 || second % 3 == 1 {
                paid += ledger.credit(second * ECONOMY_INTERVAL, 1, Some(70));
            }
        }
        assert_eq!(paid, 20);
    }
}
