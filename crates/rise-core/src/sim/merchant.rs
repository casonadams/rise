use super::{ECONOMY_INTERVAL, ResearchProject, Unit, World, credit_income, rate_amount};
use crate::rare::{RareKind, RareSite};
use crate::types::{EntityId, FactionId, MerchantDeployment, Order, TICKS_PER_SECOND, UnitKind};
use crate::{FIXED_SCALE, Rng, Vec2, Visibility};

const DEPLOY_TICKS: u16 = 10 * TICKS_PER_SECOND as u16;
const DEPLOY_REACH_SQ: i64 = (FIXED_SCALE as i64).pow(2);

impl World {
    pub(super) fn seed_rares(&mut self, starts: &[(i32, i32)], rng: &mut Rng) {
        let kinds = RareKind::ALL;
        let offset = rng.below(kinds.len());
        for (i, &start) in starts.iter().enumerate() {
            self.place_start_rare(kinds[(offset + i) % kinds.len()], start);
        }
        for kind in kinds {
            for _ in 0..32 {
                let tile = (
                    rng.range_i32(8, self.map.width - 8),
                    rng.range_i32(8, self.map.height - 8),
                );
                if self.place_rare(kind, tile) {
                    break;
                }
            }
        }
    }

    fn place_start_rare(&mut self, kind: RareKind, (x, y): (i32, i32)) {
        let dx = if x < self.map.width / 2 { 1 } else { -1 };
        let dy = if y < self.map.height / 2 { 1 } else { -1 };
        for (a, b) in [(6, 4), (6, 5), (7, 4), (7, 5)] {
            if self.place_rare(kind, (x + a * dx, y + b * dy)) {
                return;
            }
        }
    }

    fn place_rare(&mut self, kind: RareKind, tile: (i32, i32)) -> bool {
        if !self.map.terrain_at(tile.0, tile.1).is_land()
            || self.rare_occupies(tile)
            || self.buildings.values().any(|b| b.tile == tile)
            || self.nodes.values().any(|node| node.pos.to_tile() == tile)
        {
            return false;
        }
        let id = self.alloc_id();
        self.rare_sites.insert(
            id,
            RareSite {
                id,
                kind,
                pos: Vec2::from_tile(tile.0, tile.1),
            },
        );
        true
    }

    pub(super) fn rare_occupies(&self, tile: (i32, i32)) -> bool {
        self.rare_sites
            .values()
            .any(|site| site.pos.to_tile() == tile)
    }

    fn rare_discovered(&self, viewer: FactionId, site: &RareSite) -> bool {
        let (x, y) = site.pos.to_tile();
        self.visibility_at(viewer, x, y) != Visibility::Unexplored
    }

    pub fn discovered_rares(&self, viewer: FactionId) -> impl Iterator<Item = &RareSite> {
        self.rare_sites
            .values()
            .filter(move |site| self.rare_discovered(viewer, site))
    }

    pub fn merchant_assignment(&self, id: EntityId) -> Option<(RareKind, MerchantDeployment)> {
        let Order::DeployMerchant { site, deployment } = self.units.get(&id)?.order else {
            return None;
        };
        Some((self.rare_sites.get(&site)?.kind, deployment))
    }

    pub fn connected_rares(&self, owner: FactionId) -> impl Iterator<Item = RareKind> {
        self.units.values().filter_map(move |unit| {
            (unit.owner == owner)
                .then(|| trading_rare(unit))
                .flatten()
                .and_then(|site| self.rare_sites.get(&site))
                .map(|site| site.kind)
        })
    }

    pub(super) fn rare_discount(&self, owner: FactionId, project: ResearchProject) -> i32 {
        self.connected_rares(owner)
            .map(|kind| kind.spec().discount.percent_for(project))
            .max()
            .unwrap_or(0)
    }

    pub(super) fn order_merchant(&mut self, owner: FactionId, merchant: EntityId, site: EntityId) {
        let Some(target) = self
            .rare_sites
            .get(&site)
            .filter(|r| self.rare_discovered(owner, r))
        else {
            return;
        };
        if self.units.values().any(|unit| {
            unit.owner == owner
                && matches!(unit.order, Order::DeployMerchant { site: id, .. } if id == site)
        }) {
            return;
        }
        if self
            .units
            .get(&merchant)
            .is_some_and(|u| u.owner == owner && u.kind == UnitKind::Merchant)
        {
            let order = Order::DeployMerchant {
                site,
                deployment: MerchantDeployment::Approaching,
            };
            self.issue_order(merchant, order, Some(target.pos));
        }
    }

    pub(super) fn step_merchant(
        &mut self,
        unit: &Unit,
        site: EntityId,
        deployment: MerchantDeployment,
    ) {
        let target = self.rare_sites[&site].pos;
        let deployment = match deployment {
            MerchantDeployment::Approaching
                if unit.pos.distance_sq(target) > DEPLOY_REACH_SQ || self.embarked(unit) =>
            {
                self.advance_toward(unit, target);
                MerchantDeployment::Approaching
            }
            MerchantDeployment::Approaching => MerchantDeployment::SettingUp(DEPLOY_TICKS),
            MerchantDeployment::SettingUp(1) | MerchantDeployment::Trading => {
                MerchantDeployment::Trading
            }
            MerchantDeployment::SettingUp(ticks) => MerchantDeployment::SettingUp(ticks - 1),
        };
        if let Some(merchant) = self.units.get_mut(&unit.id) {
            merchant.order = Order::DeployMerchant { site, deployment };
        }
    }

    pub(super) fn step_rare_income(&mut self) {
        if !self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            return;
        }
        for unit in self.units.values() {
            let Some(site) = trading_rare(unit).and_then(|site| self.rare_sites.get(&site)) else {
                continue;
            };
            let Some(faction) = self.factions.get_mut(&unit.owner).filter(|f| !f.defeated) else {
                continue;
            };
            for resource in site.kind.production(faction.age, faction.nation) {
                credit_income(
                    faction,
                    &mut self.income,
                    resource,
                    rate_amount(faction.merchant_rate(resource), self.tick),
                    self.tick,
                );
            }
        }
    }
}

fn trading_rare(unit: &Unit) -> Option<EntityId> {
    if let Order::DeployMerchant {
        site,
        deployment: MerchantDeployment::Trading,
    } = unit.order
        && unit.hp > 0
    {
        return Some(site);
    }
    None
}

#[cfg(test)]
mod tests;
