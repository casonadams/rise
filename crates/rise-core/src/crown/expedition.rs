use super::{Block, Coins, House, Province, Reign, Report, Rival};
use crate::{FactionId, Nation, Resources, World, rng::Rng, sim::Skirmish};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Settle,
    Capture(Rival),
    Defend(Rival),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Funding {
    #[default]
    Standard,
    Provisions,
    Patronage,
}

impl Funding {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Provisions, Self::Patronage];
    pub const fn cost(self) -> Coins {
        match self {
            Self::Standard => Coins(0),
            Self::Provisions | Self::Patronage => Coins(3),
        }
    }

    pub const fn bonus(self) -> Resources {
        match self {
            Self::Standard => Resources::new(0, 0, 0, 0, 0, 0),
            Self::Provisions => Resources::new(120, 100, 0, 0, 0, 0),
            Self::Patronage => Resources::new(0, 0, 0, 65, 90, 0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battle {
    pub target: Province,
    pub operation: Operation,
    pub enemy: Nation,
    pub settings: Skirmish,
    pub player_bonus: Resources,
    pub enemy_bonus: Resources,
    pub funding: Funding,
    seed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expedition {
    origin: Reign,
    battle: Battle,
}

impl Reign {
    pub fn operation(&self, target: Province) -> Result<Operation, Block> {
        self.allowed(Coins(0))?;
        if target.home().is_some() {
            return Err(Block::HomePort);
        }
        let ruler = self.ruler(target);
        if ruler != Some(House::Player) {
            self.reachable(target)?;
        }
        match ruler {
            Some(House::Rival(r)) if self.truce(r) > 0 => Err(Block::Truce),
            Some(House::Rival(r)) => Ok(Operation::Capture(r)),
            Some(House::Player) => self
                .threat(target)
                .map(|a| Operation::Defend(a.rival))
                .ok_or(Block::Unthreatened),
            None => Ok(Operation::Settle),
        }
    }

    pub fn battle(&self, target: Province, funding: Funding) -> Result<Battle, Block> {
        let operation = self.operation(target)?;
        self.allowed(funding.cost())?;
        let mut rng = Rng::from_seed(self.seed ^ u64::from(self.season) << 32 ^ target as u64);
        let (enemy, enemy_bonus) = match operation {
            Operation::Settle => {
                let offset = 1 + rng.below(Nation::ALL.len() - 1);
                let neighbor = Nation::by_index(self.nation(House::Player) as usize + offset);
                (neighbor, Resources::default())
            }
            Operation::Capture(rival) | Operation::Defend(rival) => {
                let house = House::Rival(rival);
                (self.nation(house), self.stores(house))
            }
        };
        let mut player_bonus = self.stores(House::Player);
        player_bonus.refund(funding.bonus());
        let site = target.spec();
        let settings = Skirmish {
            victory: site.victory,
            ..Skirmish::new(site.terrain, self.opening())
        };
        Ok(Battle {
            target,
            operation,
            enemy,
            settings,
            player_bonus,
            enemy_bonus,
            funding,
            seed: rng.next_u64(),
        })
    }

    pub fn launch(&self, target: Province, funding: Funding) -> Result<Expedition, Block> {
        Ok(Expedition {
            origin: self.clone(),
            battle: self.battle(target, funding)?,
        })
    }
}

impl Expedition {
    pub const fn origin(&self) -> &Reign {
        &self.origin
    }
    pub const fn battle(&self) -> Battle {
        self.battle
    }

    pub fn world(&self, commander: &str) -> World {
        let battle = self.battle;
        let entrants = [
            (commander, self.origin.nation(House::Player)),
            (battle.enemy.spec().name, battle.enemy),
        ];
        let mut world = World::new_game(battle.seed, &entrants, battle.settings);
        for (faction, bonus) in world
            .factions
            .values_mut()
            .zip([battle.player_bonus, battle.enemy_bonus])
        {
            faction.resources.refund(bonus);
        }
        world
    }

    pub fn matches(&self, world: &World) -> bool {
        self.battle.seed == world.seed
            && self.battle.settings == world.settings()
            && world.chapter().is_none()
            && world.factions.len() == 2
            && world
                .factions
                .get(&FactionId(0))
                .is_some_and(|p| p.nation == self.origin.nation(House::Player))
            && world
                .factions
                .get(&FactionId(1))
                .is_some_and(|p| p.nation == self.battle.enemy)
    }

    pub fn finish(&self, world: &World) -> Result<Reign, Block> {
        if !self.matches(world) {
            return Err(Block::WrongBattle);
        }
        let winner = world.winner.ok_or(Block::InProgress)?;
        if winner == FactionId(0) {
            Ok(self.conclude(Report::Victory(self.battle.target)))
        } else {
            Ok(self.withdraw())
        }
    }

    pub fn withdraw(&self) -> Reign {
        self.conclude(Report::Defeat(self.battle.target))
    }

    fn conclude(&self, report: Report) -> Reign {
        let mut next = self.origin.clone();
        next.treasury.0 -= self.battle.funding.cost().0;
        next.resolve(report);
        next
    }
}
