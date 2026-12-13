mod placement;
#[cfg(test)]
mod tests;

use super::{
    ECONOMY_INTERVAL, Event, IncomeSource, SupplyRate, TickReport, World, credit_income,
    rate_amount,
};
use crate::{Age, EntityId, FIXED_SCALE, FactionId, Map, ResourceKind, UnitKind, Vec2, Visibility};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandmarkKind {
    Orchard,
    Lodge,
    Exchange,
    Court,
}

impl LandmarkKind {
    pub const ALL: [Self; 4] = [Self::Orchard, Self::Lodge, Self::Exchange, Self::Court];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Orchard => "Sun Orchard",
            Self::Lodge => "Cedar Lodge",
            Self::Exchange => "Amber Exchange",
            Self::Court => "Star Court",
        }
    }

    pub const fn resource(self) -> ResourceKind {
        match self {
            Self::Orchard => ResourceKind::Food,
            Self::Lodge => ResourceKind::Timber,
            Self::Exchange => ResourceKind::Wealth,
            Self::Court => ResourceKind::Knowledge,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landmark {
    pub id: EntityId,
    pub kind: LandmarkKind,
    pub pos: Vec2,
}

impl Landmark {
    pub const SURVEY_TICKS: u32 = 6 * crate::TICKS_PER_SECOND;
    pub const CACHE: i32 = 24;
    pub const RATE: i32 = 12;
    pub const REACH: i32 = FIXED_SCALE * 5 / 4;

    fn owner(self, map: &Map) -> Option<FactionId> {
        let (x, y) = self.pos.to_tile();
        map.owner_at(x, y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandmarkStatus {
    Lost,
    Surveyed,
    Restored { owner: FactionId, age: Age },
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Heritage {
    places: Vec<Landmark>,
    surveyed: BTreeSet<EntityId>,
    surveys: BTreeMap<(EntityId, FactionId), u32>,
}

impl Heritage {
    fn beneficiary(&self, map: &Map, site: Landmark) -> Option<FactionId> {
        if self.surveyed.contains(&site.id) {
            site.owner(map)
        } else {
            None
        }
    }
}

impl World {
    fn landmark_status(&self, site: Landmark) -> LandmarkStatus {
        if !self.heritage.surveyed.contains(&site.id) {
            return LandmarkStatus::Lost;
        }
        let Some(owner) = site.owner(&self.map) else {
            return LandmarkStatus::Surveyed;
        };
        LandmarkStatus::Restored {
            owner,
            age: self.factions[&owner].age,
        }
    }

    pub(super) fn chart_landmarks(&mut self) {
        for &site in &self.heritage.places {
            let state = self.landmark_status(site);
            let (x, y) = site.pos.to_tile();
            for grid in self.vision.values_mut() {
                if grid.at(x, y) == Visibility::Visible {
                    grid.landmarks.insert(site.id, state);
                }
            }
        }
    }

    pub fn known_landmarks(
        &self,
        viewer: FactionId,
    ) -> impl Iterator<Item = (Landmark, LandmarkStatus)> + '_ {
        self.heritage.places.iter().filter_map(move |&site| {
            let grid = self.vision.get(&viewer)?;
            let (x, y) = site.pos.to_tile();
            let state = match grid.at(x, y) {
                Visibility::Unexplored => return None,
                Visibility::Explored if site.owner(&self.map) != Some(viewer) => {
                    *grid.landmarks.get(&site.id)?
                }
                Visibility::Explored | Visibility::Visible => self.landmark_status(site),
            };
            Some((site, state))
        })
    }

    pub(super) fn next_landmark(&self, owner: FactionId, pos: Vec2) -> Option<Vec2> {
        self.known_landmarks(owner)
            .filter(|(_, status)| *status == LandmarkStatus::Lost)
            .map(|(place, _)| place.pos)
            .min_by_key(|&point| pos.distance_sq(point))
    }

    pub(super) fn landmark_occupies(&self, tile: (i32, i32)) -> bool {
        self.heritage
            .places
            .iter()
            .any(|site| site.pos.to_tile() == tile)
    }

    pub(super) fn landmark_sources(
        &self,
        owner: FactionId,
        kind: ResourceKind,
    ) -> impl Iterator<Item = IncomeSource> + '_ {
        self.heritage
            .places
            .iter()
            .filter(move |site| {
                site.kind.resource() == kind
                    && self.heritage.beneficiary(&self.map, **site) == Some(owner)
            })
            .map(|site| IncomeSource {
                id: site.id,
                district: None,
                rate: SupplyRate::Regular(Landmark::RATE),
            })
    }

    pub(super) fn step_landmarks(&mut self, report: &mut TickReport) {
        if self.heritage.surveyed.len() < self.heritage.places.len() {
            self.survey_landmarks(report);
        }
        if !self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            return;
        }
        let amount = rate_amount(Landmark::RATE, self.tick);
        for &site in &self.heritage.places {
            let Some(owner) = self.heritage.beneficiary(&self.map, site) else {
                continue;
            };
            if let Some(faction) = self.factions.get_mut(&owner).filter(|f| !f.defeated) {
                credit_income(
                    faction,
                    &mut self.income,
                    site.kind.resource(),
                    amount,
                    self.tick,
                );
            }
        }
    }

    fn discoveries(&self) -> BTreeMap<usize, BTreeSet<FactionId>> {
        let mut visits = BTreeMap::<_, BTreeSet<_>>::new();
        for scout in self
            .units
            .values()
            .filter(|u| u.kind == UnitKind::Scout && u.hp > 0)
        {
            if self.embarked(scout) || !self.can_act(scout.owner) {
                continue;
            }
            for (index, site) in self.heritage.places.iter().enumerate() {
                if scout.pos.within(site.pos, Landmark::REACH)
                    && !self.heritage.surveyed.contains(&site.id)
                {
                    visits.entry(index).or_default().insert(scout.owner);
                }
            }
        }
        visits
    }

    pub fn surveying(&self, scout: &super::Unit) -> Option<Landmark> {
        if scout.kind != UnitKind::Scout || self.embarked(scout) {
            return None;
        }
        self.heritage.places.iter().copied().find(|site| {
            scout.pos.within(site.pos, Landmark::REACH)
                && self.survey_remaining(scout.owner, site.id).is_some()
        })
    }

    pub fn survey_remaining(&self, owner: FactionId, site: EntityId) -> Option<u32> {
        self.heritage.surveys.get(&(site, owner)).copied()
    }

    fn survey_landmarks(&mut self, report: &mut TickReport) {
        let previous = std::mem::take(&mut self.heritage.surveys);
        for (index, nations) in self.discoveries() {
            let site = self.heritage.places[index];
            let mut visitors = Vec::new();
            for owner in nations {
                let key = (site.id, owner);
                let remaining = previous
                    .get(&key)
                    .copied()
                    .unwrap_or(Landmark::SURVEY_TICKS)
                    .saturating_sub(1);
                if remaining == 0 {
                    visitors.push(owner);
                } else {
                    self.heritage.surveys.insert(key, remaining);
                }
            }
            if visitors.is_empty() {
                continue;
            }
            self.heritage.surveys.retain(|&(id, _), _| id != site.id);
            self.heritage.surveyed.insert(site.id);
            let reward = Landmark::CACHE / visitors.len() as i32;
            for owner in visitors {
                if let Some(side) = self.factions.get_mut(&owner) {
                    side.resources.add_kind(site.kind.resource(), reward);
                    report
                        .events
                        .push((owner, Event::Surveyed { site, reward }));
                }
            }
        }
    }
}
