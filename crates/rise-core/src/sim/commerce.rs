use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ECONOMY_INTERVAL, Faction, GATHER_AMOUNT, World};
use crate::types::{FactionId, ResourceKind, TICKS_PER_SECOND, Tick};

const LIMITS: [i32; 8] = [70, 100, 150, 200, 260, 320, 400, 500];
const WINDOW_TICKS: u64 = 30 * TICKS_PER_SECOND as u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncomeReading {
    pub earned: i32,
    pub limit: Option<i32>,
    pub capped: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(super) struct IncomeLedger {
    bins: [i32; 30],
    second: u64,
    tokens: i64,
    updated: u64,
    denied: Option<u64>,
}

impl Default for IncomeLedger {
    fn default() -> Self {
        Self {
            bins: [0; 30],
            second: 0,
            tokens: i64::from(GATHER_AMOUNT) * WINDOW_TICKS as i64,
            updated: 0,
            denied: None,
        }
    }
}

impl IncomeLedger {
    fn earned(&self, tick: u64) -> i32 {
        let now = tick.saturating_sub(1) / ECONOMY_INTERVAL;
        self.bins
            .iter()
            .enumerate()
            .filter_map(|(index, amount)| {
                let age = (self.second % 30 + 30 - index as u64) % 30;
                let second = self.second.checked_sub(age)?;
                (second <= now && now - second < 30).then_some(*amount)
            })
            .sum()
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
        if elapsed >= 30 {
            self.bins = [0; 30];
        } else {
            for offset in 1..=elapsed {
                self.bins[((self.second + offset) % 30) as usize] = 0;
            }
        }
        self.second = second;
        self.bins[(second % 30) as usize] += paid;
        paid
    }
}

fn commerce_limit(faction: &Faction, kind: ResourceKind) -> Option<i32> {
    (kind != ResourceKind::Knowledge).then(|| LIMITS[usize::from(faction.tech.commerce).min(7)])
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
