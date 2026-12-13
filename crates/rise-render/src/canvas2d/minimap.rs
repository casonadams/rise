mod aviation;
mod chart;
mod details;
mod routes;
use super::{Canvas2dRenderer, FrameScene, IsoCamera, RARE_MARKER, faction_color};
pub(super) use chart::Chart;
use rise_core::{BuildingKind, FIXED_SCALE, FactionId, Vec2, World};
use web_sys::CanvasRenderingContext2d;

struct Inset<'a> {
    ctx: &'a CanvasRenderingContext2d,
    step: (f64, f64),
    size: f64,
    identity: crate::presentation::Identity,
}

impl Canvas2dRenderer {
    pub(super) fn draw_minimap(
        &self,
        world: &World,
        overlay: super::RenderOverlay,
        cam: &IsoCamera,
        scene: &FrameScene,
        battle: &crate::battle::BattleView,
    ) {
        let ctx = &self.ctx;
        let viewer = overlay.viewer;
        let (x, y, size) = cam.minimap_bounds();
        let size = f64::from(size);
        ctx.save();
        if cam.map.expanded() {
            self.chart
                .table(ctx, cam, world, viewer, self.presentation.identity);
        }
        if let Err(err) = ctx.translate(x.into(), y.into()) {
            ctx.restore();
            web_sys::console::error_1(&err);
            return;
        }
        ctx.set_fill_style_str("#081f25");
        ctx.fill_rect(-5., -5., size + 10., size + 10.);
        for (inset, color) in [(4.5, "#d2b574"), (1.5, "#668480")] {
            ctx.set_line_width(1.);
            ctx.set_stroke_style_str(color);
            ctx.stroke_rect(-inset, -inset, size + inset * 2., size + inset * 2.);
        }
        ctx.begin_path();
        ctx.rect(0., 0., size, size);
        ctx.clip();
        let inset = Inset {
            ctx,
            size,
            identity: self.presentation.identity,
            step: (
                size / f64::from(world.map.width),
                size / f64::from(world.map.height),
            ),
        };
        if let Err(err) = self.chart.paint(ctx, world, viewer, cam.map, size) {
            web_sys::console::error_1(&err);
        }
        if let Some(survey) = &scene.survey {
            inset.open_land(survey);
        }
        inset.viewport(cam);
        if cam.map.expanded() {
            inset.draw_atlas(world, viewer, scene, cam.map, &self.atlas);
        } else {
            inset.markers(world, viewer, scene);
        }
        inset.mission(world);
        inset.airspace(world, scene, overlay);
        inset.skirmishes(battle, viewer, world.tick);
        inset.team_markers(world, viewer, self.animation(world, battle));
        ctx.restore();
    }
}

impl Inset<'_> {
    fn open_land(&self, survey: &rise_core::sim::FrontierSurvey) {
        let (w, h) = self.step;
        self.ctx.begin_path();
        for &(x, y) in survey.open_tiles() {
            self.ctx.rect(f64::from(x) * w, f64::from(y) * h, w, h);
        }
        self.ctx.set_fill_style_str("rgba(255,210,93,.76)");
        self.ctx.fill();
    }

    fn mission(&self, world: &World) {
        if let Some(zone) = world.mission_zone() {
            let (x, y) = self.point(zone.center);
            let radius = f64::from(zone.radius) / f64::from(FIXED_SCALE);
            super::mission::zone_marker(
                self.ctx,
                (x as f32, y as f32),
                ((self.step.0 * radius) as f32, (self.step.1 * radius) as f32),
            );
        }
    }

    fn team_markers(&self, world: &World, viewer: FactionId, time: super::AnimationTime) {
        use super::requests::{Scale, pin};
        for call in world.team_requests(viewer) {
            let (x, y) = self.point(call.destination());
            let scale = if self.size >= 260. {
                Scale::Chart
            } else {
                Scale::Inset
            };
            pin(self.ctx, call, (x as f32, y as f32), scale, time);
        }
    }

    fn point(&self, pos: Vec2) -> (f64, f64) {
        crate::overview::chart_point(pos, self.step)
    }

    fn markers(&self, world: &World, viewer: FactionId, scene: &FrameScene) {
        self.ctx.set_fill_style_str(RARE_MARKER);
        for site in world.discovered_rares(viewer) {
            let (x, y) = self.point(site.pos);
            self.ctx.fill_rect(x - 1., y - 1., 2.5, 2.5);
        }
        for (site, status) in world.known_landmarks(viewer) {
            let (x, y) = self.point(site.pos);
            self.ctx
                .set_fill_style_str(crate::overview::Feature::landmark_tint(status));
            self.ctx.fill_rect(x - 1.6, y - 1.6, 3.2, 3.2);
        }
        for unit in &scene.units {
            let (x, y) = self.point(world.units[&unit.id].pos);
            self.ctx.set_fill_style_str(&faction_color(unit.owner));
            self.ctx.fill_rect(x - 1.5, y - 1.5, 3., 3.);
        }
        for city in scene
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::City || b.kind == BuildingKind::Fort)
        {
            let (x, y) = self.point(city.center);
            let d = if city.is_capital { 3.5 } else { 2. };
            self.ctx.set_fill_style_str(&faction_color(city.owner));
            self.ctx.fill_rect(x - d, y - d, 2. * d, 2. * d);
            self.ctx.set_line_width(1.5);
            self.ctx.set_stroke_style_str(if city.is_capital {
                "#ffde83"
            } else {
                "#fff7da"
            });
            self.ctx.stroke_rect(x - d, y - d, 2. * d, 2. * d);
        }
    }

    fn skirmishes(
        &self,
        battle: &crate::battle::BattleView,
        viewer: FactionId,
        tick: rise_core::Tick,
    ) {
        let mut drawn = std::collections::BTreeSet::new();
        self.ctx.set_line_width(1.6);
        self.ctx.set_stroke_style_str("#ffab63");
        for hit in battle
            .effects()
            .iter()
            .rev()
            .filter(|s| s.target.owner == viewer)
        {
            let pos = hit.target.pos;
            let (x, y) = pos.to_tile();
            if !drawn.insert((x / 4, y / 4)) {
                continue;
            }
            let t = hit.elapsed(tick) as f64 / hit.lifetime() as f64;
            let (cx, cy) = self.point(pos);
            self.ctx.set_global_alpha(1. - t);
            self.ctx.begin_path();
            if let Err(error) = self.ctx.arc(cx, cy, 4. + t * 8., 0., std::f64::consts::TAU) {
                web_sys::console::error_1(&error);
                continue;
            }
            self.ctx.stroke();
        }
        self.ctx.set_global_alpha(1.);
    }

    fn viewport(&self, cam: &IsoCamera) {
        let (w, h) = (cam.viewport_w, cam.viewport_h);
        self.ctx.begin_path();
        for (x, y) in [(0., 0.), (w, 0.), (w, h), (0., h)] {
            let (px, py) = self.point(cam.screen_to_world(x, y));
            self.ctx.line_to(px, py);
        }
        self.ctx.close_path();
        self.ctx.set_stroke_style_str("#082935c9");
        self.ctx.set_line_width(3.);
        self.ctx.stroke();
        self.ctx.set_stroke_style_str("#fffadd");
        self.ctx.set_line_width(1.3);
        self.ctx.stroke();
    }
}
