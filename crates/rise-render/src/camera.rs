use rise_core::{FIXED_SCALE, Vec2};

const BASE_TILE_W: f32 = 44.0;
const BASE_TILE_H: f32 = 22.0;
pub const MINIMAP_SIZE: f32 = 144.0;
pub const MINIMAP_MARGIN: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct IsoCamera {
    pub center_x: f32,
    pub center_y: f32,
    pub zoom: f32,
    pub viewport_w: f32,
    pub viewport_h: f32,
}

impl IsoCamera {
    pub fn new(viewport_w: f32, viewport_h: f32) -> Self {
        Self {
            center_x: 10.0,
            center_y: 10.0,
            zoom: 1.18,
            viewport_w,
            viewport_h,
        }
    }

    pub fn focus_tile(&mut self, tx: i32, ty: i32) {
        self.center_x = tx as f32;
        self.center_y = ty as f32;
    }

    pub fn pan_screen(&mut self, dx: f32, dy: f32) {
        let tw = BASE_TILE_W * self.zoom;
        let th = BASE_TILE_H * self.zoom;
        let iso_x = dx / tw;
        let iso_y = dy / th;
        self.center_x -= iso_x + iso_y;
        self.center_y -= iso_y - iso_x;
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.45, 2.5);
    }

    pub fn tile_to_screen(&self, tx: f32, ty: f32) -> (f32, f32) {
        let rx = tx - self.center_x;
        let ry = ty - self.center_y;
        let sx = (rx - ry) * (BASE_TILE_W * 0.5) * self.zoom + self.viewport_w * 0.5;
        let sy = (rx + ry) * (BASE_TILE_H * 0.5) * self.zoom + self.viewport_h * 0.5;
        (sx, sy)
    }

    pub fn world_to_screen(&self, pos: Vec2) -> (f32, f32) {
        self.tile_to_screen(
            pos.x as f32 / FIXED_SCALE as f32,
            pos.y as f32 / FIXED_SCALE as f32,
        )
    }

    pub fn screen_to_world(&self, sx: f32, sy: f32) -> Vec2 {
        let nx = (sx - self.viewport_w * 0.5) / (BASE_TILE_W * 0.5 * self.zoom);
        let ny = (sy - self.viewport_h * 0.5) / (BASE_TILE_H * 0.5 * self.zoom);
        let tx = (nx + ny) * 0.5 + self.center_x;
        let ty = (ny - nx) * 0.5 + self.center_y;
        Vec2::new(
            (tx * FIXED_SCALE as f32).round() as i32,
            (ty * FIXED_SCALE as f32).round() as i32,
        )
    }

    pub fn tile_half_size(&self) -> (f32, f32) {
        (BASE_TILE_W * 0.5 * self.zoom, BASE_TILE_H * 0.5 * self.zoom)
    }

    pub fn project_3d(
        &self,
        tile_x: f32,
        tile_y: f32,
        local_x: f32,
        local_y: f32,
        local_z: f32,
    ) -> (f32, f32) {
        let (sx, sy) = self.tile_to_screen(tile_x + local_x, tile_y + local_z);
        (sx, sy - local_y * BASE_TILE_H * 1.15 * self.zoom)
    }

    pub fn minimap_hit_test(&self, sx: f32, sy: f32, map_w: i32, map_h: i32) -> Option<(i32, i32)> {
        let ox = MINIMAP_MARGIN;
        let oy = self.viewport_h - MINIMAP_SIZE - MINIMAP_MARGIN;
        if sx < ox || sx > ox + MINIMAP_SIZE || sy < oy || sy > oy + MINIMAP_SIZE {
            return None;
        }
        let tx = (((sx - ox) / MINIMAP_SIZE) * map_w as f32).floor() as i32;
        let ty = (((sy - oy) / MINIMAP_SIZE) * map_h as f32).floor() as i32;
        Some((tx.clamp(0, map_w - 1), ty.clamp(0, map_h - 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_and_world_projection_roundtrip() {
        let cam = IsoCamera::new(1280.0, 720.0);
        let world = Vec2::from_tile(14, 9);
        let (sx, sy) = cam.world_to_screen(world);
        let back = cam.screen_to_world(sx, sy);
        assert!((back.x - world.x).abs() <= 2);
        assert!((back.y - world.y).abs() <= 2);
    }

    #[test]
    fn minimap_hit_test_maps_inside_and_rejects_outside() {
        let cam = IsoCamera::new(1280.0, 720.0);
        assert_eq!(cam.minimap_hit_test(600.0, 300.0, 48, 48), None);
        let center_x = MINIMAP_MARGIN + MINIMAP_SIZE * 0.5;
        let center_y = 720.0 - MINIMAP_MARGIN - MINIMAP_SIZE * 0.5;
        assert_eq!(
            cam.minimap_hit_test(center_x, center_y, 48, 48),
            Some((24, 24))
        );
    }
}
