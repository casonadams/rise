use super::{CAMPAIGN_PLAYER as PLAYER, Chapter, World};
use crate::{
    BuildingKind, FIXED_SCALE, Order, TICKS_PER_SECOND, UnitKind, Vec2, types::TradeRoute,
};

pub const BRIDGE_GUARDS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpeditionGoal {
    Fishing(u32),
    Settlement,
    Shipping,
    Fort,
    Hold(u32),
}

impl ExpeditionGoal {
    pub(super) const fn target(self) -> u32 {
        match self {
            Self::Fishing(n) | Self::Hold(n) => n,
            Self::Shipping | Self::Settlement | Self::Fort => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionZone {
    pub center: Vec2,
    pub radius: i32,
}

impl MissionZone {
    pub fn contains(self, pos: Vec2) -> bool {
        self.center.distance_sq(pos) <= i64::from(self.radius).pow(2)
    }
}

impl World {
    pub fn mission_zone(&self) -> Option<MissionZone> {
        let mid = self.map.width / 2;
        let center = match self.chapter()? {
            Chapter::Lifeline => Vec2::from_tile(mid, self.settings.landscape.starting_margin()),
            Chapter::Bridgehead => Vec2::from_tile(mid + 7, self.map.northern_crossing()),
            Chapter::Landfall
            | Chapter::Crossroads
            | Chapter::LongWatch
            | Chapter::Foundries
            | Chapter::Reckoning
            | Chapter::Assembly => return None,
        };
        Some(MissionZone {
            center,
            radius: 5 * FIXED_SCALE,
        })
    }

    pub fn mission_site(&self, kind: BuildingKind) -> Option<MissionZone> {
        let zone = self.mission_zone()?;
        let needs_city = kind == BuildingKind::City && !self.zone_settled(zone);
        let needs_fort = kind == BuildingKind::Fort
            && self.chapter() == Some(Chapter::Bridgehead)
            && !self.zone_fortified(zone);
        (needs_city || needs_fort).then_some(zone)
    }

    pub(in crate::sim) fn update_campaign(&mut self) {
        let Some(run) = self.campaign.filter(|s| s.chapter == Chapter::Bridgehead) else {
            return;
        };
        let secured = self.mission_zone().is_some_and(|zone| self.secured(zone));
        let held_ticks = if secured {
            run.held_ticks.saturating_add(1)
        } else {
            0
        };
        self.campaign = Some(super::Run { held_ticks, ..run });
    }

    fn secured(&self, zone: MissionZone) -> bool {
        if !self.zone_settled(zone) || !self.zone_fortified(zone) {
            return false;
        }
        let mut guards = 0;
        for u in self
            .units
            .values()
            .filter(|u| u.hp > 0 && u.kind.is_land_combatant() && zone.contains(u.pos))
        {
            if u.owner != PLAYER {
                return false;
            }
            guards += 1;
        }
        guards >= BRIDGE_GUARDS
    }

    fn zone_settled(&self, zone: MissionZone) -> bool {
        self.cities(PLAYER)
            .any(|b| zone.contains(b.center()) && !self.sieges.contains_key(&b.id))
    }

    fn zone_fortified(&self, zone: MissionZone) -> bool {
        self.working_sites(BuildingKind::Fort)
            .any(|b| zone.contains(b.center()))
    }

    pub(super) fn active_routes(&self, kind: UnitKind) -> impl Iterator<Item = TradeRoute> + '_ {
        self.units
            .values()
            .filter(move |u| u.owner == PLAYER && u.kind == kind && u.hp > 0)
            .filter_map(|u| {
                let Order::Trade(route) = u.order else {
                    return None;
                };
                (route.leg.established() && self.trade_output(u).is_some()).then_some(route)
            })
    }

    fn overseas_shipping(&self) -> u32 {
        self.active_routes(UnitKind::TradeShip)
            .filter(|route| {
                let origin = self.buildings[&route.origin].tile;
                let destination = self.buildings[&route.destination].tile;
                !self.map.same_landmass(origin, destination)
            })
            .count() as u32
    }

    pub(super) fn expedition_progress(&self, goal: ExpeditionGoal) -> u32 {
        let Some(zone) = self.mission_zone() else {
            return 0;
        };
        match goal {
            ExpeditionGoal::Fishing(_) => self
                .units
                .values()
                .filter(|u| {
                    u.owner == PLAYER
                        && u.hp > 0
                        && matches!(u.order,Order::Fish(point) if point==u.pos)
                })
                .count() as u32,
            ExpeditionGoal::Settlement => u32::from(self.zone_settled(zone)),
            ExpeditionGoal::Shipping => self.overseas_shipping(),
            ExpeditionGoal::Fort => u32::from(self.zone_fortified(zone)),
            ExpeditionGoal::Hold(_) => self
                .campaign
                .map_or(0, |run| run.held_ticks / TICKS_PER_SECOND),
        }
    }
}
