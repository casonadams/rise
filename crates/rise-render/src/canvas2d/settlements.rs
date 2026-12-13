use super::{Canvas2dRenderer, IsoCamera, Sprite};
use crate::terrain::Neighborhood;
use rise_core::{Age, FactionId, UnitKind, Vec2, Visibility, World};

impl Canvas2dRenderer {
    pub(super) fn draw_settlements(&self, lots: &[Neighborhood], cam: &IsoCamera) {
        let project = |(x, y)| cam.world_to_screen(Vec2::from_tile(x, y));
        let ctx = &self.ctx;
        ctx.begin_path();
        for lot in lots {
            if let Some(city) = lot.street {
                let (sx, sy) = project(city);
                let (ex, ey) = project(lot.tile);
                ctx.move_to(sx.into(), sy.into());
                ctx.line_to(ex.into(), ey.into());
            }
        }
        for (width, color) in [
            (5.5, "rgba(85,63,38,.26)"),
            (3.5, "rgba(214,183,130,.7)"),
            (1.8, "rgba(246,218,167,.46)"),
        ] {
            ctx.set_stroke_style_str(color);
            ctx.set_line_width(width * f64::from(cam.zoom));
            ctx.stroke();
        }
        for lot in lots {
            let (x, y) = project(lot.tile);
            let size = lot.width * cam.zoom;
            self.draw_shadow(x, y + size * 0.04, size * 0.54);
            self.atlas
                .draw(ctx, lot.sprite, (x, y), (size, size * 0.88), 0.80);
        }
    }

    pub(super) fn draw_shipping(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        clock: super::AnimationTime,
    ) {
        if world.settings().landscape.has_waterways() {
            return;
        }
        let w = world.map.width;
        let h = world.map.height;
        let age = world.factions.get(&viewer).map_or(Age::Ancient, |f| f.age);
        let craft = |kind, historic| {
            let sprite = if age >= Age::Industrial {
                Sprite::unit(kind, age)
            } else {
                Sprite::trade(historic)
            };
            (sprite, sprite.actor_size(kind))
        };
        let merchant = craft(UnitKind::TradeShip, 7);
        let skiff = craft(UnitKind::FishingBoat, 6);
        let coast = [
            ((9, 1), (9., -2.), merchant),
            ((1, 10), (-1.5, 10.), skiff),
            ((w - 8, 1), ((w - 8) as f32, -1.8), skiff),
            ((w - 2, 11), (w as f32 + 2., 11.), merchant),
            ((9, h - 2), (9., h as f32 + 1.5), merchant),
            ((1, h - 11), (-2., (h - 11) as f32), skiff),
            ((w - 9, h - 2), ((w - 9) as f32, h as f32 + 1.8), skiff),
            ((w - 2, h - 9), (w as f32 + 2., (h - 9) as f32), merchant),
        ];
        let t = clock.angle(2400);
        for ((x, y), (a, b), (sprite, size)) in coast {
            if world.visibility_at(viewer, x, y) == Visibility::Unexplored {
                continue;
            }
            let (sx, sy) = cam.tile_to_screen(a, b);
            if !cam.contains(sx, sy, 80. * cam.zoom) {
                continue;
            }
            let phase = t + (a + b);
            let pos = (
                sx + 7. * (phase * 3.).cos() * cam.zoom,
                sy + 1.2 * (phase * 29.).sin() * cam.zoom,
            );
            self.moored_boat(sprite, pos, size * cam.zoom, phase);
        }
    }

    fn moored_boat(&self, sprite: Sprite, (x, y): (f32, f32), size: f32, phase: f32) {
        self.draw_shadow(x, y, size * 0.48);
        let lapping = (phase * 32.).sin() * 0.015;
        self.ctx.set_line_width(f64::from((size * 0.012).max(0.8)));
        for (drift, height, color) in [
            (-0.23, 0.026 + lapping, "rgba(222,255,255,.54)"),
            (0.15, 0.02 - lapping, "rgba(197,248,245,.51)"),
            (-0.14, 0.074 + lapping, "rgba(245,255,244,.30)"),
        ] {
            let a = x + drift * size;
            let b = y + height * size;
            self.ctx.begin_path();
            self.ctx.move_to((a - size * 0.19).into(), b.into());
            self.ctx.quadratic_curve_to(
                a.into(),
                (b + size * 0.05).into(),
                (a + size * 0.21).into(),
                (b - size * 0.03).into(),
            );
            self.ctx.set_stroke_style_str(color);
            self.ctx.stroke();
        }
        self.atlas
            .draw(&self.ctx, sprite, (x, y), (size, size * 0.9), 0.9);
    }
}
