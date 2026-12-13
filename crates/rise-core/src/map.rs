#[cfg(test)]
mod tests;
mod waterways;
use serde::{Deserialize, Serialize};

use crate::fixed::Vec2;
use crate::rng::Rng;
use crate::sim::Landscape;
use crate::types::{EntityId, FactionId, ResourceKind};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Grass,
    Forest,
    Hill,
    Water,
    Bridge,
}

impl Terrain {
    pub const fn is_land(self) -> bool {
        matches!(self, Self::Grass | Self::Hill | Self::Forest)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ResourceNode {
    pub id: EntityId,
    pub kind: ResourceKind,
    pub pos: Vec2,
    pub remaining: i32,
}

impl ResourceNode {
    pub const WILD_STOCK: i32 = 600;
    pub(crate) const STARTING_STOCK: i32 = 800;
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    pub tiles: Vec<Terrain>,
    pub owners: Vec<Option<FactionId>>,
    pub(crate) contested: Vec<bool>,
    pub(crate) oil_fields: Vec<(i32, i32)>,
    pub(crate) shoals: Vec<(i32, i32)>,
    islands: Vec<u32>,
}

impl Map {
    pub fn new(width: i32, height: i32) -> Self {
        let len = (width * height) as usize;
        Self {
            width,
            height,
            tiles: vec![Terrain::Grass; len],
            owners: vec![None; len],
            contested: vec![false; len],
            oil_fields: Vec::new(),
            shoals: Vec::new(),
            islands: Vec::new(),
        }
    }

    pub const fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.width && y < self.height
    }

    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        self.in_bounds(x, y)
            .then_some((y * self.width + x) as usize)
    }

    pub fn terrain_at(&self, x: i32, y: i32) -> Terrain {
        self.index(x, y)
            .map(|idx| self.tiles[idx])
            .unwrap_or(Terrain::Water)
    }

    pub fn owner_at(&self, x: i32, y: i32) -> Option<FactionId> {
        self.index(x, y).and_then(|idx| self.owners[idx])
    }

    pub fn contested_at(&self, x: i32, y: i32) -> bool {
        self.index(x, y).is_some_and(|idx| self.contested[idx])
    }

    pub fn is_passable(&self, x: i32, y: i32) -> bool {
        self.in_bounds(x, y) && self.terrain_at(x, y) != Terrain::Water
    }

    pub fn generate_skirmish(
        width: i32,
        height: i32,
        landscape: Landscape,
        rng: &mut Rng,
        next_id: &mut u32,
    ) -> (Self, Vec<ResourceNode>) {
        let mut map = Self::new(width, height);
        map.populate_terrain(landscape, rng);
        map.carve_waterways(landscape, rng);
        if landscape.has_waterways() {
            map.seed_shoals(rng);
        }
        let mut nodes = scatter_resource_nodes(width, height, rng, next_id);
        nodes.retain(|node| {
            let (x, y) = node.pos.to_tile();
            map.terrain_at(x, y).is_land()
        });
        (map, nodes)
    }

    fn interior(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (1..self.height - 1).flat_map(|y| (1..self.width - 1).map(move |x| (x, y)))
    }

    fn populate_terrain(&mut self, landscape: Landscape, rng: &mut Rng) {
        self.tiles.fill(Terrain::Water);
        let mut noise = vec![0; self.tiles.len()];
        for index in self.interior().filter_map(|(x, y)| self.index(x, y)) {
            noise[index] = rng.range_i32(-1024, 1025);
        }

        // Rank the smoothed field so clustering never changes a biome's share of forest or hills.
        let mut cells = self
            .interior()
            .filter_map(|(x, y)| {
                let index = self.index(x, y)?;
                Some((self.relief(&noise, x, y), noise[index], index))
            })
            .collect::<Vec<_>>();
        cells.sort_unstable();
        let (trees, hills) = terrain_percentages(landscape);
        let forest_end = cells.len() * trees / 100;
        let hill_start = cells.len() - cells.len() * hills / 100;
        for (rank, (_, _, index)) in cells.into_iter().enumerate() {
            self.tiles[index] = if rank < forest_end {
                Terrain::Forest
            } else if rank >= hill_start {
                Terrain::Hill
            } else {
                Terrain::Grass
            };
        }
    }

    fn relief(&self, noise: &[i32], x: i32, y: i32) -> i32 {
        let mut value = 0;
        for dy in -2_i32..=2 {
            for dx in -2_i32..=2 {
                if let Some(index) = self.index(x + dx, y + dy) {
                    value += (3 - dx.abs()) * (3 - dy.abs()) * noise[index];
                }
            }
        }
        value
    }
}

const fn terrain_percentages(landscape: Landscape) -> (usize, usize) {
    match landscape {
        Landscape::Heartland => (10, 4),
        Landscape::Woodlands => (26, 5),
        Landscape::Highlands => (8, 18),
        Landscape::Riverlands => (17, 6),
        Landscape::Archipelago => (18, 7),
    }
}

fn scatter_resource_nodes(
    width: i32,
    height: i32,
    rng: &mut Rng,
    next_id: &mut u32,
) -> Vec<ResourceNode> {
    (0..(width * height / 96))
        .map(|_| {
            let x = rng.range_i32(4, width - 4);
            let y = rng.range_i32(4, height - 4);
            let kind = match rng.below(3) {
                0 => ResourceKind::Timber,
                1 => ResourceKind::Metal,
                _ => ResourceKind::Food,
            };
            let id = EntityId(*next_id);
            *next_id += 1;
            ResourceNode {
                id,
                kind,
                pos: Vec2::from_tile(x, y),
                remaining: ResourceNode::WILD_STOCK,
            }
        })
        .collect()
}
