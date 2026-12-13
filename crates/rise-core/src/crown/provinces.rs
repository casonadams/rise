use super::{House, Rival};
use crate::{
    ResourceKind,
    sim::{Landscape, VictoryRule},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Province {
    Highcourt,
    Dawnwood,
    Redcliff,
    Solara,
    Goldfields,
    Greenbank,
    Oriel,
    Vineyard,
    TwinFalls,
    Haven,
    Saffron,
    Lyre,
    Meridian,
}

use Province::{
    Dawnwood, Goldfields, Greenbank, Haven, Highcourt, Lyre, Meridian, Oriel, Redcliff, Saffron,
    Solara, TwinFalls, Vineyard,
};

pub const ROUTES: &[(Province, Province)] = &[
    (Highcourt, Dawnwood),
    (Dawnwood, Redcliff),
    (Redcliff, Solara),
    (Solara, Goldfields),
    (Goldfields, Greenbank),
    (Greenbank, Oriel),
    (Oriel, Vineyard),
    (Vineyard, TwinFalls),
    (TwinFalls, Highcourt),
    (Haven, Highcourt),
    (Haven, TwinFalls),
    (Haven, Dawnwood),
    (Saffron, Redcliff),
    (Saffron, Solara),
    (Saffron, Goldfields),
    (Lyre, Greenbank),
    (Lyre, Oriel),
    (Lyre, Vineyard),
    (Haven, Meridian),
    (Saffron, Meridian),
    (Lyre, Meridian),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yield {
    Capital(House),
    Port,
    Stores(ResourceKind, i32),
    Crown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProvinceSpec {
    pub name: &'static str,
    pub yield_kind: Yield,
    pub terrain: Landscape,
    pub victory: VictoryRule,
}

impl Province {
    pub const ALL: [Self; 13] = [
        Highcourt, Dawnwood, Redcliff, Solara, Goldfields, Greenbank, Oriel, Vineyard, TwinFalls,
        Haven, Saffron, Lyre, Meridian,
    ];

    pub const fn spec(self) -> ProvinceSpec {
        use Landscape::{Archipelago, Heartland, Highlands, Riverlands, Woodlands};
        use ResourceKind::{Food, Knowledge, Metal, Timber, Wealth};
        use VictoryRule::{Conquest, Dominion, Prestige, Standard};
        use Yield::{Capital, Crown, Port, Stores};
        let (name, yield_kind, terrain, victory) = match self {
            Highcourt => ("Highcourt", Capital(House::Player), Highlands, Standard),
            Solara => (
                "Solara",
                Capital(House::Rival(Rival::East)),
                Highlands,
                Standard,
            ),
            Oriel => (
                "Oriel",
                Capital(House::Rival(Rival::West)),
                Riverlands,
                Standard,
            ),
            Dawnwood => ("Dawnwood", Stores(Timber, 55), Woodlands, Standard),
            TwinFalls => ("Twin Falls", Stores(Knowledge, 45), Riverlands, Prestige),
            Redcliff => ("Redcliff", Stores(Metal, 65), Highlands, Conquest),
            Vineyard => ("Vine Vale", Stores(Wealth, 60), Woodlands, Prestige),
            Greenbank => ("Greenbank", Stores(Food, 70), Heartland, Dominion),
            Goldfields => ("Goldfields", Stores(Food, 70), Heartland, Standard),
            Haven => ("Haven", Port, Archipelago, Standard),
            Saffron => ("Saffron", Port, Archipelago, Prestige),
            Lyre => ("Lyre", Port, Archipelago, Dominion),
            Meridian => ("Meridian", Crown, Highlands, Standard),
        };
        ProvinceSpec {
            name,
            yield_kind,
            terrain,
            victory,
        }
    }

    pub fn neighbors(self) -> impl Iterator<Item = Self> {
        ROUTES.iter().filter_map(move |&(a, b)| {
            if self == a {
                Some(b)
            } else if self == b {
                Some(a)
            } else {
                None
            }
        })
    }

    pub const fn home(self) -> Option<House> {
        if let Yield::Capital(house) = self.spec().yield_kind {
            Some(house)
        } else {
            None
        }
    }
}
