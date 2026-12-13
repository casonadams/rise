use super::{History, Metric, Sample};
use crate::faction_color;
use rise_core::FactionId;

const WIDTH: f32 = 600.;
const HEIGHT: f32 = 120.;
const PAD_X: f32 = 5.;
const PAD_Y: f32 = 6.;
const VIEW_WIDTH: f32 = WIDTH + PAD_X * 2.;
const VIEW_HEIGHT: f32 = HEIGHT + PAD_Y * 2.;

struct Scale {
    x: f32,
    y: f32,
}

impl History {
    pub fn index_at(&self, x: f32, size: (f32, f32)) -> usize {
        let scale = (size.0 / VIEW_WIDTH).min(size.1 / VIEW_HEIGHT);
        let plot = WIDTH * scale;
        self.nearest(0.5 + (x - size.0 * 0.5) / plot.max(1.))
    }

    pub fn peak(&self, metric: Metric) -> u32 {
        self.samples
            .iter()
            .flat_map(|sample| sample.nations.values())
            .map(|&statistics| metric.value(statistics))
            .max()
            .unwrap_or_default()
    }

    pub fn graph_svg(&self, metric: Metric, cursor: usize) -> String {
        let Some(end) = self.samples.last() else {
            return String::new();
        };
        let current = self.samples.get(cursor).unwrap_or(end);
        let scale = Scale {
            x: WIDTH / end.tick.0.max(1) as f32,
            y: HEIGHT / self.peak(metric).max(1) as f32,
        };
        let mut graph = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-{PAD_X} -{PAD_Y} {VIEW_WIDTH} {VIEW_HEIGHT}" fill="none" stroke-linejoin="round"><path stroke="#28444a" d="M0 0H{WIDTH}M0 30H{WIDTH}M0 60H{WIDTH}M0 90H{WIDTH}M0 {HEIGHT}H{WIDTH}"/>"##
        );
        let x = current.tick.0 as f32 * scale.x;
        graph.push_str(&format!(
            r##"<path d="M{x:.1} 0V{HEIGHT}" stroke="#fdde99" stroke-width="1.5"/>"##
        ));
        for &id in current.nations.keys() {
            graph.push_str(&scale.line(&self.samples, metric, id));
        }
        for (&id, &stats) in &current.nations {
            let color = faction_color(id);
            let y = scale.height(metric.value(stats));
            graph.push_str(&format!(r##"<circle cx="{x:.1}" cy="{y:.1}" r="4" stroke="#e2eff0" stroke-width="1.2" fill="{color}"/>"##));
        }
        graph.push_str("</svg>");
        graph
    }
}

impl Scale {
    fn height(&self, value: u32) -> f32 {
        HEIGHT - value as f32 * self.y
    }

    fn line(&self, samples: &[Sample], metric: Metric, id: FactionId) -> String {
        let points: Vec<_> = samples
            .iter()
            .filter_map(|sample| {
                let stats = sample.nations.get(&id)?;
                let x = sample.tick.0 as f32 * self.x;
                let y = self.height(metric.value(*stats));
                Some(format!("{x:.1},{y:.1}"))
            })
            .collect();
        let color = faction_color(id);
        let path = points.join(" ");
        format!(r#"<polyline stroke="{color}" stroke-width="3" points="{path}"/>"#)
    }
}
