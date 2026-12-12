use super::{ECONOMY_INTERVAL, ResearchProject, Unit, World, credit_income, rate_amount};
use crate::rare::{RareKind, RareSite};
use crate::types::{
    Age, EntityId, FactionId, MerchantDeployment, Order, ResourceKind, TICKS_PER_SECOND, UnitKind,
};
use crate::{FIXED_SCALE, Nation, Rng, Vec2, Visibility};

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
        if !self.map.is_passable(tile.0, tile.1)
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
        if !self.rare_sites.get(&site).is_some_and(|rare| self.rare_discovered(owner, rare)) || self.units.values().any(|unit| {
            unit.owner == owner && matches!(unit.order, Order::DeployMerchant { site: target, .. } if target == site)
        }) { return; }
        if let Some(unit) = self
            .units
            .get_mut(&merchant)
            .filter(|u| u.owner == owner && u.kind == UnitKind::Merchant)
        {
            unit.order = Order::DeployMerchant {
                site,
                deployment: MerchantDeployment::Approaching,
            };
        }
    }

    pub(super) fn step_merchant(
        &mut self,
        unit: &Unit,
        site: EntityId,
        deployment: MerchantDeployment,
    ) {
        let target = self.rare_sites[&site].pos;
        let speed = self.effective_speed(unit);
        let Some(merchant) = self.units.get_mut(&unit.id) else {
            return;
        };
        let deployment = match deployment {
            MerchantDeployment::Approaching
                if merchant.pos.distance_sq(target) > DEPLOY_REACH_SQ =>
            {
                merchant.pos = merchant.pos.step_toward(target, speed);
                MerchantDeployment::Approaching
            }
            MerchantDeployment::Approaching => MerchantDeployment::SettingUp(DEPLOY_TICKS),
            MerchantDeployment::SettingUp(1) | MerchantDeployment::Trading => {
                MerchantDeployment::Trading
            }
            MerchantDeployment::SettingUp(ticks) => MerchantDeployment::SettingUp(ticks - 1),
        };
        merchant.order = Order::DeployMerchant { site, deployment };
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
            for resource in site.kind.spec().income {
                let unlocked = match resource {
                    ResourceKind::Metal => faction.age >= Age::Classical,
                    ResourceKind::Knowledge => {
                        faction.age >= Age::Classical || faction.nation == Nation::Greece
                    }
                    ResourceKind::Food
                    | ResourceKind::Timber
                    | ResourceKind::Wealth
                    | ResourceKind::Oil => true,
                };
                if unlocked {
                    credit_income(
                        faction,
                        &mut self.income,
                        resource,
                        rate_amount(10, self.tick),
                        self.tick,
                    );
                }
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
