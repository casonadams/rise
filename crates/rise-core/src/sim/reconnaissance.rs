use super::World;
use crate::{
    EntityId, FactionId, Vec2, Visibility,
    sim::Unit,
    vision::{KnownBuilding, KnownDeposit},
};

impl World {
    pub(super) fn update_sightings(&mut self) {
        let capitals: Vec<_> = self.active_capitals().map(|(_, id)| id).collect();
        for (&viewer, grid) in &mut self.vision {
            let visible = |(x, y): (i32, i32)| {
                self.map
                    .index(x, y)
                    .is_some_and(|i| grid.cells[i] == Visibility::Visible)
            };
            grid.structures.retain(|id, report| {
                report.capital = report.capital && capitals.contains(id);
                self.buildings
                    .get(id)
                    .map_or_else(|| !visible(report.tile), |b| b.owner != viewer)
            });
            for b in self
                .buildings
                .values()
                .filter(|b| b.owner != viewer && visible(b.tile))
            {
                let age = self.factions[&b.owner].age;
                let capital = capitals.contains(&b.id);
                let mut report = KnownBuilding::report(b, age, capital);
                report.hp = None;
                grid.structures.insert(b.id, report);
            }
            grid.deposits
                .retain(|id, report| self.nodes.contains_key(id) || !visible(report.pos.to_tile()));
            for d in self.nodes.values().filter(|d| visible(d.pos.to_tile())) {
                grid.deposits.entry(d.id).or_insert(KnownDeposit {
                    id: d.id,
                    kind: d.kind,
                    pos: d.pos,
                    remaining: None,
                });
            }
        }
    }

    pub(crate) fn intruders(&self, owner: FactionId) -> impl Iterator<Item = &Unit> {
        self.units
            .values()
            .filter(move |u| self.hostile(u.owner, owner) && u.kind.is_combatant() && u.hp > 0)
            .filter(move |u| {
                let (x, y) = u.pos.to_tile();
                self.map.owner_at(x, y) == Some(owner)
                    && self.visibility_at(owner, x, y) == Visibility::Visible
            })
    }

    pub fn border_threat(&self, owner: FactionId) -> Option<&Unit> {
        let cities = self
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == crate::BuildingKind::City);
        self.intruders(owner).min_by_key(|u| {
            (
                cities.clone().map(|b| u.pos.distance_sq(b.center())).min(),
                u.id,
            )
        })
    }

    pub(super) fn last_structure(&self, viewer: FactionId, target: EntityId) -> Option<Vec2> {
        let grid = self.vision.get(&viewer)?;
        let b = grid.structures.get(&target)?;
        (grid.at(b.tile.0, b.tile.1) == Visibility::Explored
            && self.visible_city_status(viewer, target).is_none())
        .then(|| b.center())
    }

    pub(super) fn sees_target(&self, unit: &Unit, pos: Vec2) -> bool {
        let (x, y) = pos.to_tile();
        let (ux, uy) = unit.pos.to_tile();
        let radius = self.sight_radius(unit);
        self.visibility_at(unit.owner, x, y) == Visibility::Visible
            || (x - ux).pow(2) + (y - uy).pow(2) <= radius * radius
    }

    pub(super) fn sight_radius(&self, unit: &Unit) -> i32 {
        self.unit_spec(unit).vision_radius
            + self
                .factions
                .get(&unit.owner)
                .map_or(0, |f| f.tech.vision_bonus())
    }

    pub(super) fn last_deposit(&self, viewer: FactionId, target: EntityId) -> Option<Vec2> {
        let grid = self.vision.get(&viewer)?;
        let pos = grid.deposits.get(&target)?.pos;
        let (x, y) = pos.to_tile();
        (grid.at(x, y) == Visibility::Explored).then_some(pos)
    }

    pub fn building_report(&self, site: &crate::Building) -> KnownBuilding {
        KnownBuilding::report(
            site,
            self.factions[&site.owner].age,
            self.is_capital(site.id),
        )
    }

    pub fn known_buildings(&self, viewer: FactionId) -> impl Iterator<Item = KnownBuilding> + '_ {
        let current = self
            .buildings
            .values()
            .filter(move |b| {
                b.owner == viewer
                    || self.visibility_at(viewer, b.tile.0, b.tile.1) == Visibility::Visible
                    || self.visible_city_status(viewer, b.id).is_some()
            })
            .map(|b| self.building_report(b));
        let history = self.vision.get(&viewer).into_iter().flat_map(move |grid| {
            grid.structures.values().copied().filter(move |b| {
                grid.at(b.tile.0, b.tile.1) == Visibility::Explored
                    && self.visible_city_status(viewer, b.id).is_none()
            })
        });
        current.chain(history)
    }

    pub fn known_deposits(&self, viewer: FactionId) -> impl Iterator<Item = KnownDeposit> + '_ {
        let visible = self
            .nodes
            .values()
            .filter(move |node| {
                let (x, y) = node.pos.to_tile();
                self.visibility_at(viewer, x, y) == Visibility::Visible
            })
            .map(|d| KnownDeposit {
                id: d.id,
                kind: d.kind,
                pos: d.pos,
                remaining: Some(d.remaining),
            });
        let history = self.vision.get(&viewer).into_iter().flat_map(|grid| {
            grid.deposits.values().copied().filter(move |d| {
                let (x, y) = d.pos.to_tile();
                grid.at(x, y) == Visibility::Explored
            })
        });
        visible.chain(history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Order, UnitKind, Vec2};

    const HOME: FactionId = FactionId(0);
    const RIVAL: FactionId = FactionId(1);

    #[test]
    fn hidden_losses_are_learned_only_on_return() {
        let mut world = World::new_skirmish(71, &["A", "B"]);
        let home = Vec2::from_tile(9, 10);
        let town = world.capitals[&RIVAL];
        let center = world.buildings[&town].center();
        let library = world
            .buildings
            .values()
            .find(|b| b.owner == RIVAL && b.id != town)
            .unwrap()
            .id;
        let deposit = world
            .nodes
            .values()
            .min_by_key(|n| n.pos.distance_sq(center))
            .unwrap()
            .id;
        let soldier = world.spawn_unit(HOME, UnitKind::Hoplite, center);
        let worker = world.spawn_unit(HOME, UnitKind::Citizen, home);
        world.recompute_vision();
        world.units.get_mut(&soldier).unwrap().pos = home;
        world.recompute_vision();
        world.buildings.remove(&library);
        world.nodes.remove(&deposit);
        assert!(
            world
                .known_deposits(HOME)
                .any(|d| d.id == deposit && d.remaining.is_none())
        );
        world.step(&[
            (
                HOME,
                Command::Attack {
                    units: vec![soldier],
                    target: library,
                },
            ),
            (
                HOME,
                Command::Gather {
                    units: vec![worker],
                    node: deposit,
                },
            ),
        ]);
        for id in [soldier, worker] {
            assert_ne!(world.units[&id].pos, home);
        }
        world.units.get_mut(&soldier).unwrap().pos = center;
        world.recompute_vision();
        world.step(&[]);
        assert!(!world.known_buildings(HOME).any(|b| b.id == library));
        assert!(!world.known_deposits(HOME).any(|n| n.id == deposit));
        assert_eq!(world.units[&worker].order, Order::Idle);
    }

    #[test]
    fn pursuit_loses_sight_of_an_escaping_unit() {
        let mut world = World::new_skirmish(71, &["A", "B"]);
        let home = Vec2::from_tile(12, 12);
        let soldier = world.spawn_unit(HOME, UnitKind::Hoplite, home);
        let target = world.spawn_unit(RIVAL, UnitKind::Scout, Vec2::from_tile(14, 12));
        world.recompute_vision();
        world.apply_command(
            HOME,
            &Command::Attack {
                units: vec![soldier],
                target,
            },
        );
        world.units.get_mut(&target).unwrap().pos = Vec2::from_tile(34, 34);
        world.recompute_vision();
        world.step(&[]);
        assert_eq!(world.units[&soldier].pos, home);
        assert_eq!(world.units[&soldier].order, Order::Idle);
    }

    #[test]
    fn placement_cannot_probe_unseen_cities() {
        use crate::{BuildingKind, sim::PlacementBlock};
        let world = World::new_skirmish(71, &["A", "B"]);
        let tile = world.buildings[&world.capitals[&RIVAL]].tile;
        assert_eq!(
            world.check_site(HOME, BuildingKind::City, tile),
            Err(PlacementBlock::Unexplored)
        );
    }
}
