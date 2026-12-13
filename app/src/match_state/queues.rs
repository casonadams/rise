use super::{MatchState, wonders::Wonders};
use rise_core::{
    Building, BuildingKind, EntityId, Faction, ResearchProject, TICKS_PER_SECOND, UnitKind,
    WonderKind,
    sim::{Law, Offer, TrainingBlock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    Study(ResearchProject),
    Training(EntityId, UnitKind),
    Building(EntityId, BuildingKind),
    Vote(Law),
    Wonder(WonderKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Timing {
    Active(u32),
    Traveling(u32),
    Building { crew: usize, seconds: u32 },
    Queued,
    Waiting,
}

impl Timing {
    fn active(ticks: u32) -> Self {
        Self::Active(ticks.div_ceil(TICKS_PER_SECOND))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Job {
    pub(crate) task: Task,
    pub(crate) time: Timing,
}

impl Job {
    fn training(site: &Building) -> Option<Self> {
        let (kind, time) = if let Some(head) = site.queue.front() {
            (head.kind, Timing::active(head.ticks_left.into()))
        } else {
            (site.repeating()?, Timing::Waiting)
        };
        Some(Self {
            task: Task::Training(site.id, kind),
            time,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Producer {
    pub(crate) id: EntityId,
    pub(crate) kind: BuildingKind,
    pub(crate) icon: rise_render::art::Sprite,
    pub(crate) location: String,
    pub(crate) orders: Vec<UnitKind>,
    pub(crate) repeating: Option<UnitKind>,
    pub(crate) offers: Vec<(UnitKind, Result<Offer, TrainingBlock>)>,
}

impl MatchState {
    fn producers(&self) -> impl Iterator<Item = &Building> {
        self.world
            .buildings
            .values()
            .filter(|b| b.owner == self.local_faction && b.kind.trains_units())
            .filter_map(|b| self.world.producer(self.local_faction, b.id))
    }

    pub(super) fn jobs(
        &self,
        faction: &Faction,
        research: &[(ResearchProject, Option<u32>)],
        wonders: &Wonders,
    ) -> Vec<Job> {
        let mut jobs = Vec::new();
        for &(project, time) in research {
            jobs.push(Job {
                task: Task::Study(project),
                time: time.map_or(Timing::Queued, Timing::active),
            });
        }
        if let Some(bill) = faction.council.pending() {
            jobs.push(Job {
                task: Task::Vote(bill.law),
                time: Timing::active(bill.remaining),
            });
        }
        if let Some(bid) = wonders.ours() {
            jobs.push(Job {
                task: Task::Wonder(bid.kind),
                time: Timing::Active(bid.seconds),
            });
        }
        for site in self.world.building_work(self.local_faction) {
            let seconds = site.ticks_left.div_ceil(TICKS_PER_SECOND);
            let time = if site.on_site == 0 {
                Timing::Traveling(seconds)
            } else {
                Timing::Building {
                    crew: site.on_site,
                    seconds,
                }
            };
            jobs.push(Job {
                task: Task::Building(site.builder, site.kind),
                time,
            });
        }
        jobs.extend(self.producers().filter_map(Job::training));
        jobs
    }

    pub(super) fn training_options(
        &self,
        b: &Building,
    ) -> Vec<(UnitKind, Result<Offer, TrainingBlock>)> {
        UnitKind::ALL
            .into_iter()
            .filter(|&kind| b.kind.can_train(kind))
            .map(|kind| {
                (
                    kind,
                    self.world.training_offer(self.local_faction, b.id, kind),
                )
            })
            .collect()
    }

    pub(crate) fn training_sites(&self) -> Vec<Producer> {
        let mut sites = self
            .producers()
            .map(|b| {
                let point = format!("{},{}", b.tile.0, b.tile.1);
                let city = b
                    .district_center()
                    .and_then(|id| self.world.buildings.get(&id))
                    .filter(|center| center.owner == self.local_faction)
                    .and_then(|center| center.city_name);
                let location =
                    city.map_or_else(|| point.clone(), |town| format!("{town}  ·  {point}"));
                let offers = self.training_options(b);
                Producer {
                    id: b.id,
                    kind: b.kind,
                    icon: self.site_icon(b),
                    location,
                    orders: b.queue.iter().map(|u| u.kind).collect(),
                    repeating: b.repeating(),
                    offers,
                }
            })
            .collect::<Vec<_>>();
        sites.sort_by_key(|s| (s.kind as u8, s.id));
        sites
    }
}
