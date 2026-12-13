use super::{Building, Combatant, TickReport, Unit, World, diplomacy::Relations};
use crate::fixed::{FIXED_SCALE, Vec2};
use crate::map::Map;
use crate::types::{EntityId, FactionId, UnitKind};
use crate::vision::{Visibility, VisionGrid};
use std::collections::BTreeSet;

pub const SUPPLY_RANGE: i32 = 5 * FIXED_SCALE;
const SUPPLY_RANGE_SQ: i64 = (SUPPLY_RANGE as i64).pow(2);
pub(super) const ATTRITION_INTERVAL: u64 = 40;
pub(super) const ATTRITION_DAMAGE: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttritionState {
    Safe,
    Exposed,
    Supplied,
}

pub struct AttritionField<'a> {
    relations: Relations<'a>,
    map: &'a Map,
    allegiance: &'a BTreeSet<FactionId>,
    sources: Vec<(FactionId, Vec2)>,
}

impl<'a> AttritionField<'a> {
    fn new<'u>(
        relations: Relations<'a>,
        map: &'a Map,
        allegiance: &'a BTreeSet<FactionId>,
        units: impl Iterator<Item = &'u Unit>,
        relief: impl Iterator<Item = (FactionId, Vec2)>,
    ) -> Self {
        let sources = if allegiance.is_empty() {
            Vec::new()
        } else {
            units
                .filter(|unit| unit.hp > 0 && unit.kind == UnitKind::SupplyWagon)
                .map(|unit| (unit.owner, unit.pos))
                .chain(relief)
                .collect()
        };
        Self {
            relations,
            map,
            allegiance,
            sources,
        }
    }

    pub fn status(&self, unit: &Unit) -> AttritionState {
        match self.hostile_owner(unit) {
            None => AttritionState::Safe,
            Some(_) if self.is_supplied(unit) => AttritionState::Supplied,
            Some(_) => AttritionState::Exposed,
        }
    }

    fn hostile_owner(&self, unit: &Unit) -> Option<FactionId> {
        let (x, y) = unit.pos.to_tile();
        self.map.owner_at(x, y).filter(|&owner| {
            unit.hp > 0
                && unit.kind != UnitKind::Scout
                && self.relations.hostile(owner, unit.owner)
                && self.allegiance.contains(&owner)
        })
    }

    fn is_supplied(&self, unit: &Unit) -> bool {
        self.sources.iter().any(|&(owner, pos)| {
            self.relations.teams.allied(owner, unit.owner)
                && unit.pos.distance_sq(pos) <= SUPPLY_RANGE_SQ
        })
    }
}

impl World {
    pub fn border_attrition_damage(&self, owner: FactionId) -> i32 {
        if self.allegiance_complete.contains(&owner) {
            ATTRITION_DAMAGE
        } else {
            0
        }
    }

    pub fn attrition_field(&self) -> AttritionField<'_> {
        AttritionField::new(
            self.envoys.relations(self.settings.teams),
            &self.map,
            &self.allegiance_complete,
            self.units.values(),
            self.relief_sites(),
        )
    }

    pub(super) fn step_attrition(&mut self) {
        if self.allegiance_complete.is_empty() || !self.tick.0.is_multiple_of(ATTRITION_INTERVAL) {
            return;
        }
        let field = AttritionField::new(
            self.envoys.relations(self.settings.teams),
            &self.map,
            &self.allegiance_complete,
            self.units.values(),
            self.relief_sites(),
        );
        for unit in self.units.values_mut() {
            if field.status(unit) == AttritionState::Exposed {
                unit.hp -= ATTRITION_DAMAGE;
            }
        }
    }

    pub(super) fn step_watchtowers(&mut self, report: &mut TickReport) {
        for tower in self.buildings.values_mut() {
            let Some(spec) = tower.kind.attack_spec() else {
                continue;
            };
            if tower.hp <= 0 || self.factions.get(&tower.owner).is_none_or(|f| f.defeated) {
                continue;
            }
            tower.defense_cooldown = tower.defense_cooldown.saturating_sub(1);
            if tower.defense_cooldown == 0
                && let Some(vision) = self.vision.get(&tower.owner)
                && let Some(target) = tower_target(
                    tower,
                    spec.range,
                    vision,
                    self.envoys.relations(self.settings.teams),
                    self.units.values(),
                )
                && let Some(unit) = self.units.get_mut(&target)
            {
                report.hit_unit(Combatant::from(&*tower), unit, spec.damage);
                tower.defense_cooldown = spec.cooldown_ticks;
            }
        }
    }
}

fn tower_target<'a>(
    tower: &Building,
    range: i32,
    vision: &VisionGrid,
    relations: Relations<'_>,
    units: impl Iterator<Item = &'a Unit>,
) -> Option<EntityId> {
    let center = tower.center();
    let range_sq = i64::from(range).pow(2);
    units
        .filter(|u| {
            relations.hostile(u.owner, tower.owner)
                && u.hp > 0
                && (u.kind.is_combatant()
                    || matches!(u.kind, UnitKind::Scout | UnitKind::SupplyWagon))
        })
        .filter_map(|unit| {
            let (x, y) = unit.pos.to_tile();
            let distance = center.distance_sq(unit.pos);
            (distance <= range_sq && vision.at(x, y) == Visibility::Visible)
                .then_some((distance, unit.id))
        })
        .min()
        .map(|(_, id)| id)
}
