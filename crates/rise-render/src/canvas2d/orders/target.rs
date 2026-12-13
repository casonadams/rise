use super::{Canvas2dRenderer, Destination, FrameScene, IsoCamera, Marker, Sprite};
use crate::orders::Intent;

impl Intent {
    pub(super) fn color(self) -> &'static str {
        match self {
            Self::Move => "#c0ffda",
            Self::Advance => "#ffc08e",
            Self::Attack => "#ff9574",
            Self::Work => "#ffdf85",
            Self::Support => "#81f6ed",
            Self::Patrol => "#ede2ff",
        }
    }
}

impl Canvas2dRenderer {
    pub(in crate::canvas2d) fn draw_target(
        &self,
        cam: &IsoCamera,
        scene: &FrameScene,
        to: Destination,
    ) {
        let ((x, y), width, height) = match to.marker {
            Marker::Ground => return,
            Marker::Actor(id) => {
                let Some(actor) = scene.units.iter().find(|u| u.id == id) else {
                    return;
                };
                let size = actor.sprite.actor_size(actor.kind);
                ((actor.sx, actor.sy), size * 0.76, size)
            }
            Marker::Structure(kind) => {
                let (width, height) = Sprite::dimensions(kind);
                (cam.world_to_screen(to.point), width * 0.85, height * 0.69)
            }
            Marker::Resource => (
                cam.world_to_screen(to.point),
                Sprite::DEPOSIT_WIDTH * 0.9,
                Sprite::DEPOSIT_WIDTH * 0.64,
            ),
        };
        let w = (width * cam.zoom * 0.5 + 3.).max(9.);
        let h = (height * cam.zoom * 0.4).max(7.);
        let y = y - height * cam.zoom * 0.35;
        if !cam.contains(x, y, w + h) {
            return;
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.begin_path();
        for direction in [-1., 1.] {
            let edge = x + direction * w;
            match to.intent {
                Intent::Attack | Intent::Advance => self.target_corners((edge, y), direction, h),
                Intent::Support | Intent::Patrol | Intent::Move => {
                    ctx.move_to((edge + direction * 5.).into(), (y - 6.).into());
                    ctx.line_to(edge.into(), y.into());
                    ctx.line_to((edge + direction * 5.).into(), (y + 6.).into());
                }
                Intent::Work => self.target_diamond(edge, y),
            }
        }
        ctx.set_line_join("round");
        ctx.set_line_cap("round");
        ctx.set_line_width(5.);
        ctx.set_stroke_style_str("rgba(14,31,32,.9)");
        ctx.stroke();
        ctx.set_line_width(2.5);
        ctx.set_stroke_style_str(to.intent.color());
        ctx.stroke();
        ctx.restore();
    }

    fn target_diamond(&self, x: f32, y: f32) {
        let ctx = &self.ctx;
        ctx.move_to(x.into(), (y - 5.).into());
        ctx.line_to((x + 3.5).into(), y.into());
        ctx.line_to(x.into(), (y + 5.).into());
        ctx.line_to((x - 3.5).into(), y.into());
        ctx.close_path();
    }

    fn target_corners(&self, (x, y): (f32, f32), side: f32, h: f32) {
        let ctx = &self.ctx;
        let span = (h * 0.45).clamp(4., 11.);
        for vertical in [-1., 1.] {
            let corner = y + vertical * h;
            ctx.move_to((x - side * span).into(), corner.into());
            ctx.line_to(x.into(), corner.into());
            ctx.line_to(x.into(), (corner - vertical * span).into());
        }
    }
}
