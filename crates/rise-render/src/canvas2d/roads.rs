use super::{AnimationTime, Canvas2dRenderer, IsoCamera, Sprite};
use crate::terrain::roads::{Bend, Road, Surface, Traveler};
use rise_core::{Age, UnitKind};
use web_sys::CanvasRenderingContext2d;

const CART_TRACK: &[(f64, &str)] = &[
    (10.5, "rgba(104,78,40,.22)"),
    (7.3, "rgba(162,122,69,.58)"),
    (6.0, "rgba(235,203,145,.85)"),
    (3.7, "rgba(137,102,61,.67)"),
    (2.6, "rgba(231,196,141,.88)"),
];
const STONE: &[(f64, &str)] = &[
    (10., "rgba(78,58,37,.36)"),
    (8.2, "#a48962"),
    (7.2, "#e8d6b4"),
    (5.9, "#ab997d"),
    (5.2, "#d5c3a2"),
    (1.8, "rgba(174,144,99,.24)"),
];
const AVENUE: &[(f64, &str)] = &[
    (11.2, "rgba(56,48,39,.4)"),
    (9.5, "#958778"),
    (8.5, "#dfd4b7"),
    (6.9, "#3b4343"),
    (6.1, "#646b6b"),
];

impl Canvas2dRenderer {
    pub(super) fn draw_roads(&self, roads: &[Road], cam: &IsoCamera) {
        let ctx = &self.ctx;
        ctx.set_line_cap("round");
        for road in roads {
            let path = road.project(cam);
            let surface = road.surface();
            let palette = match surface {
                Surface::Earth => CART_TRACK,
                Surface::Stone => STONE,
                Surface::Asphalt => AVENUE,
            };
            let scale = cam.zoom * road.width_factor();
            trace(ctx, &path);
            for &(width, color) in palette {
                ctx.set_stroke_style_str(color);
                ctx.set_line_width(width * f64::from(scale));
                ctx.stroke();
            }
            markings(ctx, &path, surface, scale);
        }
        ctx.set_line_cap("butt");
    }

    pub(super) fn road_traffic(&self, roads: &[Road], cam: &IsoCamera, time: AnimationTime) {
        if cam.zoom < 0.95 || self.reduced_motion() {
            return;
        }
        for &road in roads {
            let clock = time.cycle(road.duration() * 3);
            let Some(traveler) = road.traffic(cam, clock) else {
                continue;
            };
            let (x, y) = traveler.point;
            self.draw_shadow(x, y, cam.zoom * 3.3);
            if road.surface() == Surface::Asphalt {
                vehicle(&self.ctx, &traveler, cam.zoom, traveler.site.0);
            } else {
                self.walker(road.age, &traveler, cam.zoom);
            }
        }
    }

    fn walker(&self, age: Age, traveler: &Traveler, zoom: f32) {
        let sprite = Sprite::unit(UnitKind::Citizen, age).walking(2. * traveler.distance);
        let size = 9.2 * zoom;
        let (mut x, y) = traveler.point;
        let ctx = &self.ctx;
        ctx.save();
        if traveler.heading.0 < 0. {
            if let Err(error) = ctx.scale(-1., 1.) {
                web_sys::console::error_1(&error);
                ctx.restore();
                return;
            }
            x = -x;
        }
        self.atlas
            .draw(ctx, sprite, (x, y), (size, size), Sprite::UNIT_ANCHOR);
        ctx.restore();
    }
}

fn trace(ctx: &CanvasRenderingContext2d, path: &Bend) {
    ctx.begin_path();
    ctx.move_to(path.start.0.into(), path.start.1.into());
    ctx.quadratic_curve_to(
        path.center.0.into(),
        path.center.1.into(),
        path.end.0.into(),
        path.end.1.into(),
    );
}

fn markings(ctx: &CanvasRenderingContext2d, path: &Bend, surface: Surface, zoom: f32) {
    let (spacing, width, color) = match surface {
        Surface::Earth => return,
        Surface::Stone if zoom < 0.94 => return,
        Surface::Stone => (1.45, 0.25, "rgba(72,58,47,.27)"),
        Surface::Asphalt => (4.8, 0.44, "#efdeb0"),
    };
    let span = (path.end.0 - path.start.0).hypot(path.end.1 - path.start.1);
    let segments = (span / (zoom * spacing)).round() as u32;
    ctx.begin_path();
    for n in 1..segments {
        let t = n as f32 / segments as f32;
        let ((x, y), (dx, dy)) = path.sample(t);
        let scale = zoom / dx.hypot(dy).max(0.01);
        let mark = |a: f32, b: f32, from: f32, to: f32| {
            ctx.move_to((x + a * scale * from).into(), (y + b * scale * from).into());
            ctx.line_to((x + a * scale * to).into(), (y + b * scale * to).into());
        };
        if surface == Surface::Asphalt {
            mark(dx, dy, -1., 1.);
        } else if n.is_multiple_of(2) {
            mark(-dy, dx, -0.89, 0.89);
        } else {
            mark(-dy, dx, -2.62, -0.89);
            mark(-dy, dx, 0.89, 2.62);
        }
    }
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(width * f64::from(zoom));
    ctx.stroke();
}

type Point = (f32, f32);

fn panel(ctx: &CanvasRenderingContext2d, [first, a, b, c]: [Point; 4], color: &str) {
    ctx.begin_path();
    ctx.move_to(first.0.into(), first.1.into());
    for (x, y) in [a, b, c] {
        ctx.line_to(x.into(), y.into());
    }
    ctx.close_path();
    ctx.set_fill_style_str(color);
    ctx.fill();
}

fn projection(traveler: &Traveler, zoom: f32) -> (impl Fn(f32, f32, f32) -> Point, f32, f32) {
    let (x, y) = traveler.point;
    let (dx, dy) = traveler.heading;
    let (s, c) = (2. * dy).atan2(dx).sin_cos();
    let point = move |along: f32, across: f32, z: f32| {
        (
            x + (c * along - s * across) * zoom,
            y + ((s * along + c * across) * 0.5 - z) * zoom,
        )
    };
    (point, c.signum(), s.signum())
}

fn vehicle(ctx: &CanvasRenderingContext2d, traveler: &Traveler, zoom: f32, id: u32) {
    let (point, side, nose) = projection(traveler, zoom);
    let (body, lit) = match id % 4 {
        0 => ("#9d3b26", "#ea7952"),
        1 => ("#9d762d", "#ffd878"),
        2 => ("#546f83", "#9bcce1"),
        _ => ("#aeada1", "#fff8e7"),
    };
    let face = |a: f32, b: f32, h: f32| {
        [
            point(-a, -b, h),
            point(a, -b, h),
            point(a, b, h),
            point(-a, b, h),
        ]
    };
    panel(ctx, face(4.5, 1.95, 0.), "#222728");
    let p = |a: f32, b: f32, z: f32| point(a * nose, b * side, z);
    panel(
        ctx,
        [
            p(-4., 1.8, 0.3),
            p(4., 1.8, 0.3),
            p(4., 1.8, 1.8),
            p(-4., 1.8, 1.8),
        ],
        body,
    );
    panel(
        ctx,
        [
            p(4., -1.8, 0.3),
            p(4., 1.8, 0.3),
            p(4., 1.8, 1.8),
            p(4., -1.8, 1.8),
        ],
        body,
    );
    panel(ctx, face(4., 1.8, 1.8), lit);
    panel(
        ctx,
        [
            p(-2.7, 1.7, 1.8),
            p(2.7, 1.7, 1.8),
            p(1.8, 1.35, 3.1),
            p(-1.8, 1.35, 3.1),
        ],
        "#2d4046",
    );
    panel(
        ctx,
        [
            p(2.7, -1.7, 1.8),
            p(2.7, 1.7, 1.8),
            p(1.8, 1.35, 3.1),
            p(1.8, -1.35, 3.1),
        ],
        "#427184",
    );
    panel(ctx, face(1.8, 1.35, 3.1), lit);
}
