use super::{CommandMode, Inspection, MatchState, Pointer};
use rise_core::{
    Building, BuildingKind, Command, ManagementOrder, ProductionOrder, UnitKind, Vec2,
    sim::RallyJob,
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum ProductionAction {
    Rally,
    CancelLast,
    Configure(ProductionOrder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Production {
    pub(crate) rally: Option<Vec2>,
    pub(crate) job: Option<RallyJob>,
    pub(crate) repeat: Option<UnitKind>,
}

impl MatchState {
    pub(super) fn producer(&self) -> Option<&Building> {
        self.world
            .producer(self.local_faction, *self.selected.first()?)
    }

    pub(super) fn production(&self) -> Option<Production> {
        let building = self.producer()?;
        Some(Production {
            rally: building.rally_point,
            job: self.world.rally_job(building.id),
            repeat: building.repeating(),
        })
    }

    pub(crate) fn production_action(&mut self, action: ProductionAction) {
        let Some(building) = self.producer().map(|b| b.id) else {
            return;
        };
        self.cancel_mode();
        match action {
            ProductionAction::Rally => self.command_mode = CommandMode::Rally,
            ProductionAction::CancelLast => self.cancel_training(),
            ProductionAction::Configure(order) => {
                self.pending_commands
                    .push(Command::Manage(ManagementOrder::Production {
                        building,
                        order,
                    }))
            }
        }
    }

    fn rally_target(&self, b: &Building, pos: Vec2) -> Vec2 {
        if b.kind != BuildingKind::City {
            return pos;
        }
        if let Some(id) = self.owned_building_at(pos, |site| site.kind.worker_resource().is_some())
        {
            return self.world.buildings[&id].center();
        }
        self.deposit_at(pos).map_or(pos, |d| d.pos)
    }

    pub(super) fn set_selected_rally(&mut self, pos: Vec2) {
        if let Some(b) = self.producer() {
            let target = self.rally_target(b, pos);
            self.pending_commands.push(Command::SetRally {
                building: b.id,
                target,
            });
        }
        self.cancel_mode();
    }

    pub(super) fn rally_preview(&self, pos: Vec2) -> Option<Inspection> {
        let b = self.producer()?;
        let goal = self.rally_target(b, pos);
        let detail = match self.world.rally_job_at(b.id, goal) {
            Some(RallyJob::Work(_, kind)) => {
                format!("Fill an open job at the {}", kind.spec().label)
            }
            Some(RallyJob::Gather(_, kind)) => format!("Gather {}", kind.label()),
            None if b.kind == BuildingKind::Harbor => "Sail to nearby water".into(),
            None => "Meet here after training".into(),
        };
        Some(Inspection {
            title: "Rally flag".into(),
            detail,
            hint: "Click to set flag".into(),
            pointer: Pointer::Target,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{Nation, Order};

    #[test]
    fn targeting_a_deposit_previews_the_actual_job_and_the_clear_action_removes_it() {
        let mut game = MatchState::solo(81, "Home", Nation::Rome);
        let player = game.local_faction;
        game.quick_select(QuickSelect::Building(BuildingKind::City));
        let deposit = game.world.known_deposits(player).next().unwrap();
        let (x, y) = game.camera.world_to_screen(deposit.pos);
        game.production_action(ProductionAction::Rally);
        game.handle_hover(x, y);
        let preview = game.hud().inspection.unwrap();
        assert_eq!(preview.detail, format!("Gather {}", deposit.kind.label()));
        game.handle_click(x, y, ClickKind::Select);
        game.queue_train(UnitKind::Citizen);
        game.plan_solo();
        let focus = game.hud();
        assert_eq!(focus.command_mode, CommandMode::Select);
        assert_eq!(
            focus.selection.producer.unwrap().job,
            Some(RallyJob::Gather(deposit.id, deposit.kind))
        );
        let (_, remaining, _) = focus.production.unwrap();
        for _ in 0..remaining {
            game.tick_solo();
        }
        assert!(
            game.world
                .units
                .values()
                .any(|u| u.owner == player && u.order == Order::Gather(deposit.id))
        );
        game.production_action(ProductionAction::Configure(ProductionOrder::ClearRally));
        game.plan_solo();
        assert_eq!(game.hud().selection.producer.unwrap().rally, None);
    }

    #[test]
    fn right_clicking_terrain_from_a_library_never_sends_a_rally_order() {
        let mut game = MatchState::solo(30, "Home", Nation::China);
        game.quick_select(QuickSelect::Building(BuildingKind::Library));
        game.handle_click(520., 531., ClickKind::Order);
        assert!(game.pending_commands.is_empty());
        assert!(game.hud().selection.producer.is_none());
    }
}
