use super::{Inspection, MatchState, Pointer};
use rise_core::{
    Command, EntityId, UnitKind, Vec2, Visibility,
    sim::{INCOME_SECONDS, Landmark, LandmarkStatus, MarchMode},
};

impl MatchState {
    fn landmark_at(&self, pos: Vec2) -> Option<(Landmark, LandmarkStatus)> {
        self.world
            .known_landmarks(self.local_faction)
            .filter(|(site, _)| self.camera.hits_landmark(pos, site.pos))
            .min_by_key(|(site, _)| site.pos.distance_sq(pos))
    }

    fn surveyor(&self, site: Landmark) -> Option<EntityId> {
        self.mobile_units()
            .filter(|id| self.world.units[id].kind == UnitKind::Scout)
            .min_by_key(|id| (self.world.units[id].pos.distance_sq(site.pos), *id))
    }

    pub(super) fn survey_order(&self, pos: Vec2) -> Option<Command> {
        let (site, LandmarkStatus::Lost) = self.landmark_at(pos)? else {
            return None;
        };
        let scout = self.surveyor(site)?;
        Some(self.travel(vec![scout], site.pos, MarchMode::Move))
    }

    pub(super) fn landmark_inspection(&self, pos: Vec2) -> Option<Inspection> {
        let (site, state) = self.landmark_at(pos)?;
        self.landmark_card(site, state)
    }

    pub(super) fn landmark_card(
        &self,
        site: Landmark,
        state: LandmarkStatus,
    ) -> Option<Inspection> {
        let kind = site.kind.resource().label();
        let (x, y) = site.pos.to_tile();
        let detail = match state {
            LandmarkStatus::Lost => format!(
                "{}s survey   ·   First to finish wins {} {kind}",
                Landmark::SURVEY_TICKS / rise_core::TICKS_PER_SECOND,
                Landmark::CACHE
            ),
            LandmarkStatus::Surveyed => "Surveyed  ·  No nation holds this ground".to_string(),
            LandmarkStatus::Restored { owner, .. } => {
                format!("Restored by {}", self.world.factions.get(&owner)?.name)
            }
        };
        let detail = if self.world.visibility_at(self.local_faction, x, y) == Visibility::Explored {
            format!("Last seen   ·   {detail}")
        } else {
            detail
        };
        let hint = if let Some(ticks) = self.world.survey_remaining(self.local_faction, site.id) {
            format!(
                "Surveying  ·  Stay here for {}s",
                ticks.div_ceil(rise_core::TICKS_PER_SECOND)
            )
        } else if state != LandmarkStatus::Lost {
            format!(
                "Hold this tile for +{} {kind} every {INCOME_SECONDS}s",
                Landmark::RATE
            )
        } else if self.surveyor(site).is_some() {
            "Right-click to survey with your nearest selected scout".into()
        } else {
            "Send a scout to survey these ruins".into()
        };
        Some(Inspection {
            title: site.kind.name().to_string(),
            detail,
            hint,
            pointer: Pointer::Target,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{FIXED_SCALE, Nation, TICKS_PER_SECOND};
    use rise_render::art::Sprite;

    #[test]
    fn picking_the_cache_icon_sends_the_scout_to_its_ground_tile() {
        let mut m = MatchState::solo(421, "Local", Nation::Rome);
        let player = m.local_faction;
        m.world
            .vision
            .get_mut(&player)
            .unwrap()
            .reveal_circle(&m.world.map, 8, 8, 32);
        let (site, _) = m.world.known_landmarks(player).next().unwrap();
        m.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let scout = m.selected[0];
        m.world.units.get_mut(&scout).unwrap().pos =
            Vec2::new(site.pos.x - 4 * FIXED_SCALE, site.pos.y);
        m.world.recompute_vision();
        m.camera.focus_world(site.pos);
        let (x, y) = m.camera.world_to_screen(site.pos);
        let top = y - Sprite::TOKEN_OFFSET * m.camera.zoom;
        assert_ne!(
            m.camera.screen_to_world(x, top).to_tile(),
            site.pos.to_tile()
        );
        m.handle_hover(x, top);
        let info = m.hud().inspection.unwrap();
        assert_eq!(info.title, site.kind.name());
        assert!(info.hint.contains("Right-click"));
        m.handle_click(x, top, ClickKind::Order);
        m.plan_solo();
        for _ in 0..Landmark::SURVEY_TICKS + TICKS_PER_SECOND * 2 {
            m.tick_solo();
        }
        let report = m
            .hud()
            .bulletins
            .into_iter()
            .find(|b| b.target == Some(site.id))
            .unwrap();
        assert!(report.title.contains(site.kind.resource().label()));
        m.quick_select(QuickSelect::Entity(site.id));
        assert_eq!(m.selected, vec![scout]);
        assert!(m.hud().bulletins.is_empty());
        assert!(m.world.units[&scout].pos.within(site.pos, Landmark::REACH));
    }
}
