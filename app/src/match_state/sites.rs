use super::{ClickKind, CommandMode, MatchState};
use rise_core::{Command, ManagementOrder, Staffing};
use rise_render::sites::{LabelHit, SiteLabels};

impl MatchState {
    pub(super) fn visible_labels(&self) -> SiteLabels {
        if self.command_mode == CommandMode::Select && !self.camera.map.expanded() {
            self.labels
        } else {
            SiteLabels::Hidden
        }
    }

    pub(super) fn site_label(&self, point: (f32, f32)) -> Option<LabelHit> {
        self.visible_labels()
            .hit(&self.world, self.local_faction, &self.camera, point)
    }

    pub(super) fn choose_site(&mut self, hit: LabelHit, kind: ClickKind) {
        let (LabelHit::Select(id) | LabelHit::Staff(id)) = hit;
        let Some(building) = self.world.buildings.get(&id) else {
            return;
        };
        match kind {
            ClickKind::Order => self.issue_context_order(building.center()),
            ClickKind::Waypoint => self.waypoint(building.center()),
            ClickKind::Select if matches!(hit, LabelHit::Staff(_)) => {
                self.pending_commands
                    .push(Command::Manage(ManagementOrder::Staff(Staffing::Fill(id))));
            }
            ClickKind::Select | ClickKind::Toggle | ClickKind::Similar => self.selected = vec![id],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{BuildChoice, QuickSelect};
    use rise_core::{BuildingKind, Nation, UnitKind};
    use rise_render::sites::SiteLabel;

    #[test]
    fn an_idle_citizen_can_fill_a_vacancy_without_deselecting_the_scout() {
        let mut game = MatchState::solo(2026, "Home", Nation::Persia);
        let player = game.local_faction;
        game.labels = SiteLabels::Manage;
        let id = game
            .world
            .buildings
            .values()
            .find(|b| b.owner == player && b.kind == BuildingKind::Farm)
            .unwrap()
            .id;
        game.world.apply_command(
            player,
            &Command::Manage(ManagementOrder::Staff(Staffing::Release(id))),
        );
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let before = game.selected.clone();
        assert_eq!(before.len(), 1);
        let sites = game.labels.layout(&game.world, player, &game.camera);
        let site = sites.iter().find(|s| s.id == id).unwrap();
        let (x, y) = (
            site.left + site.width - 12.,
            site.top + SiteLabel::HEIGHT * 0.5,
        );
        game.handle_hover(x, y);
        assert_eq!(
            game.hud().inspection.unwrap().hint,
            "Assign the nearest idle citizen"
        );
        game.handle_click(x, y, ClickKind::Select);
        game.plan_solo();
        assert_eq!(game.selected, before);
        assert_eq!(game.world.worker_slots(id).unwrap().available(), 0);
        let updated = game.labels.layout(&game.world, player, &game.camera);
        let site = updated.iter().find(|s| s.id == id).unwrap();
        game.handle_click(site.left + 8., site.top + 4., ClickKind::Select);
        assert_eq!(game.selected, vec![id]);
        game.command_mode = CommandMode::Place(BuildChoice::Building(BuildingKind::City));
        assert!(game.site_label((site.left + 8., site.top + 4.)).is_none());
    }
}
