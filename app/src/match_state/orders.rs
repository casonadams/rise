use super::{CommandMode, MatchState};
use rise_core::{Command, EntityId, Maneuver, UnitKind, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldOrder {
    Hold,
    Explore,
    Recover,
    Target(Assignment),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Assignment {
    Patrol,
    Escort,
    Repair,
}

impl FieldOrder {
    pub(super) const ALL: [Self; 6] = [
        Self::Hold,
        Self::Target(Assignment::Patrol),
        Self::Target(Assignment::Escort),
        Self::Explore,
        Self::Recover,
        Self::Target(Assignment::Repair),
    ];

    fn supports(self, world: &rise_core::World, unit: &rise_core::sim::Unit) -> bool {
        let kind = unit.kind;
        match self {
            Self::Hold | Self::Target(Assignment::Patrol) => kind.is_combatant(),
            Self::Recover => world.recovery_site(unit).is_some(),
            Self::Explore => world.can_explore(unit),
            Self::Target(Assignment::Escort) => kind.can_escort(),
            Self::Target(Assignment::Repair) => kind == UnitKind::Citizen,
        }
    }
}

impl MatchState {
    fn candidates(&self, order: FieldOrder) -> impl Iterator<Item = EntityId> + '_ {
        self.selected.iter().copied().filter(move |id| {
            self.world.units.get(id).is_some_and(|u| {
                u.owner == self.local_faction && u.hp > 0 && order.supports(&self.world, u)
            })
        })
    }

    pub(super) fn offers_order(&self, order: FieldOrder) -> bool {
        self.candidates(order).next().is_some()
    }

    pub(crate) fn field_order(&mut self, order: FieldOrder) {
        if order == FieldOrder::Explore && self.selected.is_empty() {
            if let Some(scout) = self.world.idle_explorer(self.local_faction) {
                self.pending_commands
                    .push(Command::assign(vec![scout.id], Maneuver::Explore));
                self.cancel_mode();
            }
            return;
        }
        if !self.offers_order(order) {
            return;
        }
        let maneuver = match order {
            FieldOrder::Hold => Maneuver::Hold,
            FieldOrder::Explore => Maneuver::Explore,
            FieldOrder::Recover => Maneuver::Recover,
            FieldOrder::Target(task) => {
                self.command_mode = CommandMode::Target(task);
                return;
            }
        };
        self.pending_commands
            .push(Command::assign(self.candidates(order).collect(), maneuver));
        self.cancel_mode();
    }

    fn targeted_order(&self, task: Assignment, pos: Vec2) -> Option<Command> {
        let action = match task {
            Assignment::Patrol => {
                let soldiers = self.candidates(FieldOrder::Target(task)).collect();
                return Some(self.travel(soldiers, pos, rise_core::sim::MarchMode::Patrol));
            }
            Assignment::Escort => {
                let leader = self
                    .friendly_at(pos)
                    .or_else(|| {
                        self.foreign_at(pos)
                            .filter(|(_, owner)| self.world.allied(*owner, self.local_faction))
                            .map(|(id, _)| id)
                    })
                    .filter(|id| self.world.units.contains_key(id))?;
                Maneuver::Escort(leader)
            }
            Assignment::Repair => Maneuver::Repair(
                self.owned_building_at(pos, |b| self.world.can_repair(self.local_faction, b.id))?,
            ),
        };
        let units: Vec<_> = self
            .candidates(FieldOrder::Target(task))
            .filter(|&id| action != Maneuver::Escort(id))
            .collect();
        (!units.is_empty()).then(|| Command::assign(units, action))
    }

    pub(super) fn choose_target(&mut self, task: Assignment, pos: Vec2) {
        if let Some(cmd) = self.targeted_order(task, pos) {
            self.pending_commands.push(cmd);
            self.cancel_mode();
        }
    }

    pub(super) fn context_maneuver(&self, pos: Vec2) -> Option<Command> {
        if self.has_selected_citizen() {
            return self.targeted_order(Assignment::Repair, pos);
        }
        if self.selected.iter().any(|id| {
            self.world
                .units
                .get(id)
                .is_some_and(|u| u.kind == UnitKind::SupplyWagon)
        }) {
            return self.targeted_order(Assignment::Escort, pos);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{BuildingKind, Duty, Nation, Order};

    #[test]
    fn the_opening_explore_button_only_dispatches_an_idle_scout() {
        let mut game = MatchState::solo(11, "Player", Nation::Rome);
        assert!(game.selected.is_empty() && game.hud().catalog.explorer.is_some());
        let scout = game.world.idle_explorer(game.local_faction).unwrap().id;
        game.field_order(FieldOrder::Explore);
        game.plan_solo();
        assert!(game.selected.is_empty() && game.hud().catalog.explorer.is_none());
        assert!(matches!(
            game.world.units[&scout].order,
            Order::Duty(Duty::Exploring(_))
        ));
        game.field_order(FieldOrder::Explore);
        assert!(game.pending_commands.is_empty());
    }

    #[test]
    fn choosing_a_scout_exposes_exploration_and_paused_planning_applies_it() {
        let mut game = MatchState::solo(11, "Player", Nation::Rome);
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let scout = game.selected[0];
        assert_eq!(game.hud().selection.orders, [FieldOrder::Explore]);
        game.field_order(FieldOrder::Hold);
        assert!(game.pending_commands.is_empty());
        game.field_order(FieldOrder::Explore);
        game.plan_solo();
        assert!(matches!(
            game.world.units[&scout].order,
            Order::Duty(Duty::Exploring(_))
        ));
        assert_eq!(game.world.tick.0, 0);
    }

    #[test]
    fn recover_keeps_healthy_members_on_their_original_order() {
        let mut game = MatchState::solo(11, "Player", Nation::Rome);
        game.selected = game
            .world
            .units
            .values()
            .filter(|u| u.owner == game.local_faction)
            .map(|u| u.id)
            .collect();
        assert!(game.selected.len() > 1);
        let hurt = game.selected[0];
        assert!(!game.offers_order(FieldOrder::Recover));
        game.world.units.get_mut(&hurt).unwrap().hp -= 8;
        assert!(game.hud().selection.orders.contains(&FieldOrder::Recover));
        game.field_order(FieldOrder::Recover);
        assert_eq!(
            game.pending_commands,
            [Command::assign(vec![hurt], Maneuver::Recover)]
        );
        game.plan_solo();
        assert!(matches!(
            game.world.units[&hurt].order,
            Order::Duty(Duty::Recovering(_))
        ));
    }

    #[test]
    fn citizen_repairs_from_context_or_target_mode() {
        for click in [ClickKind::Select, ClickKind::Order] {
            let mut game = MatchState::solo(11, "Player", Nation::Rome);
            game.quick_select(QuickSelect::Unit(UnitKind::Citizen));
            let id = game.selected[0];
            let repair = FieldOrder::Target(Assignment::Repair);
            assert_eq!(game.hud().selection.orders, [repair]);
            let site = game
                .world
                .buildings
                .values_mut()
                .find(|b| b.owner == game.local_faction && b.kind == BuildingKind::Library)
                .unwrap();
            site.hp -= 14;
            let target = site.id;
            let (x, y) = game.camera.world_to_screen(site.center());
            if click == ClickKind::Select {
                game.field_order(repair);
                assert_eq!(
                    game.hud().command_mode,
                    CommandMode::Target(Assignment::Repair)
                );
            }
            game.handle_click(x, y, click);
            assert_eq!(
                game.pending_commands,
                [Command::assign(vec![id], Maneuver::Repair(target))]
            );
            assert_eq!(game.hud().command_mode, CommandMode::Select);
        }
    }

    #[test]
    fn patrol_uses_minimap_target_and_can_be_cancelled_without_an_order() {
        let mut game = MatchState::solo(11, "Player", Nation::Rome);
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let id = game.selected[0];
        let unit = game.world.units.get_mut(&id).unwrap();
        unit.kind = UnitKind::Hoplite;
        unit.hp = unit.kind.spec().max_hp;
        let patrol = FieldOrder::Target(Assignment::Patrol);
        assert_eq!(
            game.hud().selection.orders,
            [
                FieldOrder::Hold,
                patrol,
                FieldOrder::Target(Assignment::Escort)
            ]
        );
        game.field_order(patrol);
        game.cancel_mode();
        assert!(game.pending_commands.is_empty());
        game.field_order(patrol);
        let (x, y, side) = game.camera.minimap_bounds();
        game.handle_click(x + side / 2., y + side / 2., ClickKind::Select);
        let goal = Vec2::from_tile(game.world.map.width / 2, game.world.map.height / 2);
        assert_eq!(
            game.pending_commands,
            [Command::assign(vec![id], Maneuver::Patrol(goal))]
        );
        assert_eq!(game.hud().command_mode, CommandMode::Select);
    }
}

#[cfg(test)]
mod contextual_tests {
    use super::*;
    use rise_core::{FactionId, Nation};

    #[test]
    fn support_units_move_to_a_contact_and_only_troops_in_a_group_attack() {
        let mut state = MatchState::solo(44, "West", Nation::Rome);
        let point = Vec2::from_tile(12, 9);
        let enemy = state
            .world
            .units
            .values_mut()
            .find(|u| u.owner == FactionId(1))
            .unwrap();
        enemy.pos = point;
        let contact = enemy.id;
        let scout = state
            .world
            .units
            .values()
            .find(|u| u.owner == state.local_faction && u.kind == UnitKind::Scout)
            .unwrap()
            .id;
        let citizen = state
            .world
            .units
            .values_mut()
            .find(|u| u.owner == state.local_faction && u.kind == UnitKind::Citizen)
            .unwrap();
        citizen.kind = UnitKind::Hoplite;
        let troop = citizen.id;
        state.world.recompute_vision();
        state.selected = vec![scout];
        state.issue_context_order(point);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::Move {
                units: vec![scout],
                target: point
            })
        );
        state.selected.push(troop);
        state.issue_context_order(point);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::Attack {
                units: vec![troop],
                target: contact
            })
        );
    }
}
