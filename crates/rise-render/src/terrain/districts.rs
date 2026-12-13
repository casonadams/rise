use super::TerrainFrame;
use crate::art::{Borough, Sprite};
use rise_core::{Age, BuildingKind, FactionId, Nation, Vec2, Visibility, World, sim::CityTier};
use std::collections::BTreeSet;

type Tile = (i32, i32);

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct District {
    tile: Tile,
    layout: Layout,
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Center(Nation, Age, CityTier),
    Pasture(Sprite),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Neighborhood {
    pub(crate) tile: Tile,
    pub(crate) sprite: Sprite,
    pub(crate) width: f32,
    pub(crate) street: Option<Tile>,
}

impl District {
    pub(super) fn visible(world: &World, viewer: FactionId) -> Vec<Self> {
        world
            .buildings
            .values()
            .filter(|b| {
                b.owner == viewer
                    || world.visibility_at(viewer, b.tile.0, b.tile.1) == Visibility::Visible
            })
            .filter_map(|b| {
                let layout = if b.kind == BuildingKind::City {
                    let faction = &world.factions[&b.owner];
                    let grade = world
                        .allied(b.owner, viewer)
                        .then(|| world.city_development(b.id))
                        .flatten()
                        .map_or(CityTier::Town, |development| development.tier());
                    Layout::Center(faction.nation, faction.age, grade)
                } else if b.kind == BuildingKind::Farm && !b.id.0.is_multiple_of(3) {
                    Layout::Pasture(Sprite::trade(8 + (b.id.0 / 2 % 2) as u8))
                } else {
                    return None;
                };
                Some(Self {
                    tile: b.tile,
                    layout,
                })
            })
            .collect()
    }
}

impl TerrainFrame {
    pub(crate) fn neighborhoods(&self) -> Vec<Neighborhood> {
        let mut lots = Vec::new();
        let mut used = self.reserved.clone();
        for &district in &self.districts {
            let (x, y) = district.tile;
            let (sx, sy) = self.camera.world_to_screen(Vec2::from_tile(x, y));
            if !self.camera.contains(sx, sy, 220. * self.camera.zoom) {
                continue;
            }
            match district.layout {
                Layout::Center(nation, age, grade) => {
                    let mut available = city_plots((x, y));
                    for (sprite, width) in streets(nation, age, grade) {
                        let Some(tile) =
                            available.find(|&p| self.open_plot(&used, district.tile, p))
                        else {
                            break;
                        };
                        used.insert(tile);
                        lots.push(Neighborhood {
                            tile,
                            sprite,
                            width,
                            street: Some((x, y)),
                        });
                    }
                }
                Layout::Pasture(sprite) => {
                    let tile = (x + 1, y + 2);
                    if self.open_plot(&used, district.tile, tile) {
                        used.insert(tile);
                        lots.push(Neighborhood {
                            tile,
                            sprite,
                            width: 19.,
                            street: None,
                        });
                    }
                }
            }
        }
        lots.sort_by_key(|lot| lot.tile.0 + lot.tile.1);
        lots
    }

    fn open_plot(&self, used: &BTreeSet<Tile>, (a, b): Tile, (x, y): Tile) -> bool {
        self.map
            .index(x, y)
            .is_some_and(|i| self.sight[i] == Visibility::Visible)
            && self.map.terrain_at(x, y).is_land()
            && self
                .map
                .overland_connection(Vec2::from_tile(a, b), Vec2::from_tile(x, y))
            && !self.roads.iter().any(|road| road.crosses((x, y)))
            && (x - 1..=x + 1).all(|a| (y - 1..=y + 1).all(|b| !used.contains(&(a, b))))
    }
}

fn city_plots((x, y): Tile) -> impl Iterator<Item = Tile> {
    [
        (-3, 0),
        (0, 3),
        (-2, 1),
        (1, -2),
        (2, -2),
        (-1, 3),
        (3, -1),
        (-3, -1),
        (-2, 2),
        (-1, -3),
        (3, 0),
        (3, -4),
        (-4, 3),
        (0, -5),
        (0, 5),
        (-5, 0),
        (5, 0),
        (3, 3),
        (-3, -3),
        (5, 2),
        (-5, -2),
        (2, 5),
        (-2, -5),
    ]
    .into_iter()
    .map(move |(dx, dy)| (x + dx, y + dy))
}

fn streets(nation: Nation, age: Age, tier: CityTier) -> impl Iterator<Item = (Sprite, f32)> {
    let downtown: &[(Borough, f32)] = match tier {
        CityTier::Town => &[],
        CityTier::City => &[(Borough::Square, 38.), (Borough::Gardens, 35.)],
        CityTier::Metropolis => &[
            (Borough::Landmark, 47.),
            (Borough::Square, 39.),
            (Borough::Apartments, 43.),
            (Borough::Gardens, 37.),
        ],
    };
    let count = match age {
        Age::Ancient | Age::Classical => 1,
        Age::Medieval | Age::Gunpowder | Age::Enlightenment => 2,
        Age::Industrial => 3,
        Age::Modern | Age::Information => 4,
    };
    std::iter::once((Sprite::housing(nation, age), 31.))
        .chain(
            downtown
                .iter()
                .map(move |&(landmark, size)| (Sprite::borough(landmark, age), size)),
        )
        .chain((0..count).map(move |i| {
            (
                Sprite::quarter(nation, age, i),
                [36., 32., 34., 30.][i as usize],
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IsoCamera;

    #[test]
    fn growing_city_blocks_are_unique_and_represent_their_period() {
        for nation in Nation::ALL {
            for age in [
                Age::Ancient,
                Age::Medieval,
                Age::Industrial,
                Age::Information,
            ] {
                let plots = |tier| {
                    streets(nation, age, tier)
                        .map(|(sprite, _)| sprite)
                        .collect::<Vec<_>>()
                };
                let old = plots(CityTier::Town);
                let main = plots(CityTier::Metropolis);
                assert!(main.len() > old.len());
                assert!(old.iter().all(|h| main.contains(h)));
                assert!(main.iter().all(|h| h.cell < 16));
                assert_eq!(main.iter().collect::<BTreeSet<_>>().len(), main.len());
            }
        }
    }

    #[test]
    fn houses_along_an_inlet_keep_their_streets_on_dry_land() {
        let world = World::new_skirmish(7, &["West", "East"]);
        let cam = IsoCamera::new(960., 720.);
        let mut frame = TerrainFrame::capture(&world, FactionId(0), cam, (960, 720));
        frame.sight.fill(Visibility::Visible);
        frame.reserved.clear();
        frame.roads.clear();
        frame.districts = vec![District {
            tile: (8, 8),
            layout: Layout::Center(Nation::Rome, Age::Information, CityTier::Metropolis),
        }];
        frame.map.tiles.fill(rise_core::Terrain::Grass);
        for y in 1..frame.map.height - 1 {
            let i = frame.map.index(7, y).unwrap();
            frame.map.tiles[i] = rise_core::Terrain::Water;
        }
        let lots = frame.neighborhoods();
        assert!(lots.len() >= 3);
        assert!(lots.iter().all(|lot| lot.tile.0 >= 8), "{lots:?}");
    }

    #[test]
    fn houses_leave_the_approach_to_the_barracks_clear() {
        let viewer = FactionId(0);
        let mut world = World::new_skirmish(7, &["Home", "Rival"]);
        let tile = (3, 8);
        world.apply_command(
            viewer,
            &rise_core::Command::Build {
                kind: BuildingKind::Barracks,
                tile,
            },
        );
        let mut cam = IsoCamera::new(1300., 900.);
        cam.focus_tile(8, 8);
        let frame = TerrainFrame::capture(&world, viewer, cam, (1300, 900));
        assert!(frame.roads.iter().any(|r| r.end.to_tile() == tile));
        let plots = frame.neighborhoods();
        assert!(plots.iter().any(|p| p.street.is_some()));
        for lot in plots {
            assert!(
                !(lot.tile.1 == 8 && (3..=8).contains(&lot.tile.0)),
                "{lot:?}"
            );
        }
    }

    #[test]
    fn roads_and_houses_age_without_revealing_the_enemy_or_covering_a_site() {
        let mut world = World::new_skirmish(7, &["Home", "Rival"]);
        let viewer = FactionId(0);
        let mut cam = IsoCamera::new(1300., 900.);
        cam.focus_tile(8, 8);
        let frame = |w: &World| TerrainFrame::capture(w, viewer, cam, (1300, 900));
        let before = frame(&world);
        world.factions.get_mut(&viewer).unwrap().age = Age::Modern;
        let after = frame(&world);
        assert!(before != after);
        assert!(!before.roads.is_empty());
        assert!(after.roads.iter().all(|r| r.age == Age::Modern));
        let plots = after.neighborhoods();
        assert!(plots.iter().filter(|p| p.street.is_some()).count() >= 2);
        for lot in &plots {
            let (x, y) = lot.tile;
            assert_eq!(world.visibility_at(viewer, x, y), Visibility::Visible);
            assert!(!after.reserved.contains(&lot.tile));
        }
        world.factions.get_mut(&FactionId(1)).unwrap().age = Age::Information;
        assert!(frame(&world) == after);
    }
}
