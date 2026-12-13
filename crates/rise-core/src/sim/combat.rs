use super::{Building, TickReport, Unit, World};
use crate::{BuildingKind, EntityId, FactionId, UnitKind, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Unit(UnitKind),
    Building(BuildingKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combatant {
    pub id: EntityId,
    pub owner: FactionId,
    pub pos: Vec2,
    pub kind: Subject,
}

impl From<&Unit> for Combatant {
    fn from(unit: &Unit) -> Self {
        Self {
            id: unit.id,
            owner: unit.owner,
            pos: unit.pos,
            kind: Subject::Unit(unit.kind),
        }
    }
}

impl From<&Building> for Combatant {
    fn from(building: &Building) -> Self {
        Self {
            id: building.id,
            owner: building.owner,
            pos: building.center(),
            kind: Subject::Building(building.kind),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    Hit,
    Destroyed,
    Breached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strike {
    pub attacker: Combatant,
    pub target: Combatant,
    pub damage: i32,
    pub impact: Impact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitPower {
    pub per_hit: i32,
    pub matchup_pct: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackPreview {
    Blocked,
    Approach(HitPower),
    InRange(HitPower),
}

impl World {
    pub fn attack_preview(
        &self,
        viewer: FactionId,
        attacker: EntityId,
        target: EntityId,
    ) -> Option<AttackPreview> {
        let unit = self.units.get(&attacker)?;
        if unit.owner != viewer || unit.hp <= 0 || self.unit_spec(unit).attack <= 0 {
            return None;
        }
        let pos = self.hostile_position(viewer, target)?;
        let (x, y) = pos.to_tile();
        if self.visibility_at(viewer, x, y) != crate::Visibility::Visible {
            return None;
        }
        if self.attack_position(unit, pos).is_none() {
            return Some(AttackPreview::Blocked);
        }
        let power = self.attack_power(unit, target);
        Some(if self.in_attack_range(unit, pos) {
            AttackPreview::InRange(power)
        } else {
            AttackPreview::Approach(power)
        })
    }

    pub(super) fn hostile_position(&self, owner: FactionId, id: EntityId) -> Option<Vec2> {
        self.units
            .get(&id)
            .filter(|target| self.hostile(target.owner, owner) && target.hp > 0)
            .map(|target| target.pos)
            .or_else(|| {
                self.buildings
                    .get(&id)
                    .filter(|target| self.hostile(target.owner, owner) && target.hp > 0)
                    .map(Building::center)
            })
    }

    fn attack_power(&self, attacker: &Unit, target_id: EntityId) -> HitPower {
        let spec = self.unit_spec(attacker);
        let base = spec.attack;
        let (tech_pct, nation_pct, age_pct) =
            self.factions
                .get(&attacker.owner)
                .map_or((100, 100, 100), |f| {
                    (
                        f.tech.attack_percent() + self.attack_bonus(f.id),
                        f.nation.spec().attack_pct,
                        f.age.combat_percent(),
                    )
                });
        let target_pct = if let Some(target_unit) = self.units.get(&target_id) {
            attacker.kind.counter_percent(target_unit.kind)
        } else {
            spec.building_damage_pct
        };
        let scaled = (i64::from(base)
            * i64::from(tech_pct)
            * i64::from(nation_pct)
            * i64::from(age_pct)
            * i64::from(target_pct))
            / 100_000_000;
        HitPower {
            per_hit: attacker.service.rank().damage((scaled as i32).max(1)),
            matchup_pct: target_pct,
        }
    }
}

impl TickReport {
    pub(super) fn hit_unit(&mut self, attacker: Combatant, unit: &mut Unit, damage: i32) {
        self.record(attacker, Combatant::from(&*unit), &mut unit.hp, damage);
    }

    fn record(
        &mut self,
        attacker: Combatant,
        target: Combatant,
        hp: &mut i32,
        damage: i32,
    ) -> Impact {
        let lost = damage.min(*hp);
        *hp -= damage;
        let impact = if *hp > 0 {
            Impact::Hit
        } else if target.kind == Subject::Building(BuildingKind::City) {
            Impact::Breached
        } else {
            Impact::Destroyed
        };
        self.strikes.push(Strike {
            attacker,
            target,
            damage: lost,
            impact,
        });
        impact
    }
}

impl World {
    pub(super) fn respond_to_fire(&mut self, strikes: &[Strike]) {
        if strikes.is_empty() {
            return;
        }
        let idle = self.units.values().filter(|u| {
            u.hp > 0 && u.kind.is_combatant() && u.order == crate::Order::Idle && !self.embarked(u)
        });
        let orders: Vec<_> = idle
            .filter_map(|guard| {
                let threat = strikes
                    .iter()
                    .filter(|s| {
                        s.target.owner == guard.owner
                            && (s.target.id == guard.id
                                || (matches!(s.target.kind, Subject::Building(_))
                                    && s.target.pos.within(guard.pos, super::AGGRO_RANGE)))
                    })
                    .filter_map(|s| self.units.get(&s.attacker.id))
                    .filter(|u| {
                        u.hp > 0
                            && self.hostile(u.owner, guard.owner)
                            && self.sees_target(guard, u.pos)
                            && self.attack_position(guard, u.pos).is_some()
                    })
                    .min_by_key(|u| (guard.pos.distance_sq(u.pos), u.id))?;
                Some((guard.id, threat.id))
            })
            .collect();
        for (id, threat) in orders {
            self.issue_order(id, crate::Order::Attack(threat), None);
        }
    }

    pub(super) fn resolve_attack(
        &mut self,
        unit: &Unit,
        target_id: EntityId,
        report: &mut TickReport,
    ) {
        let damage = self.attack_power(unit, target_id).per_hit;
        let from = Combatant::from(unit);
        if let Some(target) = self.units.get_mut(&target_id) {
            report.hit_unit(from, target, damage);
        } else if let Some(site) = self.buildings.get_mut(&target_id) {
            let target = Combatant::from(&*site);
            if report.record(from, target, &mut site.hp, damage) == Impact::Breached {
                self.breach_city(target_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Order};

    const HOME: FactionId = FactionId(0);
    const AWAY: FactionId = FactionId(1);

    fn battle() -> World {
        let mut world = World::new_skirmish(177, &["East", "West"]);
        world.units.clear();
        world
    }

    #[test]
    fn combat_preview_matches_first_impact_and_needs_current_vision() {
        let mut w = battle();
        let spear = w.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(20, 20));
        let cavalry = w.spawn_unit(AWAY, UnitKind::Cavalry, Vec2::from_tile(19, 20));
        let scout = w.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(22, 20));
        w.recompute_vision();
        let prediction = w.attack_preview(HOME, spear, cavalry);
        assert!(w.attack_preview(AWAY, spear, cavalry).is_none());
        assert!(w.attack_preview(HOME, scout, cavalry).is_none());
        assert!(w.attack_preview(HOME, spear, scout).is_none());
        let report = w.step(&[(
            HOME,
            Command::Attack {
                units: vec![spear],
                target: cavalry,
            },
        )]);
        let hit = report
            .strikes
            .iter()
            .find(|s| s.attacker.id == spear)
            .unwrap();
        let power = HitPower {
            per_hit: hit.damage,
            matchup_pct: 150,
        };
        assert_eq!(prediction, Some(AttackPreview::InRange(power)));
        w.units.get_mut(&spear).unwrap().pos = Vec2::from_tile(30, 20);
        w.recompute_vision();
        assert_eq!(
            w.attack_preview(HOME, spear, cavalry),
            Some(AttackPreview::Approach(power))
        );
        w.units.remove(&scout);
        w.recompute_vision();
        assert!(w.attack_preview(HOME, spear, cavalry).is_none());
    }

    #[test]
    fn structure_preview_uses_the_current_era_and_building_multiplier() {
        for (kind, modifier) in [(UnitKind::Siege, 250), (UnitKind::Slinger, 75)] {
            let mut w = battle();
            let city = w.capitals[&AWAY];
            let (x, y) = w.buildings[&city].tile;
            w.factions.get_mut(&HOME).unwrap().age = crate::Age::Industrial;
            let unit = w.spawn_unit(HOME, kind, Vec2::from_tile(x - 3, y));
            w.recompute_vision();
            let prediction = w.attack_preview(HOME, unit, city);
            let report = w.step(&[(
                HOME,
                Command::Attack {
                    units: vec![unit],
                    target: city,
                },
            )]);
            let power = HitPower {
                per_hit: report.strikes[0].damage,
                matchup_pct: modifier,
            };
            assert_eq!(prediction, Some(AttackPreview::InRange(power)));
        }
    }

    #[test]
    fn local_guards_respond_to_visible_siege_fire_without_breaking_a_hold_order() {
        use crate::{Age, Duty};
        let mut w = battle();
        let city = w.capitals[&HOME];
        let (x, y) = w.buildings[&city].tile;
        w.factions.get_mut(&AWAY).unwrap().age = Age::Modern;
        let raider = w.spawn_unit(AWAY, UnitKind::Siege, Vec2::from_tile(x + 9, y));
        let center = Vec2::from_tile(x, y);
        let guard = w.spawn_unit(HOME, UnitKind::Hoplite, center);
        let waiting = w.spawn_unit(HOME, UnitKind::Hoplite, center);
        w.units.get_mut(&waiting).unwrap().order = Order::Duty(Duty::Holding);
        let reserve = w.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(x - 6, y));
        w.recompute_vision();
        let report = w.step(&[(
            AWAY,
            Command::Attack {
                units: vec![raider],
                target: city,
            },
        )]);
        assert_eq!(report.strikes[0].target.id, city);
        assert_eq!(w.units[&guard].order, Order::Attack(raider));
        assert_eq!(w.units[&waiting].order, Order::Duty(Duty::Holding));
        assert_eq!(w.units[&reserve].order, Order::Idle);
    }

    #[test]
    fn an_idle_unit_uses_its_entire_reach_when_an_enemy_is_visible() {
        let mut w = battle();
        w.factions.get_mut(&HOME).unwrap().age = crate::Age::Industrial;
        let guard = w.spawn_unit(HOME, UnitKind::Slinger, Vec2::from_tile(8, 8));
        let rival = w.spawn_unit(AWAY, UnitKind::Scout, Vec2::from_tile(14, 8));
        w.recompute_vision();
        for _ in 0..5 {
            w.step(&[]);
        }
        assert!(w.units[&rival].hp < UnitKind::Scout.spec().max_hp);
        assert_eq!(w.units[&guard].pos, Vec2::from_tile(8, 8));
    }

    #[test]
    fn attacks_report_only_health_lost_and_preserve_locations_after_cleanup() {
        let mut world = battle();
        let origin = Vec2::from_tile(10, 10);
        let end = Vec2::from_tile(11, 10);
        let soldier = world.spawn_unit(HOME, UnitKind::Hoplite, origin);
        let target = world.spawn_unit(AWAY, UnitKind::Scout, end);
        world.units.get_mut(&target).unwrap().hp = 1;
        world.recompute_vision();
        let attack = Command::Attack {
            units: vec![soldier],
            target,
        };
        let mut replay = world.clone();
        let report = world.step(&[(HOME, attack.clone())]);
        assert_eq!(report, replay.step(&[(HOME, attack)]));
        assert_eq!(world.checksum(), replay.checksum());
        assert_eq!(report.strikes.len(), 1);
        let strike = report.strikes[0];
        assert_eq!(strike.attacker.id, soldier);
        assert_eq!(strike.attacker.pos, origin);
        assert_eq!(strike.target.id, target);
        assert_eq!(strike.target.pos, end);
        assert_eq!(strike.damage, 1);
        assert_eq!(strike.impact, Impact::Destroyed);
        assert!(!world.units.contains_key(&target));
        assert!(world.step(&[]).strikes.is_empty());
    }

    #[test]
    fn troops_approaching_one_target_in_a_column_share_the_front() {
        for kind in [UnitKind::Hoplite, UnitKind::Slinger, UnitKind::Cavalry] {
            let mut world = battle();
            let city = world.spawn_building(AWAY, BuildingKind::City, (21, 20));
            let center = world.buildings[&city].center();
            let units: Vec<_> = (0..6)
                .map(|i| world.spawn_unit(HOME, kind, Vec2::from_tile(15 - i, 20)))
                .collect();
            world.recompute_vision();
            let command = Command::Attack {
                units: units.clone(),
                target: city,
            };
            let mut reversed = units.clone();
            reversed.reverse();
            let mut replay = world.clone();
            replay.step(&[(
                HOME,
                Command::Attack {
                    units: reversed,
                    target: city,
                },
            )]);
            world.step(&[(HOME, command)]);
            for _ in 1..125 {
                world.step(&[]);
                replay.step(&[]);
            }
            assert_eq!(world.checksum(), replay.checksum());
            for (i, id) in units.iter().enumerate() {
                let pos = world.units[id].pos;
                assert!(
                    pos.distance(center) <= kind.spec().range,
                    "{kind:?} stopped out of reach: {pos:?}"
                );
                for other in &units[..i] {
                    assert!(
                        pos.distance(world.units[other].pos) > crate::FIXED_SCALE / 2,
                        "{kind:?} stacked at {pos:?} beside {:?}",
                        world.units[other].pos
                    );
                }
            }
        }
    }

    #[test]
    fn fort_attacks_only_report_on_firing_ticks() {
        let mut world = battle();
        let fort = world.spawn_building(HOME, BuildingKind::Fort, (10, 10));
        let scout = world.spawn_unit(AWAY, UnitKind::Scout, Vec2::from_tile(12, 10));
        world.recompute_vision();
        let report = world.step(&[]);
        let strike = report.strikes[0];
        assert_eq!(strike.attacker.id, fort);
        assert_eq!(strike.target.id, scout);
        assert_eq!(strike.impact, Impact::Hit);
        assert_eq!(
            strike.damage,
            BuildingKind::Fort.attack_spec().unwrap().damage
        );
        assert!(world.step(&[]).strikes.is_empty());
    }

    #[test]
    fn a_lost_city_reports_a_breach_instead_of_vanishing() {
        let mut world = battle();
        let city = world
            .buildings
            .values()
            .find(|b| b.owner == AWAY && b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let pos = world.buildings[&city].center();
        world.buildings.get_mut(&city).unwrap().hp = 1;
        let slinger = world.spawn_unit(HOME, UnitKind::Slinger, pos);
        world.units.get_mut(&slinger).unwrap().order = Order::Attack(city);
        world.recompute_vision();
        let report = world.step(&[]);
        assert_eq!(report.strikes[0].impact, Impact::Breached);
        assert!(world.buildings.contains_key(&city));
    }
}
