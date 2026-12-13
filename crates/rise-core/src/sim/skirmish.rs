use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{Age, EntityId, ResourceNode, Resources, TechLevels};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Landscape {
    #[default]
    Heartland,
    Highlands,
    Woodlands,
    Riverlands,
    Archipelago,
}

impl Landscape {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Heartland => "Heartland",
            Self::Highlands => "Highlands",
            Self::Woodlands => "Woodlands",
            Self::Riverlands => "Riverlands",
            Self::Archipelago => "Archipelago",
        }
    }

    pub const fn has_waterways(self) -> bool {
        matches!(self, Self::Riverlands | Self::Archipelago)
    }

    pub const fn starting_margin(self) -> i32 {
        if matches!(self, Self::Archipelago) {
            10
        } else {
            8
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Heartland => Self::Highlands,
            Self::Highlands => Self::Woodlands,
            Self::Woodlands => Self::Riverlands,
            Self::Riverlands => Self::Archipelago,
            Self::Archipelago => Self::Heartland,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Opening {
    #[default]
    Ancient,
    Classical,
    Industrial,
}

impl Opening {
    pub const fn age(self) -> Age {
        match self {
            Self::Ancient => Age::Ancient,
            Self::Classical => Age::Classical,
            Self::Industrial => Age::Industrial,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Ancient => Self::Classical,
            Self::Classical => Self::Industrial,
            Self::Industrial => Self::Ancient,
        }
    }

    pub(super) const fn treasury(self) -> Resources {
        match self {
            Self::Ancient => Resources::starting(),
            Self::Classical => Resources::new(480, 450, 200, 300, 200, 0),
            Self::Industrial => Resources::new(700, 600, 350, 340, 450, 0),
        }
    }

    pub(super) const fn tech(self) -> TechLevels {
        let level = match self {
            Self::Ancient => 0,
            Self::Classical => 1,
            Self::Industrial => 4,
        };
        TechLevels {
            military: level,
            civic: level,
            science: level,
            commerce: level,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Skirmish {
    pub landscape: Landscape,
    pub opening: Opening,
    pub teams: super::Teams,
    pub victory: super::VictoryRule,
}

impl Skirmish {
    pub const fn new(landscape: Landscape, opening: Opening) -> Self {
        Self {
            landscape,
            opening,
            teams: super::Teams::FreeForAll,
            victory: super::VictoryRule::Standard,
        }
    }

    pub(super) const fn map_size(self, players: usize) -> i32 {
        if matches!(self.landscape, Landscape::Archipelago) {
            return match players {
                0..=2 => 64,
                3..=4 => 72,
                _ => 84,
            };
        }
        match players {
            0..=2 => 48,
            3..=4 => 56,
            _ => 72,
        }
    }
}

pub(super) fn outlying_nodes(
    nodes: Vec<ResourceNode>,
    starts: &[(i32, i32)],
) -> BTreeMap<EntityId, ResourceNode> {
    let mut occupied = BTreeSet::new();
    nodes
        .into_iter()
        .filter(|node| {
            let (x, y) = node.pos.to_tile();
            starts
                .iter()
                .all(|&(cx, cy)| (x - cx).abs().max((y - cy).abs()) > 6)
                && occupied.insert((x, y))
        })
        .map(|node| (node.id, node))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildingKind, FactionId, Nation, TechTrack, Terrain, World};

    #[test]
    fn starting_minerals_trees_and_orchards_have_clear_ground_for_gatherers() {
        for seed in 0..20 {
            let world = World::new_skirmish(seed, &["a", "b", "c", "d"]);
            for node in world.nodes.values() {
                let tile = node.pos.to_tile();
                assert!(
                    world.buildings.values().all(|b| {
                        let dx = (b.tile.0 - tile.0).abs();
                        let dy = (b.tile.1 - tile.1).abs();
                        dx.max(dy) >= 2
                    }),
                    "Deposit at {tile:?} inside the settlement"
                );
                assert!(
                    !world
                        .nodes
                        .values()
                        .any(|other| other.id != node.id && other.pos == node.pos)
                );
            }
        }
    }

    #[test]
    fn scenarios_scale_the_world_and_start_every_player_on_equal_terms() {
        for count in [2, 4, 8] {
            let entrants = vec![("Player", Nation::Greece); count];
            for opening in [Opening::Ancient, Opening::Classical, Opening::Industrial] {
                let settings = Skirmish {
                    opening,
                    ..Skirmish::default()
                };
                let world = World::new_game(12, &entrants, settings);
                assert_eq!(world.factions.len(), count);
                assert_eq!(
                    world
                        .buildings
                        .values()
                        .filter(|b| b.kind == BuildingKind::City)
                        .count(),
                    count
                );
                for state in world.factions.values() {
                    assert_eq!(state.age, opening.age());
                    assert_eq!(state.resources, world.factions[&FactionId(0)].resources);
                    for track in TechTrack::ALL {
                        assert_eq!(state.tech.level(track), opening.tech().level(track));
                    }
                }
                assert_eq!(
                    world.checksum(),
                    World::new_game(12, &entrants, settings).checksum()
                );
            }
        }
    }

    #[test]
    fn map_choice_changes_the_distribution_of_work_sites() {
        let count = |landscape, kind| {
            World::new_game(
                3,
                &[("A", Nation::Rome), ("B", Nation::Japan)],
                Skirmish {
                    landscape,
                    ..Skirmish::default()
                },
            )
            .map
            .tiles
            .iter()
            .filter(|&&t| t == kind)
            .count()
        };
        assert!(
            count(Landscape::Highlands, Terrain::Hill)
                > count(Landscape::Heartland, Terrain::Hill) * 2
        );
        assert!(
            count(Landscape::Woodlands, Terrain::Forest)
                > count(Landscape::Heartland, Terrain::Forest) * 2
        );
    }
}
