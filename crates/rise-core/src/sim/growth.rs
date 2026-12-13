use super::{CityStatus, World};
use crate::{BuildingKind, EntityId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CityTier {
    Town,
    City,
    Metropolis,
}

impl CityTier {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Town => "Town",
            Self::City => "City",
            Self::Metropolis => "Metropolis",
        }
    }

    pub const fn building_types(self) -> usize {
        match self {
            Self::Town => 0,
            Self::City => 5,
            Self::Metropolis => 8,
        }
    }

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Town => Some(Self::City),
            Self::City => Some(Self::Metropolis),
            Self::Metropolis => None,
        }
    }

    pub const fn population_bonus(self) -> u16 {
        4 * self as u16
    }

    pub const fn border_bonus(self) -> i32 {
        self as i32
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Development {
    sites: [Option<EntityId>; BuildingKind::ALL.len()],
}

impl Development {
    pub fn site(&self, kind: BuildingKind) -> Option<EntityId> {
        self.sites[kind as usize]
    }

    pub fn includes(&self, kind: BuildingKind) -> bool {
        self.site(kind).is_some()
    }

    pub fn variety(&self) -> usize {
        self.sites.iter().flatten().count()
    }

    pub fn tier(&self) -> CityTier {
        let n = self.variety();
        let mut tier = CityTier::Town;
        while let Some(next) = tier.next() {
            if n < next.building_types() {
                break;
            }
            tier = next;
        }
        tier
    }

    pub fn advances_with(&self, kind: BuildingKind) -> Option<CityTier> {
        if self.includes(kind) || kind == BuildingKind::City {
            return None;
        }
        self.tier()
            .next()
            .filter(|next| self.variety() + 1 == next.building_types())
    }
}

impl World {
    pub fn city_development(&self, city: EntityId) -> Option<Development> {
        if self.city_status(city) != Some(CityStatus::Secure) {
            return None;
        }
        let center = self.buildings.get(&city)?;
        if center.hp <= 0 {
            return None;
        }
        let local = self
            .buildings
            .values()
            .filter(|b| b.economic_city == Some(city) && b.hp > 0 && b.owner == center.owner);
        let mut development = Development::default();
        for b in local {
            development.sites[b.kind as usize].get_or_insert(b.id);
        }
        Some(development)
    }
}

#[cfg(test)]
mod tests;
