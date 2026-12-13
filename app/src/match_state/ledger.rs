use super::{BuildChoice, MatchState};
use rise_core::sim::{
    DistrictEffect, DistrictSite, Improvement, IncomeSource, Offer, TrainingBlock, WorkerSlots,
};
use rise_core::{Building, BuildingKind, EntityId, ResourceKind, UnitKind};
use rise_render::art::Sprite;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Directive {
    Locate(EntityId),
    Build { city: EntityId, kind: BuildingKind },
    Training(EntityId, QueueEdit),
    Assign(EntityId),
    Release(EntityId),
    Commerce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueueEdit {
    Recruit(UnitKind),
    Repeat(UnitKind),
    Finish,
    CancelLast,
}

impl Directive {
    pub(crate) const fn citizen(city: EntityId) -> Self {
        Self::Training(city, QueueEdit::Recruit(UnitKind::Citizen))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ledger {
    pub(crate) cities: Vec<CityAccount>,
    pub(crate) producers: Vec<super::queues::Producer>,
    pub(crate) sources: Vec<Contributor>,
    pub(crate) next_limit: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CityAccount {
    pub(crate) id: EntityId,
    pub(crate) icon: Sprite,
    pub(crate) name: String,
    pub(crate) growth: Option<rise_core::sim::Development>,
    pub(crate) queue: usize,
    pub(crate) train: Result<Offer, TrainingBlock>,
    pub(crate) district: Option<DistrictEffect>,
    pub(crate) extension: Option<BuildingKind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Contributor {
    pub(crate) source: IncomeSource,
    pub(crate) icon: Sprite,
    pub(crate) label: String,
    pub(crate) slots: Option<WorkerSlots>,
}

impl Ledger {
    pub(crate) fn regular_income(&self) -> i32 {
        self.sources
            .iter()
            .filter_map(|s| s.source.rate.regular())
            .sum()
    }
}

impl MatchState {
    pub(crate) fn ledger(&self, kind: ResourceKind) -> Ledger {
        let owner = self.local_faction;
        let cities = self
            .world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == BuildingKind::City)
            .filter_map(|b| self.city_account(b, kind))
            .collect();
        let sources = self
            .world
            .income_sources(owner, kind)
            .filter_map(|s| self.contributor(s))
            .collect();
        Ledger {
            cities,
            producers: Vec::new(),
            sources,
            next_limit: self.world.next_commerce_limit(owner),
        }
    }

    fn city_account(&self, city: &Building, resource: ResourceKind) -> Option<CityAccount> {
        let owner = self.local_faction;
        let capital = self.world.is_capital(city.id);
        let name = city.city_name?;
        let district = Improvement::ALL
            .into_iter()
            .filter_map(|spec| self.world.projected_district(city.id, spec.building))
            .find(|e| e.output.kind == resource);
        let extension = district
            .filter(|effect| !effect.active)
            .map(|effect| effect.improvement.building)
            .filter(|&kind| {
                self.world.district_site(owner, kind, city.tile) == DistrictSite::Available(city.id)
            });
        Some(CityAccount {
            id: city.id,
            icon: self.site_icon(city),
            name: if capital {
                format!("★ {name}")
            } else {
                name.to_string()
            },
            growth: self.world.city_development(city.id),
            queue: city.queue.len(),
            train: self.world.training_offer(owner, city.id, UnitKind::Citizen),
            district,
            extension,
        })
    }

    fn contributor(&self, source: IncomeSource) -> Option<Contributor> {
        let age = self.world.factions[&self.local_faction].age;
        let id = source.id;
        let (icon, label) = if let Some(b) = self.world.buildings.get(&id) {
            let name = b.wonder.map_or(b.kind.spec().label, |w| w.spec().label);
            (self.site_icon(b), name.to_owned())
        } else if let Some((site, _)) = self
            .world
            .known_landmarks(self.local_faction)
            .find(|(site, _)| site.id == id)
        {
            (Sprite::treasure(site.kind), site.kind.name().into())
        } else {
            let unit = self.world.units.get(&id)?;
            let mut label = unit.kind.spec_in(age).label.to_owned();
            if let Some((rare, _)) = self.world.merchant_assignment(id) {
                label = format!("{label} · {}", rare.spec().label);
            }
            (Sprite::unit(unit.kind, age), label)
        };
        Some(Contributor {
            source,
            icon,
            label,
            slots: self.world.worker_slots(id),
        })
    }

    pub(crate) fn plan_building(
        &mut self,
        city: EntityId,
        kind: BuildingKind,
    ) -> Result<(), &'static str> {
        let owner = self.local_faction;
        let f = &self.world.factions[&owner];
        if !kind.unlocked(f.age, f.tech) {
            return Err("Research the project’s requirements first.");
        }
        let center = self
            .world
            .producer(owner, city)
            .filter(|b| b.kind == BuildingKind::City)
            .ok_or("Choose a secure city.")?
            .center();
        let builder = self.idle_builder(center.to_tile());
        if builder.is_none() && kind.requires_builder() {
            return Err("Recruit a citizen or release one from a job first.");
        }
        self.select_at(builder.unwrap_or(city), center);
        self.clear_hover();
        self.start_build(BuildChoice::Building(kind));
        Ok(())
    }
}
