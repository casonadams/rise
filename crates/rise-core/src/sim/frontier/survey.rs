use super::{BuildingKind, Claim, FactionId, Visibility, World};
use crate::sim::Landscape;

type Tile = (i32, i32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontierSurvey {
    tiles: Vec<Tile>,
    pub first_on_island: bool,
    pub unseen: usize,
    pub landmarks: usize,
    pub rare_goods: usize,
    pub oil: usize,
}

impl FrontierSurvey {
    /// Known neutral ground in reach. Rival and disputed tiles are excluded.
    pub fn open_tiles(&self) -> &[Tile] {
        &self.tiles
    }

    pub fn includes(&self, tile: Tile) -> bool {
        self.tiles.binary_search(&tile).is_ok()
    }
}

impl World {
    pub fn frontier_survey(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: Tile,
    ) -> Option<FrontierSurvey> {
        if !matches!(kind, BuildingKind::City | BuildingKind::Fort)
            || !self.can_survey(owner, tile)
            || !self.can_place_building(owner, kind, tile)
        {
            return None;
        }
        let radius = self.factions.get(&owner)?.claim_radius(kind);
        let claim = Claim {
            owner: Some(owner),
            tile,
            radius,
        };
        let (tiles, unseen) = self.survey_ground(owner, claim);
        let contains = |t| tiles.binary_search(&t).is_ok();
        Some(FrontierSurvey {
            unseen,
            first_on_island: kind == BuildingKind::City && self.new_island(owner, tile),
            oil: self
                .discovered_oil(owner)
                .filter(|&site| contains(site))
                .count(),
            rare_goods: self
                .discovered_rares(owner)
                .filter(|site| contains(site.pos.to_tile()))
                .count(),
            landmarks: self
                .known_landmarks(owner)
                .filter(|(site, _)| contains(site.pos.to_tile()))
                .count(),
            tiles,
        })
    }

    fn survey_ground(&self, owner: FactionId, claim: Claim) -> (Vec<Tile>, usize) {
        let (x, y) = claim.tile;
        let mut open = Vec::new();
        let mut unseen = 0;
        for i in (x - claim.radius).max(0)..=(x + claim.radius).min(self.map.width - 1) {
            for j in (y - claim.radius).max(0)..=(y + claim.radius).min(self.map.height - 1) {
                let t = (i, j);
                if claim.range_sq(t).is_none() {
                    continue;
                }
                if !self.can_survey(owner, t) {
                    unseen += 1;
                } else if self.map.owner_at(i, j).is_none()
                    && !self.map.contested_at(i, j)
                    && self.map.same_landmass(t, claim.tile)
                {
                    open.push(t);
                }
            }
        }
        (open, unseen)
    }

    fn can_survey(&self, owner: FactionId, (x, y): Tile) -> bool {
        match self.visibility_at(owner, x, y) {
            Visibility::Visible => true,
            Visibility::Explored => self.is_free_play(),
            Visibility::Unexplored => false,
        }
    }

    fn new_island(&self, owner: FactionId, tile: Tile) -> bool {
        self.settings.landscape == Landscape::Archipelago
            && !self
                .buildings
                .values()
                .filter(|b| b.kind == BuildingKind::City && b.owner == owner)
                .map(|b| b.tile)
                .chain(
                    self.construction_sites(owner)
                        .filter(|&(k, _, _)| k == BuildingKind::City)
                        .map(|(_, site, _)| site),
                )
                .any(|other| self.map.same_landmass(tile, other))
    }
}
