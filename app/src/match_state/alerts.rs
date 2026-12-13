use super::MatchState;
use rise_core::{BuildingKind, sim::CityStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) tile: (i32, i32),
    pub(crate) message: &'static str,
}

impl MatchState {
    pub(crate) fn alert(&self) -> Option<Alert> {
        let world = &self.world;
        let owner = self.local_faction;
        if world.winner.is_some() || world.factions[&owner].defeated {
            return None;
        }
        if let Some(siege) = world.capital_sieges().find(|s| s.defender == owner)
            && let Some(city) = world.buildings.get(&siege.city)
        {
            return Some(Alert {
                tile: city.tile,
                message: if city.owner == owner {
                    "Capital occupied  ·  Send infantry to retake it"
                } else {
                    "Capital annexed  ·  Breach it and send infantry"
                },
            });
        }
        let cities = world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == BuildingKind::City);
        for city in cities {
            if matches!(
                world.city_status(city.id),
                Some(CityStatus::Breached | CityStatus::Occupied { .. })
            ) {
                return Some(Alert {
                    tile: city.tile,
                    message: "City breached  ·  Rally infantry at the center",
                });
            }
        }
        let nearest = world.border_threat(owner);
        nearest.map(|u| Alert {
            tile: u.pos.to_tile(),
            message: "Enemy troops inside your borders",
        })
    }

    pub(crate) fn focus_alert(&mut self) {
        if let Some(alert) = self.alert() {
            self.camera.focus_tile(alert.tile.0, alert.tile.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::match_state::{MatchState, QuickSelect};
    use rise_core::{BuildingKind, FactionId, Nation, UnitKind, Vec2};

    #[test]
    fn warnings_ignore_hidden_rivals_and_focus_visible_incursions_without_replacing_selection() {
        let mut game = MatchState::solo(91, "Home", Nation::Rome);
        game.quick_select(QuickSelect::Building(BuildingKind::Library));
        let selected = game.selected.clone();
        let id = game
            .world
            .units
            .values()
            .find(|u| u.owner == FactionId(1))
            .unwrap()
            .id;
        game.world.units.get_mut(&id).unwrap().kind = UnitKind::Cavalry;
        assert!(game.alert().is_none());
        let pos = Vec2::from_tile(12, 8);
        game.world.units.get_mut(&id).unwrap().pos = pos;
        game.world.recompute_vision();
        assert_eq!(game.hud().standings.alert.unwrap().tile, pos.to_tile());
        game.focus_alert();
        assert_eq!((game.camera.center_x, game.camera.center_y), (12., 8.));
        assert_eq!(game.selected, selected);
        game.world.units.get_mut(&id).unwrap().kind = UnitKind::Scout;
        assert!(game.alert().is_none());
    }
}
