use serde::{Deserialize, Serialize};

use crate::types::{ResourceKind, Resources};

#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub enum Nation {
    #[default]
    Rome,
    Egypt,
    Greece,
    China,
    Persia,
    Japan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NationSpec {
    pub name: &'static str,
    pub(crate) towns: &'static [&'static str],
    pub power_name: &'static str,
    pub summary: &'static str,
    pub attack_pct: i32,
    pub speed_pct: i32,
    pub train_time_pct: i32,
    pub research_cost_pct: i32,
    pub border_bonus: i32,
    pub extra_citizens: u8,
    pub boosted_resource: Option<(ResourceKind, i32)>,
}

const NATION_SPECS: [NationSpec; 6] = [
    NationSpec {
        name: "Romans",
        towns: &[
            "Roma",
            "Capua",
            "Ostia",
            "Verona",
            "Ravenna",
            "Ariminum",
            "Pisa",
            "Syracuse",
            "Tarraco",
            "Aquileia",
            "Mediolanum",
            "Pompeii",
        ],
        power_name: "Power of Caesar",
        summary: "+15% combat attack, +1 border radius",
        attack_pct: 115,
        speed_pct: 100,
        train_time_pct: 100,
        research_cost_pct: 100,
        border_bonus: 1,
        extra_citizens: 0,
        boosted_resource: None,
    },
    NationSpec {
        name: "Egyptians",
        towns: &[
            "Memphis",
            "Thebes",
            "Alexandria",
            "Giza",
            "Amarna",
            "Rosetta",
            "Edfu",
            "Sais",
            "Heliopolis",
            "Abydos",
            "Tanis",
            "Aswan",
        ],
        power_name: "Power of the Nile",
        summary: "+30% Food yield, +1 border radius",
        attack_pct: 100,
        speed_pct: 100,
        train_time_pct: 100,
        research_cost_pct: 100,
        border_bonus: 1,
        extra_citizens: 0,
        boosted_resource: Some((ResourceKind::Food, 130)),
    },
    NationSpec {
        name: "Greeks",
        towns: &[
            "Athens", "Sparta", "Corinth", "Argos", "Delphi", "Rhodes", "Knossos", "Mycenae",
            "Megara", "Naxos", "Chalcis", "Ephesus",
        ],
        power_name: "Power of Philosophy",
        summary: "-15% research/age cost, +25% Knowledge",
        attack_pct: 100,
        speed_pct: 100,
        train_time_pct: 100,
        research_cost_pct: 85,
        border_bonus: 0,
        extra_citizens: 0,
        boosted_resource: Some((ResourceKind::Knowledge, 125)),
    },
    NationSpec {
        name: "Chinese",
        towns: &[
            "Chang'an",
            "Luoyang",
            "Nanjing",
            "Hangzhou",
            "Beijing",
            "Chengdu",
            "Suzhou",
            "Kaifeng",
            "Guangzhou",
            "Yangzhou",
            "Xiamen",
            "Kunming",
        ],
        power_name: "Power of Culture",
        summary: "+1 starting Citizen, 20% faster training",
        attack_pct: 100,
        speed_pct: 100,
        train_time_pct: 80,
        research_cost_pct: 100,
        border_bonus: 0,
        extra_citizens: 1,
        boosted_resource: None,
    },
    NationSpec {
        name: "Persians",
        towns: &[
            "Persepolis",
            "Susa",
            "Ecbatana",
            "Pasargadae",
            "Isfahan",
            "Shiraz",
            "Tabriz",
            "Yazd",
            "Kerman",
            "Bam",
            "Ray",
            "Nishapur",
        ],
        power_name: "Power of Ceremony",
        summary: "+25% Wealth, +2 border radius, half market fees",
        attack_pct: 100,
        speed_pct: 100,
        train_time_pct: 100,
        research_cost_pct: 100,
        border_bonus: 2,
        extra_citizens: 0,
        boosted_resource: Some((ResourceKind::Wealth, 125)),
    },
    NationSpec {
        name: "Japanese",
        towns: &[
            "Kyoto", "Nara", "Edo", "Osaka", "Kamakura", "Nagoya", "Kanazawa", "Nagasaki",
            "Sendai", "Himeji", "Kobe", "Sakai",
        ],
        power_name: "Power of Bushido",
        summary: "+10% combat attack, +15% unit speed",
        attack_pct: 110,
        speed_pct: 115,
        train_time_pct: 100,
        research_cost_pct: 100,
        border_bonus: 0,
        extra_citizens: 0,
        boosted_resource: None,
    },
];

impl Nation {
    pub const ALL: [Self; 6] = [
        Self::Rome,
        Self::Egypt,
        Self::Greece,
        Self::China,
        Self::Persia,
        Self::Japan,
    ];

    pub const fn spec(self) -> NationSpec {
        NATION_SPECS[self as usize]
    }

    pub const fn by_index(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }

    pub const fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub const fn market_fee(self, base: i32) -> i32 {
        match self {
            Self::Persia => base / 2,
            Self::Rome | Self::Egypt | Self::Greece | Self::China | Self::Japan => base,
        }
    }

    pub fn scale_research_cost(self, cost: Resources) -> Resources {
        cost.scaled_percent(self.spec().research_cost_pct)
    }

    pub const fn yield_rate(self, kind: ResourceKind, amount: i32) -> i32 {
        amount * self.resource_yield_pct(kind) / 100
    }

    pub const fn resource_yield_pct(self, kind: ResourceKind) -> i32 {
        if let Some((boosted, pct)) = self.spec().boosted_resource
            && matches!(
                (boosted, kind),
                (ResourceKind::Food, ResourceKind::Food)
                    | (ResourceKind::Timber, ResourceKind::Timber)
                    | (ResourceKind::Metal, ResourceKind::Metal)
                    | (ResourceKind::Wealth, ResourceKind::Wealth)
                    | (ResourceKind::Knowledge, ResourceKind::Knowledge)
                    | (ResourceKind::Oil, ResourceKind::Oil)
            )
        {
            pct
        } else {
            100
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greek_discount_and_egyptian_food_bonus_apply() {
        let base = Resources::new(100, 100, 100, 100, 100, 0);
        let greek = Nation::Greece.scale_research_cost(base);
        assert_eq!(greek.knowledge, 85);
        assert_eq!(Nation::Egypt.resource_yield_pct(ResourceKind::Food), 130);
        assert_eq!(Nation::Egypt.resource_yield_pct(ResourceKind::Timber), 100);
    }
}
