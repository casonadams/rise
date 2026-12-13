use super::MatchState;
use rise_core::sim::{RequestId, RequestKind, TeamOrder};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Calls {
    pub(crate) cooldown: u32,
    pub(crate) active: Vec<MapCall>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapCall {
    pub(crate) id: RequestId,
    pub(crate) kind: RequestKind,
    pub(crate) sender: Option<String>,
    pub(crate) tile: (i32, i32),
    pub(crate) remaining: u32,
    pub(crate) ready: usize,
    pub(crate) sent: usize,
    pub(crate) total: usize,
}

impl MatchState {
    pub(super) fn can_request(&self) -> bool {
        let player = self.local_faction;
        self.world.has_teammate(player) && self.world.request_cooldown(player) == 0
    }

    pub(super) fn calls(&self) -> Option<Calls> {
        let player = self.local_faction;
        let world = &self.world;
        if !world.has_teammate(player) {
            return None;
        }
        let active = world
            .team_requests(player)
            .map(|call| {
                let name = (call.id.sender != player)
                    .then(|| world.factions[&call.id.sender].name.clone());
                MapCall {
                    id: call.id,
                    sender: name,
                    tile: call.tile,
                    kind: call.kind,
                    remaining: call.remaining(world.tick),
                    ready: world.response_force(player, call.id).len(),
                    sent: call.sent_by(player),
                    total: call.dispatched(),
                }
            })
            .collect();
        Some(Calls {
            cooldown: world.request_cooldown(player),
            active,
        })
    }

    pub(crate) fn answer_call(&mut self, id: RequestId) {
        if !self.world.response_force(self.local_faction, id).is_empty() {
            self.pending_commands.push(TeamOrder::Answer(id).command());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{
        FactionId, Nation, Order, UnitKind, World,
        sim::{Skirmish, Teams},
    };
    use rise_render::MapMode;
    const HOME: FactionId = FactionId(0);
    const ALLY: FactionId = FactionId(2);

    fn side() -> MatchState {
        let world = World::new_game(
            41,
            &[
                ("East", Nation::Rome),
                ("North", Nation::Egypt),
                ("West", Nation::Japan),
                ("South", Nation::China),
            ],
            Skirmish {
                teams: Teams::TwoSides,
                ..Default::default()
            },
        );
        MatchState::from_world(world, HOME, vec![ALLY])
    }

    #[test]
    fn marking_a_team_request_keeps_the_current_selection_and_waits_for_the_ally() {
        let mut game = side();
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let scout = game.selected[0];
        let mark = MapMode::Request(RequestKind::Scout);
        game.show_map(mark);
        let (left, top, size) = game.camera.minimap_bounds();
        let (x, y) = (left + size * 0.5, top + size * 0.5);
        let tile = game.minimap_tile(x, y).unwrap();
        game.handle_click(x, y, ClickKind::Order);
        assert_eq!(game.camera.map, MapMode::Territory);
        assert!(game.pending_commands.is_empty());
        game.show_map(mark);
        game.handle_click(x, y, ClickKind::Select);
        game.plan_solo();
        let pending = game.hud().standings.calls.unwrap();
        assert_eq!(pending.active.len(), 1);
        assert_eq!(pending.active[0].tile, tile);
        assert_eq!(pending.active[0].total, 0);
        assert_eq!(pending.cooldown, rise_core::sim::REQUEST_INTERVAL);
        game.show_map(mark);
        assert_eq!(game.camera.map, MapMode::Territory);
        assert_eq!(game.selected, [scout]);
        assert_eq!(game.world.units[&scout].order, Order::Idle);
        game.tick_solo();
        assert_eq!(game.hud().standings.calls.unwrap().active[0].total, 1);
    }

    #[test]
    fn answering_a_request_once_commits_the_available_scout_and_retains_the_sender() {
        let mut game = side();
        game.world.apply_command(
            ALLY,
            &TeamOrder::Request {
                kind: RequestKind::Scout,
                tile: (27, 29),
            }
            .command(),
        );
        let first = game.hud().standings.calls.unwrap().active.remove(0);
        assert_eq!(first.sender.as_deref(), Some("West"));
        assert_eq!(first.ready, 1);
        game.answer_call(first.id);
        game.plan_solo();
        let active = game.hud().standings.calls.unwrap().active.remove(0);
        assert_eq!(active.sent, 1);
        assert_eq!(active.ready, 0);
        assert_eq!(active.total, 1);
        game.answer_call(first.id);
        assert!(game.pending_commands.is_empty());
    }

    #[test]
    fn single_player_duels_do_not_offer_team_signals() {
        let mut game = MatchState::solo(43, "Home", Nation::Greece);
        game.show_map(MapMode::Request(RequestKind::Advance));
        assert_eq!(game.camera.map, MapMode::Inset);
        assert!(game.hud().standings.calls.is_none());
    }
}
