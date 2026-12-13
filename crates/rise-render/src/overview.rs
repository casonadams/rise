mod pins;
mod routes;
pub(crate) use pins::chart_point;
pub use pins::{Feature, ResourcePin};
pub use routes::{Hub, Nameplate, RouteMap};

use crate::{MapMode, Rgb, faction_rgb, scene::terrain_rgb};
use rise_core::{FactionId, Terrain, Visibility, World};

const FOG: Rgb = Rgb::new(10, 35, 43);
const CONTESTED: Rgb = Rgb::new(249, 165, 56);
const DETAIL: i32 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Control {
    #[default]
    Unknown,
    Neutral,
    Owned(FactionId),
    Contested,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tile {
    terrain: Option<Terrain>,
    control: Control,
}

impl Tile {
    fn survey(world: &World, viewer: FactionId, x: i32, y: i32) -> Self {
        let control = match world.visibility_at(viewer, x, y) {
            Visibility::Unexplored => return Self::default(),
            Visibility::Explored => Control::Unknown,
            Visibility::Visible if world.map.contested_at(x, y) => Control::Contested,
            Visibility::Visible => world
                .map
                .owner_at(x, y)
                .map_or(Control::Neutral, Control::Owned),
        };
        Self {
            terrain: Some(world.map.terrain_at(x, y)),
            control,
        }
    }
}

#[derive(PartialEq, Eq)]
pub struct Survey {
    width: i32,
    height: i32,
    mode: MapMode,
    tiles: Vec<Tile>,
}

impl Survey {
    pub fn new(world: &World, viewer: FactionId, mode: MapMode) -> Self {
        let (width, height) = (world.map.width, world.map.height);
        let tiles = (0..height)
            .flat_map(|y| (0..width).map(move |x| Tile::survey(world, viewer, x, y)))
            .collect();
        Self {
            width,
            height,
            mode,
            tiles,
        }
    }

    fn scale(&self) -> i32 {
        if self.mode.expanded() { DETAIL } else { 1 }
    }

    pub fn size(&self) -> (u32, u32) {
        (
            (self.width * self.scale()) as u32,
            (self.height * self.scale()) as u32,
        )
    }

    fn sample(&self, x: i32, y: i32) -> Tile {
        let index = y.clamp(0, self.height - 1) * self.width + x.clamp(0, self.width - 1);
        self.tiles[index as usize]
    }

    pub fn pixels(&self) -> Vec<u8> {
        let (w, h) = self.size();
        let scale = self.scale();
        let mut pixels = vec![0; (w * h * 4) as usize];
        for y in 0..self.height {
            for x in 0..self.width {
                let center = self.sample(x, y);
                if center.terrain.is_none() {
                    continue;
                }
                for j in 0..scale {
                    let start = ((y * scale + j) * w as i32 + x * scale) as usize * 4;
                    let row = &mut pixels[start..start + scale as usize * 4];
                    for (i, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        *pixel = self.shade((x, y), center, i as i32, j);
                    }
                }
            }
        }
        pixels
    }

    fn shade(&self, (x, y): (i32, i32), center: Tile, i: i32, j: i32) -> [u8; 4] {
        let grain = grain(x * DETAIL + i, y * DETAIL + j);
        let patch = self.patch(x, y, i, j);
        let mask = Mask::new(patch, center);
        let rgb = mask.color(center, self.mode);
        let ink = if self.mode.expanded() && mask.shore < 24 {
            relief(center.terrain, i, j)
        } else {
            0
        };
        let delta = ink + grain;
        let opacity = if self.mode.expanded() {
            mask.coverage.min(224) as u8 + 26
        } else {
            255
        };
        [
            rgb.r.saturating_add_signed(delta),
            rgb.g.saturating_add_signed(delta),
            rgb.b.saturating_add_signed(delta),
            opacity,
        ]
    }

    fn patch(&self, x: i32, y: i32, i: i32, j: i32) -> [(Tile, i32); 4] {
        let axis = |p| {
            if self.mode.expanded() {
                p * 2 + 1 - DETAIL
            } else {
                0
            }
        };
        let (u, v) = (axis(i), axis(j));
        let (a, b) = (x + u.signum(), y + v.signum());
        let (s, t) = (u.abs(), v.abs());
        let diameter = DETAIL * 2;
        [
            (self.sample(x, y), (diameter - s) * (diameter - t)),
            (self.sample(a, y), s * (diameter - t)),
            (self.sample(x, b), t * (diameter - s)),
            (self.sample(a, b), s * t),
        ]
    }
}

pub(crate) fn grain(x: i32, y: i32) -> i8 {
    let seed = (x as u32).wrapping_mul(0x84ac_145f) ^ (y as u32).wrapping_mul(0x79b5_9cb7);
    let fleck = (seed ^ (seed >> 15)).wrapping_mul(0x85eb_ca6b);
    ((fleck >> 27) as i8 - 16) / 2
}

struct Mask {
    coverage: i32,
    shore: i32,
    frontier: i32,
    stain: Rgb,
}

impl Mask {
    fn new(patch: [(Tile, i32); 4], center: Tile) -> Self {
        let mut coverage = 0;
        let mut shore = 0;
        let mut frontier = 0;
        let mut mix = [0; 3];
        for (other, weight) in patch {
            let Some(terrain) = other.terrain else {
                continue;
            };
            coverage += weight;
            if other.control != center.control {
                frontier += weight;
            }
            if (terrain == Terrain::Water) != (center.terrain == Some(Terrain::Water)) {
                shore += weight;
                continue;
            }
            let tone = terrain_rgb(terrain);
            for (channel, value) in mix.iter_mut().zip([tone.r, tone.g, tone.b]) {
                *channel += i32::from(value) * weight;
            }
        }
        let [r, g, b] = mix.map(|channel| (channel / (coverage - shore).max(1)) as u8);
        Self {
            coverage,
            shore,
            frontier,
            stain: Rgb::new(r, g, b),
        }
    }

    fn color(&self, center: Tile, mode: MapMode) -> Rgb {
        let paint = if center.terrain == Some(Terrain::Water) {
            self.water()
        } else {
            self.land(center.control, mode)
        };
        if center.control == Control::Unknown {
            blended(paint, FOG, 43)
        } else {
            paint
        }
    }

    fn water(&self) -> Rgb {
        match self.shore {
            172.. => Rgb::new(174, 216, 187),
            134.. => Rgb::new(75, 156, 157),
            54.. => blended(self.stain, Rgb::new(69, 163, 168), self.shore as u16 / 2),
            _ => self.stain,
        }
    }

    fn land(&self, control: Control, mode: MapMode) -> Rgb {
        if self.shore >= 184 {
            return Rgb::new(114, 90, 56);
        }
        if self.shore >= 156 {
            return Rgb::new(237, 212, 149);
        }
        let owner = match control {
            Control::Owned(owner) => owner,
            Control::Contested => return CONTESTED,
            Control::Unknown | Control::Neutral => return self.stain,
        };
        let color = faction_rgb(owner);
        if self.frontier > 157 {
            return blended(color, FOG, 27);
        }
        let tint = match mode {
            MapMode::Inset => 45,
            MapMode::Territory | MapMode::Request(_) => 54,
            MapMode::Resources => 13,
            MapMode::Trade(_) => 32,
        };
        blended(self.stain, color, tint)
    }
}

fn blended(base: Rgb, tint: Rgb, weight: u16) -> Rgb {
    let mix = |a, b| ((u16::from(a) * (100 - weight) + u16::from(b) * weight) / 100) as u8;
    Rgb::new(
        mix(base.r, tint.r),
        mix(base.g, tint.g),
        mix(base.b, tint.b),
    )
}

fn relief(terrain: Option<Terrain>, x: i32, y: i32) -> i8 {
    let dx = x - 5;
    match terrain {
        Some(Terrain::Forest) if y == 8 && dx == 0 => -75,
        Some(Terrain::Forest) if (1..8).contains(&y) && dx.abs() <= (y + 1) / 3 => {
            if dx < 0 && y != 7 { 22 } else { -55 }
        }
        Some(Terrain::Hill) if (2..=7).contains(&y) && dx.abs() <= (y - 1) / 2 => {
            if dx < 0 || y < 4 { 52 } else { -57 }
        }
        Some(Terrain::Water) if x > 1 && x < 9 && y == 5 + (x / 4) % 2 => 8,
        None
        | Some(
            Terrain::Grass | Terrain::Forest | Terrain::Water | Terrain::Hill | Terrain::Bridge,
        ) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::Terrain;

    #[test]
    fn atlas_layers_keep_unseen_terrain_and_ownership_private() {
        let viewer = FactionId(0);
        let mut world = World::new_skirmish(97, &["A", "B"]);
        let center = world.map.index(32, 32).unwrap();
        let visible = world.map.index(8, 10).unwrap();
        assert_eq!(world.visibility_at(viewer, 32, 32), Visibility::Unexplored);
        for mode in [MapMode::Inset, MapMode::Territory, MapMode::Resources] {
            world.map.tiles[center] = Terrain::Grass;
            world.map.owners[center] = None;
            world.map.tiles[visible] = Terrain::Grass;
            let before = Survey::new(&world, viewer, mode).pixels();
            world.map.tiles[center] = Terrain::Water;
            world.map.owners[center] = Some(FactionId(1));
            assert_eq!(Survey::new(&world, viewer, mode).pixels(), before);
            world.map.tiles[visible] = Terrain::Hill;
            assert_ne!(Survey::new(&world, viewer, mode).pixels(), before);
        }
        assert_ne!(
            Survey::new(&world, viewer, MapMode::Resources).pixels(),
            Survey::new(&world, viewer, MapMode::Territory).pixels()
        );
    }
}
