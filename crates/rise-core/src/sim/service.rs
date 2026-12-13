use super::{Building, Strike, Subject, Unit, World};
use crate::{BuildingKind, Duty, EntityId, FIXED_SCALE, Order, TICKS_PER_SECOND, Tick};
use serde::{Deserialize, Serialize};

pub const RECOVERY_DELAY: u32 = 4;
pub const RECOVERY_PER_SECOND: i32 = 5;
const RECOVERY_RADIUS: i32 = FIXED_SCALE * 2;
const SEASONED: u16 = 80;
const VETERAN: u16 = 200;
const ELITE: u16 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Regular,
    Seasoned,
    Veteran,
    Elite,
}

impl Rank {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Regular => "Regular",
            Self::Seasoned => "Seasoned",
            Self::Veteran => "Veteran",
            Self::Elite => "Elite",
        }
    }

    pub const fn next_threshold(self) -> Option<u16> {
        match self {
            Self::Regular => Some(SEASONED),
            Self::Seasoned => Some(VETERAN),
            Self::Veteran => Some(ELITE),
            Self::Elite => None,
        }
    }

    pub const fn chevrons(self) -> u8 {
        match self {
            Self::Regular => 0,
            Self::Seasoned => 1,
            Self::Veteran => 2,
            Self::Elite => 3,
        }
    }

    pub const fn attack_bonus(self) -> i32 {
        6 * self.chevrons() as i32
    }

    pub(super) const fn damage(self, base: i32) -> i32 {
        base + (base * self.attack_bonus() + 50) / 100
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Service {
    experience: u16,
    safe_after: Tick,
}

impl Service {
    pub const fn experience(self) -> u16 {
        self.experience
    }

    pub const fn rank(self) -> Rank {
        match self.experience {
            ELITE.. => Rank::Elite,
            VETERAN.. => Rank::Veteran,
            SEASONED.. => Rank::Seasoned,
            _ => Rank::Regular,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    Returning,
    Sheltering,
    Healing,
}

impl World {
    pub(super) fn record_battle(&mut self, strikes: &[Strike]) {
        for strike in strikes {
            let Subject::Unit(kind) = strike.target.kind else {
                continue;
            };
            if let Some(unit) = self.units.get_mut(&strike.target.id) {
                unit.service.safe_after =
                    Tick(self.tick.0 + u64::from(RECOVERY_DELAY * TICKS_PER_SECOND));
            }
            if kind.is_combatant()
                && let Some(unit) = self.units.get_mut(&strike.attacker.id)
                && unit.kind.is_combatant()
            {
                let earned = strike.damage.clamp(0, i32::from(ELITE)) as u16;
                unit.service.experience = unit.service.experience.saturating_add(earned).min(ELITE);
            }
        }
    }

    fn provides_care(&self, unit: &Unit, site: &Building) -> bool {
        if site.owner != unit.owner || site.hp <= 0 || !self.city_usable(site.id) {
            return false;
        }
        if unit.kind.is_vessel() {
            site.kind == BuildingKind::Harbor
        } else {
            matches!(site.kind, BuildingKind::City | BuildingKind::Fort)
        }
    }

    pub fn recovery_site(&self, unit: &Unit) -> Option<EntityId> {
        if unit.hp <= 0 || unit.hp >= self.unit_spec(unit).max_hp || unit.order == Order::Construct
        {
            return None;
        }
        self.buildings
            .values()
            .filter(|b| self.provides_care(unit, b))
            .min_by_key(|b| (unit.pos.distance_sq(b.center()), b.id))
            .map(|b| b.id)
    }

    fn sheltered(&self, unit: &Unit, center: crate::Vec2) -> bool {
        unit.pos.within(center, RECOVERY_RADIUS) && !self.embarked(unit)
    }

    pub fn recovery(&self, unit: &Unit) -> Option<Recovery> {
        let Order::Duty(Duty::Recovering(site)) = unit.order else {
            return None;
        };
        let site = self
            .buildings
            .get(&site)
            .filter(|b| self.provides_care(unit, b))?;
        Some(if !self.sheltered(unit, site.center()) {
            Recovery::Returning
        } else if self.tick < unit.service.safe_after {
            Recovery::Sheltering
        } else {
            Recovery::Healing
        })
    }

    pub(super) fn return_to_safety(&mut self, unit: &Unit, site: EntityId) {
        if unit.hp >= self.unit_spec(unit).max_hp {
            self.set_duty(unit.id, None);
            return;
        }
        let Some(center) = self
            .buildings
            .get(&site)
            .filter(|b| self.provides_care(unit, b))
            .map(Building::center)
        else {
            let next = self.recovery_site(unit).map(Duty::Recovering);
            self.set_duty(unit.id, next);
            return;
        };
        if !self.sheltered(unit, center) {
            self.approach_target(unit, center, RECOVERY_RADIUS);
        }
    }

    pub(super) fn restore_health(&mut self, id: EntityId, amount: i32) {
        let Some(actor) = self.units.get_mut(&id).filter(|u| u.hp > 0) else {
            return;
        };
        let full = actor.kind.spec_in(self.factions[&actor.owner].age).max_hp;
        actor.hp = (actor.hp + amount).min(full);
        if actor.hp == full && matches!(actor.order, Order::Duty(Duty::Recovering(_))) {
            self.set_duty(id, None);
        }
    }

    pub(super) fn treat_wounded(&mut self) {
        if !self.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            return;
        }
        let wounded: Vec<_> = self
            .units
            .values()
            .filter(|unit| self.recovery(unit) == Some(Recovery::Healing))
            .map(|unit| unit.id)
            .collect();
        for id in wounded {
            self.restore_health(id, RECOVERY_PER_SECOND);
        }
    }
}

#[cfg(test)]
mod tests;
