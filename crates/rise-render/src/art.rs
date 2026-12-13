mod architecture;

pub use architecture::Architecture;
use rise_core::{Age, BuildingKind, Nation, ResourceKind, UnitKind, WonderKind, sim::AirService};

macro_rules! sheets {
    ($($variant:ident => $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Sheet { $($variant),+ }

        impl Sheet {
            const PATHS: &[&str] = &[$(concat!("art/", $file, ".webp")),+];
            pub const ALL: [Self; Self::PATHS.len()] = [$(Self::$variant),+];

            pub const fn path(self) -> &'static str {
                Self::PATHS[self as usize]
            }
        }
    };
}

sheets! {
    Settlement => "settlement",
    Yamato => "yamato",
    Han => "han",
    Nile => "nile",
    Susa => "susa",
    Hellas => "hellas",
    Capitals => "capitals",
    Civic => "civic",
    Boroughs => "boroughs",
    Quarters => "quarters",
    Guilds => "guilds",
    Cairo => "cairo",
    Byzantium => "byzantium",
    Ming => "ming",
    Isfahan => "isfahan",
    Edo => "edo",
    Harvest => "harvest",
    Wonders => "wonders",
    Industry => "industry",
    Metropolis => "metropolis",
    Cultivation => "cultivation",
    Naval => "naval",
    Wings => "wings",
    Envoys => "envoys",
    Late => "late",
    Landscape => "landscape",
    Deposits => "deposits",
    Landmarks => "landmarks",
    Wildlife => "wildlife",
    Ridgelines => "ridgelines",
    Escarpments => "escarpments",
    Trade => "trade",
    Units => "units",
    Journey => "journey",
    Banner => "banner",
    Era => "era",
    Voyage => "voyage",
    Caravan => "caravan",
    Craft => "craft",
    Labor => "labor",
    Works => "works",
    Directives => "directives",
    Embers => "embers",
    Icons => "icons",
    Discoveries => "discoveries",
    Council => "council",
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sprite {
    pub sheet: Sheet,
    pub cell: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Borough {
    Square,
    Apartments,
    Gardens,
    Landmark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CommandIcon {
    Attack,
    Hold,
    Patrol,
    Escort,
    Explore,
    Repair,
    Stop,
    Garrison,
    Release,
    Alert,
    Diplomacy,
    Treaty,
    Map,
    Campaign,
    Journal,
    Voyage,
}

impl Sprite {
    const fn envoys(cell: u8) -> Self {
        Self {
            sheet: Sheet::Envoys,
            cell,
        }
    }

    pub const fn emblem(nation: Nation) -> Self {
        Self::envoys(nation as u8)
    }

    pub const fn pact(terms: rise_core::sim::Accord) -> Self {
        use rise_core::sim::Accord;
        Self::envoys(match terms {
            Accord::Truce => 8,
            Accord::Trade => 9,
            Accord::Scholars => 10,
        })
    }
    pub const COMPASS: Self = Self::envoys(7);
    pub const AGREEMENT: Self = Self::envoys(6);
    pub const LETTER: Self = Self::envoys(11);
    pub const BANNERS: Self = Self::envoys(12);
    pub const HOURGLASS: Self = Self::envoys(13);

    pub const fn law(law: rise_core::sim::Law) -> Self {
        Self {
            sheet: Sheet::Council,
            cell: law as u8,
        }
    }

    pub const fn seal(law: rise_core::sim::Law) -> Self {
        Self {
            sheet: Sheet::Council,
            cell: 8 + law as u8,
        }
    }

    pub const fn command(icon: CommandIcon) -> Self {
        Self {
            sheet: Sheet::Directives,
            cell: icon as u8,
        }
    }

    pub const BUILDING_ANCHOR: f32 = 0.72;
    pub const UNIT_ANCHOR: f32 = 0.92;
    pub const DEPOSIT_WIDTH: f32 = 44.;
    pub const RUIN_WIDTH: f32 = 50.;
    pub const TOKEN_OFFSET: f32 = Self::RUIN_WIDTH * 0.71;
    pub fn token_radius(zoom: f32) -> f32 {
        (Self::RUIN_WIDTH * 0.27 * zoom).clamp(10., 18.)
    }

    pub fn actor(world: &rise_core::World, unit: &rise_core::sim::Unit) -> Self {
        let age = world.factions[&unit.owner].age;
        if world.embarked(unit) {
            Self::ferry(age)
        } else if unit.kind == UnitKind::SupplyWagon && age < Age::Industrial {
            Self {
                sheet: Sheet::Caravan,
                cell: 13,
            }
        } else {
            Self::unit(unit.kind, age)
        }
    }

    pub(crate) fn working(self, job: rise_core::sim::Labor, phase: u64) -> Self {
        use rise_core::sim::Labor;
        let sheet = if self.sheet == Sheet::Units {
            Sheet::Craft
        } else if self.sheet == Sheet::Late && self.cell == 0 {
            Sheet::Labor
        } else {
            Sheet::Works
        };
        let (row, poses) = match job {
            Labor::Harvest(ResourceKind::Food) => (0, [0, 0, 1, 2, 2, 3, 3, 3]),
            Labor::Harvest(ResourceKind::Timber) => (1, [0, 0, 1, 1, 2, 3, 3, 0]),
            Labor::Harvest(ResourceKind::Metal) => (2, [0, 0, 1, 1, 2, 3, 3, 0]),
            Labor::Harvest(ResourceKind::Oil | ResourceKind::Wealth | ResourceKind::Knowledge) => {
                return self;
            }
            Labor::Build | Labor::Repair => (3, [0, 1, 2, 2, 3, 0, 1, 3]),
        };
        Self {
            sheet,
            cell: row * 4 + poses[((phase / 3) % 8) as usize],
        }
    }

    fn stride_row(self) -> Option<(Sheet, u8)> {
        use Sheet::{Banner, Caravan, Era, Journey, Voyage};
        Some(if self.sheet == Sheet::Units {
            match self.cell {
                0..=3 => (Journey, self.cell),
                6 => (Banner, 0),
                7..=8 => (Caravan, self.cell - 7),
                9..=11 => (Banner, self.cell - 8),
                12..=13 => (Era, self.cell - 12),
                _ => return None,
            }
        } else if self.sheet == Sheet::Late {
            match self.cell {
                0..=1 => (Voyage, self.cell),
                2 => (Caravan, 2),
                4 => (Voyage, 2),
                6..=7 => (Era, self.cell - 4),
                12 => (Voyage, 3),
                _ => return None,
            }
        } else if self.sheet == Caravan && self.cell / 4 == 3 {
            (Caravan, 3)
        } else {
            return None;
        })
    }

    pub(crate) fn walking(self, tiles: f32) -> Self {
        use Sheet::{Banner, Caravan, Journey, Voyage};
        let Some(step) = self.stride_row() else {
            return self;
        };
        let mounted = matches!(
            step,
            (Journey | Banner, 3) | (Voyage, 2 | 3) | (Caravan, 0 | 3)
        );
        let length = if mounted { 2. } else { 1.25 };
        let (sheet, row) = step;
        Self {
            sheet,
            cell: row * 4 + ((tiles / length).fract() * 4.) as u8,
        }
    }

    pub fn actor_size(self, kind: UnitKind) -> f32 {
        if self.sheet == Sheet::Caravan && kind == UnitKind::SupplyWagon {
            46.
        } else if self.sheet == Sheet::Naval && !kind.is_vessel() {
            34.
        } else {
            Self::unit_size(kind)
        }
    }

    pub const fn unit_size(kind: UnitKind) -> f32 {
        match kind {
            UnitKind::Citizen => 18.,
            UnitKind::Warship => 58.,
            UnitKind::FishingBoat => 32.,
            UnitKind::TradeShip => 48.,
            UnitKind::Scout | UnitKind::Merchant | UnitKind::Hoplite | UnitKind::Slinger => 23.,
            UnitKind::Cavalry | UnitKind::Siege | UnitKind::SupplyWagon | UnitKind::Caravan => 34.,
        }
    }

    const fn discovery(cell: u8) -> Self {
        Self {
            sheet: Sheet::Discoveries,
            cell,
        }
    }

    pub const fn age(age: Age) -> Self {
        Self::discovery(age as u8)
    }

    pub const LIBRARY: Self = Self::discovery(8);
    pub const COMPLETE: Self = Self::discovery(9);
    pub const QUEUED: Self = Self::discovery(10);
    pub const LOCKED: Self = Self::discovery(11);
    pub const CROWN: Self = Self::discovery(12);
    pub const DEFEAT: Self = Self::discovery(13);
    pub const CHART: Self = Self::discovery(14);
    pub const GLOBE: Self = Self::discovery(15);

    pub const fn resource(kind: ResourceKind) -> Self {
        Self {
            sheet: Sheet::Icons,
            cell: kind as u8,
        }
    }

    pub const fn research(track: rise_core::TechTrack) -> Self {
        Self {
            sheet: Sheet::Icons,
            cell: 8 + track as u8,
        }
    }

    pub const POPULATION: Self = Self {
        sheet: Sheet::Icons,
        cell: 6,
    };
    pub const MONUMENT: Self = Self {
        sheet: Sheet::Icons,
        cell: 7,
    };
    pub const FLAG: Self = Self {
        sheet: Sheet::Icons,
        cell: 12,
    };
    pub const TIME: Self = Self {
        sheet: Sheet::Icons,
        cell: 13,
    };
    pub const DISCOVERY: Self = Self {
        sheet: Sheet::Icons,
        cell: 14,
    };
    pub const VICTORY: Self = Self {
        sheet: Sheet::Icons,
        cell: 15,
    };

    pub const fn rare(kind: rise_core::RareKind) -> Self {
        Self::trade(kind as u8)
    }

    pub const fn trade(cell: u8) -> Self {
        Self {
            sheet: Sheet::Trade,
            cell,
        }
    }

    pub const fn hill(cell: u8) -> Self {
        Self {
            sheet: Sheet::Escarpments,
            cell,
        }
    }

    pub const fn ridge(cell: u8) -> Self {
        Self {
            sheet: Sheet::Ridgelines,
            cell,
        }
    }

    pub const fn wildlife(cell: u8) -> Self {
        Self {
            sheet: Sheet::Wildlife,
            cell,
        }
    }

    pub const fn ruin(
        kind: rise_core::sim::LandmarkKind,
        status: rise_core::sim::LandmarkStatus,
    ) -> Self {
        use rise_core::sim::LandmarkStatus;
        let row = match status {
            LandmarkStatus::Lost | LandmarkStatus::Surveyed => 0,
            LandmarkStatus::Restored { age, .. } if age as u8 >= Age::Industrial as u8 => 2,
            LandmarkStatus::Restored { .. } => 1,
        };
        Self {
            sheet: Sheet::Landmarks,
            cell: row * 4 + kind as u8,
        }
    }

    pub const fn treasure(kind: rise_core::sim::LandmarkKind) -> Self {
        Self {
            sheet: Sheet::Landmarks,
            cell: 12 + kind as u8,
        }
    }

    pub const fn landscape(cell: u8) -> Self {
        Self {
            sheet: Sheet::Landscape,
            cell,
        }
    }

    pub const fn landmark(site: &rise_core::vision::KnownBuilding, nation: Nation) -> Self {
        if let Some(wonder) = site.wonder {
            return Self::wonder(wonder);
        }
        if site.capital {
            return Self::capital(nation, site.age);
        }
        let design = Architecture::new(nation, site.age);
        if matches!(site.kind, BuildingKind::Farm) {
            return design.farm(site.id);
        }
        design.building(site.kind)
    }

    const fn cultivation(age: Age, column: u8) -> Self {
        Self {
            sheet: Sheet::Cultivation,
            cell: 4 * Self::period(age) + column,
        }
    }

    pub fn construction(kind: BuildingKind, age: Age, remaining: u32) -> Option<(Self, f32)> {
        let duration = kind.construction_ticks()?;
        let elapsed = duration.saturating_sub(remaining);
        let stage = if elapsed < duration / 2 { 2 } else { 3 };
        Some((
            Self::cultivation(age, stage),
            elapsed as f32 / duration as f32,
        ))
    }

    pub const fn capital(nation: Nation, age: Age) -> Self {
        let (sheet, start) = match nation {
            Nation::Egypt => (Sheet::Capitals, 0),
            Nation::Persia => (Sheet::Capitals, 4),
            Nation::China => (Sheet::Capitals, 8),
            Nation::Japan => (Sheet::Capitals, 12),
            Nation::Greece => (Sheet::Civic, 0),
            Nation::Rome => (Sheet::Civic, 4),
        };
        Self {
            sheet,
            cell: start + Self::period(age),
        }
    }

    const fn period(age: Age) -> u8 {
        match age {
            Age::Ancient | Age::Classical => 0,
            Age::Medieval | Age::Gunpowder | Age::Enlightenment => 1,
            Age::Industrial => 2,
            Age::Modern | Age::Information => 3,
        }
    }

    const fn naval(cell: u8) -> Self {
        Self {
            sheet: Sheet::Naval,
            cell,
        }
    }

    pub const fn ferry(age: Age) -> Self {
        Self::naval(4 + Self::period(age))
    }

    pub const fn borough(kind: Borough, age: Age) -> Self {
        Self {
            sheet: Sheet::Boroughs,
            cell: 4 * kind as u8 + Self::period(age),
        }
    }

    pub const fn quarter(nation: Nation, age: Age, block: u8) -> Self {
        let region = match nation {
            Nation::Rome | Nation::Greece => 0,
            Nation::Egypt | Nation::Persia => 1,
            Nation::China | Nation::Japan => 2,
        };
        let design = match age {
            Age::Ancient | Age::Classical => {
                [[0, 2, 1], [1, 2, 0], [3, 2, 0]][region][block as usize % 3]
            }
            Age::Medieval | Age::Gunpowder | Age::Enlightenment => {
                [[4, 5, 0], [6, 1, 4], [7, 3, 4]][region][block as usize % 3]
            }
            Age::Industrial => 8 + block % 4,
            Age::Modern | Age::Information => 12 + block % 4,
        };
        Self {
            sheet: Sheet::Quarters,
            cell: design,
        }
    }

    pub const fn housing(nation: Nation, age: Age) -> Self {
        let cell = match age {
            Age::Industrial => 14,
            Age::Modern | Age::Information => 15,
            Age::Ancient | Age::Classical | Age::Medieval | Age::Gunpowder | Age::Enlightenment => {
                match nation {
                    Nation::Egypt => 8,
                    Nation::Persia => 9,
                    Nation::China => 10,
                    Nation::Japan => 11,
                    Nation::Greece => 12,
                    Nation::Rome => 13,
                }
            }
        };
        Self {
            sheet: Sheet::Civic,
            cell,
        }
    }

    const fn wings(cell: u8) -> Self {
        Self {
            sheet: Sheet::Wings,
            cell,
        }
    }

    const fn air_era(age: Age) -> u8 {
        match age {
            Age::Ancient
            | Age::Classical
            | Age::Medieval
            | Age::Gunpowder
            | Age::Enlightenment
            | Age::Industrial => 0,
            Age::Modern => 1,
            Age::Information => 2,
        }
    }

    pub const fn aircraft(service: AirService, age: Age, science: u8) -> Self {
        let first = match service {
            AirService::Survey => 0,
            AirService::Relief | AirService::Airlift => 4,
        };
        let era = if matches!(age, Age::Information) && science >= rise_core::MAX_TECH_LEVEL {
            3
        } else {
            Self::air_era(age)
        };
        Self::wings(first + era)
    }

    pub const fn service(service: AirService) -> Self {
        Self::wings(match service {
            AirService::Survey => 12,
            AirService::Relief => 13,
            AirService::Airlift => 14,
        })
    }

    pub const SUPPLIES: Self = Self::wings(11);

    const fn airfield(age: Age) -> Self {
        match age {
            Age::Ancient | Age::Classical | Age::Medieval | Age::Gunpowder | Age::Enlightenment => {
                Self::LOCKED
            }
            Age::Industrial | Age::Modern | Age::Information => Self::wings(8 + Self::air_era(age)),
        }
    }

    pub const fn building(kind: BuildingKind, age: Age) -> Self {
        Architecture::new(Nation::Rome, age).building(kind)
    }

    pub const fn project(percent: u8) -> Self {
        let stage = match percent {
            0..=24 => 0,
            25..=49 => 1,
            50..=74 => 2,
            75.. => 3,
        };
        Self {
            sheet: Sheet::Wonders,
            cell: 12 + stage,
        }
    }

    pub const fn wonder(kind: WonderKind) -> Self {
        Self {
            sheet: Sheet::Wonders,
            cell: kind as u8,
        }
    }

    pub fn unit(kind: UnitKind, age: Age) -> Self {
        use Age::{Classical, Enlightenment, Gunpowder, Industrial, Information, Medieval, Modern};
        let original = |cell| Self {
            sheet: Sheet::Units,
            cell,
        };
        let late = |cell| Self {
            sheet: Sheet::Late,
            cell,
        };
        let changes: &[(Age, Self)] = match kind {
            UnitKind::Warship => return Self::naval(8 + Self::period(age)),
            UnitKind::FishingBoat => return Self::naval(12 + u8::from(age >= Industrial)),
            UnitKind::TradeShip => return Self::naval(14 + u8::from(age >= Industrial)),
            UnitKind::Citizen => &[(Industrial, late(0)), (Modern, late(1))],
            UnitKind::Hoplite => &[
                (Medieval, original(9)),
                (Gunpowder, original(12)),
                (Industrial, original(13)),
            ],
            UnitKind::Slinger => &[
                (Classical, original(10)),
                (Gunpowder, late(6)),
                (Industrial, late(7)),
            ],
            UnitKind::Cavalry => &[
                (Medieval, original(11)),
                (Gunpowder, late(12)),
                (Industrial, late(13)),
                (Modern, original(14)),
            ],
            UnitKind::Siege => &[
                (Medieval, late(8)),
                (Gunpowder, late(9)),
                (Enlightenment, late(10)),
                (Industrial, late(11)),
                (Information, late(14)),
            ],
            UnitKind::SupplyWagon => &[(Industrial, original(15))],
            UnitKind::Scout => &[
                (Medieval, late(4)),
                (Industrial, late(3)),
                (Information, late(15)),
            ],
            UnitKind::Caravan => &[(Industrial, late(5))],
            UnitKind::Merchant => &[(Industrial, late(2))],
        };
        changes
            .iter()
            .rev()
            .find(|(era, _)| age >= *era)
            .map_or_else(|| original(kind as u8), |(_, sprite)| *sprite)
    }

    const OIL_SITE: Self = Self::trade(5);

    pub const fn deposit(kind: ResourceKind) -> Option<Self> {
        let cell = match kind {
            ResourceKind::Food => 0,
            ResourceKind::Timber => 4,
            ResourceKind::Metal => 8,
            ResourceKind::Oil => return Some(Self::OIL_SITE),
            ResourceKind::Wealth | ResourceKind::Knowledge => return None,
        };
        Some(Self {
            sheet: Sheet::Deposits,
            cell,
        })
    }

    pub fn supply(kind: ResourceKind, remaining: Option<i32>) -> Option<Self> {
        let mut deposit = Self::deposit(kind)?;
        if deposit.sheet == Sheet::Deposits
            && let Some(amount) = remaining
        {
            let full = rise_core::ResourceNode::WILD_STOCK;
            let missing = full - amount.clamp(1, full);
            deposit.cell += (4 * missing / full) as u8;
        }
        Some(deposit)
    }

    pub fn oil_field(age: Age, variant: u32) -> Self {
        if age >= Age::Industrial {
            Self::OIL_SITE
        } else {
            Self {
                sheet: Sheet::Deposits,
                cell: 12 + (variant % 4) as u8,
            }
        }
    }

    pub fn covers(kind: BuildingKind, dx: f32, dy: f32) -> bool {
        let (width, height) = Self::dimensions(kind);
        let row = dy / height + Self::BUILDING_ANCHOR;
        let span = (0.49 - (row - 0.6).abs() * 0.36) * width;
        (0.08..=0.95).contains(&row) && dx.abs() <= span
    }

    pub const fn dimensions(kind: BuildingKind) -> (f32, f32) {
        match kind {
            BuildingKind::City => (88.0, 82.0),
            BuildingKind::Fort | BuildingKind::Wonder => (94.0, 88.0),
            BuildingKind::Farm => (75.0, 59.0),
            BuildingKind::Harbor => (75., 72.),
            BuildingKind::Airfield => (90., 78.),
            BuildingKind::Watchtower | BuildingKind::OilWell => (58.0, 72.0),
            BuildingKind::Library => (69.0, 63.0),
            BuildingKind::Granary
            | BuildingKind::LumberMill
            | BuildingKind::Smelter
            | BuildingKind::Woodcutter
            | BuildingKind::Mine
            | BuildingKind::Market
            | BuildingKind::Barracks
            | BuildingKind::SiegeFactory
            | BuildingKind::Stable => (66.0, 58.0),
        }
    }
}

pub fn formation_svg(shape: rise_core::sim::Formation) -> String {
    use rise_core::sim::Formation;

    let ranks: &[&[u8]] = match shape {
        Formation::Block => &[&[10, 20, 30], &[10, 20, 30], &[10, 20, 30]],
        Formation::Line => &[&[5, 15, 25, 35], &[5, 15, 25, 35]],
        Formation::Column => &[&[15, 25], &[15, 25], &[15, 25], &[15, 25]],
        Formation::Wedge => &[&[20], &[15, 25], &[10, 30], &[5, 35]],
    };
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><g stroke-width="1.4">"##,
    );
    let offset = 5 + (4 - ranks.len()) * 5;
    for (row, positions) in ranks.iter().enumerate() {
        let y = offset + row * 10;
        let (fill, stroke) = if row == 0 {
            ("#efb549", "#fff2bd")
        } else {
            ("#2a948a", "#abefe0")
        };
        for x in *positions {
            svg.push_str(&format!(
                r#"<circle cx="{x}" cy="{y}" r="3.6" stroke="{stroke}" fill="{fill}"/>"#
            ));
        }
    }
    svg.push_str("</g></svg>");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(nation: Nation, age: Age, kind: BuildingKind, id: u32) -> Sprite {
        let report = rise_core::vision::KnownBuilding {
            id: rise_core::EntityId(id),
            tile: (1, 1),
            kind,
            owner: rise_core::FactionId(0),
            age,
            wonder: None,
            capital: kind == BuildingKind::City,
            city_name: None,
            hp: None,
        };
        Sprite::landmark(&report, nation)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn each_atlas_has_a_distinct_file_in_the_web_asset_directory() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut files = std::collections::BTreeSet::new();
        for sheet in Sheet::ALL {
            let file = assets.join(sheet.path());
            assert!(file.is_file(), "missing {sheet:?} at {}", file.display());
            assert!(files.insert(file), "duplicate path for {sheet:?}");
        }
    }

    #[test]
    fn every_nation_has_its_own_capital_in_each_architectural_period() {
        let mut unique = std::collections::BTreeSet::new();
        for nation in Nation::ALL {
            for age in [Age::Ancient, Age::Medieval, Age::Industrial, Age::Modern] {
                let sprite = Sprite::capital(nation, age);
                assert!(sprite.cell < 16 && unique.insert(sprite));
                assert_eq!(site(nation, age, BuildingKind::City, 1), sprite);
                assert_ne!(Sprite::housing(nation, age), sprite);
            }
        }
    }

    #[test]
    fn districts_retain_their_national_style_until_industrialization() {
        use std::collections::BTreeSet;
        for age in Age::ALL
            .into_iter()
            .take_while(|age| *age < Age::Industrial)
        {
            let mut sprites = BTreeSet::new();
            for nation in Nation::ALL {
                let design = Architecture::new(nation, age);
                for kind in BuildingKind::ALL {
                    let sprite = design.building(kind);
                    assert!(sprite.cell < 16);
                    if !matches!(
                        kind,
                        BuildingKind::Airfield
                            | BuildingKind::OilWell
                            | BuildingKind::Wonder
                            | BuildingKind::Harbor
                    ) {
                        assert!(sprites.insert(sprite), "{nation:?} {kind:?} {age:?}");
                    }
                }
                for id in [1, 2] {
                    let plot = site(nation, age, BuildingKind::Farm, id);
                    assert!(
                        plot.cell < 16 && sprites.insert(plot),
                        "{nation:?} {id} {age:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn each_unit_has_a_unique_role_silhouette_and_era_upgrade() {
        for (i, age) in Age::ALL.into_iter().enumerate() {
            assert_eq!(i, age as usize);
            let mut sprites = Vec::new();
            for (j, kind) in UnitKind::ALL.into_iter().enumerate() {
                assert_eq!(j, kind as usize);
                let sprite = Sprite::unit(kind, age);
                assert!(sprite.cell < 16 && !sprites.contains(&sprite));
                sprites.push(sprite);
                assert_ne!(
                    Sprite::unit(kind, Age::Ancient),
                    Sprite::unit(kind, Age::Industrial)
                );
            }
        }
    }

    #[test]
    fn future_industrial_facilities_use_existing_hud_symbols_on_opening_build_cards() {
        for nation in Nation::ALL {
            let design = Architecture::new(nation, Age::Ancient);
            for kind in [BuildingKind::OilWell, BuildingKind::Airfield] {
                assert!(
                    matches!(
                        design.building(kind).sheet,
                        Sheet::Icons | Sheet::Discoveries
                    ),
                    "{nation:?} {kind:?}"
                );
            }
        }
    }

    #[test]
    fn aviation_advances_from_a_locked_badge_to_three_distinct_hangars_and_four_fleets() {
        let mut runways = Vec::new();
        let mut fleets = Vec::new();
        for age in [Age::Ancient, Age::Industrial, Age::Modern, Age::Information] {
            let sprite = Sprite::building(BuildingKind::Airfield, age);
            assert!(!runways.contains(&sprite));
            runways.push(sprite);
        }
        for (age, level) in [
            (Age::Industrial, 3),
            (Age::Modern, 4),
            (Age::Information, 6),
            (Age::Information, rise_core::MAX_TECH_LEVEL),
        ] {
            for service in [AirService::Survey, AirService::Airlift] {
                let sprite = Sprite::aircraft(service, age, level);
                assert!(!fleets.contains(&sprite));
                fleets.push(sprite);
            }
        }
    }

    #[test]
    fn workplaces_keep_distinct_silhouettes_across_the_four_architectural_periods() {
        for kind in [
            BuildingKind::City,
            BuildingKind::Farm,
            BuildingKind::Market,
            BuildingKind::Watchtower,
            BuildingKind::Library,
            BuildingKind::Mine,
            BuildingKind::Barracks,
            BuildingKind::Granary,
        ] {
            let mut seen = std::collections::BTreeSet::new();
            for age in [Age::Classical, Age::Medieval, Age::Industrial, Age::Modern] {
                let icon = Sprite::building(kind, age);
                assert!(seen.insert(icon), "{kind:?} {age:?}");
            }
        }
        for age in Age::ALL {
            let mut seen = std::collections::BTreeSet::new();
            for kind in BuildingKind::ALL {
                let icon = Sprite::building(kind, age);
                assert!(icon.cell < 16 && seen.insert(icon), "{kind:?} {age:?}");
            }
        }
    }

    #[test]
    fn neighboring_farms_and_building_stages_stay_visually_distinct() {
        let kind = BuildingKind::Granary;
        let ticks = kind.construction_ticks().unwrap();
        let mut artwork = std::collections::BTreeSet::new();
        for age in [Age::Ancient, Age::Medieval, Age::Industrial, Age::Modern] {
            for id in [1, 3, 5] {
                let icon = site(Nation::Rome, age, BuildingKind::Farm, id);
                assert!(icon.cell < 16 && artwork.insert(icon));
            }
            for (remaining, progress) in [(ticks, 0.), (ticks / 2, 0.5)] {
                let (frame, fraction) = Sprite::construction(kind, age, remaining).unwrap();
                assert!(frame.cell < 16 && artwork.insert(frame));
                assert!((progress - fraction).abs() < f32::EPSILON);
            }
        }
    }

    #[test]
    fn industrial_towns_change_architecture_but_keep_historic_wonders() {
        for kind in BuildingKind::ALL {
            let old = Sprite::building(kind, Age::Enlightenment);
            let new = Sprite::building(kind, Age::Industrial);
            assert_eq!(old == new, kind == BuildingKind::Wonder);
        }
    }

    #[test]
    fn each_wonder_and_phase_of_construction_has_its_own_illustration() {
        let mut cells = std::collections::BTreeSet::new();
        for icon in WonderKind::ALL
            .map(Sprite::wonder)
            .into_iter()
            .chain([0, 25, 50, 75].map(Sprite::project))
        {
            assert!(icon.cell < 16 && cells.insert(icon));
        }
        assert_eq!(cells.len(), 16);
        assert_eq!(Sprite::project(99), Sprite::project(75));
    }

    #[test]
    fn a_visible_deposit_dwindles_in_four_steps_and_fog_keeps_the_figure_unknown() {
        let mut images = std::collections::BTreeSet::new();
        let full = rise_core::ResourceNode::WILD_STOCK;
        for kind in [
            ResourceKind::Food,
            ResourceKind::Timber,
            ResourceKind::Metal,
        ] {
            for amount in [full, full * 3 / 4, full / 2, 1] {
                assert!(images.insert(Sprite::supply(kind, Some(amount)).unwrap()));
            }
            assert_eq!(Sprite::supply(kind, None), Sprite::supply(kind, Some(full)));
            assert_eq!(
                Sprite::supply(kind, Some(full + 1)),
                Sprite::supply(kind, Some(full))
            );
        }
        for age in Age::ALL {
            let field = Sprite::oil_field(age, 2);
            assert_eq!(field == Sprite::trade(5), age >= Age::Industrial);
        }
        assert_eq!(images.len(), 12);
    }

    #[test]
    fn trade_art_has_a_distinct_illustration_for_every_resource() {
        use rise_core::RareKind::{Dye, Furs, Papyrus, Silk, Silver};
        for (cell, kind) in [Papyrus, Silk, Dye, Furs, Silver].into_iter().enumerate() {
            assert_eq!(Sprite::rare(kind), Sprite::trade(cell as u8));
        }
        assert_eq!(Sprite::deposit(ResourceKind::Oil), Some(Sprite::trade(5)));
    }

    #[test]
    fn every_building_has_its_own_illustration() {
        let mut seen = Vec::new();
        for (index, kind) in BuildingKind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, index);
            let sprite = Sprite::building(kind, Age::Ancient);
            assert!(sprite.cell < 16 && !seen.contains(&sprite));
            seen.push(sprite);
        }
    }
}
