use serde::{Deserialize, Serialize};

use crate::fixed::Vec2;
use crate::rng::Rng;
use crate::types::{EntityId, FactionId, ResourceKind};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Grass,
    Forest,
    Hill,
    Water,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ResourceNode {
    pub id: EntityId,
    pub kind: ResourceKind,
    pub pos: Vec2,
    pub remaining: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    pub tiles: Vec<Terrain>,
    pub owners: Vec<Option<FactionId>>,
}

impl Map {
    pub fn new(width: i32, height: i32) -> Self {
        let len = (width * height) as usize;
        Self {
            width,
            height,
            tiles: vec![Terrain::Grass; len],
            owners: vec![None; len],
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

    pub fn is_passable(&self, x: i32, y: i32) -> bool {
        self.in_bounds(x, y) && self.terrain_at(x, y) != Terrain::Water
    }

    pub fn generate_skirmish(
        width: i32,
        height: i32,
        rng: &mut Rng,
        next_id: &mut u32,
    ) -> (Self, Vec<ResourceNode>) {
        let mut map = Self::new(width, height);
        map.populate_terrain(rng);
        let nodes = scatter_resource_nodes(width, height, rng, next_id);
        (map, nodes)
    }

    fn populate_terrain(&mut self, rng: &mut Rng) {
        for y in 0..self.height {
            for x in 0..self.width {
                let terrain = if self.is_border(x, y) {
                    Terrain::Water
                } else {
                    roll_terrain(rng)
                };
                if let Some(idx) = self.index(x, y) {
                    self.tiles[idx] = terrain;
                }
            }
        }
    }

    fn is_border(&self, x: i32, y: i32) -> bool {
        x == 0 || y == 0 || x == self.width - 1 || y == self.height - 1
    }
}

fn roll_terrain(rng: &mut Rng) -> Terrain {
    match rng.below(100) {
        0..10 => Terrain::Forest,
        10..14 => Terrain::Hill,
        _ => Terrain::Grass,
    }
}

fn scatter_resource_nodes(
    width: i32,
    height: i32,
    rng: &mut Rng,
    next_id: &mut u32,
) -> Vec<ResourceNode> {
    (0..24)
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
                remaining: 600,
            }
        })
        .collect()
}
