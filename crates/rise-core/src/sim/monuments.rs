use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{CityStatus, Event, PlacementBlock, TickReport, World};
use crate::{
    BuildingKind, EntityId, FactionId, Patronage, ResourceKind, TICKS_PER_SECOND, Tick, WonderKind,
};

const WORK: u32 = 420;
const BASE_RATE: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WonderEvent {
    Started,
    Complete(EntityId),
    LostRace,
    CityLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WonderBlock {
    Taken,
    InProgress,
    Age,
    Resources,
    Site(PlacementBlock),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WonderForecast {
    pub sponsors: u32,
    pub resource: ResourceKind,
    pub income: i32,
    pub seconds: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WonderProject {
    pub kind: WonderKind,
    pub host: EntityId,
    pub tile: (i32, i32),
    pub percent: u8,
    pub forecast: WonderForecast,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Commission {
    kind: WonderKind,
    host: EntityId,
    pub(super) tile: (i32, i32),
    started: Tick,
    work: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WonderBenefits {
    pub population: u16,
    pub claim_radius: i32,
    pub wealth: i32,
}

impl super::Faction {
    pub fn wonder_benefits(&self, kind: WonderKind) -> WonderBenefits {
        let spec = kind.spec();
        WonderBenefits {
            population: BuildingKind::Wonder.spec().pop_cap + spec.pop_cap_bonus,
            claim_radius: if self.defeated {
                0
            } else {
                self.claim_radius(BuildingKind::Wonder) + spec.border_bonus
            },
            wealth: self
                .nation
                .yield_rate(ResourceKind::Wealth, spec.passive_wealth),
        }
    }
}

impl World {
    fn holds_city(&self, owner: FactionId, id: EntityId) -> bool {
        self.buildings
            .get(&id)
            .is_some_and(|b| b.hp > 0 && b.owner == owner)
            && self.city_status(id) == Some(CityStatus::Secure)
    }

    pub fn sponsoring_cities(&self, owner: FactionId, deal: Patronage) -> BTreeSet<EntityId> {
        self.buildings
            .values()
            .filter(|b| b.owner == owner && b.hp > 0 && b.kind == deal.building)
            .filter_map(|b| b.district_center())
            .filter(|&city| self.holds_city(owner, city))
            .collect()
    }

    pub fn wonder_forecast(&self, owner: FactionId, kind: WonderKind) -> Option<WonderForecast> {
        let deal = kind.spec().patronage?;
        let sponsors = self.sponsoring_cities(owner, deal).len() as u32;
        let work = self
            .commissions
            .get(&owner)
            .filter(|job| job.kind == kind)
            .map_or(0, |job| job.work);
        Some(WonderForecast {
            sponsors,
            resource: deal.resource,
            income: deal.bonus * sponsors as i32,
            seconds: WORK.saturating_sub(work).div_ceil(BASE_RATE + sponsors),
        })
    }

    pub fn wonder_project(&self, owner: FactionId) -> Option<WonderProject> {
        let job = self.commissions.get(&owner)?;
        Some(WonderProject {
            kind: job.kind,
            host: job.host,
            tile: job.tile,
            percent: (job.work * 100 / WORK) as u8,
            forecast: self.wonder_forecast(owner, job.kind)?,
        })
    }

    pub fn has_world_project(&self, owner: FactionId) -> bool {
        self.buildings.values().any(|b| {
            b.owner == owner && b.hp > 0 && b.wonder.is_some_and(|w| w.spec().patronage.is_some())
        })
    }

    pub fn wonder_owner(&self, kind: WonderKind) -> Option<FactionId> {
        self.buildings
            .values()
            .find(|b| b.wonder == Some(kind))
            .map(|b| b.owner)
    }

    pub fn wonder_access(&self, owner: FactionId, kind: WonderKind) -> Result<(), WonderBlock> {
        let spec = kind.spec();
        let Some(f) = self
            .factions
            .get(&owner)
            .filter(|f| !f.defeated && f.age >= spec.min_age)
        else {
            return Err(WonderBlock::Age);
        };
        if self.wonder_owner(kind).is_some() {
            return Err(WonderBlock::Taken);
        }
        if spec.patronage.is_some() && self.commissions.contains_key(&owner) {
            return Err(WonderBlock::InProgress);
        }
        if !f.resources.can_afford(spec.cost) {
            return Err(WonderBlock::Resources);
        }
        Ok(())
    }

    pub fn check_wonder(
        &self,
        owner: FactionId,
        kind: WonderKind,
        tile: (i32, i32),
    ) -> Result<Option<EntityId>, WonderBlock> {
        self.wonder_access(owner, kind)?;
        self.check_site(owner, BuildingKind::Wonder, tile)
            .map_err(WonderBlock::Site)?;
        if kind.spec().patronage.is_none() {
            return Ok(None);
        }
        self.nearby_city(owner, tile)
            .filter(|&id| self.holds_city(owner, id))
            .map(Some)
            .ok_or(WonderBlock::Site(PlacementBlock::OutsideDistrict))
    }

    pub fn can_build_wonder(&self, owner: FactionId, kind: WonderKind, tile: (i32, i32)) -> bool {
        self.check_wonder(owner, kind, tile).is_ok()
    }

    pub(super) fn try_build_wonder(
        &mut self,
        owner: FactionId,
        kind: WonderKind,
        tile: (i32, i32),
        report: &mut TickReport,
    ) {
        let Ok(host) = self.check_wonder(owner, kind, tile) else {
            return;
        };
        let Some(f) = self.factions.get_mut(&owner) else {
            return;
        };
        if !f.resources.spend(kind.spec().cost) {
            return;
        }
        if let Some(host) = host {
            self.commissions.insert(
                owner,
                Commission {
                    kind,
                    host,
                    tile,
                    started: self.tick,
                    work: 0,
                },
            );
            report
                .events
                .push((owner, Event::Wonder(kind, WonderEvent::Started)));
        } else {
            self.finish_wonder(owner, kind, tile, None, report);
        }
    }

    fn finish_wonder(
        &mut self,
        owner: FactionId,
        kind: WonderKind,
        tile: (i32, i32),
        host: Option<EntityId>,
        report: &mut TickReport,
    ) {
        let id = self.spawn_building(owner, BuildingKind::Wonder, tile);
        if let Some(b) = self.buildings.get_mut(&id) {
            b.wonder = Some(kind);
            b.economic_city = host.or(b.economic_city);
        }
        report
            .events
            .push((owner, Event::Wonder(kind, WonderEvent::Complete(id))));
        self.recompute_borders();
        self.recompute_vision();
    }

    pub(super) fn step_wonders(&mut self, report: &mut TickReport) {
        if self.commissions.is_empty() {
            return;
        }
        let mut jobs = std::mem::take(&mut self.commissions);
        let mut ready = Vec::new();
        jobs.retain(|&owner, job| {
            if !self.holds_city(owner, job.host) {
                self.refund_wonder(owner, job.kind, WonderEvent::CityLost, report);
                return false;
            }
            let elapsed = self.tick.0 - job.started.0;
            if elapsed > 0 && elapsed.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
                let patrons = job
                    .kind
                    .spec()
                    .patronage
                    .map_or(0, |deal| self.sponsoring_cities(owner, deal).len() as u32);
                job.work += BASE_RATE + patrons;
                if job.work >= WORK {
                    ready.push((job.started, owner));
                }
            }
            true
        });
        self.commissions = jobs;
        ready.sort_unstable();
        for (_, owner) in ready {
            if let Some(job) = self.commissions.remove(&owner) {
                self.finish_wonder(owner, job.kind, job.tile, Some(job.host), report);
                self.refund_rivals(job.kind, report);
            }
        }
    }

    fn refund_rivals(&mut self, kind: WonderKind, report: &mut TickReport) {
        let mut jobs = std::mem::take(&mut self.commissions);
        jobs.retain(|&rival, job| {
            if job.kind != kind {
                return true;
            }
            self.refund_wonder(rival, kind, WonderEvent::LostRace, report);
            false
        });
        self.commissions = jobs;
    }

    fn refund_wonder(
        &mut self,
        owner: FactionId,
        kind: WonderKind,
        reason: WonderEvent,
        report: &mut TickReport,
    ) {
        if let Some(f) = self.factions.get_mut(&owner) {
            f.resources.refund(kind.spec().cost);
            report.events.push((owner, Event::Wonder(kind, reason)));
        }
    }
}

#[cfg(test)]
mod tests;
