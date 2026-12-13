use super::{Planner, Purchase};
use crate::{
    Age, BuildingKind, Command, Nation, ResourceKind, WONDER_VICTORY_POINTS, WonderKind,
    sim::{VictoryRule, WonderBlock},
};

impl Planner<'_> {
    pub(in crate::ai) fn monument(&self) -> Option<Purchase> {
        let owner = self.faction.id;
        let active = self.world.wonder_project(owner);
        let score = self.world.wonder_points(owner) + active.map_or(0, |p| p.kind.spec().points);
        let objective = self.world.settings().victory == VictoryRule::Standard;
        if objective
            && score >= WONDER_VICTORY_POINTS
            && (active.is_some() || self.world.has_world_project(owner))
        {
            return None;
        }
        if let Some(investment) = self.patronage() {
            return Some(investment);
        }
        let wonder = WonderKind::ALL.into_iter().find(|w| {
            let spec = w.spec();
            spec.patronage.is_none()
                && spec.min_age <= self.faction.age
                && self.world.wonder_owner(*w).is_none()
        })?;
        self.fund(wonder)
    }

    pub(in crate::ai) fn patronage(&self) -> Option<Purchase> {
        let owner = self.faction.id;
        if self.faction.age < Age::Medieval
            || self.world.wonder_project(owner).is_some()
            || self.world.has_world_project(owner)
        {
            return None;
        }
        let rivals = self
            .world
            .factions
            .keys()
            .filter_map(|&id| self.world.wonder_project(id))
            .collect::<Vec<_>>();
        let (_, _, _, candidate) = WonderKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let deficit = self.investment_gap(kind)?;
                let forecast = self.world.wonder_forecast(owner, kind)?;
                let behind = rivals
                    .iter()
                    .any(|p| p.kind == kind && p.forecast.seconds <= forecast.seconds);
                (!behind).then_some((
                    deficit,
                    forecast.seconds,
                    std::cmp::Reverse(kind.spec().points),
                    kind,
                ))
            })
            .min()?;
        self.fund(candidate)
    }

    fn investment_gap(&self, kind: WonderKind) -> Option<i32> {
        let f = self.faction;
        let cost = kind.spec().cost;
        match self.world.wonder_access(f.id, kind) {
            Ok(()) => Some(0),
            Err(WonderBlock::Resources)
                if f.nation == Nation::Egypt
                    && self.world.settings().victory == VictoryRule::Standard
                    && cost.oil <= f.resources.oil =>
            {
                Some(
                    ResourceKind::ALL
                        .into_iter()
                        .map(|r| (cost.amount(r) - f.resources.amount(r)).max(0))
                        .sum(),
                )
            }
            Err(
                WonderBlock::Age
                | WonderBlock::Resources
                | WonderBlock::Taken
                | WonderBlock::InProgress
                | WonderBlock::Site(_),
            ) => None,
        }
    }

    fn fund(&self, kind: WonderKind) -> Option<Purchase> {
        let Command::Build { tile, .. } = self.build(BuildingKind::Wonder)?.order else {
            return None;
        };
        let spec = kind.spec();
        if spec.patronage.is_some()
            && self
                .world
                .economic_city_for(self.faction.id, BuildingKind::Wonder, tile)
                .is_none()
        {
            return None;
        }
        Some(Purchase {
            order: Command::BuildWonder { kind, tile },
            cost: spec.cost,
        })
    }
}
