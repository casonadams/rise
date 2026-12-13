use serde::{Deserialize, Serialize};

use crate::{
    Age, Building, BuildingKind, EntityId, FactionId, Map, ResourceKind, Vec2, WonderKind,
};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct KnownBuilding {
    pub id: EntityId,
    pub tile: (i32, i32),
    pub kind: BuildingKind,
    pub owner: FactionId,
    pub age: Age,
    pub wonder: Option<WonderKind>,
    pub capital: bool,
    pub city_name: Option<crate::sim::CityName>,
    pub hp: Option<i32>,
}

impl KnownBuilding {
    pub(crate) fn report(site: &Building, age: Age, capital: bool) -> Self {
        Self {
            id: site.id,
            tile: site.tile,
            kind: site.kind,
            owner: site.owner,
            age,
            wonder: site.wonder,
            city_name: site.city_name,
            capital,
            hp: Some(site.hp),
        }
    }

    pub fn center(self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct KnownDeposit {
    pub id: EntityId,
    pub kind: ResourceKind,
    pub pos: Vec2,
    pub remaining: Option<i32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Unexplored,
    Explored,
    Visible,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct VisionGrid {
    width: i32,
    height: i32,
    pub(crate) cells: Vec<Visibility>,
    pub(crate) structures: BTreeMap<EntityId, KnownBuilding>,
    pub(crate) deposits: BTreeMap<EntityId, KnownDeposit>,
    pub(crate) landmarks: BTreeMap<EntityId, crate::sim::LandmarkStatus>,
}

impl VisionGrid {
    pub fn new(width: i32, height: i32) -> Self {
        let len = (width * height) as usize;
        Self {
            width,
            height,
            cells: vec![Visibility::Unexplored; len],
            structures: BTreeMap::new(),
            deposits: BTreeMap::new(),
            landmarks: BTreeMap::new(),
        }
    }

    pub fn at(&self, x: i32, y: i32) -> Visibility {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return Visibility::Unexplored;
        }
        self.cells[(y * self.width + x) as usize]
    }

    pub fn decay_to_explored(&mut self) {
        for cell in &mut self.cells {
            if *cell == Visibility::Visible {
                *cell = Visibility::Explored;
            }
        }
    }

    pub fn reveal_circle(&mut self, map: &Map, cx: i32, cy: i32, radius: i32) {
        let r2 = radius * radius;
        let min_x = (cx - radius).max(0);
        let max_x = (cx + radius).min(map.width - 1);
        let min_y = (cy - radius).max(0);
        let max_y = (cy + radius).min(map.height - 1);

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = x - cx;
                let dy = y - cy;
                if dx * dx + dy * dy <= r2
                    && let Some(idx) = map.index(x, y)
                {
                    self.cells[idx] = Visibility::Visible;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_transitions_from_unexplored_to_visible_to_explored() {
        let map = Map::new(16, 16);
        let mut grid = VisionGrid::new(16, 16);
        assert_eq!(grid.at(8, 8), Visibility::Unexplored);

        grid.reveal_circle(&map, 8, 8, 3);
        assert_eq!(grid.at(8, 8), Visibility::Visible);
        assert_eq!(grid.at(10, 8), Visibility::Visible);
        assert_eq!(grid.at(15, 15), Visibility::Unexplored);

        grid.decay_to_explored();
        assert_eq!(grid.at(8, 8), Visibility::Explored);
        assert_eq!(grid.at(15, 15), Visibility::Unexplored);
    }
}
