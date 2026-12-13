use super::{Nation, World};
use crate::FactionId;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityName {
    nation: Nation,
    rank: u32,
}

impl fmt::Display for CityName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let towns = self.nation.spec().towns;
        let rank = self.rank as usize;
        let town = towns[rank % towns.len()];
        match rank / towns.len() {
            0 => f.write_str(town),
            1 => write!(f, "New {town}"),
            generation => write!(f, "{town} {}", generation + 1),
        }
    }
}

impl World {
    pub(super) fn found_city(&self, owner: FactionId) -> CityName {
        let nation = self.factions[&owner].nation;
        let rank = self
            .buildings
            .values()
            .filter_map(|b| b.city_name)
            .filter(|name| name.nation == nation)
            .map(|name| name.rank + 1)
            .max()
            .unwrap_or_default();
        CityName { nation, rank }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildingKind, sim::Skirmish};
    use std::collections::BTreeSet;

    #[test]
    fn names_stay_with_a_city_across_conquest_and_another_founder_of_the_same_nation() {
        let mut world = World::new_game(
            31,
            &[
                ("A", Nation::China),
                ("B", Nation::China),
                ("C", Nation::Japan),
            ],
            Skirmish::default(),
        );
        let capital = world.cities(FactionId(0)).next().unwrap().id;
        let first = world.buildings[&capital].city_name.unwrap();
        assert_eq!(first.to_string(), "Chang'an");
        world.buildings.get_mut(&capital).unwrap().owner = FactionId(2);
        for x in 0..25 {
            world.spawn_building(FactionId(1), BuildingKind::City, (x, 30));
        }
        assert_eq!(world.buildings[&capital].city_name, Some(first));
        let names: Vec<_> = world
            .buildings
            .values()
            .filter_map(|b| b.city_name)
            .map(|n| n.to_string())
            .collect();
        assert_eq!(names.len(), 28);
        assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    }
}
