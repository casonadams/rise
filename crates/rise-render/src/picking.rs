use crate::{IsoCamera, art::Sprite};
use rise_core::{Building, Vec2, sim::Unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnitHit {
    Body,
    Feet,
}

impl IsoCamera {
    fn sprite_offset(&self, pointer: Vec2, anchor: Vec2) -> (f32, f32) {
        let (x, y) = self.world_to_screen(pointer);
        let (cx, cy) = self.world_to_screen(anchor);
        ((x - cx) / self.zoom, (y - cy) / self.zoom)
    }

    pub fn hits_building(&self, pointer: Vec2, building: &Building) -> bool {
        self.hits_structure(pointer, building.center(), building.kind)
    }

    pub fn hits_structure(
        &self,
        pointer: Vec2,
        center: Vec2,
        kind: rise_core::BuildingKind,
    ) -> bool {
        let (dx, dy) = self.sprite_offset(pointer, center);
        Sprite::covers(kind, dx, dy)
    }

    pub fn unit_hit(
        &self,
        pointer: Vec2,
        unit: &Unit,
        world: &rise_core::World,
        battle: &crate::battle::BattleView,
    ) -> Option<UnitHit> {
        let (dx, dy) = self.sprite_offset(pointer, battle.feet(unit));
        let size = battle.actor(world, unit).actor_size(unit.kind);
        let pad = (4. / self.zoom).max(1.);
        let inside = dx.abs() <= size * 0.34 + pad
            && dy >= -size * Sprite::UNIT_ANCHOR - pad
            && dy <= pad + 2.;
        inside.then_some(if dy < -size * 0.16 {
            UnitHit::Body
        } else {
            UnitHit::Feet
        })
    }

    pub fn hits_landmark(&self, pointer: Vec2, pos: Vec2) -> bool {
        let (dx, dy) = self.sprite_offset(pointer, pos);
        let width = Sprite::RUIN_WIDTH;
        let top = Sprite::TOKEN_OFFSET;
        let token = Sprite::token_radius(self.zoom) / self.zoom;
        (dx / (width * 0.51)).powi(2) + ((dy + width * 0.27) / (width * 0.49)).powi(2) <= 1.
            || (dx * dx + (dy + top).powi(2)) <= token * token
    }

    pub fn hits_resource(&self, pointer: Vec2, pos: Vec2) -> bool {
        let (dx, dy) = self.sprite_offset(pointer, pos);
        let width = Sprite::DEPOSIT_WIDTH;
        (dx / (width * 0.55)).powi(2) + ((dy + width * 0.25) / (width * 0.51)).powi(2) <= 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resources_pick_by_their_painted_bounds_at_every_zoom() {
        let site = Vec2::from_tile(14, 12);
        let mut cam = IsoCamera::new(740., 465.);
        for zoom in [0.5, 1., 2., 3.6] {
            cam.zoom = zoom;
            let (x, y) = cam.world_to_screen(site);
            let top = cam.screen_to_world(x, y - 26. * zoom);
            assert_ne!(site.to_tile(), top.to_tile());
            assert!(cam.hits_resource(top, site));
            assert!(cam.hits_resource(site, site));
            assert!(!cam.hits_resource(cam.screen_to_world(x + 30. * zoom, y), site));
        }
    }
}
