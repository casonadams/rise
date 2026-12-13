use super::{TerrainFrame, roads::Verge, scramble};
use crate::art::Sprite;
use rise_core::{Terrain, Visibility, sim::Landscape};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq)]
pub(crate) struct Prop {
    pub base: (f32, f32),
    pub width: f32,
    pub sprite: Sprite,
    pub visibility: Visibility,
}

impl Prop {
    fn clear_verge(mut self, roads: &[Verge]) -> Option<Self> {
        let (x, y) = self.base;
        let fits = |width: f32| {
            let center = (x, y - 0.34 * width);
            roads.iter().all(|road| road.allows(center, 0.4 * width))
        };
        self.width = [1., 0.72, 0.48]
            .into_iter()
            .map(|scale| self.width * scale)
            .find(|&w| fits(w))?;
        Some(self)
    }
}

impl TerrainFrame {
    pub(crate) fn scenery(&self) -> Vec<Prop> {
        let clearings = clearings(&self.reserved);
        let roads = self
            .roads
            .iter()
            .filter_map(|road| road.clearance(&self.camera))
            .collect::<Vec<_>>();
        let mut props = (1..self.map.height - 1)
            .flat_map(|y| (1..self.map.width - 1).map(move |x| (x, y)))
            .filter_map(|site| self.prop(site, &clearings)?.clear_verge(&roads))
            .collect::<Vec<_>>();
        props.sort_by(|a, b| a.base.1.total_cmp(&b.base.1));
        props
    }

    fn prop(&self, (x, y): (i32, i32), clearings: &BTreeSet<(i32, i32)>) -> Option<Prop> {
        let visibility = self.sight[self.map.index(x, y)?];
        if visibility == Visibility::Unexplored || self.reserved.contains(&(x, y)) {
            return None;
        }
        let (sx, sy) = self.camera.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
        let zoom = self.camera.zoom;
        if !self.camera.contains(sx, sy, 85. * zoom) {
            return None;
        }
        let variant = variety(x, y, self.seed);
        let group = variety(x / 5, y / 5, self.seed);
        let (sprite, width) = match self.map.terrain_at(x, y) {
            Terrain::Forest => (tree(self.climate, variant, group), 42.),
            Terrain::Hill => self.hill((x, y), variant),
            Terrain::Grass => meadow(self.climate, variant)?,
            Terrain::Water if variant.is_multiple_of(69) => (Sprite::wildlife(3), 25.),
            Terrain::Water | Terrain::Bridge => return None,
        };
        let width = width * (0.82 + ((variant >> 8) % 23) as f32 / 60.);
        let width = if clearings.contains(&(x, y)) {
            width.min(29.)
        } else {
            width
        };
        let dx = ((variant >> 16) % 11) as f32 - 5.;
        let dy = ((variant >> 24) % 7) as f32 - 3.;
        Some(Prop {
            base: (sx + dx * zoom, sy + dy * zoom),
            width: width * zoom,
            sprite,
            visibility,
        })
    }

    fn hill(&self, (x, y): (i32, i32), variant: u32) -> (Sprite, f32) {
        let cell = (variant % 4) as u8;
        if self.peak((x, y), variant) {
            return match self.climate {
                Landscape::Highlands => (Sprite::hill(cell), 71.),
                Landscape::Archipelago => (Sprite::hill(12), 61.),
                Landscape::Woodlands => (Sprite::hill(10), 57.),
                Landscape::Heartland | Landscape::Riverlands => (Sprite::ridge(9), 53.),
            };
        }
        if variant.is_multiple_of(29) {
            return (Sprite::wildlife(13), 27.);
        }
        match self.climate {
            Landscape::Highlands if variant.is_multiple_of(7) => (Sprite::ridge(cell % 2), 40.),
            Landscape::Highlands => (Sprite::hill(4 + cell), 39.),
            Landscape::Archipelago => (Sprite::hill(13 + (variant % 3) as u8), 40.),
            Landscape::Heartland | Landscape::Woodlands | Landscape::Riverlands => {
                (Sprite::hill(8 + cell), 37.)
            }
        }
    }

    fn peak(&self, (x, y): (i32, i32), variant: u32) -> bool {
        let mut supporting = 0;
        let adjacent = (x - 1..=x + 1).flat_map(|a| (y - 1..=y + 1).map(move |b| (a, b)));
        for (a, b) in adjacent.filter(|&site| site != (x, y)) {
            let Some(index) = self.map.index(a, b) else {
                continue;
            };
            if self.sight[index] == Visibility::Unexplored || self.map.tiles[index] != Terrain::Hill
            {
                continue;
            }
            if variety(a, b, self.seed) > variant {
                return false;
            }
            supporting += 1;
        }
        supporting >= 3
    }
}

fn clearings(reserved: &BTreeSet<(i32, i32)>) -> BTreeSet<(i32, i32)> {
    reserved
        .iter()
        .flat_map(|&(x, y)| (x - 1..=x + 1).flat_map(move |a| (y - 1..=y + 1).map(move |b| (a, b))))
        .collect()
}

fn variety(x: i32, y: i32, seed: u64) -> u32 {
    scramble(x as u32, y as u32, seed as u32 ^ (seed >> 32) as u32)
}

fn meadow(climate: Landscape, variant: u32) -> Option<(Sprite, f32)> {
    if variant.is_multiple_of(71) {
        let herd = match climate {
            Landscape::Woodlands => 12,
            Landscape::Highlands => 14,
            Landscape::Heartland | Landscape::Riverlands | Landscape::Archipelago => {
                [12, 14, 15][(variant % 3) as usize]
            }
        };
        return Some((Sprite::wildlife(herd), 25.));
    }
    if !variant.is_multiple_of(16) {
        return None;
    }
    let flowers = match climate {
        Landscape::Archipelago => Sprite::wildlife(11),
        Landscape::Highlands if (variant >> 4).is_multiple_of(2) => Sprite::ridge(14),
        Landscape::Woodlands if (variant >> 4).is_multiple_of(2) => Sprite::ridge(12),
        Landscape::Riverlands if variant.is_multiple_of(5) => Sprite::ridge(15),
        Landscape::Riverlands => Sprite::wildlife(10),
        Landscape::Heartland if variant.is_multiple_of(5) => Sprite::ridge(13),
        Landscape::Woodlands | Landscape::Highlands | Landscape::Heartland => {
            Sprite::wildlife(8 + ((variant >> 4) % 2) as u8)
        }
    };
    Some((flowers, 15.))
}

fn tree(climate: Landscape, variant: u32, group: u32) -> Sprite {
    let species = match climate {
        Landscape::Highlands => [
            Sprite::ridge(4),
            Sprite::ridge(5),
            Sprite::wildlife(6),
            Sprite::trade(12),
        ],
        Landscape::Woodlands => [
            Sprite::ridge(4),
            Sprite::ridge(6),
            Sprite::ridge(7),
            Sprite::trade(13),
        ],
        Landscape::Archipelago => [
            Sprite::ridge(8),
            Sprite::trade(15),
            Sprite::ridge(8),
            Sprite::wildlife(5),
        ],
        Landscape::Riverlands => [
            Sprite::ridge(10),
            Sprite::wildlife(4),
            Sprite::ridge(6),
            Sprite::wildlife(5),
        ],
        Landscape::Heartland => [
            Sprite::landscape(0),
            Sprite::landscape(1),
            Sprite::landscape(2),
            Sprite::wildlife(5),
        ],
    };
    let specimen = if variant.is_multiple_of(3) {
        variant
    } else {
        group
    };
    species[(specimen % 4) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IsoCamera;
    use rise_core::{FactionId, World};

    #[test]
    fn reserved_and_unknown_sites_stay_clear_and_peaks_depend_only_on_known_land() {
        let world = World::new_skirmish(7, &["Home", "Rival"]);
        let mut cam = IsoCamera::new(640., 480.);
        cam.focus_tile(8, 8);
        let mut frame = TerrainFrame::capture(&world, FactionId(0), cam, (640, 480));
        frame.climate = Landscape::Highlands;
        frame.map.tiles.fill(Terrain::Hill);
        frame.sight.fill(Visibility::Unexplored);
        assert!(frame.scenery().is_empty());
        for y in 5..=11 {
            for x in 5..=11 {
                frame.sight[frame.map.index(x, y).unwrap()] = Visibility::Visible;
            }
        }
        frame.reserved.clear();
        let hills = frame.scenery();
        assert_eq!(hills.len(), 49);
        assert!(hills.iter().any(|prop| prop.width > 53. * cam.zoom));
        assert!(
            hills
                .windows(2)
                .all(|pair| pair[0].base.1 <= pair[1].base.1)
        );
        for (terrain, sight) in frame.map.tiles.iter_mut().zip(&frame.sight) {
            if *sight == Visibility::Unexplored {
                *terrain = Terrain::Forest;
            }
        }
        assert_eq!(hills, frame.scenery());
        frame.reserved.insert((8, 8));
        assert_eq!(frame.scenery().len(), 48);
    }
}
