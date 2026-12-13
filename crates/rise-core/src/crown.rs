mod expedition;
mod provinces;
mod rivals;
mod season;
#[cfg(test)]
mod tests;

use crate::{Nation, Resources, ai::Difficulty, sim::Opening};
pub use expedition::{Battle, Expedition, Funding, Operation};
pub use provinces::{Province, ProvinceSpec, ROUTES, Yield};
pub use rivals::Advance;
pub use season::{Decree, Dispatch, Report};
use serde::{Deserialize, Serialize};

pub const SEASONS: u8 = 12;
pub const REQUIRED_PROVINCES: usize = 5;
pub const CROWN_BONUS: u16 = 2;
pub const TRUCE_SEASONS: u8 = 2;
pub const TRADE_REVENUE: Coins = Coins(5);
pub const HOME_REVENUE: Coins = Coins(2);
pub const PORT_REVENUE: Coins = Coins(2);

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Coins(pub u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Rival {
    East,
    West,
}

impl Rival {
    pub const ALL: [Self; 2] = [Self::East, Self::West];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum House {
    Player,
    Rival(Rival),
}

impl House {
    pub const ALL: [Self; 3] = [
        Self::Player,
        Self::Rival(Rival::East),
        Self::Rival(Rival::West),
    ];
    pub const fn index(self) -> usize {
        match self {
            Self::Player => 0,
            Self::Rival(r) => 1 + r as usize,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Outcome {
    Crowned(House),
    Renown(House),
    Draw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Block {
    GameOver,
    HomePort,
    OutOfReach,
    NotHeld,
    AlreadyFortified,
    NotIndependent,
    Truce,
    RequiresBattle,
    Unthreatened,
    NotEnoughCoins(Coins),
    InProgress,
    WrongBattle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Holding {
    ruler: Option<House>,
    garrison: Garrison,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Garrison {
    Open,
    Fortified,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reign {
    seed: u64,
    season: u8,
    nations: [Nation; House::ALL.len()],
    difficulty: Difficulty,
    provinces: [Holding; Province::ALL.len()],
    treasury: Coins,
    truces: [u8; Rival::ALL.len()],
    renown: [u16; House::ALL.len()],
    claim: Option<House>,
    outcome: Option<Outcome>,
    events: Vec<Report>,
}

impl Reign {
    pub fn new(seed: u64, nation: Nation, difficulty: Difficulty) -> Self {
        let offset = 1 + (seed % (Nation::ALL.len() - 1) as u64) as usize;
        let east = Nation::by_index(nation as usize + offset);
        let west = Nation::by_index(nation as usize + 1 + offset % (Nation::ALL.len() - 1));
        Self {
            seed,
            season: 1,
            nations: [nation, east, west],
            difficulty,
            provinces: Province::ALL.map(|p| Holding {
                ruler: p.home(),
                garrison: Garrison::Open,
            }),
            treasury: Coins(8),
            truces: [0; Rival::ALL.len()],
            renown: [0; House::ALL.len()],
            claim: None,
            outcome: None,
            events: Vec::new(),
        }
    }

    pub const fn season(&self) -> u8 {
        self.season
    }
    pub const fn opening(&self) -> Opening {
        match self.season {
            0..=4 => Opening::Ancient,
            5..=8 => Opening::Classical,
            _ => Opening::Industrial,
        }
    }
    pub const fn difficulty(&self) -> Difficulty {
        self.difficulty
    }
    pub const fn nation(&self, house: House) -> Nation {
        self.nations[house.index()]
    }
    pub const fn ruler(&self, place: Province) -> Option<House> {
        self.provinces[place as usize].ruler
    }
    pub const fn fortified(&self, place: Province) -> bool {
        matches!(self.provinces[place as usize].garrison, Garrison::Fortified)
    }
    pub const fn treasury(&self) -> Coins {
        self.treasury
    }
    pub const fn truce(&self, rival: Rival) -> u8 {
        self.truces[rival as usize]
    }
    pub const fn renown(&self, house: House) -> u16 {
        self.renown[house.index()]
    }
    pub const fn claim(&self) -> Option<House> {
        self.claim
    }
    pub const fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }
    pub fn events(&self) -> &[Report] {
        &self.events
    }

    pub fn provinces(&self, house: House) -> impl Iterator<Item = Province> + '_ {
        Province::ALL
            .into_iter()
            .filter(move |&p| self.ruler(p) == Some(house))
    }

    pub fn revenue(&self) -> Coins {
        let ports = self
            .provinces(House::Player)
            .filter(|p| p.spec().yield_kind == Yield::Port)
            .count() as u16;
        Coins(HOME_REVENUE.0 + ports * PORT_REVENUE.0)
    }

    pub fn stores(&self, house: House) -> Resources {
        let mut result = Resources::default();
        for p in self.provinces(house) {
            if let Yield::Stores(kind, n) = p.spec().yield_kind {
                result.add_kind(kind, n);
            }
        }
        result
    }

    fn allowed(&self, cost: Coins) -> Result<(), Block> {
        if self.outcome.is_some() {
            return Err(Block::GameOver);
        }
        if cost > self.treasury {
            return Err(Block::NotEnoughCoins(cost));
        }
        Ok(())
    }
}
