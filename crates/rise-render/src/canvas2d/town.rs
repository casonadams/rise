use super::{
    Canvas2dRenderer, DrawableBuilding, IsoCamera, MeshKey, draw_hp_bar, faction_color, faction_rgb,
};
use crate::art::Sprite;
use crate::battle::{BattleView, Facing, Stride};
use crate::scene::DrawableUnit;
use rise_core::{FactionId, World, sim::CityStatus};

impl Canvas2dRenderer {
    pub(super) fn draw_building(
        &self,
        time: super::AnimationTime,
        b: &DrawableBuilding,
        cam: &IsoCamera,
    ) {
        if b.hp_ratio.is_none() {
            self.ctx.set_global_alpha(0.52);
        }
        let (w, h) = Sprite::dimensions(b.kind);
        let size = (w * cam.zoom, h * cam.zoom);
        self.draw_shadow(b.sx, b.sy, size.0 * 0.48);
        if b.selected {
            self.draw_selection_ring(b.sx, b.sy, size.0 * 0.57);
        }
        if !self.atlas.draw(
            &self.ctx,
            b.sprite,
            (b.sx, b.sy),
            size,
            Sprite::BUILDING_ANCHOR,
        ) && let Some(mesh) = self.meshes.get(MeshKey::Building(b.kind))
        {
            self.draw_mesh(mesh, b.tile_x, b.tile_y, Some(faction_rgb(b.owner)), cam);
        }
        let Some(hp) = b.hp_ratio else {
            self.ctx.set_global_alpha(1.);
            return;
        };
        if hp < 0.52 {
            self.draw_damage(b, hp, cam, time);
        }
        self.pennant(b, cam, time);
        if self.presentation.health.building(b) {
            draw_hp_bar(&self.ctx, b.sx, b.sy + size.1 * 0.28, size.0 * 0.6, hp);
        }
    }

    pub(super) fn draw_construction(&self, world: &World, cam: &IsoCamera, viewer: FactionId) {
        for site in crate::sites::Worksite::visible(world, viewer) {
            let (sx, sy) = cam.world_to_screen(site.center());
            let (w, h) = Sprite::dimensions(site.kind);
            let size = (w * cam.zoom, h * cam.zoom);
            if !cam.contains(sx, sy, size.0.max(size.1)) {
                continue;
            }
            self.draw_shadow(sx, sy, size.0 * 0.48);
            self.atlas.draw(
                &self.ctx,
                site.sprite,
                (sx, sy),
                size,
                Sprite::BUILDING_ANCHOR,
            );
            let y = sy + (size.1 * 0.3).max(cam.zoom * 27.);
            construction_bar(&self.ctx, sx, y, (size.0 * 0.7).clamp(40., 135.), site);
        }
    }

    pub(super) fn draw_unit_sprite(
        &self,
        world: &World,
        unit: &DrawableUnit,
        key: MeshKey,
        cam: &IsoCamera,
        battle: &BattleView,
    ) -> bool {
        let motion = battle.motion(unit.id);
        let sprite = if key == MeshKey::TradePost {
            Sprite::landscape(15)
        } else if self.atlas.ready(unit.sprite) {
            unit.sprite
        } else {
            Sprite::actor(world, &world.units[&unit.id])
        };
        let size = cam.zoom * sprite.actor_size(unit.kind);
        let facing = if key == MeshKey::TradePost {
            Facing::Right
        } else {
            motion.facing
        };
        if self.reduced_motion() {
            return self.paint_pose(unit, sprite, size, facing, (0., 0.));
        }
        let time = self.animation(world, battle);
        let stride = time.angle(12) + unit.id.0 as f32;
        let lift = if sprite.sheet == crate::art::Sheet::Naval {
            let phase = time.angle(80) + unit.id.0 as f32;
            self.wake(unit, size, phase);
            phase.sin() * 0.7 - 1.5
        } else if motion.stride == Stride::Walking {
            stride.sin().abs() * 0.48
        } else {
            0.
        };
        let (dx, dy) = battle.impulse(unit.id, world.tick, cam);
        self.paint_pose(unit, sprite, size, facing, (dx, dy - lift * cam.zoom))
    }

    pub(super) fn show_obscured(&self, unit: &DrawableUnit, cam: &IsoCamera, battle: &BattleView) {
        let facing = battle.motion(unit.id).facing;
        let size = unit.sprite.actor_size(unit.kind) * cam.zoom;
        if unit.selected {
            self.draw_selection_ring(unit.sx, unit.sy, 9. * cam.zoom);
            self.ctx.set_global_alpha(0.92);
        } else {
            self.ctx.set_global_alpha(0.57);
        }
        if !self.paint_pose(unit, unit.sprite, size, facing, (0., 0.)) {
            super::trace_ellipse(&self.ctx, unit.sx, unit.sy, size * 0.22, size * 0.12);
            self.ctx.set_fill_style_str(&faction_color(unit.owner));
            self.ctx.fill();
        }
        self.ctx.set_global_alpha(1.);
    }

    fn paint_pose(
        &self,
        unit: &DrawableUnit,
        sprite: Sprite,
        size: f32,
        facing: Facing,
        (dx, dy): (f32, f32),
    ) -> bool {
        let flip = facing == Facing::Left;
        if flip {
            self.ctx.save();
            if let Err(error) = self.ctx.scale(-1., 1.) {
                self.ctx.restore();
                web_sys::console::error_1(&error);
                return false;
            }
        }
        let x = (unit.sx + dx) * if flip { -1. } else { 1. };
        let drawn = self
            .atlas
            .draw_actor(&self.ctx, sprite, unit.owner, (x, unit.sy + dy), size);
        if flip {
            self.ctx.restore();
        }
        drawn
    }

    pub(super) fn capture_zones(&self, scene: &super::FrameScene, cam: &IsoCamera) {
        let radius = rise_core::sim::CAPTURE_RADIUS;
        let (rx, ry) = super::reach_radii(cam, radius);
        for city in &scene.buildings {
            let color = match city.city_status {
                None | Some(CityStatus::Secure) => continue,
                Some(CityStatus::Breached) => "#ffc069".to_owned(),
                Some(CityStatus::Occupied { occupier, .. }) => faction_color(occupier),
            };
            let (x, y) = (city.sx, city.sy);
            if !cam.contains(x, y, rx) {
                continue;
            }
            let ctx = &self.ctx;
            ctx.save();
            super::trace_ellipse(ctx, x, y, rx, ry);
            ctx.set_fill_style_str(&color);
            ctx.set_global_alpha(0.08);
            ctx.fill();
            ctx.set_global_alpha(0.92);
            for (stroke, width) in [("rgba(24,24,15,.76)", 4.), (color.as_str(), 2.)] {
                ctx.set_stroke_style_str(stroke);
                ctx.set_line_width(width);
                ctx.stroke();
            }
            ctx.restore();
        }
    }

    fn control_markers(&self, city: &DrawableBuilding, cam: &IsoCamera, accent: &str) {
        let (rx, ry) = super::reach_radii(cam, rise_core::sim::CAPTURE_RADIUS);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(accent);
        ctx.set_stroke_style_str("#171e23");
        ctx.set_line_width(1.);
        for (u, v) in [(rx, 0.), (-rx, 0.), (0., ry), (0., -ry)] {
            super::trace_diamond(ctx, city.sx + u, city.sy + v, 5., 4.);
            ctx.fill();
            ctx.stroke();
        }
    }

    pub(super) fn city_badge(&self, building: &DrawableBuilding, cam: &IsoCamera) {
        let (Some(name), Some(status)) = (building.city_name, building.city_status) else {
            return;
        };
        let mut label = if building.is_capital {
            format!("★  {name}")
        } else {
            name.to_string()
        };
        let accent = match status {
            CityStatus::Secure => "#cba363".to_owned(),
            CityStatus::Breached => {
                label.push_str("  ·  Breached");
                "#ffad68".to_owned()
            }
            CityStatus::Occupied {
                occupier,
                remaining_ticks,
            } => {
                let time = crate::presentation::countdown(remaining_ticks);
                label.push_str(&format!("  ·  Assimilation {time}"));
                faction_color(occupier)
            }
        };
        let ctx = &self.ctx;
        let width = (label.chars().count() as f64 * 7.4 + 19.).max(58.);
        let x = f64::from(building.sx);
        let (y, panel) = if status == CityStatus::Secure {
            (
                f64::from(building.sy + cam.zoom * 14.),
                "rgba(10,26,29,.94)",
            )
        } else {
            self.control_markers(building, cam, &accent);
            (f64::from(building.sy - cam.zoom * 32.) - 10., "#111827")
        };
        ctx.set_fill_style_str(panel);
        ctx.fill_rect(x - width * 0.5, y, width, 19.);
        ctx.set_line_width(if status == CityStatus::Secure { 1. } else { 2. });
        ctx.set_stroke_style_str(&accent);
        ctx.stroke_rect(x - width * 0.5, y, width, 19.);
        ctx.set_fill_style_str("#f7dc95");
        ctx.set_font("bold 13px Georgia, serif");
        ctx.set_text_align("center");
        if let Err(e) = ctx.fill_text(&label, x, y + 14.) {
            web_sys::console::error_1(&e);
        }
    }
}

fn construction_bar(
    ctx: &web_sys::CanvasRenderingContext2d,
    cx: f32,
    y: f32,
    width: f32,
    site: crate::sites::Worksite,
) {
    let (center, y, w) = (f64::from(cx), f64::from(y), f64::from(width));
    let x = center - w * 0.5;
    ctx.set_fill_style_str("#102329e8");
    ctx.fill_rect(x - 1., y - 1., w + 2., 6.);
    let progress = site.progress;
    ctx.set_fill_style_str(&faction_color(site.owner));
    ctx.fill_rect(x - 6., y - 1., 5., 6.);
    ctx.fill_rect(x + w + 1., y - 1., 5., 6.);
    ctx.set_fill_style_str("#ffce6a");
    ctx.fill_rect(x, y, w * f64::from(progress), 4.);
    ctx.set_fill_style_str("#fff1aa");
    ctx.fill_rect(x, y, w * f64::from(progress), 1.);
    let Some(job) = site.crew else {
        return;
    };
    let start = cx - job.assigned.saturating_sub(1) as f32 * 4.;
    for i in 0..job.assigned {
        let mark = start + 8. * i as f32;
        super::trace_ellipse(ctx, mark, y as f32 + 9., 3., 3.);
        ctx.set_fill_style_str(if i < job.on_site {
            "#ffe598"
        } else {
            "#739caa"
        });
        ctx.fill();
        ctx.set_line_width(1.5);
        ctx.set_stroke_style_str("#142228");
        ctx.stroke();
    }
}
