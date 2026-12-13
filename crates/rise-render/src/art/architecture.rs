use super::{Sheet, Sprite};
use rise_core::{Age, BuildingKind, EntityId, Nation, WonderKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Architecture {
    pub nation: Nation,
    pub age: Age,
}

enum BuildingDesign {
    City,
    Standard(u8),
    Library,
    Market,
    Wonder,
    OilWell,
    Harbor,
    Airfield,
}

impl Architecture {
    pub const fn new(nation: Nation, age: Age) -> Self {
        Self { nation, age }
    }

    const fn regional(self) -> (Sheet, Sheet) {
        match self.nation {
            Nation::Rome => (Sheet::Settlement, Sheet::Guilds),
            Nation::Egypt => (Sheet::Nile, Sheet::Cairo),
            Nation::Greece => (Sheet::Hellas, Sheet::Byzantium),
            Nation::China => (Sheet::Han, Sheet::Ming),
            Nation::Persia => (Sheet::Susa, Sheet::Isfahan),
            Nation::Japan => (Sheet::Yamato, Sheet::Edo),
        }
    }

    const fn sheet(self) -> Sheet {
        match self.age {
            Age::Ancient | Age::Classical => self.regional().0,
            Age::Medieval | Age::Gunpowder | Age::Enlightenment => self.regional().1,
            Age::Industrial => Sheet::Industry,
            Age::Modern | Age::Information => Sheet::Metropolis,
        }
    }

    pub const fn building(self, kind: BuildingKind) -> Sprite {
        use BuildingDesign::{Airfield, City, Harbor, Library, Market, OilWell, Standard, Wonder};
        const DESIGNS: [BuildingDesign; BuildingKind::ALL.len()] = [
            City,
            Standard(1),
            Standard(2),
            Standard(3),
            Standard(4),
            Library,
            Wonder,
            Market,
            Standard(7),
            Standard(8),
            Standard(9),
            Standard(10),
            Standard(11),
            Standard(12),
            Standard(13),
            OilWell,
            Harbor,
            Airfield,
        ];
        let sheet = self.sheet();
        match DESIGNS[kind as usize] {
            City if matches!(self.age, Age::Industrial) => Sprite::landscape(12),
            City if matches!(self.age, Age::Enlightenment) => Sprite { sheet, cell: 15 },
            City => Sprite { sheet, cell: 0 },
            Library if matches!(self.age, Age::Enlightenment) => Sprite { sheet, cell: 14 },
            Library if matches!(self.age, Age::Information) => Sprite { sheet, cell: 15 },
            Library => Sprite { sheet, cell: 5 },
            Market if matches!(self.age, Age::Enlightenment) => Sprite {
                sheet: Sheet::Harvest,
                cell: 10 + self.nation as u8,
            },
            Market => Sprite { sheet, cell: 6 },
            OilWell if matches!(self.age, Age::Industrial | Age::Modern | Age::Information) => {
                Sprite { sheet, cell: 14 }
            }
            OilWell => Sprite::resource(rise_core::ResourceKind::Oil),
            Harbor => Sprite::naval(Sprite::period(self.age)),
            Airfield => Sprite::airfield(self.age),
            Wonder => Sprite::wonder(WonderKind::Pyramids),
            Standard(cell) => Sprite { sheet, cell },
        }
    }

    pub(super) const fn farm(self, id: EntityId) -> Sprite {
        let plot = (id.0 % 3) as u8;
        if plot == 0 {
            return self.building(BuildingKind::Farm);
        }
        let variant = plot - 1;
        match (self.nation, self.age) {
            (Nation::Rome, _) | (_, Age::Industrial | Age::Modern | Age::Information) => {
                Sprite::cultivation(self.age, variant)
            }
            (_, Age::Ancient | Age::Classical) => Sprite {
                sheet: self.sheet(),
                cell: 14 + variant,
            },
            (nation, Age::Medieval | Age::Gunpowder | Age::Enlightenment) => Sprite {
                sheet: Sheet::Harvest,
                cell: 2 * (nation as u8 - 1) + variant,
            },
        }
    }
}

impl From<&rise_core::Faction> for Architecture {
    fn from(faction: &rise_core::Faction) -> Self {
        Self::new(faction.nation, faction.age)
    }
}
