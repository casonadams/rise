use crate::{
    Rgb,
    art::{Sheet, Sprite},
};

impl Sprite {
    pub fn apply_team_color(self, pixels: &mut [u8], team: Rgb) {
        let olive = matches!(
            (self.sheet, self.cell),
            (Sheet::Units, 13..=15) | (Sheet::Late, 7 | 11 | 14) | (Sheet::Era, 4..=7 | 12..=15)
        );
        for pixel in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .filter(|p| p[3] > 0)
        {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
            let textile = (g.min(b) - r).max((b - g).min(b - r) * 0.76);
            let mask = if olive && r >= g && g > b && r - g < (g - b) * 0.67 {
                ((g - b - 5.) / 19.).clamp(0., 0.80)
            } else {
                ((textile - 5.) / 18.).clamp(0., 1.)
            };
            if mask == 0. {
                continue;
            }
            let value = 0.28 * r + 0.52 * g + 0.20 * b;
            for (channel, tint) in pixel.iter_mut().zip([team.r, team.g, team.b]) {
                let base = f32::from(*channel);
                let color =
                    value * ((f32::from(tint) + 17.) / 138.) + (value - 139.).max(0.) * 0.56;
                *channel = (base + (color - base) * mask).round().clamp(0., 255.) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{Age, UnitKind};

    #[test]
    fn uniform_shading_preserves_transparency_gold_and_untinted_details() {
        let infantry = Sprite::unit(UnitKind::Hoplite, Age::Ancient);
        let mut pixels = [
            12, 90, 100, 255, 34, 148, 154, 208, 201, 161, 64, 255, 19, 122, 155, 0, 152, 149, 147,
            255,
        ];
        let original = pixels;
        infantry.apply_team_color(&mut pixels, Rgb::new(240, 68, 68));
        assert!(pixels[0] > pixels[1] && pixels[0] < pixels[4]);
        assert_eq!(pixels[7], 208);
        assert_eq!(pixels[8..], original[8..]);
    }

    #[test]
    fn olive_paint_is_scoped_to_late_units() {
        let mut color = [128, 119, 74, 255];
        let team = Rgb::new(45, 132, 218);
        Sprite::unit(UnitKind::Siege, Age::Medieval).apply_team_color(&mut color, team);
        assert_eq!(color, [128, 119, 74, 255]);
        Sprite::unit(UnitKind::Cavalry, Age::Modern).apply_team_color(&mut color, team);
        assert!(color[2] > color[0]);
    }
}
