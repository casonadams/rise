use super::MatchState;
use rise_core::{
    EntityId, WonderKind,
    sim::{CityName, WonderBlock, WonderForecast},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wonders {
    pub(crate) entries: Vec<Entry>,
    pub(crate) completed_project: bool,
    pub(crate) races: Vec<Bid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) kind: WonderKind,
    pub(crate) builder: Option<String>,
    pub(crate) benefits: rise_core::sim::WonderBenefits,
    pub(crate) blocked: Option<WonderBlock>,
    pub(crate) forecast: Option<WonderForecast>,
    pub(crate) sponsors: Vec<CityName>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bid {
    pub(crate) kind: WonderKind,
    pub(crate) name: String,
    pub(crate) host: Option<(EntityId, CityName)>,
    pub(crate) percent: u8,
    pub(crate) seconds: u32,
}

impl MatchState {
    pub(super) fn wonders(&self) -> Wonders {
        let mut races = Vec::new();
        let w = &self.world;
        for (&id, nation) in &w.factions {
            let Some(bid) = w.wonder_project(id) else {
                continue;
            };
            let host = (self.local_faction == id)
                .then(|| {
                    w.buildings[&bid.host]
                        .city_name
                        .map(|name| (bid.host, name))
                })
                .flatten();
            races.push(Bid {
                kind: bid.kind,
                name: nation.name.clone(),
                host,
                percent: bid.percent,
                seconds: bid.forecast.seconds,
            });
        }
        races.sort_by_key(|bid| bid.seconds);
        let entries = WonderKind::ALL
            .into_iter()
            .map(|kind| self.wonder_entry(kind))
            .collect();
        Wonders {
            entries,
            races,
            completed_project: w.has_world_project(self.local_faction),
        }
    }

    fn wonder_entry(&self, kind: WonderKind) -> Entry {
        let w = &self.world;
        let owner = self.local_faction;
        let holder = w.wonder_owner(kind);
        let builder = holder.map(|id| w.factions[&id].name.clone());
        let blocked = w.wonder_access(owner, kind).err();
        let forecast = if holder.is_none_or(|id| id == owner) {
            w.wonder_forecast(owner, kind)
        } else {
            None
        };
        let mut sponsors = Vec::new();
        if forecast.is_some_and(|q| q.sponsors > 0)
            && let Some(deal) = kind.spec().patronage
        {
            sponsors.extend(
                w.sponsoring_cities(owner, deal)
                    .into_iter()
                    .filter_map(|id| w.buildings[&id].city_name),
            );
        }
        Entry {
            kind,
            builder,
            benefits: w.factions[&owner].wonder_benefits(kind),
            blocked,
            forecast,
            sponsors,
        }
    }
}

impl Wonders {
    pub(crate) fn entry(&self, kind: WonderKind) -> Option<&Entry> {
        self.entries.iter().find(|item| item.kind == kind)
    }

    pub(crate) fn builder(&self, kind: WonderKind) -> Option<&str> {
        self.entry(kind)?.builder.as_deref()
    }

    pub(crate) fn forecast(&self, kind: WonderKind) -> Option<WonderForecast> {
        self.entry(kind)?.forecast
    }

    pub(crate) fn ours(&self) -> Option<&Bid> {
        self.races.iter().find(|bid| bid.host.is_some())
    }

    pub(crate) fn card_status(&self, kind: WonderKind) -> Option<String> {
        match self.entry(kind)?.blocked? {
            WonderBlock::Taken => Some("Already built".into()),
            WonderBlock::Age => Some(kind.spec().min_age.label().into()),
            WonderBlock::InProgress => Some(self.ours().filter(|p| p.kind == kind).map_or_else(
                || "Project busy".into(),
                |p| format!("{}% · {}s", p.percent, p.seconds),
            )),
            WonderBlock::Resources | WonderBlock::Site(_) => None,
        }
    }
}
