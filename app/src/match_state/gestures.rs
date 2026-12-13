use super::{CommandMode, MatchState};
use rise_core::Vec2;
use rise_render::{MapMode, SelectRect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ClickKind {
    Select,
    Order,
    Waypoint,
    Toggle,
    Similar,
}

impl MatchState {
    pub(crate) fn show_map(&mut self, mode: MapMode) {
        if let MapMode::Request(_) = mode {
            if !self.can_request() {
                return;
            }
            self.cancel_mode();
        }
        self.preview_march = None;
        self.camera.map = if let MapMode::Trade(draft) = mode {
            self.cancel_mode();
            MapMode::Trade(self.trade_view(draft))
        } else {
            mode
        };
        self.select_rect = None;
        self.clear_hover();
    }

    pub(super) fn minimap_tile(&self, x: f32, y: f32) -> Option<(i32, i32)> {
        self.camera
            .minimap_hit_test(x, y, self.world.map.width, self.world.map.height)
    }

    pub(super) fn drag_minimap(&mut self, rect: SelectRect) -> bool {
        if self.minimap_tile(rect.x0, rect.y0).is_none() {
            return false;
        }
        let (x, y, side) = self.camera.minimap_bounds();
        if let Some((tx, ty)) =
            self.minimap_tile(rect.x1.clamp(x, x + side), rect.y1.clamp(y, y + side))
        {
            self.camera.focus_tile(tx, ty);
        }
        self.select_rect = None;
        true
    }

    pub(crate) fn drag_map(&mut self, rect: SelectRect, dx: f32, dy: f32) {
        if !self.drag_minimap(rect) && !self.camera.map.expanded() {
            self.camera.pan_screen(dx, dy);
        }
    }

    pub(crate) fn preview_box(&mut self, rect: SelectRect) {
        if !self.drag_minimap(rect) && !self.camera.map.expanded() {
            self.select_rect = Some(rect);
        }
    }

    pub(crate) fn handle_click(&mut self, x: f32, y: f32, kind: ClickKind) {
        if let MapMode::Trade(draft) = self.camera.map {
            return self.choose_hub((x, y), kind, draft);
        }
        if kind == ClickKind::Order && self.command_mode != CommandMode::Select {
            return self.cancel_mode();
        }
        if let Some(tile) = self.minimap_tile(x, y) {
            let target = self.chart_pin((x, y)).map_or(tile, |pin| pin.pos.to_tile());
            self.map_click(target, kind);
            return;
        }
        if self.camera.map.expanded() {
            return;
        }
        if let Some(hit) = self.site_label((x, y)) {
            return self.choose_site(hit, kind);
        }
        let pos = self.camera.screen_to_world(x, y);
        if kind == ClickKind::Toggle
            && let CommandMode::Place(choice @ super::BuildChoice::Building(_)) = self.command_mode
        {
            return self.repeat_placement(choice, pos.to_tile());
        }
        match kind {
            ClickKind::Order => self.issue_context_order(pos),
            ClickKind::Waypoint => self.waypoint(pos),
            ClickKind::Toggle if self.command_mode == CommandMode::Select => self.toggle_unit(pos),
            ClickKind::Similar if self.command_mode == CommandMode::Select => {
                self.select_similar(pos)
            }
            ClickKind::Similar | ClickKind::Select | ClickKind::Toggle => {
                self.handle_primary_click(pos)
            }
        }
    }

    fn map_click(&mut self, (tx, ty): (i32, i32), kind: ClickKind) {
        if let MapMode::Request(request) = self.camera.map {
            if kind != ClickKind::Order && self.can_request() {
                self.pending_commands.push(
                    rise_core::sim::TeamOrder::Request {
                        kind: request,
                        tile: (tx, ty),
                    }
                    .command(),
                );
            }
            self.show_map(MapMode::Territory);
            return;
        }
        if kind == ClickKind::Waypoint {
            self.waypoint(Vec2::from_tile(tx, ty));
        } else if kind == ClickKind::Order {
            self.issue_context_order(Vec2::from_tile(tx, ty));
        } else {
            self.click_minimap(tx, ty);
            if !matches!(self.command_mode, CommandMode::Flight(_)) {
                self.show_map(MapMode::Inset);
            }
        }
    }

    fn toggle_unit(&mut self, pos: Vec2) {
        let Some(id) = self
            .friendly_at(pos)
            .filter(|id| self.world.units.contains_key(id))
        else {
            return;
        };
        self.selected
            .retain(|item| self.world.units.contains_key(item));
        if self.selected.contains(&id) {
            self.selected.retain(|&item| item != id);
        } else {
            self.selected.push(id);
            self.selected.sort_unstable();
        }
    }

    pub(crate) fn select_kind(&mut self, kind: rise_core::UnitKind) {
        self.cancel_mode();
        self.selected.retain(|id| {
            self.world.units.get(id).is_some_and(|actor| {
                actor.owner == self.local_faction && actor.hp > 0 && actor.kind == kind
            })
        });
    }

    fn select_similar(&mut self, pos: Vec2) {
        let Some(unit) = self
            .selected
            .first()
            .and_then(|id| self.world.units.get(id))
            .filter(|u| {
                self.camera
                    .unit_hit(pos, u, &self.world, &self.battle)
                    .is_some()
            })
        else {
            self.select_near(pos);
            return;
        };
        self.selected = self
            .world
            .units
            .values()
            .filter(|u| u.owner == self.local_faction && u.kind == unit.kind && u.hp > 0)
            .filter(|u| {
                let (x, y) = self.camera.world_to_screen(self.battle.feet(u));
                self.camera.contains(x, y, 0.) && self.minimap_tile(x, y).is_none()
            })
            .map(|u| u.id)
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::SoloSetup;
    use rise_core::{Nation, UnitKind};

    #[test]
    fn a_secondary_click_on_either_map_cancels_targeting_and_keeps_current_orders() {
        let mut game = MatchState::skirmish(41, "A", SoloSetup::new(Nation::Rome));
        let unit = game
            .world
            .units
            .values_mut()
            .find(|u| u.owner == game.local_faction)
            .unwrap();
        unit.kind = UnitKind::Hoplite;
        game.selected = vec![unit.id];
        for mode in [MapMode::Inset, MapMode::Territory] {
            game.start_attack_targeting();
            game.show_map(mode);
            let (x, y, side) = game.camera.minimap_bounds();
            game.handle_click(x + side / 2.0, y + side / 2.0, ClickKind::Order);
            assert!(game.pending_commands.is_empty());
            assert_eq!(game.command_mode, CommandMode::Select);
        }
    }

    #[test]
    fn shift_selection_toggles_and_double_tap_selects_only_peers_in_the_viewport() {
        let mut game = MatchState::skirmish(41, "A", SoloSetup::new(Nation::Rome));
        let owner = game.local_faction;
        let mut local = game
            .world
            .units
            .values_mut()
            .filter(|u| u.owner == owner && u.kind == UnitKind::Citizen);
        let mut ids = Vec::new();
        for x in [19, 21, 42] {
            let u = local.next().unwrap();
            u.pos = Vec2::from_tile(x, 20);
            ids.push(u.id);
        }
        game.camera = rise_render::IsoCamera::new(850., 480.);
        game.camera.zoom = 2.;
        game.camera.focus_tile(20, 20);
        let click = |game: &mut MatchState, i: usize, kind| {
            let (x, y) = game.camera.world_to_screen(game.world.units[&ids[i]].pos);
            game.handle_click(x, y, kind);
        };
        click(&mut game, 0, ClickKind::Select);
        click(&mut game, 1, ClickKind::Toggle);
        assert_eq!(game.selected, ids[..2]);
        click(&mut game, 1, ClickKind::Toggle);
        assert_eq!(game.selected, [ids[0]]);
        click(&mut game, 0, ClickKind::Similar);
        assert_eq!(game.selected, ids[..2]);
        assert!(game.pending_commands.is_empty());
    }
}
