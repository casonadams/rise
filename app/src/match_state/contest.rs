use super::{CommandMode, Inspection, MatchState, Pointer, countdown};
use rise_core::{
    Building, Command, EntityId, FIXED_SCALE, Vec2,
    sim::{CAPTURE_RADIUS, CaptureReport, CityStatus, Unit},
};

impl MatchState {
    pub(super) fn pointed_entity(&self, pos: Vec2) -> Option<EntityId> {
        self.foreign_at(pos)
            .map(|(id, _)| id)
            .or_else(|| self.friendly_at(pos))
    }

    fn land_force(&self) -> impl Iterator<Item = &Unit> {
        self.selected_combatants()
            .filter_map(|id| self.world.units.get(&id))
            .filter(|u| u.kind.is_land_combatant())
    }

    pub(super) fn contest_order(&self, pos: Vec2) -> Option<Command> {
        let city = self.pointed_entity(pos)?;
        let report = self.world.capture_report(self.local_faction, city)?;
        if !report.eligible {
            return None;
        }
        let units = self.land_force().map(|u| u.id).collect::<Vec<_>>();
        let target = self.world.buildings.get(&city)?.center();
        (!units.is_empty()).then_some(Command::Move { units, target })
    }

    pub(super) fn contest_card(&self, city: &Building, title: &str) -> Option<Inspection> {
        let viewer = self.local_faction;
        let report = self.world.capture_report(viewer, city.id)?;
        let (status, held) = match report.status {
            CityStatus::Secure => return None,
            CityStatus::Breached => ("Breached".to_owned(), false),
            CityStatus::Occupied {
                occupier,
                remaining_ticks,
            } => {
                let nation = self.world.factions.get(&occupier)?.nation.spec().name;
                (
                    format!(
                        "{nation}  ·  Assimilation in {}",
                        countdown(remaining_ticks)
                    ),
                    self.world.allied(viewer, occupier),
                )
            }
        };
        let verb = if held {
            "reinforce"
        } else if self.world.allied(viewer, city.owner) {
            "retake"
        } else {
            "occupy"
        };
        Some(Inspection {
            title: title.into(),
            detail: format!(
                "{status}\nYour side within {} tiles  ·  {} ({} infantry)\nStrongest rival in sight  ·  {}",
                CAPTURE_RADIUS / FIXED_SCALE,
                report.troops,
                report.infantry,
                report.strongest_rival
            ),
            hint: self.contest_hint(report, verb),
            pointer: if report.eligible {
                Pointer::Target
            } else {
                Pointer::Blocked
            },
        })
    }

    fn contest_hint(&self, report: CaptureReport, verb: &str) -> String {
        if !report.eligible {
            return "A treaty prevents your troops from taking control".into();
        }
        let mut force = self.land_force().peekable();
        if force.peek().is_none() {
            return "Bring infantry and outnumber each rival force".into();
        }
        let click = if self.command_mode == CommandMode::Attack {
            "Click"
        } else {
            "Right-click"
        };
        if report.infantry == 0 && !force.any(|unit| unit.kind.can_capture()) {
            return format!("{click} to reinforce  ·  Bring infantry to take control");
        }
        format!("{click} to {verb}")
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ClickKind, MatchState, Pointer};
    use rise_core::{
        BuildingKind, Command, EntityId, FactionId, Nation, Order, UnitKind, Vec2, sim::CityStatus,
    };

    fn breach() -> (MatchState, EntityId, Vec<EntityId>) {
        let mut game = MatchState::solo(221, "Home", Nation::Rome);
        let owner = game.local_faction;
        let city = game
            .world
            .buildings
            .values_mut()
            .find(|b| b.owner != owner && b.kind == BuildingKind::City)
            .unwrap();
        let (id, (x, y)) = (city.id, city.tile);
        city.hp = 1;
        let mut group = game.world.units.values_mut().filter(|u| u.owner == owner);
        let units = [UnitKind::Siege, UnitKind::Hoplite]
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                let unit = group.next().unwrap();
                unit.pos = Vec2::from_tile(x - 6 - i as i32, y);
                unit.order = Order::Idle;
                unit.kind = kind;
                unit.hp = kind.spec().max_hp;
                unit.id
            })
            .collect::<Vec<_>>();
        game.world.recompute_vision();
        game.world.step(&[(
            owner,
            Command::Attack {
                units: vec![units[0]],
                target: id,
            },
        )]);
        assert_eq!(game.world.city_status(id), Some(CityStatus::Breached));
        game.world.recompute_vision();
        game.camera.focus_tile(x, y);
        (game, id, units)
    }

    #[test]
    fn clicking_a_breached_city_brings_the_whole_land_force_in_to_claim_it() {
        let (mut game, target, units) = breach();
        let point = game.world.buildings[&target].center();
        let (x, y) = game.camera.world_to_screen(point);
        game.handle_hover(x, y);
        game.selected = vec![units[0]];
        let card = game.hud().inspection.unwrap();
        assert!(card.hint.contains("infantry"), "{card:?}");
        game.selected = units.clone();
        let card = game.hud().inspection.unwrap();
        assert_eq!(card.pointer, Pointer::Target);
        assert!(card.hint.contains("occupy"), "{card:?}");
        game.handle_click(x, y, ClickKind::Order);
        game.plan_solo();
        for id in &units {
            assert!(matches!(game.world.units[id].order, Order::MoveTo(_)));
        }
        for _ in 0..4 * rise_core::TICKS_PER_SECOND {
            game.world.step(&[]);
        }
        assert!(matches!(
            game.world.city_status(target),
            Some(CityStatus::Occupied {
                occupier: FactionId(0),
                ..
            })
        ));
        game.handle_hover(x, y);
        let card = game.hud().inspection.unwrap();
        assert!(
            card.detail.contains("2") && card.detail.contains("1 infantry"),
            "{card:?}"
        );
        assert!(card.hint.contains("reinforce"), "{card:?}");
    }
}
