use crate::faction_color;
use rise_core::{BuildingKind, FactionId, Terrain, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Territory {
    width: i32,
    height: i32,
    land: Vec<Strip>,
    settlements: Vec<Settlement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Region {
    Neutral,
    Disputed,
    Held(FactionId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Strip {
    start: (i32, i32),
    width: i32,
    region: Region,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settlement {
    tile: (i32, i32),
    capital: bool,
}

impl Region {
    fn at(world: &World, x: i32, y: i32) -> Option<Self> {
        let map = &world.map;
        if map.terrain_at(x, y) == Terrain::Water {
            None
        } else if map.contested_at(x, y) {
            Some(Self::Disputed)
        } else {
            Some(map.owner_at(x, y).map_or(Self::Neutral, Self::Held))
        }
    }

    fn color(self) -> String {
        match self {
            Self::Neutral => "#44635b".into(),
            Self::Disputed => "#c68e50".into(),
            Self::Held(id) => faction_color(id),
        }
    }
}

impl Territory {
    pub(super) fn from_world(world: &World) -> Self {
        let (width, height) = (world.map.width, world.map.height);
        let mut land = Vec::new();
        for y in 0..height {
            let mut x = 0;
            while x < width {
                let region = Region::at(world, x, y);
                let start = (x, y);
                x += 1;
                while x < width && Region::at(world, x, y) == region {
                    x += 1;
                }
                if let Some(region) = region {
                    land.push(Strip {
                        start,
                        width: x - start.0,
                        region,
                    });
                }
            }
        }
        let settlements = world
            .buildings
            .values()
            .filter(|b| b.kind == BuildingKind::City)
            .map(|b| Settlement {
                tile: b.tile,
                capital: world.is_capital(b.id),
            })
            .collect();
        Self {
            width,
            height,
            land,
            settlements,
        }
    }

    pub(super) fn svg(&self) -> String {
        let (w, h) = (self.width, self.height);
        let mut map = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#0e3343"/><g shape-rendering="crispEdges">"##
        );
        for strip in &self.land {
            let (x, y) = strip.start;
            let color = strip.region.color();
            let span = strip.width;
            map.push_str(&format!(
                r#"<path fill="{color}" d="M{x} {y}h{span}v1H{x}Z"/>"#
            ));
        }
        map.push_str(r##"</g><g stroke="#051820" stroke-width=".45">"##);
        for settlement in &self.settlements {
            let (x, y) = settlement.tile;
            let (r, color) = if settlement.capital {
                ("1.6", "#ffe49c")
            } else {
                ("1", "#fff")
            };
            map.push_str(&format!(
                r#"<circle cx="{x}.5" cy="{y}.5" r="{r}" fill="{color}"/>"#
            ));
        }
        map.push_str("</g></svg>");
        map
    }
}
