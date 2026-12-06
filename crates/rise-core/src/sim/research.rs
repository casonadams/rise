use serde::{Deserialize, Serialize};

use super::World;
use crate::tech::{TechLevels, TechTrack};
use crate::types::{Age, BuildingKind, FactionId, TICKS_PER_SECOND};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchProject {
    Technology(TechTrack),
    AdvanceTo(Age),
}

impl ResearchProject {
    fn duration(self, tech: TechLevels) -> u32 {
        let frames = match self {
            Self::Technology(track) => 200 + 75 * u32::from(tech.level(track)),
            Self::AdvanceTo(age) => 250 + 150 * age as u32,
        };
        // https://riseofnations.fandom.com/wiki/Frame: 15 reference frames per game second.
        (frames * TICKS_PER_SECOND * 100).div_ceil(15 * (100 + 10 * u32::from(tech.science)))
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ResearchJob {
    project: ResearchProject,
    ticks_left: Option<u32>,
}

impl World {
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
        let discount = self.rare_discount(actor, project);
        let Some(faction) = self.factions.get_mut(&actor) else {
            return;
        };
        let cost = match project {
            ResearchProject::Technology(track) => faction.tech.next_cost(track),
            ResearchProject::AdvanceTo(Age::Classical)
                if faction.tech.classical_techs_missing() != 0 =>
            {
                None
            }
            ResearchProject::AdvanceTo(_) => faction
                .age
                .advance_cost()
                .map(|cost| faction.tech.discount(cost)),
        };
        if let Some(cost) = cost
            && faction.resources.spend(
                faction
                    .nation
                    .scale_research_cost(cost)
                    .scaled_percent(100 - discount),
            )
        {
            self.research
                .entry(library.id)
                .or_default()
                .push_back(ResearchJob {
                    project,
                    ticks_left: None,
                });
        }
    }

    pub(super) fn step_research(&mut self) {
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
                .get_or_insert_with(|| job.project.duration(faction.tech));
            *remaining -= 1;
            if *remaining == 0 {
                completed.push((library.owner, job.project));
                jobs.pop_front();
            }
            !jobs.is_empty()
        });
        for (owner, project) in completed {
            self.complete_research(owner, project);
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
            ResearchProject::AdvanceTo(age) => faction.age = age,
        }
    }
}
