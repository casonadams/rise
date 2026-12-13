use super::{Canvas2dRenderer, IsoCamera, RARE_MARKER, Sprite, trace_diamond};
use crate::terrain::Prop;
use rise_core::{FactionId, Visibility, World};

impl Canvas2dRenderer {
    pub(super) fn draw_landscape(&self, props: &[Prop]) {
        for prop in props {
            let (x, y) = prop.base;
            if prop.visibility == Visibility::Explored {
                self.ctx.set_global_alpha(0.46);
            }
            self.draw_shadow(x, y, prop.width * 0.44);
            self.atlas.draw(
                &self.ctx,
                prop.sprite,
                prop.base,
                (prop.width, prop.width * 0.88),
                0.88,
            );
            self.ctx.set_global_alpha(1.);
        }
    }

    pub(super) fn draw_goods(&self, world: &World, viewer: FactionId, cam: &IsoCamera) {
        for (x, y) in world.discovered_oil(viewer) {
            let pos = cam.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
            let variant = crate::terrain::scramble(x as u32, y as u32, world.seed as u32);
            let sprite = Sprite::oil_field(world.factions[&viewer].age, variant);
            self.draw_commodity(sprite, pos, cam, "#e7b74f");
        }
        for site in world.discovered_rares(viewer) {
            self.draw_commodity(
                Sprite::rare(site.kind),
                cam.world_to_screen(site.pos),
                cam,
                RARE_MARKER,
            );
        }
    }

    fn draw_commodity(&self, sprite: Sprite, (x, y): (f32, f32), cam: &IsoCamera, color: &str) {
        let width = Sprite::DEPOSIT_WIDTH * cam.zoom;
        if !cam.contains(x, y, width) {
            return;
        }
        self.draw_shadow(x, y, width * 0.5);
        self.atlas
            .draw(&self.ctx, sprite, (x, y), (width, width * 0.84), 0.78);
        self.commodity_pin((x, y), cam, color);
    }

    pub(super) fn deposit_count(
        &self,
        (x, y): (f32, f32),
        kind: rise_core::ResourceKind,
        remaining: i32,
    ) {
        let ctx = &self.ctx;
        let (cx, cy) = (f64::from(x), f64::from(y));
        ctx.set_fill_style_str("rgba(10,26,29,.94)");
        ctx.fill_rect(cx - 23., cy - 10., 46., 18.);
        ctx.set_line_width(1.);
        ctx.set_stroke_style_str("#d6b879");
        ctx.stroke_rect(cx - 23., cy - 10., 46., 18.);
        self.atlas.draw(
            ctx,
            Sprite::resource(kind),
            (x - 13., y - 1.),
            (15., 15.),
            0.5,
        );
        ctx.set_fill_style_str("#fff0ca");
        ctx.set_font("bold 11px system-ui");
        ctx.set_text_align("center");
        if let Err(error) = ctx.fill_text(&remaining.to_string(), cx + 8., cy + 3.) {
            web_sys::console::error_1(&error);
        }
    }

    pub(super) fn commodity_pin(&self, (x, y): (f32, f32), cam: &IsoCamera, color: &str) {
        let width = Sprite::DEPOSIT_WIDTH * cam.zoom;
        let r = (2.5 * cam.zoom).max(2.5);
        trace_diamond(&self.ctx, x, y + width * 0.13, r, r * 1.28);
        self.ctx.set_fill_style_str(color);
        self.ctx.fill();
        self.ctx.set_stroke_style_str("#122934");
        self.ctx.set_line_width(1.2);
        self.ctx.stroke();
    }
}
