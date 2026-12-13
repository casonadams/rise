use crate::faction_color;
use rise_core::{
    FactionId,
    crown::{Advance, House, Province, ROUTES, Reign},
};

const WIDTH: f32 = 1448.;
const HEIGHT: f32 = 1086.;

#[derive(Clone, Copy)]
pub struct Chart {
    scale: f32,
}

impl Chart {
    pub fn fit(width: f32) -> Self {
        Self {
            scale: width / WIDTH,
        }
    }
    pub fn width(self) -> f32 {
        WIDTH * self.scale
    }
    pub fn height(self) -> f32 {
        HEIGHT * self.scale
    }
    pub fn point(self, place: Province) -> (f32, f32) {
        let (x, y) = origin(place);
        (x * self.scale, y * self.scale)
    }
    pub fn marker(self) -> f32 {
        (82. * self.scale).clamp(28., 50.)
    }
}

fn origin(place: Province) -> (f32, f32) {
    match place {
        Province::Highcourt => (701., 99.),
        Province::Dawnwood => (1062., 126.),
        Province::Redcliff => (1302., 365.),
        Province::Solara => (1246., 711.),
        Province::Goldfields => (974., 885.),
        Province::Greenbank => (482., 885.),
        Province::Oriel => (206., 710.),
        Province::Vineyard => (165., 382.),
        Province::TwinFalls => (374., 131.),
        Province::Haven => (693., 273.),
        Province::Saffron => (984., 565.),
        Province::Lyre => (485., 560.),
        Province::Meridian => (724., 435.),
    }
}

pub fn routes_svg(reign: &Reign, chosen: Province) -> String {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}" stroke-linecap="round" fill="none">"#
    );
    for &(a, b) in ROUTES {
        let (x, y) = origin(a);
        let (u, v) = origin(b);
        let edge = format!("M{x} {y}L{u} {v}");
        let active = a == chosen || b == chosen;
        let (ink, dash) = if active {
            ("#ffe29b", "20 12")
        } else {
            ("#fcf5df", "5 16")
        };
        svg.push_str(&format!(r##"<path d="{edge}" stroke="#092633" stroke-width="9" opacity=".55"/><path d="{edge}" stroke="{ink}" stroke-width="4.8" stroke-dasharray="{dash}"/>"##));
    }
    for plan in reign.plans() {
        svg.push_str(&direction(plan));
    }
    svg.push_str("</svg>");
    svg
}

fn direction(plan: Advance) -> String {
    let (x, y) = origin(plan.from);
    let (u, v) = origin(plan.to);
    let ink = faction_color(FactionId(House::Rival(plan.rival).index() as u8));
    let bearing = (v - y).atan2(u - x).to_degrees();
    let length = (v - y).hypot(u - x);
    let body = length * 0.62;
    let head = body + 23.;
    format!(
        r##"<g transform="translate({x} {y}) rotate({bearing})"><path d="M0 0H{body}" stroke="#271c12" stroke-width="18"/><path d="M0 0H{body}" stroke="{ink}" stroke-width="11"/><path d="M{head} 0l-35 -24 7 24 -7 24Z" fill="{ink}" stroke="#ffeba9" stroke-width="4" stroke-linejoin="round"/></g>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{Nation, ai::Difficulty};
    #[test]
    fn province_targets_fit_the_painting_and_stay_distinct_on_a_small_screen() {
        for width in [268., 320., 640., 812.] {
            let board = Chart::fit(width);
            let d = board.marker();
            for p in Province::ALL {
                let (x, y) = board.point(p);
                assert!(x >= d * 0.5 && x <= width - d * 0.5);
                assert!(y >= d * 0.5 && y <= board.height() - d * 0.5);
                for q in Province::ALL.into_iter().filter(|&q| q != p) {
                    let (u, v) = board.point(q);
                    assert!(
                        (x - u).abs().max((y - v).abs()) >= d,
                        "{p:?} overlaps {q:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_announced_advance_gets_an_arrow_on_the_map() {
        let campaign = Reign::new(4, Nation::Egypt, Difficulty::Standard);
        let svg = routes_svg(&campaign, Province::Haven);
        assert_eq!(svg.matches("rotate(").count(), campaign.plans().count());
        assert_eq!(svg.matches("stroke-dasharray").count(), ROUTES.len());
    }
}
