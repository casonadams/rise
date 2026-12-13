use super::{DistrictSite, World, frontier};
use crate::{BuildingKind, EntityId, FactionId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementBlock {
    Locked,
    Water,
    Crossing,
    MissingShore,
    NearbyHarbor { tiles: i32 },
    OutsideBorder,
    Crowded,
    Unexplored,
    CityLimit,
    CitySpacing { tiles: i32 },
    MissingOil,
    MissingForest,
    OutsideDistrict,
    DistrictTaken(EntityId),
}

impl World {
    pub fn hill_mine_cost(&self, owner: FactionId) -> crate::Resources {
        let mut price = self.building_cost(owner, BuildingKind::Mine);
        price.timber -= price.timber / 4;
        price
    }

    fn known_hill(&self, owner: FactionId, (x, y): (i32, i32)) -> bool {
        self.map.terrain_at(x, y) == crate::Terrain::Hill
            && self.visibility_at(owner, x, y) != crate::Visibility::Unexplored
    }

    pub fn site_cost(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> crate::Resources {
        if kind == BuildingKind::Mine && self.known_hill(owner, tile) {
            self.hill_mine_cost(owner)
        } else {
            self.building_cost(owner, kind)
        }
    }

    pub fn hill_mine_sites(&self, owner: FactionId) -> impl Iterator<Item = (i32, i32)> + '_ {
        (1..self.map.height - 1)
            .flat_map(move |y| (1..self.map.width - 1).map(move |x| (x, y)))
            .filter(move |&tile| {
                self.known_hill(owner, tile)
                    && self.can_place_building(owner, BuildingKind::Mine, tile)
            })
    }

    pub fn can_place_building(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> bool {
        self.check_site(owner, kind, tile).is_ok()
    }

    pub fn check_site(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Result<(), PlacementBlock> {
        if self
            .factions
            .get(&owner)
            .is_none_or(|f| !kind.unlocked(f.age, f.tech))
        {
            return Err(PlacementBlock::Locked);
        }
        if self.visibility_at(owner, tile.0, tile.1) == crate::Visibility::Unexplored
            && (kind == BuildingKind::Harbor
                || self.settings.landscape == super::Landscape::Archipelago
                || (kind == BuildingKind::City && self.map.owner_at(tile.0, tile.1) != Some(owner)))
        {
            return Err(PlacementBlock::Unexplored);
        }
        match self.map.terrain_at(tile.0, tile.1) {
            crate::Terrain::Water => return Err(PlacementBlock::Water),
            crate::Terrain::Bridge => return Err(PlacementBlock::Crossing),
            crate::Terrain::Grass | crate::Terrain::Hill | crate::Terrain::Forest => {}
        }
        if !frontier::within_reach(&self.map, owner, kind, tile) {
            return Err(PlacementBlock::OutsideBorder);
        }
        let crowded = self
            .buildings
            .values()
            .map(|b| b.tile)
            .chain(self.construction_tiles())
            .any(|(x, y)| (x - tile.0).abs() < 2 && (y - tile.1).abs() < 2);
        if crowded || self.rare_occupies(tile) || self.landmark_occupies(tile) {
            return Err(PlacementBlock::Crowded);
        }
        self.check_requirements(owner, kind, tile)
    }

    fn check_requirements(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Result<(), PlacementBlock> {
        if kind.one_per_city() {
            return match self.district_site(owner, kind, tile) {
                DistrictSite::Outside => Err(PlacementBlock::OutsideDistrict),
                DistrictSite::Reserved(id) => Err(PlacementBlock::DistrictTaken(id)),
                DistrictSite::Available(_) => Ok(()),
            };
        }
        match kind {
            BuildingKind::City => self.city_site(owner, tile),
            BuildingKind::Harbor => self.harbor_site(owner, tile),
            BuildingKind::OilWell => self
                .can_tap_oil(owner, tile)
                .then_some(())
                .ok_or(PlacementBlock::MissingOil),
            BuildingKind::Woodcutter => self
                .workplace_capacity(kind, tile)
                .filter(|&slots| slots > 0)
                .map(|_| ())
                .ok_or(PlacementBlock::MissingForest),
            BuildingKind::Market
            | BuildingKind::Airfield
            | BuildingKind::Granary
            | BuildingKind::LumberMill
            | BuildingKind::Smelter
            | BuildingKind::Farm
            | BuildingKind::Mine
            | BuildingKind::Barracks
            | BuildingKind::Library
            | BuildingKind::Wonder
            | BuildingKind::Watchtower
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory
            | BuildingKind::Fort => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BuildingKind::{City, Farm, Fort, Woodcutter};
    use PlacementBlock::{CityLimit, Crowded, Locked, MissingForest, OutsideBorder, Water};

    #[test]
    fn only_known_open_hills_offer_a_discount_and_the_site_quote_is_binding() {
        use crate::{Command, Terrain};
        let owner = FactionId(0);
        let mine = BuildingKind::Mine;
        let tile = (8, 10);
        let mut world = World::new_skirmish(91, &["A", "B"]);
        let ground = world.map.index(tile.0, tile.1).unwrap();
        let remote = world.map.index(36, 38).unwrap();
        world.map.tiles[remote] = Terrain::Hill;
        assert_eq!(world.site_cost(owner, mine, (36, 38)).timber, 80);
        assert!(!world.hill_mine_sites(owner).any(|site| site == (36, 38)));
        world.factions.get_mut(&owner).unwrap().resources.timber = 60;
        let build = Command::Build { kind: mine, tile };
        for (terrain, price, bank) in [(Terrain::Grass, 80, 60), (Terrain::Hill, 60, 0)] {
            world.map.tiles[ground] = terrain;
            assert_eq!(world.site_cost(owner, mine, tile).timber, price);
            assert_eq!(
                world.hill_mine_sites(owner).any(|site| site == tile),
                terrain == Terrain::Hill
            );
            assert_eq!(
                world.site_cost(owner, Farm, tile),
                world.building_cost(owner, Farm)
            );
            world.apply_command(owner, &build);
            assert_eq!(world.factions[&owner].resources.timber, bank);
        }
        assert!(
            world
                .buildings
                .values()
                .any(|b| b.kind == mine && b.tile == tile)
        );
        assert!(!world.hill_mine_sites(owner).any(|site| site == tile));
    }

    #[test]
    fn the_validator_distinguishes_civic_research_terrain_and_space() {
        let world = World::new_skirmish(91, &["A", "B"]);
        let owner = FactionId(0);
        for (kind, tile, problem) in [
            (Farm, (8, 10), None),
            (Woodcutter, (8, 10), Some(MissingForest)),
            (City, (16, 8), Some(CityLimit)),
            (Fort, (8, 10), Some(Locked)),
            (Farm, (0, 0), Some(Water)),
            (Farm, (8, 8), Some(Crowded)),
            (Farm, (36, 38), Some(OutsideBorder)),
        ] {
            assert_eq!(
                world.check_site(owner, kind, tile).err(),
                problem,
                "{kind:?} {tile:?}"
            );
            assert_eq!(
                world.can_place_building(owner, kind, tile),
                problem.is_none()
            );
        }
    }
}
