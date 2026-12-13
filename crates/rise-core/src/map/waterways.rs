use super::{Landscape, Map, Rng, Terrain};

impl Map {
    pub(super) fn carve_waterways(&mut self, landscape: Landscape, rng: &mut Rng) {
        match landscape {
            Landscape::Riverlands => self.carve_river(rng),
            Landscape::Archipelago => self.carve_islands(landscape.starting_margin(), rng),
            Landscape::Heartland | Landscape::Woodlands | Landscape::Highlands => {}
        }
    }

    pub(crate) const fn northern_crossing(&self) -> i32 {
        self.height / 5
    }

    fn carve_river(&mut self, rng: &mut Rng) {
        let (mid, half) = (self.width / 2, self.height / 2);
        let bends = (0..=half / 8 + 1)
            .map(|_| rng.range_i32(-3, 4))
            .collect::<Vec<_>>();
        let outer = self.northern_crossing();
        for y in 1..=half {
            let segment = (y / 8) as usize;
            let t = y % 8;
            let bend = (bends[segment] * (8 - t) + bends[segment + 1] * t) / 8;
            let width = 3 + (5 - y).max(0) / 2 + i32::from((y - half).abs() < 4);
            let drift = if (5..=15).contains(&y) {
                bend.clamp(-2, 2)
            } else {
                bend
            };
            let crossing = y == outer || y == half || (self.height >= 72 && y == half - 10);
            let tile = if crossing {
                Terrain::Bridge
            } else {
                Terrain::Water
            };
            let center = mid + drift * (half - y).min(4) / 4;
            for x in center - width..center + width {
                self.set_terrain(x, y, tile);
                self.set_terrain(self.width - 1 - x, self.height - 1 - y, tile);
            }
        }
    }

    fn carve_islands(&mut self, margin: i32, rng: &mut Rng) {
        let radius = (self.width.min(self.height) / 2 - margin - 4) / 2;
        let islands = island_shapes(self.width, self.height, margin, radius, rng);
        for y in 1..self.height - 1 {
            for x in 1..self.width - 1 {
                if !islands
                    .iter()
                    .any(|&(a, b, r)| (a - x).pow(2) + (b - y).pow(2) <= r * r)
                {
                    self.set_terrain(x, y, Terrain::Water);
                }
            }
        }
        self.fill_enclosed_pools();
        self.index_islands();
    }

    fn mark_region(&self, origin: usize, labels: &mut [u32], label: u32) {
        let land = self.tiles[origin].is_land();
        let mut frontier = vec![origin];
        labels[origin] = label;
        while let Some(i) = frontier.pop() {
            let (x, y) = (i as i32 % self.width, i as i32 / self.width);
            for (u, v) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                let Some(next) = self.index(u, v) else {
                    continue;
                };
                if labels[next] == 0 && self.tiles[next].is_land() == land {
                    labels[next] = label;
                    frontier.push(next);
                }
            }
        }
    }

    fn index_islands(&mut self) {
        let mut labels = vec![0; self.tiles.len()];
        let mut island = 0;
        for (i, terrain) in self.tiles.iter().enumerate() {
            if labels[i] == 0 && terrain.is_land() {
                island += 1;
                self.mark_region(i, &mut labels, island);
            }
        }
        self.islands = labels;
    }

    pub fn same_landmass(&self, (x, y): (i32, i32), (a, b): (i32, i32)) -> bool {
        if !self.is_passable(x, y) || !self.is_passable(a, b) {
            return false;
        }
        if self.islands.is_empty() {
            return true;
        }
        let island = |x, y| self.index(x, y).and_then(|i| self.islands.get(i));
        island(x, y) == island(a, b)
    }

    fn fill_enclosed_pools(&mut self) {
        let mut connected = vec![0; self.tiles.len()];
        self.mark_region(0, &mut connected, 1);
        for (terrain, open) in self.tiles.iter_mut().zip(connected) {
            if open == 0 && *terrain == Terrain::Water {
                *terrain = Terrain::Grass;
            }
        }
    }

    pub fn navigable(&self, x: i32, y: i32) -> bool {
        self.in_bounds(x, y) && !self.terrain_at(x, y).is_land()
    }

    pub fn landing(&self, (x, y): (i32, i32)) -> Option<(i32, i32)> {
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .into_iter()
            .find(|&(a, b)| self.in_bounds(a, b) && self.terrain_at(a, b) == Terrain::Water)
    }

    pub(super) fn seed_shoals(&mut self, rng: &mut Rng) {
        let mut candidates = Vec::new();
        for y in 2..self.height - 2 {
            for x in 2..self.width - 2 {
                if self.terrain_at(x, y) == Terrain::Water
                    && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .all(|&(a, b)| self.terrain_at(a, b) == Terrain::Water)
                {
                    candidates.push((rng.next_u64(), (x, y)));
                }
            }
        }
        candidates.sort_unstable();
        for (_, (x, y)) in candidates {
            if self
                .shoals
                .iter()
                .all(|&(a, b)| (x - a).pow(2) + (y - b).pow(2) >= 7 * 7)
            {
                self.shoals.push((x, y));
            }
        }
    }

    fn set_terrain(&mut self, x: i32, y: i32, tile: Terrain) {
        if let Some(index) = self.index(x, y) {
            self.tiles[index] = tile;
        }
    }
}

fn island_shapes(
    width: i32,
    height: i32,
    margin: i32,
    radius: i32,
    rng: &mut Rng,
) -> Vec<(i32, i32, i32)> {
    let mut islands = Vec::new();
    let core = (radius - 2).max(8);
    for y in [margin, height / 2, height - 1 - margin] {
        for x in [margin, width / 2, width - 1 - margin] {
            islands.push((x, y, core));
            for _ in 0..9 {
                let (dx, dy) = (
                    rng.range_i32(-core, core + 1),
                    rng.range_i32(-core, core + 1),
                );
                let r = radius - dx.abs().max(dy.abs());
                if dx * dx + dy * dy <= core * core && r >= 2 {
                    islands.push((x + dx, y + dy, r.min(core / 2)));
                }
            }
        }
    }
    islands
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BuildingKind, FactionId, Nation, World,
        sim::{Opening, PlacementBlock, Skirmish},
    };
    use std::collections::VecDeque;

    fn flood(map: &Map, start: (i32, i32), accept: impl Fn(Terrain) -> bool) -> usize {
        let mut queue = VecDeque::from([start]);
        let mut seen = vec![false; map.tiles.len()];
        while let Some((x, y)) = queue.pop_front() {
            let Some(index) = map.index(x, y) else {
                continue;
            };
            if seen[index] || !accept(map.tiles[index]) {
                continue;
            }
            seen[index] = true;
            queue.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
        }
        seen.iter().filter(|&&t| t).count()
    }

    #[test]
    fn capitals_start_on_dry_ground_with_connected_seas_and_local_deposits() {
        for landscape in [Landscape::Archipelago, Landscape::Riverlands] {
            for players in [2, 4, 8] {
                let sides = vec![("Home", Nation::China); players];
                for seed in 1..=6 {
                    let world =
                        World::new_game(seed, &sides, Skirmish::new(landscape, Opening::Ancient));
                    let map = &world.map;
                    let sea = flood(map, (0, 0), |t| !t.is_land());
                    assert_eq!(
                        sea,
                        map.tiles.iter().filter(|t| !t.is_land()).count(),
                        "{landscape:?} {seed} {players}"
                    );
                    for (x, y) in world
                        .nodes
                        .values()
                        .map(|node| node.pos.to_tile())
                        .chain(world.buildings.values().map(|b| b.tile))
                        .chain(world.units.values().map(|u| u.pos.to_tile()))
                        .chain(map.oil_fields.iter().copied())
                    {
                        assert!(
                            map.terrain_at(x, y).is_land(),
                            "{landscape:?} {seed} {players} at {x},{y}"
                        );
                    }
                    assert!(map.oil_fields.len() >= players);
                    let m = landscape.starting_margin();
                    let shore = flood(map, (m, m), |t| t != Terrain::Water);
                    let total = map.tiles.iter().filter(|&&t| t != Terrain::Water).count();
                    assert_eq!(shore == total, landscape == Landscape::Riverlands);
                }
            }
        }
    }

    #[test]
    fn river_crossings_cannot_be_occupied_by_buildings() {
        let settings = Skirmish::new(Landscape::Riverlands, Opening::Ancient);
        let world = World::new_game(
            22,
            &[("Home", Nation::Egypt), ("Rival", Nation::China)],
            settings,
        );
        let center = world.map.width / 2;
        assert_eq!(world.map.terrain_at(center, center), Terrain::Bridge);
        assert_eq!(
            world.check_site(FactionId(0), BuildingKind::Farm, (center, center)),
            Err(PlacementBlock::Crossing)
        );
    }
}
