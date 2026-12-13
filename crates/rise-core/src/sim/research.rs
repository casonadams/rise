use serde::{Deserialize, Serialize};

use super::World;
use crate::tech::TechTrack;
use crate::types::{
    Age, BuildingKind, EntityId, FactionId, ResearchOrder, Resources, TICKS_PER_SECOND,
};

pub use crate::types::ResearchProject;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllegianceStatus {
    Available,
    Researching(u32),
    Complete,
}

impl ResearchProject {
    fn duration(self, faction: &super::Faction) -> u32 {
        let tech = faction.tech;
        let frames = match self {
            Self::Technology(track) => 200 + 75 * u32::from(tech.level(track)),
            Self::AdvanceTo(age) => 250 + 150 * age as u32,
            Self::Allegiance => 300,
        };
        // https://riseofnations.fandom.com/wiki/Frame: 15 reference frames per game second.
        let pct = if faction.council.has(super::Law::ScholarsCourt) {
            100 - super::Law::STUDY_REDUCTION
        } else {
            100
        };
        (frames * TICKS_PER_SECOND * pct).div_ceil(15 * tech.research_rate())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ResearchJob {
    project: ResearchProject,
    price: Resources,
    ticks_left: Option<u32>,
}

impl World {
    pub fn allegiance(&self, owner: FactionId) -> AllegianceStatus {
        if self.allegiance_complete.contains(&owner) {
            return AllegianceStatus::Complete;
        }
        self.research_jobs(owner)
            .find_map(|(project, ticks)| {
                (project == ResearchProject::Allegiance).then(|| {
                    AllegianceStatus::Researching(
                        ticks.unwrap_or_else(|| project.duration(&self.factions[&owner])),
                    )
                })
            })
            .unwrap_or(AllegianceStatus::Available)
    }

    pub fn allegiance_cost(&self, owner: FactionId) -> Resources {
        self.research_offer(owner, ResearchProject::Allegiance)
            .map_or_else(Resources::default, |q| q.cost)
    }

    pub(super) fn apply_research_order(&mut self, actor: FactionId, order: ResearchOrder) {
        match order {
            ResearchOrder::Library(track) => {
                self.queue_research(actor, ResearchProject::Technology(track))
            }
            ResearchOrder::Allegiance { tower } => self.queue_allegiance(actor, tower),
        }
    }

    fn queue_allegiance(&mut self, actor: FactionId, tower: EntityId) {
        if self.allegiance(actor) != AllegianceStatus::Available
            || !self.buildings.get(&tower).is_some_and(|building| {
                building.owner == actor
                    && building.kind == BuildingKind::Watchtower
                    && building.hp > 0
            })
        {
            return;
        }
        let cost = self.allegiance_cost(actor);
        if self
            .factions
            .get_mut(&actor)
            .is_some_and(|faction| faction.resources.spend(cost))
        {
            self.research
                .entry(tower)
                .or_default()
                .push_back(ResearchJob {
                    project: ResearchProject::Allegiance,
                    price: cost,
                    ticks_left: None,
                });
        }
    }

    pub fn current_research(&self, building: EntityId) -> Option<(ResearchProject, u32)> {
        let head = self.research.get(&building)?.front()?;
        Some((head.project, head.ticks_left?))
    }

    pub fn research_jobs(
        &self,
        owner: FactionId,
    ) -> impl Iterator<Item = (ResearchProject, Option<u32>)> + '_ {
        self.research
            .iter()
            .filter(move |(id, _)| self.buildings.get(id).is_some_and(|b| b.owner == owner))
            .flat_map(|(_, jobs)| jobs.iter().map(|job| (job.project, job.ticks_left)))
    }

    pub(super) fn try_advance_age(&mut self, actor: FactionId) {
        if let Some(next) = self.factions[&actor].age.next() {
            self.queue_research(actor, ResearchProject::AdvanceTo(next));
        }
    }

    pub(super) fn queue_research(&mut self, actor: FactionId, project: ResearchProject) {
        if self
            .research_jobs(actor)
            .any(|(queued, _)| queued == project)
        {
            return;
        }
        if project == ResearchProject::AdvanceTo(Age::Classical)
            && self.factions[&actor].tech.classical_techs_missing() != 0
        {
            return;
        }
        let Some(library) = self
            .buildings
            .values()
            .filter(|building| building.owner == actor && building.kind == BuildingKind::Library)
            .min_by_key(|building| {
                self.research
                    .get(&building.id)
                    .map_or(0, std::collections::VecDeque::len)
            })
        else {
            return;
        };
        let Some(quote) = self.research_offer(actor, project) else {
            return;
        };
        if self
            .factions
            .get_mut(&actor)
            .is_some_and(|f| f.resources.spend(quote.cost))
        {
            self.research
                .entry(library.id)
                .or_default()
                .push_back(ResearchJob {
                    project,
                    price: quote.cost,
                    ticks_left: None,
                });
        }
    }

    pub fn research_offer(
        &self,
        actor: FactionId,
        project: ResearchProject,
    ) -> Option<super::Offer> {
        let faction = self.factions.get(&actor)?;
        let base = match project {
            ResearchProject::Technology(track) => faction.tech.next_cost(track)?,
            ResearchProject::AdvanceTo(next) => {
                if faction.age.next() != Some(next) {
                    return None;
                }
                faction.tech.discount(faction.age.advance_cost()?)
            }
            ResearchProject::Allegiance => {
                faction.tech.discount(Resources::new(0, 0, 60, 60, 0, 0))
            }
        };
        let cost = faction
            .nation
            .scale_research_cost(base)
            .scaled_percent(100 - self.rare_discount(actor, project));
        let cost = if faction.council.has(super::Law::PublicSchools) {
            cost.scaled_percent(100 - super::Law::STUDY_DISCOUNT)
        } else {
            cost
        };
        Some(super::Offer {
            cost,
            ticks: project.duration(faction),
        })
    }

    pub(super) fn cancel_research(&mut self, owner: FactionId, project: ResearchProject) {
        for (site, jobs) in &mut self.research {
            if self.buildings.get(site).is_none_or(|b| b.owner != owner) {
                continue;
            }
            if let Some(index) = jobs.iter().position(|job| job.project == project)
                && let Some(job) = jobs.remove(index)
                && let Some(f) = self.factions.get_mut(&owner)
            {
                f.resources.refund(job.price);
                break;
            }
        }
    }

    pub(super) fn step_research(&mut self, report: &mut super::TickReport) {
        let mut completed = Vec::new();
        self.research.retain(|id, jobs| {
            let Some(library) = self.buildings.get(id) else {
                return false;
            };
            let faction = &self.factions[&library.owner];
            let Some(job) = jobs.front_mut().filter(|_| !faction.defeated) else {
                return false;
            };
            let remaining = job
                .ticks_left
                .get_or_insert_with(|| job.project.duration(faction));
            *remaining -= 1;
            if *remaining == 0 {
                completed.push((library.owner, job.project));
                jobs.pop_front();
            }
            !jobs.is_empty()
        });
        for (owner, project) in completed {
            self.complete_research(owner, project);
            report
                .events
                .push((owner, super::Event::Discovered(project)));
        }
    }

    fn complete_research(&mut self, owner: FactionId, project: ResearchProject) {
        let Some(faction) = self.factions.get_mut(&owner) else {
            return;
        };
        match project {
            ResearchProject::Technology(track) => {
                faction.tech.increment(track);
                match track {
                    TechTrack::Civic => self.recompute_borders(),
                    TechTrack::Science => self.recompute_vision(),
                    TechTrack::Military | TechTrack::Commerce => {}
                }
            }
            ResearchProject::AdvanceTo(age) => {
                let previous = std::mem::replace(&mut faction.age, age);
                self.upgrade_force(owner, previous, age);
            }
            ResearchProject::Allegiance => {
                self.allegiance_complete.insert(owner);
            }
        }
    }
}
