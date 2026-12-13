use super::{
    Advance, Block, CROWN_BONUS, Coins, Garrison, Holding, House, Outcome, Province,
    REQUIRED_PROVINCES, Reign, Rival, SEASONS, TRADE_REVENUE, TRUCE_SEASONS,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decree {
    Fortify(Province),
    Truce(Rival),
}

impl Decree {
    pub const fn cost(self) -> Coins {
        match self {
            Self::Fortify(_) => Coins(4),
            Self::Truce(_) => Coins(6),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    Charter(Province),
    Trade,
}

impl Dispatch {
    pub const fn cost(self) -> Coins {
        match self {
            Self::Charter(_) => Coins(7),
            Self::Trade => Coins(0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Report {
    Chartered(Province),
    Traded,
    Victory(Province),
    Defeat(Province),
    Taken(Rival, Province),
    Repelled(Rival, Province),
    Blocked(Rival, Province),
}

impl Reign {
    pub fn may_decree(&self, order: Decree) -> Result<(), Block> {
        match order {
            Decree::Fortify(p) if p.home().is_some() => return Err(Block::HomePort),
            Decree::Fortify(p) if self.ruler(p) != Some(House::Player) => {
                return Err(Block::NotHeld);
            }
            Decree::Fortify(p) if self.fortified(p) => return Err(Block::AlreadyFortified),
            Decree::Truce(rival) if self.truce(rival) > 0 => return Err(Block::Truce),
            Decree::Truce(_) | Decree::Fortify(_) => {}
        }
        self.allowed(order.cost())
    }

    pub fn decree(&mut self, order: Decree) -> Result<(), Block> {
        self.may_decree(order)?;
        self.treasury.0 -= order.cost().0;
        match order {
            Decree::Fortify(p) => self.provinces[p as usize].garrison = Garrison::Fortified,
            Decree::Truce(r) => self.truces[r as usize] = TRUCE_SEASONS,
        }
        Ok(())
    }

    pub fn may_dispatch(&self, order: Dispatch) -> Result<(), Block> {
        if let Dispatch::Charter(p) = order {
            if p == Province::Meridian {
                return Err(Block::RequiresBattle);
            }
            if self.ruler(p).is_some() {
                return Err(Block::NotIndependent);
            }
            self.reachable(p)?;
        }
        self.allowed(order.cost())
    }

    pub fn dispatch(&mut self, order: Dispatch) -> Result<(), Block> {
        self.may_dispatch(order)?;
        self.treasury.0 -= order.cost().0;
        let event = match order {
            Dispatch::Charter(p) => Report::Chartered(p),
            Dispatch::Trade => Report::Traded,
        };
        self.resolve(event);
        Ok(())
    }

    pub(super) fn reachable(&self, place: Province) -> Result<(), Block> {
        if place
            .neighbors()
            .any(|p| self.ruler(p) == Some(House::Player))
        {
            Ok(())
        } else {
            Err(Block::OutOfReach)
        }
    }

    pub(super) fn resolve(&mut self, order: Report) {
        let moves = self.plans().collect::<Vec<_>>();
        self.events.clear();
        self.events.push(order);
        let protected = match order {
            Report::Chartered(p) | Report::Victory(p) => {
                self.gain(p, House::Player);
                Some(p)
            }
            Report::Traded => {
                self.treasury.0 += TRADE_REVENUE.0;
                None
            }
            Report::Defeat(_) | Report::Blocked(..) | Report::Taken(..) | Report::Repelled(..) => {
                None
            }
        };
        for step in moves {
            let report = self.march(step, protected);
            self.events.push(report);
        }
        self.complete_season();
    }

    fn gain(&mut self, province: Province, house: House) {
        if self.ruler(province) != Some(house) {
            self.provinces[province as usize] = Holding {
                ruler: Some(house),
                garrison: Garrison::Open,
            };
        }
    }

    fn march(&mut self, step: Advance, protected: Option<Province>) -> Report {
        let Advance { rival, from, to } = step;
        if self.ruler(from) != Some(House::Rival(rival)) || Some(to) == protected {
            return Report::Blocked(rival, to);
        }
        if self.fortified(to) {
            self.provinces[to as usize].garrison = Garrison::Open;
            return Report::Repelled(rival, to);
        }
        self.gain(to, House::Rival(rival));
        Report::Taken(rival, to)
    }

    fn complete_season(&mut self) {
        for house in House::ALL {
            self.renown[house.index()] += self.season_score(house);
        }
        let next = self
            .ruler(Province::Meridian)
            .filter(|&house| self.provinces(house).count() >= REQUIRED_PROVINCES);
        if let Some(house) = next
            && self.claim == Some(house)
        {
            self.outcome = Some(Outcome::Crowned(house));
        } else if self.season >= SEASONS {
            self.outcome = Some(self.standings());
        } else {
            self.season += 1;
            self.treasury.0 += self.revenue().0;
            for truce in &mut self.truces {
                *truce = truce.saturating_sub(1);
            }
        }
        self.claim = next;
    }

    pub fn season_score(&self, house: House) -> u16 {
        let bonus = if self.ruler(Province::Meridian) == Some(house) {
            CROWN_BONUS
        } else {
            0
        };
        self.provinces(house).count() as u16 + bonus
    }

    fn standings(&self) -> Outcome {
        let mut houses = House::ALL;
        houses.sort_by_key(|&h| std::cmp::Reverse(self.renown(h)));
        if self.renown(houses[0]) == self.renown(houses[1]) {
            Outcome::Draw
        } else {
            Outcome::Renown(houses[0])
        }
    }
}
