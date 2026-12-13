mod survey;
pub use survey::FrontierSurvey;

use super::{Building, World};
use crate::{BuildingKind, FactionId, Map, Visibility};

pub const FRONTIER_REACH: i32 = 3;
const OIL_REACH: i32 = 2;

pub(super) fn within_reach(
    map: &Map,
    actor: FactionId,
    kind: BuildingKind,
    (x, y): (i32, i32),
) -> bool {
    if let Some(owner) = map.owner_at(x, y) {
        return owner == actor;
    }
    if kind == BuildingKind::City && map.is_passable(x, y) {
        return !map.contested_at(x, y);
    }
    if kind != BuildingKind::Fort || !map.is_passable(x, y) {
        return false;
    }
    (-FRONTIER_REACH..=FRONTIER_REACH).any(|dy| {
        (-FRONTIER_REACH..=FRONTIER_REACH).any(|dx| {
            dx * dx + dy * dy <= FRONTIER_REACH.pow(2)
                && map.owner_at(x + dx, y + dy) == Some(actor)
                && map.same_landmass((x, y), (x + dx, y + dy))
        })
    })
}

#[derive(Clone, Copy)]
struct Claim {
    owner: Option<FactionId>,
    tile: (i32, i32),
    radius: i32,
}

impl Claim {
    fn range_sq(&self, tile: (i32, i32)) -> Option<i32> {
        let distance = (tile.0 - self.tile.0).pow(2) + (tile.1 - self.tile.1).pow(2);
        (distance <= self.radius.pow(2)).then_some(distance)
    }
}

fn territory(map: &Map, tile: (i32, i32), claims: &[Claim]) -> (Option<FactionId>, bool) {
    let mut nearest = i32::MAX;
    let mut owner = None;
    let mut contested = false;
    for claim in claims {
        let Some(distance) = claim
            .range_sq(tile)
            .filter(|_| map.same_landmass(tile, claim.tile))
        else {
            continue;
        };
        if distance < nearest {
            nearest = distance;
            owner = claim.owner;
            contested = false;
        } else if distance == nearest && owner != claim.owner {
            contested = true;
        }
    }
    if contested {
        (None, true)
    } else {
        (owner, false)
    }
}

impl super::Faction {
    pub fn claim_radius(&self, kind: BuildingKind) -> i32 {
        let base = kind.spec().border_radius;
        if base == 0 || self.defeated {
            return 0;
        }
        let charter = if self.council.has(super::Law::FreeCities) {
            super::Law::BORDER_BONUS
        } else {
            0
        };
        base + self.tech.border_bonus() + self.nation.spec().border_bonus + charter
    }
}

impl World {
    fn claim(&self, building: &Building) -> Option<Claim> {
        let faction = self.factions.get(&building.owner)?;
        let radius = building.wonder.map_or_else(
            || faction.claim_radius(building.kind),
            |kind| faction.wonder_benefits(kind).claim_radius,
        );
        if radius == 0 {
            return None;
        }
        let urban = self
            .city_development(building.id)
            .map_or(0, |d| d.tier().border_bonus());
        Some(Claim {
            owner: self.city_usable(building.id).then_some(building.owner),
            tile: building.tile,
            radius: radius + urban,
        })
    }

    pub fn recompute_borders(&mut self) {
        let claims: Vec<_> = self
            .buildings
            .values()
            .filter_map(|b| self.claim(b))
            .collect();
        self.map.owners.fill(None);
        self.map.contested.fill(false);
        for y in 0..self.map.height {
            for x in 0..self.map.width {
                if self.map.is_passable(x, y)
                    && let Some(idx) = self.map.index(x, y)
                {
                    let (owner, contested) = territory(&self.map, (x, y), &claims);
                    self.map.owners[idx] = owner;
                    self.map.contested[idx] = contested;
                }
            }
        }
        self.victory.update_territory(&self.map);
    }

    pub(super) fn seed_oil(&mut self, starts: &[(i32, i32)]) {
        let center = (self.map.width / 2, self.map.height / 2);
        for (i, &(x, y)) in starts.iter().enumerate() {
            let outer = if y == center.1 {
                (x + (x - center.0).signum() * 6, y + 2)
            } else {
                (x + 2, y + (y - center.1).signum() * 6)
            };
            self.reserve_oil(outer, Some(FactionId(i as u8)));
        }
        for offset in [-5, 5] {
            self.reserve_oil((center.0 + offset, center.1 - offset), None);
        }
    }

    fn reserve_oil(&mut self, (x, y): (i32, i32), home: Option<FactionId>) {
        let tile = (-2..=2)
            .flat_map(|dy| (-2..=2).map(move |dx| (x + dx, y + dy)))
            .filter(|&(a, b)| self.map.terrain_at(a, b).is_land() && !self.rare_occupies((a, b)))
            .filter(|&(a, b)| home.is_none_or(|owner| self.map.owner_at(a, b) == Some(owner)))
            .filter(|&(a, b)| {
                self.buildings
                    .values()
                    .all(|s| (a - s.tile.0).abs() >= 2 || (b - s.tile.1).abs() >= 2)
            })
            .filter(|&tile| !self.nodes.values().any(|n| n.pos.to_tile() == tile))
            .filter(|&(a, b)| {
                self.map
                    .oil_fields
                    .iter()
                    .all(|&(i, j)| (a - i).pow(2) + (b - j).pow(2) > 4 * OIL_REACH.pow(2))
            })
            .min_by_key(|&(a, b)| (a - x).pow(2) + (b - y).pow(2));
        if let Some(tile) = tile {
            self.map.oil_fields.push(tile);
        }
    }

    pub fn discovered_oil(&self, viewer: FactionId) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.map
            .oil_fields
            .iter()
            .copied()
            .filter(move |&(x, y)| self.visibility_at(viewer, x, y) != Visibility::Unexplored)
    }

    pub(super) fn can_tap_oil(&self, owner: FactionId, tile: (i32, i32)) -> bool {
        self.discovered_oil(owner).any(|(x, y)| {
            let close = |(a, b): (i32, i32)| (x - a).pow(2) + (y - b).pow(2) <= OIL_REACH.pow(2);
            close(tile)
                && !self
                    .buildings
                    .values()
                    .any(|b| b.kind == BuildingKind::OilWell && close(b.tile))
                && !self.pending_wells().any(close)
        })
    }
}

#[cfg(test)]
mod tests;
