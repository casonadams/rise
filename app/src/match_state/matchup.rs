use super::{CommandMode, Inspection, MatchState, Pointer};
use rise_core::{
    Command, EntityId,
    sim::{AttackPreview, HitPower},
};

#[derive(Default)]
pub(super) struct Engagement {
    units: Vec<EntityId>,
    in_range: usize,
    blocked: usize,
    favored: usize,
    power: Option<HitPower>,
}

impl Engagement {
    fn add(&mut self, id: EntityId, preview: AttackPreview) {
        let power = match preview {
            AttackPreview::Blocked => {
                self.blocked += 1;
                return;
            }
            AttackPreview::Approach(power) => power,
            AttackPreview::InRange(power) => {
                self.in_range += 1;
                power
            }
        };
        if self.units.is_empty() {
            self.power = Some(power);
        } else if self.power != Some(power) {
            self.power = None;
        }
        self.units.push(id);
        self.favored += usize::from(power.matchup_pct > 100);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.units.is_empty() && self.blocked == 0
    }

    pub(super) fn order(self, target: EntityId) -> Option<Command> {
        (!self.units.is_empty()).then_some(Command::Attack {
            units: self.units,
            target,
        })
    }

    fn summary(&self) -> String {
        let total = self.units.len();
        let reach = match (self.in_range, total) {
            (0, 1) => "Must approach".into(),
            (1, 1) => "In range".into(),
            (count, _) => format!("{count} of {total} in range"),
        };
        if self.blocked > 0 {
            return format!("{reach}  ·  {} blocked", self.blocked);
        }
        if let Some(power) = self.power {
            let modifier = match power.matchup_pct {
                100 => String::new(),
                pct => format!(" ({:+}%)", pct - 100),
            };
            let each = if total > 1 { " each" } else { "" };
            return format!("{reach}  ·  {} per hit{each}{modifier}", power.per_hit);
        }
        if self.favored == 0 {
            reach
        } else {
            format!("{reach}  ·  {} with bonus", self.favored)
        }
    }
}

impl MatchState {
    pub(super) fn engagement(&self, target: EntityId) -> Engagement {
        let mut group = Engagement::default();
        for &id in &self.selected {
            if self.command_mode == CommandMode::Attack
                && !self
                    .world
                    .units
                    .get(&id)
                    .is_some_and(|u| u.kind.is_combatant())
            {
                continue;
            }
            if let Some(preview) = self.world.attack_preview(self.local_faction, id, target) {
                group.add(id, preview);
            }
        }
        group
    }

    pub(super) fn target_card(&self, card: &mut Inspection, label: &str, target: EntityId) {
        let group = self.engagement(target);
        card.pointer = Pointer::Target;
        card.hint = if group.is_empty() {
            if self
                .selected
                .iter()
                .any(|id| self.world.units.contains_key(id))
            {
                "Right-click to move here"
            } else {
                label
            }
        } else if group.units.is_empty() {
            card.pointer = Pointer::Blocked;
            "Beyond reach from the shoreline"
        } else {
            card.detail.push('\n');
            card.detail.push_str(&group.summary());
            if self.command_mode == CommandMode::Attack {
                "Click to engage"
            } else {
                "Right-click to attack"
            }
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ClickKind, MatchState, Pointer};
    use rise_core::{Command, EntityId, FactionId, Nation, UnitKind, Vec2};

    fn inland_engagement() -> (MatchState, Vec<EntityId>, EntityId, (f32, f32)) {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let point = Vec2::from_tile(20, 20);
        let mut own = state
            .world
            .units
            .values_mut()
            .filter(|u| u.owner == state.local_faction);
        let mut group = Vec::new();
        for (kind, x) in [
            (UnitKind::Warship, 0),
            (UnitKind::Hoplite, 19),
            (UnitKind::Slinger, 14),
        ] {
            let u = own.next().unwrap();
            u.kind = kind;
            u.pos = Vec2::from_tile(x, 20);
            group.push(u.id);
        }
        let rival = state
            .world
            .units
            .values_mut()
            .find(|u| u.owner == FactionId(1))
            .unwrap();
        rival.kind = UnitKind::Cavalry;
        rival.pos = point;
        let enemy = rival.id;
        state.world.recompute_vision();
        state.camera.focus_tile(20, 20);
        let (x, y) = state.camera.world_to_screen(point);
        state.handle_hover(x, y);
        (state, group, enemy, (x, y))
    }

    #[test]
    fn an_inland_order_leaves_unreachable_ships_on_their_current_mission() {
        let (mut game, units, target, (x, y)) = inland_engagement();
        game.selected = vec![units[0]];
        assert_eq!(game.hud().inspection.unwrap().pointer, Pointer::Blocked);
        game.handle_click(x, y, ClickKind::Order);
        assert!(game.pending_commands.is_empty());
        game.selected = units.clone();
        let attack = Command::Attack {
            units: units[1..].to_vec(),
            target,
        };
        game.handle_click(x, y, ClickKind::Order);
        assert_eq!(game.pending_commands.pop(), Some(attack.clone()));
        game.start_attack_targeting();
        game.handle_click(x, y, ClickKind::Select);
        assert_eq!(game.pending_commands.pop(), Some(attack));
    }

    #[test]
    fn cards_distinguish_a_counter_from_a_mixed_group_closing_the_distance() {
        let (mut game, units, _, _) = inland_engagement();
        game.selected = vec![units[1]];
        let card = game.hud().inspection.unwrap();
        assert!(
            card.detail.contains("24 per hit") && card.detail.contains("+50%"),
            "{card:?}"
        );
        assert!(card.detail.contains("In range"), "{card:?}");
        game.selected = units;
        let card = game.hud().inspection.unwrap();
        assert!(
            card.detail.contains("1 of 2 in range") && card.detail.contains("1 blocked"),
            "{card:?}"
        );
    }
}
