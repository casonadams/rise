use super::{Landmark, LandmarkKind, World};
use crate::{Rng, Terrain, Vec2, sim::Landscape};

type Tile = (i32, i32);
fn distance((x, y): Tile, (a, b): Tile) -> i32 {
    (x - a).pow(2) + (y - b).pow(2)
}

#[derive(Clone, Copy)]
struct Clearing {
    tile: Tile,
    draw: i32,
}

impl World {
    pub(in crate::sim) fn seed_landmarks(&mut self, starts: &[Tile], rng: &mut Rng) {
        if starts.is_empty() {
            return;
        }
        let islands = self.settings.landscape == Landscape::Archipelago;
        let near = if islands { 7 } else { 11 };
        let center = (self.map.width / 2, self.map.height / 2);
        let sites = self.clearings(starts, near, rng);
        let kinds = LandmarkKind::ALL;
        let first = rng.below(kinds.len());
        for &start in starts {
            let target = sites
                .iter()
                .filter(|plot| self.map.same_landmass(start, plot.tile) && self.isolated(plot.tile))
                .min_by_key(|plot| {
                    let d = distance(start, plot.tile);
                    (d - (near + 2).pow(2)).abs() * 5 + distance(center, plot.tile) / 4 + plot.draw
                });
            if let Some(plot) = target {
                self.add_landmark(kinds[first], plot.tile);
            }
        }
        for i in 1..=starts.len().max(kinds.len() - 1) {
            let target = sites
                .iter()
                .filter(|plot| self.isolated(plot.tile))
                .min_by_key(|plot| {
                    let claimed = self.map.owner_at(plot.tile.0, plot.tile.1).is_some();
                    (claimed, distance(center, plot.tile) + plot.draw * 4)
                });
            let Some(plot) = target else { break };
            self.add_landmark(kinds[(first + i) % kinds.len()], plot.tile);
        }
    }

    fn clearings(&self, starts: &[Tile], near: i32, rng: &mut Rng) -> Vec<Clearing> {
        let resources: Vec<_> = self
            .nodes
            .values()
            .map(|n| n.pos.to_tile())
            .chain(self.rare_sites.values().map(|r| r.pos.to_tile()))
            .chain(self.map.oil_fields.iter().copied())
            .collect();
        (2..self.map.height - 2)
            .flat_map(|y| (2..self.map.width - 2).map(move |x| (x, y)))
            .filter(|&(x, y)| self.map.terrain_at(x, y) == Terrain::Grass)
            .filter(|&tile| {
                starts
                    .iter()
                    .all(|&start| distance(tile, start) >= near.pow(2))
            })
            .filter(|&tile| resources.iter().all(|&other| distance(tile, other) > 2))
            .map(|tile| Clearing {
                tile,
                draw: rng.range_i32(0, 48),
            })
            .collect()
    }

    fn isolated(&self, tile: Tile) -> bool {
        self.heritage
            .places
            .iter()
            .all(|site| distance(site.pos.to_tile(), tile) >= 7 * 7)
    }

    fn add_landmark(&mut self, kind: LandmarkKind, (x, y): Tile) {
        let id = self.alloc_id();
        self.heritage.places.push(Landmark {
            id,
            kind,
            pos: Vec2::from_tile(x, y),
        });
    }
}
