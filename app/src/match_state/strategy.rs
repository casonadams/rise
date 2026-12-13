use super::{CommandMode, Inspection, MapCursor, MatchState, Pointer};
use rise_core::{Terrain, Visibility};
use rise_render::{
    MapMode,
    overview::{Feature, ResourcePin},
};

impl MatchState {
    pub(crate) fn focus_objective(&mut self) {
        if let Some(zone) = self.world.mission_zone() {
            self.camera.focus_world(zone.center);
            self.clear_hover();
        }
    }

    pub(crate) fn focus_site(&mut self, kind: rise_core::BuildingKind) {
        let center = (self.camera.center_x as i32, self.camera.center_y as i32);
        self.clear_hover();
        if let Some((x, y)) = rise_render::next_site(&self.world, self.local_faction, kind, center)
        {
            self.show_map(MapMode::Inset);
            let site = rise_core::Vec2::from_tile(x, y);
            self.camera.focus_world(site);
            self.cursor = MapCursor::Suggested(kind, site);
        } else if rise_render::suggests_sites_for(kind) {
            self.cursor = MapCursor::NoSite(kind);
        }
    }

    pub(super) fn chart_pin(&self, at: (f32, f32)) -> Option<ResourcePin> {
        if matches!(self.command_mode, CommandMode::Flight(_)) {
            return None;
        }
        self.camera
            .resource_pin(&self.world, self.local_faction, at)
    }

    pub(super) fn map_inspection(&self) -> Option<Inspection> {
        let (x, y) = self.cursor_point()?;
        if let MapMode::Trade(draft) = self.camera.map {
            return self.hub_inspection((x, y), draft);
        }
        let tile = self.minimap_tile(x, y)?;
        let pin = self.chart_pin((x, y));
        if self.command_mode == CommandMode::Select
            && let Some(Feature::Landmark(site, state)) = pin.map(|p| p.feature)
        {
            return self.landmark_card(site, state);
        }
        let tile = pin.map_or(tile, |p| p.pos.to_tile());
        let visibility = self.world.visibility_at(self.local_faction, tile.0, tile.1);
        let label = match visibility {
            Visibility::Unexplored => "Uncharted".into(),
            Visibility::Visible | Visibility::Explored => match pin {
                Some(pin) => feature_label(pin.feature),
                None => self.map_label(tile),
            },
        };
        let detail = match visibility {
            Visibility::Unexplored => "Send a scout to explore".into(),
            Visibility::Explored => "Last seen".into(),
            Visibility::Visible => self.claimant(tile),
        };
        let hint = if matches!(self.camera.map, MapMode::Request(_)) {
            "Mark a request for your team"
        } else {
            self.destination_hint()
        };
        Some(Inspection {
            title: format!("{label}  ·  {}, {}", tile.0, tile.1),
            detail,
            hint: hint.into(),
            pointer: Pointer::Select,
        })
    }

    fn destination_hint(&self) -> &'static str {
        match self.command_mode {
            CommandMode::Flight(service) => service.label(),
            CommandMode::Attack => "Set attack destination",
            CommandMode::Waypoint => "Add route stop",
            CommandMode::Rally => "Set rally point",
            CommandMode::Target(super::Assignment::Patrol) => "Set patrol route",
            CommandMode::Select
            | CommandMode::Target(super::Assignment::Escort | super::Assignment::Repair)
            | CommandMode::Place(_)
            | CommandMode::Garrison => "Go here",
        }
    }

    fn claimant(&self, (x, y): (i32, i32)) -> String {
        if self.world.map.contested_at(x, y) {
            return "Contested ground".into();
        }
        let Some(owner) = self.world.map.owner_at(x, y) else {
            return "Neutral".into();
        };
        let faction = &self.world.factions[&owner];
        if owner == self.local_faction {
            "Home territory".into()
        } else if let Some(terms) = self.pact_hint(owner) {
            terms
        } else if self.world.allied(owner, self.local_faction) {
            format!("{}  ·  Ally", faction.name)
        } else {
            format!("{}  ·  Rival", faction.name)
        }
    }

    fn map_label(&self, tile: (i32, i32)) -> String {
        if let Some(b) = self
            .world
            .known_buildings(self.local_faction)
            .find(|b| b.tile == tile)
        {
            if let Some(name) = b.city_name {
                return name.to_string();
            }
            return b
                .wonder
                .map_or(b.kind.spec().label, |w| w.spec().label)
                .into();
        }
        match self.world.map.terrain_at(tile.0, tile.1) {
            Terrain::Grass => "Grassland",
            Terrain::Forest => "Forest",
            Terrain::Hill => "Hill",
            Terrain::Water => "Water",
            Terrain::Bridge => "Crossing",
        }
        .into()
    }
}

fn feature_label(feature: Feature) -> String {
    match feature {
        Feature::Landmark(site, _) => site.kind.name().to_string(),
        Feature::Rare(kind) => format!("{}  ·  Rare good", kind.spec().label),
        Feature::Deposit(node) => node.remaining.map_or_else(
            || node.kind.label().to_owned(),
            |n| format!("{n} {}", node.kind.label()),
        ),
        Feature::Oil => "Oil field".into(),
        Feature::Shoal => "Fishing shoal".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{Command, Nation, UnitKind, Vec2};

    #[test]
    fn finding_sites_can_reach_a_scouted_island_and_compare_plots_without_spending() {
        use crate::{
            match_state::BuildChoice,
            skirmish::{MapNumber, SoloSetup},
        };
        use rise_core::{
            BuildingKind,
            sim::{Landscape, Opening},
        };
        let map = MapNumber::read("127").unwrap();
        let mut plan = SoloSetup::new(Nation::Persia);
        plan.settings.landscape = Landscape::Archipelago;
        plan.settings.opening = Opening::Industrial;
        let mut game = MatchState::free_play(plan.free_play(map), "Home");
        let owner = game.local_faction;
        let away = (53, 53);
        let w = &mut game.world;
        w.vision
            .get_mut(&owner)
            .unwrap()
            .reveal_circle(&w.map, away.0, away.1, 9);
        w.recompute_vision();
        assert_eq!(w.visibility_at(owner, away.0, away.1), Visibility::Explored);
        let before = w.checksum();
        let kind = BuildingKind::City;
        game.start_build(BuildChoice::Building(kind));
        let center = |g: &MatchState| (g.camera.center_x as i32, g.camera.center_y as i32);
        game.focus_site(kind);
        let first = center(&game);
        assert!(
            game.world.map.same_landmass(away, first),
            "was shown {first:?}"
        );
        assert!(game.world.can_place_building(owner, kind, first));
        assert_eq!(game.hover_tile(), Some(first));
        for (w, h) in [(390., 631.), (668., 199.), (1280., 720.)] {
            game.camera.viewport_w = w;
            game.camera.viewport_h = h;
            assert_eq!(game.hover_tile(), Some(first), "viewport {w} x {h}");
        }
        game.focus_site(kind);
        assert_ne!(center(&game), first);
        assert_eq!(game.world.checksum(), before);
        assert!(game.pending_commands.is_empty());
    }

    #[test]
    fn a_failed_search_explains_how_to_get_a_suggestion_until_the_player_points_elsewhere() {
        use super::super::BuildChoice;
        use rise_core::{BuildingKind, sim::Chapter};
        let mut game = MatchState::campaign(Chapter::Lifeline, "Home");
        let city = BuildingKind::City;
        let before = game.world.checksum();
        game.start_build(BuildChoice::Building(city));
        game.focus_site(city);
        let info = game
            .hud()
            .inspection
            .expect("explain why no sites are suggested");
        assert!(info.detail.contains("Scout"));
        assert_eq!(game.hover_tile(), None);
        game.handle_hover(game.camera.viewport_w * 0.5, game.camera.viewport_h * 0.5);
        assert!(game.hover_tile().is_some());
        assert_ne!(game.hud().inspection.unwrap(), info);
        assert_eq!(game.world.checksum(), before);
        assert!(game.pending_commands.is_empty());
    }

    #[test]
    fn strategic_orders_use_the_same_tile_as_the_camera_and_do_not_reveal_unseen_land() {
        let mut game = MatchState::solo(43, "Home", Nation::Greece);
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let scout = game.selected[0];
        let home = game.camera.center_x;
        game.show_map(MapMode::Territory);
        let (left, top, size) = game.camera.minimap_bounds();
        let tile = (game.world.map.width / 2, game.world.map.height / 2);
        let (x, y) = (left + size * 0.5, top + size * 0.5);
        game.handle_hover(x, y);
        assert!(
            game.hud()
                .inspection
                .unwrap()
                .title
                .starts_with("Uncharted")
        );
        game.handle_click(x, y, ClickKind::Order);
        assert_eq!(
            game.pending_commands,
            [Command::Move {
                units: vec![scout],
                target: Vec2::from_tile(tile.0, tile.1)
            }]
        );
        assert_eq!(game.camera.center_x, home);
        assert_eq!(game.camera.map, MapMode::Territory);
        game.handle_click(x, y, ClickKind::Select);
        assert_eq!(game.camera.map, MapMode::Inset);
        assert_eq!(
            (game.camera.center_x, game.camera.center_y),
            (tile.0 as f32, tile.1 as f32)
        );
        assert_eq!(game.selected, [scout]);
        assert_eq!(
            game.world.visibility_at(game.local_faction, tile.0, tile.1),
            Visibility::Unexplored
        );
    }

    #[test]
    fn chart_pins_accept_clicks_and_inspection_across_the_painted_icon() {
        let mut game = MatchState::solo(13, "A", Nation::Rome);
        let owner = game.local_faction;
        let deposit = game.world.known_deposits(owner).next().unwrap();
        let (dx, dy) = deposit.pos.to_tile();
        game.show_map(MapMode::Resources);
        game.camera.viewport_w = 860.;
        game.camera.viewport_h = 650.;
        let (x, y, side) = game.camera.minimap_bounds();
        let edge = x + (dx as f32 + 1.15) * side / game.world.map.width as f32;
        let mid = y + (dy as f32 + 0.5) * side / game.world.map.height as f32;
        game.handle_hover(edge, mid);
        let title = game.hud().inspection.unwrap().title;
        assert!(title.contains(deposit.kind.label()), "{title}");
        game.handle_click(edge, mid, ClickKind::Select);
        assert_eq!(
            (game.camera.center_x, game.camera.center_y),
            (dx as f32, dy as f32)
        );
    }

    #[test]
    fn resource_cards_use_visible_deposits_and_hide_on_leaving_the_chart() {
        let mut game = MatchState::solo(13, "A", Nation::Rome);
        let owner = game.local_faction;
        let deposit = game.world.known_deposits(owner).next().unwrap();
        let (dx, dy) = deposit.pos.to_tile();
        game.show_map(MapMode::Resources);
        let (x, y, side) = game.camera.minimap_bounds();
        game.handle_hover(
            x + (dx as f32 + 0.5) * side / game.world.map.width as f32,
            y + (dy as f32 + 0.5) * side / game.world.map.height as f32,
        );
        assert!(
            game.hud()
                .inspection
                .unwrap()
                .title
                .contains(deposit.kind.label())
        );
        game.show_map(MapMode::Inset);
        assert!(game.hud().inspection.is_none());
    }
}
