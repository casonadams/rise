use super::{CommandMode, MatchState};
use rise_core::{
    Command, EntityId, Vec2,
    sim::{Formation, March, MarchMode, Queueing},
};
use rise_render::SelectRect;

#[derive(Clone, Copy, Debug)]
pub(crate) enum MarchInput {
    Attack,
    CycleFormation,
    AddWaypoint,
    Deploy(SelectRect, Queueing),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MarchSettings {
    pub(crate) formation: Formation,
    pub(crate) stops: usize,
}

impl MatchState {
    pub(super) fn mobile_units(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.selected.iter().copied().filter(|id| {
            self.world
                .units
                .get(id)
                .is_some_and(|unit| unit.owner == self.local_faction && unit.hp > 0)
        })
    }

    pub(super) fn march_settings(&self) -> MarchSettings {
        let stops = self
            .mobile_units()
            .map(|id| self.world.queued_stops(id).len())
            .max()
            .unwrap_or_default();
        MarchSettings {
            formation: self.formation,
            stops,
        }
    }

    pub(super) fn travel(&self, units: Vec<EntityId>, target: Vec2, mode: MarchMode) -> Command {
        let mut plan = March::new(target, mode);
        if units.len() > 1 {
            plan.formation = self.formation;
        }
        plan.command(units)
    }

    pub(super) fn waypoint(&mut self, target: Vec2) {
        let mode = if self.command_mode == CommandMode::Attack {
            MarchMode::AttackMove
        } else {
            MarchMode::Move
        };
        let plan = March {
            formation: self.formation,
            queueing: Queueing::Append,
            ..March::new(target, mode)
        };
        self.deploy(plan);
    }

    fn deploy(&mut self, plan: March) {
        let units = self.mobile_units().collect::<Vec<_>>();
        if !units.is_empty() {
            self.pending_commands.push(plan.command(units));
            self.cancel_mode();
        }
    }

    pub(crate) fn directed_march(&self, rect: SelectRect, queueing: Queueing) -> Option<March> {
        if self.camera.map.expanded()
            || self.minimap_tile(rect.x0, rect.y0).is_some()
            || self.mobile_units().next().is_none()
        {
            return None;
        }
        let mode = match self.command_mode {
            CommandMode::Select | CommandMode::Waypoint => MarchMode::Move,
            CommandMode::Attack => MarchMode::AttackMove,
            CommandMode::Target(super::Assignment::Patrol) => MarchMode::Patrol,
            CommandMode::Target(super::Assignment::Repair | super::Assignment::Escort)
            | CommandMode::Flight(_)
            | CommandMode::Rally
            | CommandMode::Garrison
            | CommandMode::Place(_) => return None,
        };
        Some(March {
            target: self.camera.screen_to_world(rect.x0, rect.y0),
            face: Some(self.camera.screen_to_world(rect.x1, rect.y1)),
            mode,
            formation: self.formation,
            queueing: if self.command_mode == CommandMode::Waypoint {
                Queueing::Append
            } else {
                queueing
            },
        })
    }

    pub(crate) fn march_input(&mut self, input: MarchInput) {
        self.preview_march = None;
        match input {
            MarchInput::Attack => self.start_attack_targeting(),
            MarchInput::CycleFormation => self.formation = self.formation.next(),
            MarchInput::AddWaypoint => {
                if self.mobile_units().next().is_some() {
                    self.command_mode = CommandMode::Waypoint;
                }
            }
            MarchInput::Deploy(rect, queueing) => {
                if let Some(plan) = self.directed_march(rect, queueing) {
                    self.deploy(plan);
                } else {
                    self.handle_click(rect.x0, rect.y0, super::ClickKind::Order);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::ClickKind;
    use crate::skirmish::SoloSetup;
    use rise_core::{Nation, Order, UnitKind};
    use rise_render::IsoCamera;

    #[test]
    fn deploying_then_adding_stops_with_either_input_keeps_the_selection_and_face() {
        let mut game = MatchState::skirmish(33, "Home", SoloSetup::new(Nation::Greece));
        let ids: Vec<_> = game
            .world
            .units
            .values()
            .filter(|u| u.owner == game.local_faction && u.kind == UnitKind::Citizen)
            .map(|u| u.id)
            .collect();
        game.selected = ids.clone();
        game.camera = IsoCamera::new(900., 500.);
        game.camera.focus_tile(16, 16);
        game.march_input(MarchInput::CycleFormation);
        let drag = SelectRect {
            x0: 450.,
            y0: 250.,
            x1: 510.,
            y1: 293.,
        };
        let preview = game.directed_march(drag, Queueing::Replace).unwrap();
        assert_eq!(preview.formation, Formation::Line);
        let stations = game.world.march_plan(game.local_faction, &ids, preview);
        assert_eq!(stations.len(), ids.len());
        game.march_input(MarchInput::Deploy(drag, Queueing::Replace));
        game.plan_solo();
        for station in stations {
            assert_eq!(
                game.world.units[&station.unit].order,
                Order::MoveTo(station.destination)
            );
        }
        game.handle_click(292., 201., ClickKind::Waypoint);
        game.march_input(MarchInput::AddWaypoint);
        game.handle_click(520., 306., ClickKind::Select);
        game.plan_solo();
        assert_eq!(game.hud().march.stops, 2);
        assert_eq!(game.hud().command_mode, CommandMode::Select);
        assert_eq!(game.selected, ids);
        game.stop_selected();
        game.plan_solo();
        assert_eq!(game.hud().march.stops, 0);
    }
}
