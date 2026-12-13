use serde::{Deserialize, Serialize};

use crate::fixed::{FIXED_SCALE, Vec2};
use crate::tech::{TechLevels, TechTrack};
use crate::wonder::WonderKind;

pub const TICKS_PER_SECOND: u32 = 20;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FactionId(pub u8);

impl FactionId {
    pub fn seat_number(self) -> u16 {
        u16::from(self.0) + 1
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(pub u32);

#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub struct Tick(pub u64);

impl Tick {
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Age {
    Ancient,
    Classical,
    Medieval,
    Gunpowder,
    Enlightenment,
    Industrial,
    Modern,
    Information,
}

impl Age {
    pub const ALL: [Self; 8] = [
        Self::Ancient,
        Self::Classical,
        Self::Medieval,
        Self::Gunpowder,
        Self::Enlightenment,
        Self::Industrial,
        Self::Modern,
        Self::Information,
    ];

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Ancient => Some(Self::Classical),
            Self::Classical => Some(Self::Medieval),
            Self::Medieval => Some(Self::Gunpowder),
            Self::Gunpowder => Some(Self::Enlightenment),
            Self::Enlightenment => Some(Self::Industrial),
            Self::Industrial => Some(Self::Modern),
            Self::Modern => Some(Self::Information),
            Self::Information => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ancient => "Ancient Age",
            Self::Classical => "Classical Age",
            Self::Medieval => "Medieval Age",
            Self::Gunpowder => "Gunpowder Age",
            Self::Enlightenment => "Enlightenment Age",
            Self::Industrial => "Industrial Age",
            Self::Modern => "Modern Age",
            Self::Information => "Information Age",
        }
    }

    pub const fn advance_cost(self) -> Option<Resources> {
        match self {
            Self::Ancient => Some(Resources::new(250, 0, 0, 0, 0, 0)),
            Self::Classical => Some(Resources::new(350, 250, 150, 200, 200, 0)),
            Self::Medieval => Some(Resources::new(500, 350, 300, 350, 350, 0)),
            Self::Gunpowder => Some(Resources::new(700, 450, 450, 500, 500, 0)),
            Self::Enlightenment => Some(Resources::new(900, 600, 600, 700, 700, 0)),
            Self::Industrial => Some(Resources::new(1200, 750, 800, 900, 900, 200)),
            Self::Modern => Some(Resources::new(1500, 900, 1000, 1200, 1200, 500)),
            Self::Information => None,
        }
    }

    pub const fn combat_percent(self) -> i32 {
        100 + (self as i32) * 15
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    Food,
    Timber,
    Metal,
    Wealth,
    Knowledge,
    Oil,
}

impl ResourceKind {
    pub const ALL: [Self; 6] = [
        Self::Food,
        Self::Timber,
        Self::Metal,
        Self::Wealth,
        Self::Knowledge,
        Self::Oil,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Food => "Food",
            Self::Timber => "Timber",
            Self::Metal => "Metal",
            Self::Wealth => "Wealth",
            Self::Knowledge => "Knowledge",
            Self::Oil => "Oil",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Resources {
    pub food: i32,
    pub timber: i32,
    pub metal: i32,
    pub wealth: i32,
    pub knowledge: i32,
    pub oil: i32,
}

impl Resources {
    pub const fn amount(self, kind: ResourceKind) -> i32 {
        match kind {
            ResourceKind::Food => self.food,
            ResourceKind::Timber => self.timber,
            ResourceKind::Metal => self.metal,
            ResourceKind::Wealth => self.wealth,
            ResourceKind::Knowledge => self.knowledge,
            ResourceKind::Oil => self.oil,
        }
    }

    pub const fn new(
        food: i32,
        timber: i32,
        metal: i32,
        wealth: i32,
        knowledge: i32,
        oil: i32,
    ) -> Self {
        Self {
            food,
            timber,
            metal,
            wealth,
            knowledge,
            oil,
        }
    }

    pub const fn starting() -> Self {
        Self::new(300, 250, 100, 150, 50, 0)
    }

    pub const fn can_afford(self, cost: Self) -> bool {
        self.food >= cost.food
            && self.timber >= cost.timber
            && self.metal >= cost.metal
            && self.wealth >= cost.wealth
            && self.knowledge >= cost.knowledge
            && self.oil >= cost.oil
    }

    pub fn spend(&mut self, cost: Self) -> bool {
        if !self.can_afford(cost) {
            return false;
        }
        self.food -= cost.food;
        self.timber -= cost.timber;
        self.metal -= cost.metal;
        self.wealth -= cost.wealth;
        self.knowledge -= cost.knowledge;
        self.oil -= cost.oil;
        true
    }

    pub(crate) const fn scaled_percent(self, pct: i32) -> Self {
        Self::new(
            self.food * pct / 100,
            self.timber * pct / 100,
            self.metal * pct / 100,
            self.wealth * pct / 100,
            self.knowledge * pct / 100,
            self.oil * pct / 100,
        )
    }

    pub(crate) fn refund(&mut self, price: Self) {
        for kind in ResourceKind::ALL {
            self.add_kind(kind, price.amount(kind));
        }
    }

    pub fn add_kind(&mut self, kind: ResourceKind, amount: i32) {
        match kind {
            ResourceKind::Food => self.food += amount,
            ResourceKind::Timber => self.timber += amount,
            ResourceKind::Metal => self.metal += amount,
            ResourceKind::Wealth => self.wealth += amount,
            ResourceKind::Knowledge => self.knowledge += amount,
            ResourceKind::Oil => self.oil += amount,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    Citizen,
    Hoplite,
    Slinger,
    Cavalry,
    Siege,
    SupplyWagon,
    Scout,
    Caravan,
    Merchant,
    FishingBoat,
    Warship,
    TradeShip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitSpec {
    pub label: &'static str,
    pub cost: Resources,
    pub max_hp: i32,
    pub attack: i32,
    pub building_damage_pct: i32,
    pub range: i32,
    pub speed_per_tick: i32,
    pub cooldown_ticks: u16,
    pub train_ticks: u16,
    pub pop_cost: u16,
    pub vision_radius: i32,
}

const UNIT_SPECS: [UnitSpec; UnitKind::ALL.len()] = [
    UnitSpec {
        label: "Citizen",
        cost: Resources::new(50, 0, 0, 0, 0, 0),
        max_hp: 45,
        attack: 4,
        building_damage_pct: 100,
        range: FIXED_SCALE,
        speed_per_tick: 120,
        cooldown_ticks: 24,
        train_ticks: 60,
        pop_cost: 1,
        vision_radius: 6,
    },
    UnitSpec {
        label: "Hoplite",
        cost: Resources::new(40, 20, 15, 0, 0, 0),
        max_hp: 110,
        attack: 14,
        building_damage_pct: 100,
        range: FIXED_SCALE,
        speed_per_tick: 110,
        cooldown_ticks: 20,
        train_ticks: 70,
        pop_cost: 1,
        vision_radius: 7,
    },
    UnitSpec {
        label: "Slinger",
        cost: Resources::new(30, 35, 0, 0, 0, 0),
        max_hp: 65,
        attack: 11,
        building_damage_pct: 75,
        range: FIXED_SCALE * 5,
        speed_per_tick: 125,
        cooldown_ticks: 22,
        train_ticks: 65,
        pop_cost: 1,
        vision_radius: 8,
    },
    UnitSpec {
        label: "Light Horse",
        cost: Resources::new(70, 0, 30, 20, 0, 0),
        max_hp: 150,
        attack: 18,
        building_damage_pct: 100,
        range: FIXED_SCALE + 200,
        speed_per_tick: 175,
        cooldown_ticks: 18,
        train_ticks: 90,
        pop_cost: 2,
        vision_radius: 10,
    },
    UnitSpec {
        label: "Catapult",
        cost: Resources::new(0, 100, 75, 40, 0, 0),
        max_hp: 140,
        attack: 22,
        building_damage_pct: 250,
        range: FIXED_SCALE * 7,
        speed_per_tick: 75,
        cooldown_ticks: 40,
        train_ticks: 110,
        pop_cost: 2,
        vision_radius: 9,
    },
    UnitSpec {
        label: "Supply Wagon",
        cost: Resources::new(60, 60, 0, 40, 0, 0),
        max_hp: 120,
        attack: 0,
        building_damage_pct: 0,
        range: FIXED_SCALE,
        speed_per_tick: 115,
        cooldown_ticks: 30,
        train_ticks: 80,
        pop_cost: 1,
        vision_radius: 7,
    },
    UnitSpec {
        label: "Scout",
        cost: Resources::new(0, 50, 0, 40, 0, 0),
        max_hp: 50,
        attack: 0,
        building_damage_pct: 0,
        range: 0,
        speed_per_tick: 135,
        cooldown_ticks: 0,
        train_ticks: 240,
        pop_cost: 1,
        vision_radius: 4,
    },
    UnitSpec {
        label: "Caravan",
        cost: Resources::new(10, 30, 0, 0, 0, 0),
        max_hp: 90,
        attack: 0,
        building_damage_pct: 0,
        range: 0,
        speed_per_tick: 105,
        cooldown_ticks: 0,
        train_ticks: 208,
        pop_cost: 1,
        vision_radius: 3,
    },
    UnitSpec {
        label: "Merchant",
        cost: Resources::new(0, 30, 0, 10, 0, 0),
        max_hp: 90,
        attack: 0,
        building_damage_pct: 0,
        range: 0,
        speed_per_tick: 90,
        cooldown_ticks: 0,
        train_ticks: 208,
        pop_cost: 1,
        vision_radius: 3,
    },
    UnitSpec {
        label: "Fishing Boat",
        cost: Resources::new(0, 50, 0, 0, 0, 0),
        max_hp: 80,
        attack: 0,
        building_damage_pct: 0,
        range: 0,
        speed_per_tick: 115,
        cooldown_ticks: 0,
        train_ticks: 200,
        pop_cost: 1,
        vision_radius: 6,
    },
    UnitSpec {
        label: "Galley",
        cost: Resources::new(0, 85, 30, 30, 0, 0),
        max_hp: 210,
        attack: 15,
        building_damage_pct: 80,
        range: 5 * FIXED_SCALE,
        speed_per_tick: 155,
        cooldown_ticks: 23,
        train_ticks: 330,
        pop_cost: 2,
        vision_radius: 9,
    },
    UnitSpec {
        label: "Trade Ship",
        cost: Resources::new(20, 60, 0, 20, 0, 0),
        max_hp: 140,
        attack: 0,
        building_damage_pct: 0,
        range: 0,
        speed_per_tick: 120,
        cooldown_ticks: 0,
        train_ticks: 260,
        pop_cost: 1,
        vision_radius: 5,
    },
];

const ERA_LABELS: [[&str; Age::ALL.len()]; UnitKind::ALL.len()] = [
    ["Citizen"; Age::ALL.len()],
    [
        "Hoplite",
        "Hoplite",
        "Pikeman",
        "Musketeer",
        "Musketeer",
        "Rifleman",
        "Infantry",
        "Infantry",
    ],
    [
        "Slinger",
        "Archer",
        "Crossbowman",
        "Skirmisher",
        "Skirmisher",
        "Machine Gun",
        "Machine Gun",
        "Machine Gun",
    ],
    [
        "Light Horse",
        "Light Horse",
        "Knight",
        "Cuirassier",
        "Cuirassier",
        "Armored Car",
        "Main Tank",
        "Main Tank",
    ],
    [
        "Catapult",
        "Catapult",
        "Trebuchet",
        "Bombard",
        "Cannon",
        "Artillery",
        "Howitzer",
        "Rocket Art.",
    ],
    [
        "Supply Wagon",
        "Supply Wagon",
        "Supply Wagon",
        "Supply Wagon",
        "Supply Wagon",
        "Supply Truck",
        "Supply Truck",
        "Supply Truck",
    ],
    ["Scout"; 8],
    ["Caravan"; 8],
    ["Merchant"; 8],
    [
        "Fishing Boat",
        "Fishing Boat",
        "Fishing Boat",
        "Fishing Boat",
        "Fishing Boat",
        "Trawler",
        "Trawler",
        "Trawler",
    ],
    [
        "Galley", "Galley", "Galleon", "Galleon", "Galleon", "Cruiser", "Corvette", "Corvette",
    ],
    [
        "Trade Ship",
        "Trade Ship",
        "Trade Ship",
        "Trade Ship",
        "Trade Ship",
        "Freighter",
        "Freighter",
        "Freighter",
    ],
];

impl UnitKind {
    pub const ALL: [Self; 12] = [
        Self::Citizen,
        Self::Hoplite,
        Self::Slinger,
        Self::Cavalry,
        Self::Siege,
        Self::SupplyWagon,
        Self::Scout,
        Self::Caravan,
        Self::Merchant,
        Self::FishingBoat,
        Self::Warship,
        Self::TradeShip,
    ];
    pub const fn spec(self) -> UnitSpec {
        UNIT_SPECS[self as usize]
    }

    pub const fn can_escort(self) -> bool {
        self.is_combatant() || matches!(self, Self::SupplyWagon)
    }

    pub const fn trade_terminal(self) -> Option<BuildingKind> {
        match self {
            Self::Caravan => Some(BuildingKind::City),
            Self::TradeShip => Some(BuildingKind::Harbor),
            Self::Citizen
            | Self::Hoplite
            | Self::Slinger
            | Self::Cavalry
            | Self::Siege
            | Self::SupplyWagon
            | Self::Scout
            | Self::Merchant
            | Self::FishingBoat
            | Self::Warship => None,
        }
    }

    pub const fn is_vessel(self) -> bool {
        matches!(self, Self::FishingBoat | Self::TradeShip | Self::Warship)
    }

    pub const fn is_combatant(self) -> bool {
        matches!(
            self,
            Self::Hoplite | Self::Slinger | Self::Cavalry | Self::Siege | Self::Warship
        )
    }

    pub const fn is_land_combatant(self) -> bool {
        self.is_combatant() && !self.is_vessel()
    }

    pub const fn counter_percent(self, target: Self) -> i32 {
        if matches!(
            (self, target),
            (Self::Hoplite, Self::Cavalry)
                | (Self::Cavalry, Self::Slinger | Self::Siege)
                | (Self::Slinger, Self::Hoplite)
        ) {
            150
        } else if matches!(self, Self::Warship) && target.is_vessel() {
            135
        } else {
            100
        }
    }

    pub const fn era_label(self, age: Age) -> &'static str {
        ERA_LABELS[self as usize][age as usize]
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BuildingKind {
    City,
    Farm,
    Woodcutter,
    Mine,
    Barracks,
    Library,
    Wonder,
    Market,
    Watchtower,
    Stable,
    SiegeFactory,
    Granary,
    LumberMill,
    Smelter,
    Fort,
    OilWell,
    Harbor,
    Airfield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingSpec {
    pub label: &'static str,
    pub cost: Resources,
    pub max_hp: i32,
    pub footprint: i32,
    pub border_radius: i32,
    pub pop_cap: u16,
    pub vision_radius: i32,
    pub passive_yield: Option<(ResourceKind, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingAttackSpec {
    pub damage: i32,
    pub range: i32,
    pub cooldown_ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingRequirement {
    pub age: Age,
    pub track: TechTrack,
    pub level: u8,
}

impl BuildingRequirement {
    pub const fn new(age: Age, track: TechTrack, level: u8) -> Self {
        Self { age, track, level }
    }

    pub fn met(self, age: Age, tech: TechLevels) -> bool {
        age >= self.age && tech.level(self.track) >= self.level
    }
}

const BUILDING_SPECS: [BuildingSpec; 18] = [
    BuildingSpec {
        label: "City",
        cost: Resources::new(10, 10, 0, 0, 0, 0),
        max_hp: 1200,
        footprint: 3,
        border_radius: 10,
        pop_cap: 25,
        vision_radius: 12,
        passive_yield: Some((ResourceKind::Wealth, 2)),
    },
    BuildingSpec {
        label: "Farm",
        cost: Resources::new(0, 60, 0, 0, 0, 0),
        max_hp: 250,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Woodcutter Camp",
        cost: Resources::new(0, 50, 0, 0, 0, 0),
        max_hp: 250,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Mine",
        cost: Resources::new(0, 80, 0, 0, 0, 0),
        max_hp: 300,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: Some((ResourceKind::Metal, 4)),
    },
    BuildingSpec {
        label: "Barracks",
        cost: Resources::new(0, 120, 30, 0, 0, 0),
        max_hp: 550,
        footprint: 2,
        border_radius: 3,
        pop_cap: 5,
        vision_radius: 8,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Library",
        cost: Resources::new(0, 100, 0, 80, 0, 0),
        max_hp: 400,
        footprint: 2,
        border_radius: 2,
        pop_cap: 0,
        vision_radius: 7,
        passive_yield: Some((ResourceKind::Knowledge, 4)),
    },
    BuildingSpec {
        label: "Wonder",
        cost: Resources::new(200, 250, 100, 150, 0, 0),
        max_hp: 1500,
        footprint: 3,
        border_radius: 4,
        pop_cap: 5,
        vision_radius: 10,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Market",
        cost: Resources::new(0, 80, 0, 0, 0, 0),
        max_hp: 1200,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 6,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Watchtower",
        cost: Resources::new(0, 90, 30, 0, 0, 0),
        max_hp: 450,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 7,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Stable",
        cost: Resources::new(0, 120, 30, 0, 0, 0),
        max_hp: 550,
        footprint: 2,
        border_radius: 3,
        pop_cap: 5,
        vision_radius: 8,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Siege Factory",
        cost: Resources::new(0, 150, 50, 0, 0, 0),
        max_hp: 550,
        footprint: 2,
        border_radius: 3,
        pop_cap: 5,
        vision_radius: 8,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Granary",
        cost: Resources::new(0, 80, 0, 20, 0, 0),
        max_hp: 380,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Lumber Mill",
        cost: Resources::new(70, 0, 0, 20, 0, 0),
        max_hp: 380,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Smelter",
        cost: Resources::new(0, 100, 0, 50, 0, 0),
        max_hp: 480,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 5,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Fort",
        cost: Resources::new(0, 160, 110, 60, 0, 0),
        max_hp: 1000,
        footprint: 3,
        border_radius: 6,
        pop_cap: 5,
        vision_radius: 10,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Oil Well",
        cost: Resources::new(0, 120, 80, 60, 0, 0),
        max_hp: 550,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 4,
        passive_yield: Some((ResourceKind::Oil, 3)),
    },
    BuildingSpec {
        label: "Harbor",
        cost: Resources::new(0, 90, 0, 30, 0, 0),
        max_hp: 670,
        footprint: 2,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 10,
        passive_yield: None,
    },
    BuildingSpec {
        label: "Airfield",
        cost: Resources::new(0, 135, 100, 80, 0, 0),
        max_hp: 740,
        footprint: 3,
        border_radius: 0,
        pop_cap: 0,
        vision_radius: 9,
        passive_yield: None,
    },
];

impl BuildingKind {
    pub const ALL: [Self; BUILDING_SPECS.len()] = [
        Self::City,
        Self::Farm,
        Self::Woodcutter,
        Self::Mine,
        Self::Barracks,
        Self::Library,
        Self::Wonder,
        Self::Market,
        Self::Watchtower,
        Self::Stable,
        Self::SiegeFactory,
        Self::Granary,
        Self::LumberMill,
        Self::Smelter,
        Self::Fort,
        Self::OilWell,
        Self::Harbor,
        Self::Airfield,
    ];

    pub const fn spec(self) -> BuildingSpec {
        BUILDING_SPECS[self as usize]
    }

    pub const fn attack_spec(self) -> Option<BuildingAttackSpec> {
        if matches!(self, Self::Fort) {
            Some(BuildingAttackSpec {
                damage: 20,
                range: FIXED_SCALE * 7,
                cooldown_ticks: 20,
            })
        } else if matches!(self, Self::Watchtower) {
            Some(BuildingAttackSpec {
                damage: 12,
                range: FIXED_SCALE * 6,
                cooldown_ticks: 24,
            })
        } else {
            None
        }
    }

    pub const fn worker_resource(self) -> Option<ResourceKind> {
        match self {
            Self::Farm => Some(ResourceKind::Food),
            Self::Woodcutter => Some(ResourceKind::Timber),
            Self::City
            | Self::Mine
            | Self::Barracks
            | Self::Library
            | Self::Wonder
            | Self::Market
            | Self::Watchtower
            | Self::Stable
            | Self::SiegeFactory
            | Self::Granary
            | Self::LumberMill
            | Self::Smelter
            | Self::Fort
            | Self::OilWell
            | Self::Harbor
            | Self::Airfield => None,
        }
    }

    pub const fn construction_ticks(self) -> Option<u32> {
        let seconds = match self {
            Self::City => 40,
            Self::Market => 28,
            Self::Watchtower => 14,
            Self::Granary | Self::LumberMill | Self::Smelter => 12,
            Self::Fort => 26,
            Self::OilWell => 16,
            Self::Harbor => 18,
            Self::Airfield => 24,
            Self::Farm
            | Self::Woodcutter
            | Self::Mine
            | Self::Barracks
            | Self::Library
            | Self::Wonder
            | Self::Stable
            | Self::SiegeFactory => return None,
        };
        Some(seconds * TICKS_PER_SECOND)
    }

    pub const fn requires_builder(self) -> bool {
        self.construction_ticks().is_some()
    }

    pub const fn requirement(self) -> Option<BuildingRequirement> {
        use BuildingRequirement as Req;
        match self {
            Self::Stable => Some(Req::new(Age::Classical, TechTrack::Military, 1)),
            Self::SiegeFactory => Some(Req::new(Age::Classical, TechTrack::Military, 2)),
            Self::Granary | Self::LumberMill => {
                Some(Req::new(Age::Classical, TechTrack::Science, 1))
            }
            Self::Smelter => Some(Req::new(Age::Medieval, TechTrack::Science, 2)),
            Self::Fort => Some(Req::new(Age::Medieval, TechTrack::Military, 2)),
            Self::OilWell => Some(Req::new(Age::Industrial, TechTrack::Science, 2)),
            Self::Airfield => Some(Req::new(Age::Industrial, TechTrack::Science, 3)),
            Self::Market | Self::Harbor => Some(Req::new(Age::Ancient, TechTrack::Commerce, 1)),
            Self::City
            | Self::Farm
            | Self::Woodcutter
            | Self::Mine
            | Self::Barracks
            | Self::Library
            | Self::Wonder
            | Self::Watchtower => None,
        }
    }

    pub fn unlocked(self, age: Age, tech: TechLevels) -> bool {
        self.requirement().is_none_or(|req| req.met(age, tech))
    }

    pub fn trains_units(self) -> bool {
        UnitKind::ALL.into_iter().any(|unit| self.can_train(unit))
    }

    pub const fn can_train(self, unit: UnitKind) -> bool {
        matches!(
            (self, unit),
            (Self::City, UnitKind::Citizen)
                | (Self::Market, UnitKind::Caravan | UnitKind::Merchant)
                | (
                    Self::Harbor,
                    UnitKind::FishingBoat | UnitKind::TradeShip | UnitKind::Warship
                )
                | (
                    Self::Barracks,
                    UnitKind::Hoplite | UnitKind::Slinger | UnitKind::Scout
                )
                | (Self::Stable, UnitKind::Cavalry)
                | (Self::SiegeFactory, UnitKind::Siege | UnitKind::SupplyWagon)
        )
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRoute {
    pub origin: EntityId,
    pub destination: EntityId,
    pub leg: TradeLeg,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeLeg {
    Approach,
    FirstOutbound,
    FirstReturn,
    Outbound,
    Inbound,
}

impl TradeLeg {
    pub const fn established(self) -> bool {
        matches!(self, Self::Inbound | Self::Outbound)
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Approach => Self::FirstOutbound,
            Self::FirstOutbound => Self::FirstReturn,
            Self::FirstReturn | Self::Inbound => Self::Outbound,
            Self::Outbound => Self::Inbound,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MerchantDeployment {
    Approaching,
    SettingUp(u16),
    Trading,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerAssignment {
    Work(EntityId),
    Gather(EntityId),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maneuver {
    Hold,
    Patrol(Vec2),
    Escort(EntityId),
    Explore,
    Repair(EntityId),
    Recover,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duty {
    Holding,
    Patrolling { home: Vec2, destination: Vec2 },
    Escorting(EntityId),
    Exploring(Vec2),
    Repairing(EntityId),
    Recovering(EntityId),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Idle,
    Duty(Duty),
    MoveTo(Vec2),
    Attack(EntityId),
    Gather(EntityId),
    Work(EntityId),
    Construct,
    Garrison {
        city: EntityId,
        resume: Option<WorkerAssignment>,
    },
    Trade(TradeRoute),
    Fish(Vec2),
    DeployMerchant {
        site: EntityId,
        deployment: MerchantDeployment,
    },
    AttackMove {
        destination: Vec2,
        target: Option<EntityId>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Manage(ManagementOrder),
    Move {
        units: Vec<EntityId>,
        target: Vec2,
    },
    Attack {
        units: Vec<EntityId>,
        target: EntityId,
    },
    Gather {
        units: Vec<EntityId>,
        node: EntityId,
    },
    Train {
        building: EntityId,
        kind: UnitKind,
    },
    Build {
        kind: BuildingKind,
        tile: (i32, i32),
    },
    BuildWonder {
        kind: WonderKind,
        tile: (i32, i32),
    },
    SetRally {
        building: EntityId,
        target: Vec2,
    },
    Research(ResearchOrder),
    AdvanceAge,
    Work {
        units: Vec<EntityId>,
        building: EntityId,
    },
    Construct {
        builder: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    },
    DeployMerchant {
        merchant: EntityId,
        site: EntityId,
    },
    AttackMove {
        units: Vec<EntityId>,
        target: Vec2,
    },
    Shelter {
        city: EntityId,
        order: ShelterOrder,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchProject {
    Technology(TechTrack),
    AdvanceTo(Age),
    Allegiance,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    Buy(ResourceKind),
    Sell(ResourceKind),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionOrder {
    ClearRally,
    Repeat(UnitKind),
    FinishQueue,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ManagementOrder {
    March {
        units: Vec<EntityId>,
        plan: crate::sim::March,
    },
    Council(crate::sim::CouncilOrder),
    Production {
        building: EntityId,
        order: ProductionOrder,
    },
    Aid {
        recipient: FactionId,
        resource: ResourceKind,
    },
    Assign {
        units: Vec<EntityId>,
        maneuver: Maneuver,
    },
    CancelTraining(EntityId),
    CancelResearch(ResearchProject),
    Trade(Exchange),
    Stop(Vec<EntityId>),
    Staff(Staffing),
    Dispatch(crate::sim::FlightPlan),
    Envoy(crate::sim::EnvoyOrder),
    Team(crate::sim::TeamOrder),
    Route(crate::sim::RouteOrder),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staffing {
    Fill(EntityId),
    Release(EntityId),
    NewSite {
        citizen: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    },
    Assist {
        citizen: EntityId,
        tile: (i32, i32),
    },
}

impl Command {
    pub const fn assist(citizen: EntityId, tile: (i32, i32)) -> Self {
        Self::Manage(ManagementOrder::Staff(Staffing::Assist { citizen, tile }))
    }

    pub fn assign(units: Vec<EntityId>, maneuver: Maneuver) -> Self {
        Self::Manage(ManagementOrder::Assign { units, maneuver })
    }

    pub const fn research(track: TechTrack) -> Self {
        Self::Research(ResearchOrder::Library(track))
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchOrder {
    Library(TechTrack),
    Allegiance { tower: EntityId },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ShelterOrder {
    Enter(Vec<EntityId>),
    Release,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_counters_follow_rock_paper_scissors_triangle() {
        let cases = [
            (UnitKind::Hoplite, UnitKind::Cavalry, 150),
            (UnitKind::Cavalry, UnitKind::Slinger, 150),
            (UnitKind::Slinger, UnitKind::Hoplite, 150),
            (UnitKind::Hoplite, UnitKind::Hoplite, 100),
            (UnitKind::Citizen, UnitKind::Cavalry, 100),
        ];
        for (attacker, defender, expected) in cases {
            assert_eq!(attacker.counter_percent(defender), expected);
        }
    }

    #[test]
    fn era_labels_and_combat_scaling_progress_across_ages() {
        assert_eq!(UnitKind::Cavalry.era_label(Age::Ancient), "Light Horse");
        assert_eq!(UnitKind::Cavalry.era_label(Age::Medieval), "Knight");
        assert_eq!(UnitKind::Cavalry.era_label(Age::Modern), "Main Tank");
        assert!(Age::Modern.combat_percent() > Age::Ancient.combat_percent());
    }
}
