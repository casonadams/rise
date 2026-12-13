use serde::{Deserialize, Serialize};

use crate::{EntityId, ResearchProject, ResourceKind, TechTrack, Vec2};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RareKind {
    Papyrus,
    Silk,
    Dye,
    Furs,
    Silver,
}

#[derive(Clone, Copy, Debug)]
pub struct RareSpec {
    pub label: &'static str,
    pub income: [ResourceKind; 2],
    pub discount: RareDiscount,
}

#[derive(Clone, Copy, Debug)]
pub enum RareDiscount {
    Research(TechTrack),
    AgeAdvance,
}

impl RareDiscount {
    pub(crate) fn percent_for(self, project: ResearchProject) -> i32 {
        match (self, project) {
            (Self::Research(track), ResearchProject::Technology(target)) if track == target => 25,
            (Self::AgeAdvance, ResearchProject::AdvanceTo(_)) => 15,
            _ => 0,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Research(TechTrack::Science) => "Science research -25%",
            Self::Research(TechTrack::Commerce) => "Commerce research -25%",
            Self::Research(TechTrack::Civic) => "Civic research -25%",
            Self::Research(TechTrack::Military) => "Military research -25%",
            Self::AgeAdvance => "Age advancement -15%",
        }
    }
}

impl RareKind {
    pub const RATE: i32 = 10;

    pub fn production(
        self,
        age: crate::Age,
        nation: crate::Nation,
    ) -> impl Iterator<Item = ResourceKind> {
        self.spec()
            .income
            .into_iter()
            .filter(move |kind| match kind {
                ResourceKind::Metal => age >= crate::Age::Classical,
                ResourceKind::Knowledge => {
                    age >= crate::Age::Classical || nation == crate::Nation::Greece
                }
                ResourceKind::Food
                | ResourceKind::Timber
                | ResourceKind::Wealth
                | ResourceKind::Oil => true,
            })
    }

    pub(crate) const ALL: [Self; 5] = [
        Self::Papyrus,
        Self::Silk,
        Self::Dye,
        Self::Furs,
        Self::Silver,
    ];

    pub const fn spec(self) -> RareSpec {
        const SPECS: [RareSpec; 5] = [
            RareSpec {
                label: "Papyrus",
                income: [ResourceKind::Timber, ResourceKind::Knowledge],
                discount: RareDiscount::Research(TechTrack::Science),
            },
            RareSpec {
                label: "Silk",
                income: [ResourceKind::Timber, ResourceKind::Wealth],
                discount: RareDiscount::Research(TechTrack::Commerce),
            },
            RareSpec {
                label: "Dye",
                income: [ResourceKind::Wealth, ResourceKind::Knowledge],
                discount: RareDiscount::Research(TechTrack::Civic),
            },
            RareSpec {
                label: "Furs",
                income: [ResourceKind::Food, ResourceKind::Metal],
                discount: RareDiscount::Research(TechTrack::Military),
            },
            RareSpec {
                label: "Silver",
                income: [ResourceKind::Wealth, ResourceKind::Metal],
                discount: RareDiscount::AgeAdvance,
            },
        ];
        SPECS[self as usize]
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RareSite {
    pub id: EntityId,
    pub kind: RareKind,
    pub pos: Vec2,
}
