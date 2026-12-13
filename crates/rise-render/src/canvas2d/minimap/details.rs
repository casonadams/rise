use super::{FrameScene, Inset, chart::label, faction_color};
use crate::{
    MapMode,
    canvas2d::{atlas::Atlas, trace_diamond, trace_ellipse},
    overview::{Feature, ResourcePin},
    scene::DrawableBuilding,
};
use rise_core::{BuildingKind, FactionId, Terrain, Vec2, Visibility, World};

impl Inset<'_> {
    pub(super) fn draw_atlas(
        &self,
        world: &World,
        viewer: FactionId,
        scene: &FrameScene,
        mode: MapMode,
        atlas: &Atlas,
    ) {
        self.grid();
        self.bridges(world, viewer);
        match mode {
            MapMode::Trade(map) => return self.network(world, viewer, map),
            MapMode::Territory | MapMode::Request(_) | MapMode::Inset => self.units(world, scene),
            MapMode::Resources => self.resources(world, viewer, atlas),
        }
        self.destinations(world, viewer, scene);
        self.settlements(scene, mode);
    }

    fn grid(&self) {
        let ctx = self.ctx;
        ctx.begin_path();
        for n in 1..8 {
            let offset = f64::from(n) * self.size / 8.;
            ctx.move_to(0., offset);
            ctx.line_to(self.size, offset);
            ctx.move_to(offset, 0.);
            ctx.line_to(offset, self.size);
        }
        ctx.set_stroke_style_str("rgba(249,223,176,.13)");
        ctx.set_line_width(1.);
        ctx.stroke();
    }

    fn bridges(&self, world: &World, viewer: FactionId) {
        if !world.settings().landscape.has_waterways() {
            return;
        }
        let ctx = self.ctx;
        let w = self.step.0;
        for y in 0..world.map.height {
            for x in 0..world.map.width {
                if world.map.terrain_at(x, y) != Terrain::Bridge
                    || world.visibility_at(viewer, x, y) == Visibility::Unexplored
                {
                    continue;
                }
                let (u, v) = self.point(Vec2::from_tile(x, y));
                ctx.set_fill_style_str("#f8d99c");
                ctx.fill_rect(u - w * 0.5, v - w * 0.35, w + 0.5, w * 0.7);
                ctx.set_fill_style_str("#69452a");
                for gap in [-0.4, 0.4] {
                    ctx.fill_rect(u - w * 0.5, v + gap * w, w + 0.5, 1.);
                }
            }
        }
    }

    fn destinations(&self, world: &World, viewer: FactionId, scene: &FrameScene) {
        let ctx = self.ctx;
        ctx.set_stroke_style_str("#f6df9e");
        ctx.set_line_width(1.5);
        for u in scene
            .units
            .iter()
            .filter(|u| u.owner == viewer && u.selected)
        {
            let (x, y) = self.point(world.units[&u.id].pos);
            ctx.begin_path();
            ctx.move_to(x, y);
            for pos in crate::orders::route(world, viewer, u.id) {
                let tile = pos.to_tile();
                if world.visibility_at(viewer, tile.0, tile.1) == Visibility::Unexplored {
                    break;
                }
                let (u, v) = self.point(pos);
                ctx.line_to(u, v);
            }
            ctx.stroke();
        }
    }

    fn units(&self, world: &World, scene: &FrameScene) {
        let ctx = self.ctx;
        for unit in &scene.units {
            let pos = world.units[&unit.id].pos;
            let (x, y) = self.point(pos);
            let r = if unit.kind.is_combatant() { 3.7 } else { 2.7 };
            trace_ellipse(ctx, x as f32, y as f32, r, r);
            ctx.set_fill_style_str(&faction_color(unit.owner));
            ctx.fill();
            ctx.set_stroke_style_str(if unit.selected { "#fffdd4" } else { "#112e30" });
            ctx.set_line_width(if unit.selected { 1.7 } else { 1. });
            ctx.stroke();
        }
    }

    fn settlements(&self, scene: &FrameScene, mode: MapMode) {
        let ctx = self.ctx;
        let mut labels = Vec::new();
        for b in scene.buildings.iter().filter(|b| {
            matches!(
                b.kind,
                BuildingKind::City
                    | BuildingKind::Fort
                    | BuildingKind::Harbor
                    | BuildingKind::Wonder
            )
        }) {
            let (x, y) = self.point(b.center);
            let r = if b.is_capital { 9. } else { 5. };
            if b.is_capital {
                self.star(x, y, r);
            } else {
                trace_diamond(ctx, x as f32, y as f32, r as f32, r as f32);
            }
            ctx.set_fill_style_str(&faction_color(b.owner));
            ctx.fill();
            ctx.set_stroke_style_str(if b.is_capital { "#ffe389" } else { "#f3efda" });
            ctx.set_line_width(1.6);
            ctx.stroke();
            if matches!(mode, MapMode::Territory | MapMode::Request(_)) && self.size >= 320. {
                self.place_name(b, &mut labels);
            }
        }
    }

    fn place_name(&self, b: &DrawableBuilding, placed: &mut Vec<(f64, f64, f64)>) {
        let Some(name) = b.city_name else {
            return;
        };
        let title = match self.identity {
            crate::presentation::Identity::Colors => name.to_string(),
            crate::presentation::Identity::Numbered => {
                format!("P{}  ·  {name}", b.owner.seat_number())
            }
        };
        let width = title.chars().count() as f64 * 7. + 13.;
        let (u, v) = self.point(b.center);
        let x = u.clamp(width * 0.5, self.size - width * 0.5);
        let Some(y) = [v + 13., v - 32., v + 34., v - 53.].into_iter().find(|y| {
            *y > 0.
                && *y + 19. < self.size
                && placed
                    .iter()
                    .all(|&(cx, cy, w)| (x - cx).abs() > (width + w) * 0.5 || (y - cy).abs() > 20.)
        }) else {
            return;
        };
        placed.push((x, y, width));
        let ctx = self.ctx;
        ctx.set_fill_style_str("rgba(7,26,30,.9)");
        ctx.fill_rect(x - width * 0.5, y, width, 18.);
        ctx.set_text_align("center");
        ctx.set_font("bold 12px Georgia, serif");
        ctx.set_fill_style_str("#ffdf9b");
        label(ctx, &title, x, y + 13.);
    }

    fn star(&self, x: f64, y: f64, r: f64) {
        let ctx = self.ctx;
        ctx.begin_path();
        for i in 0..10 {
            let angle = std::f64::consts::PI * f64::from(i) / 5.;
            let d = if i % 2 == 0 { r } else { r * 0.47 };
            ctx.line_to(x + angle.sin() * d, y - angle.cos() * d);
        }
        ctx.close_path();
    }

    fn resources(&self, world: &World, viewer: FactionId, atlas: &Atlas) {
        for pin in ResourcePin::known(world, viewer) {
            self.pin(atlas, pin);
        }
    }

    fn pin(&self, atlas: &Atlas, pin: ResourcePin) {
        let (x, y) = self.point(pin.pos);
        let (icon, color) = pin.feature.symbol();
        let ctx = self.ctx;
        let step = self.step.0 as f32;
        let size = ResourcePin::size(step);
        let radius = ResourcePin::radius(step);
        if matches!(pin.feature, Feature::Landmark(..)) {
            let outer = pin.outer_radius(step);
            trace_ellipse(ctx, x as f32, y as f32, outer, outer);
            ctx.set_fill_style_str("#071c24");
            ctx.fill();
            ctx.set_stroke_style_str(color);
            ctx.set_line_width(1.8);
            ctx.stroke();
        }
        trace_ellipse(ctx, x as f32, y as f32, radius, radius);
        ctx.set_fill_style_str("#133038");
        ctx.fill();
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(1.5);
        ctx.stroke();
        if !atlas.draw(ctx, icon, (x as f32, y as f32), (size, size), 0.5) {
            ctx.set_fill_style_str(color);
            ctx.fill_rect(x - 2., y - 2., 4., 4.);
        }
    }
}
