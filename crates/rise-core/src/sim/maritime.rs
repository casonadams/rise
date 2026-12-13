use super::{
    ECONOMY_INTERVAL, Faction, PlacementBlock, RatePeriod, Unit, World, credit_income,
    production_rate, rate_amount,
};
use crate::{BuildingKind, FactionId, Order, ResourceKind, UnitKind, Vec2, Visibility};

const HARBOR_SPACING: i32 = 6;
const FISHING_RATE: i32 = 32;

impl Faction {
    pub fn fishing_rate(&self) -> i32 {
        production_rate(self, ResourceKind::Food, FISHING_RATE, RatePeriod::Window)
    }
}

impl World {
    pub fn available_shoals(&self, owner: FactionId) -> usize {
        self.discovered_shoals(owner)
            .count()
            .saturating_sub(self.unit_commitments(owner, UnitKind::FishingBoat))
    }

    pub(super) fn harbor_site(
        &self,
        owner: FactionId,
        tile: (i32, i32),
    ) -> Result<(), PlacementBlock> {
        if !self.settings.landscape.has_waterways() || self.map.landing(tile).is_none() {
            return Err(PlacementBlock::MissingShore);
        }
        let harbors = self
            .buildings
            .values()
            .filter(|b| b.kind == BuildingKind::Harbor && b.owner == owner)
            .map(|b| b.tile);
        let docks = self
            .construction_sites(owner)
            .filter(|(kind, ..)| *kind == BuildingKind::Harbor)
            .map(|(_, site, _)| site);
        if harbors
            .chain(docks)
            .any(|(x, y)| (x - tile.0).pow(2) + (y - tile.1).pow(2) < HARBOR_SPACING.pow(2))
        {
            return Err(PlacementBlock::NearbyHarbor {
                tiles: HARBOR_SPACING,
            });
        }
        Ok(())
    }

    pub fn coastal_sites(&self, owner: FactionId) -> impl Iterator<Item = (i32, i32)> + '_ {
        (1..self.map.height - 1)
            .flat_map(move |y| (1..self.map.width - 1).map(move |x| (x, y)))
            .filter(move |&(x, y)| {
                self.map.owner_at(x, y) == Some(owner) && self.map.landing((x, y)).is_some()
            })
            .filter(move |&tile| self.can_place_building(owner, BuildingKind::Harbor, tile))
    }

    pub fn discovered_shoals(&self, viewer: FactionId) -> impl Iterator<Item = Vec2> + '_ {
        self.map
            .shoals
            .iter()
            .copied()
            .filter(move |&(x, y)| self.visibility_at(viewer, x, y) != Visibility::Unexplored)
            .map(|(x, y)| Vec2::from_tile(x, y))
    }

    pub fn fishing_boat_at(&self, owner: FactionId, shoal: Vec2) -> Option<&Unit> {
        self.units
            .values()
            .find(|u| u.owner == owner && u.hp > 0 && u.order == Order::Fish(shoal))
    }

    pub(super) fn start_fishing(&mut self, boat: &Unit) {
        let target = self
            .discovered_shoals(boat.owner)
            .filter(|&pos| self.fishing_boat_at(boat.owner, pos).is_none())
            .min_by_key(|&pos| (boat.pos.distance_sq(pos), pos));
        if let Some(pos) = target
            && let Some(vessel) = self.units.get_mut(&boat.id)
        {
            vessel.order = Order::Fish(pos);
        }
    }

    pub(super) fn step_fishing(&mut self, boat: &Unit, shoal: Vec2) {
        if boat.pos != shoal {
            self.advance_toward(boat, shoal);
            return;
        }
        if self.tick.0.is_multiple_of(ECONOMY_INTERVAL)
            && let Some(faction) = self.factions.get_mut(&boat.owner)
        {
            credit_income(
                faction,
                &mut self.income,
                ResourceKind::Food,
                rate_amount(faction.fishing_rate(), self.tick),
                self.tick,
            );
        }
    }
}
#[cfg(test)]
mod tests;
