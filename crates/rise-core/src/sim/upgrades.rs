use super::{Unit, World};
use crate::{Age, FIXED_SCALE, FactionId, UnitKind, UnitSpec};

enum Upgrade {
    Health(i32),
    Range(i32),
    Mobility(i32),
    Sight(i32),
    Cooldown(u16),
    Oil(i32),
}

impl Upgrade {
    fn apply(&self, spec: &mut UnitSpec) {
        match *self {
            Self::Health(extra) => spec.max_hp += extra,
            Self::Range(tiles) => spec.range = tiles * FIXED_SCALE,
            Self::Mobility(extra) => spec.speed_per_tick += extra,
            Self::Sight(extra) => spec.vision_radius += extra,
            Self::Cooldown(delta) => spec.cooldown_ticks -= delta,
            Self::Oil(price) => spec.cost.oil = price,
        }
    }
}

impl UnitKind {
    fn upgrades(self) -> &'static [(Age, Upgrade)] {
        use Age::{Gunpowder, Industrial, Information, Medieval, Modern};
        use Upgrade::{Cooldown, Health, Mobility, Oil, Range, Sight};
        match self {
            Self::Citizen => &[],
            Self::Hoplite => &[
                (Gunpowder, Range(3)),
                (Industrial, Range(4)),
                (Industrial, Health(25)),
            ],
            Self::Slinger => &[
                (Gunpowder, Range(6)),
                (Industrial, Cooldown(4)),
                (Industrial, Health(15)),
            ],
            Self::Cavalry => &[
                (Medieval, Health(25)),
                (Industrial, Range(3)),
                (Industrial, Mobility(30)),
                (Modern, Health(65)),
                (Modern, Oil(30)),
                (Modern, Range(4)),
            ],
            Self::Siege => &[
                (Gunpowder, Range(8)),
                (Industrial, Mobility(30)),
                (Industrial, Health(40)),
                (Modern, Range(9)),
                (Modern, Oil(20)),
            ],
            Self::SupplyWagon => &[
                (Industrial, Mobility(55)),
                (Industrial, Health(30)),
                (Modern, Oil(10)),
            ],
            Self::Scout => &[
                (Medieval, Mobility(30)),
                (Medieval, Sight(1)),
                (Industrial, Mobility(50)),
                (Industrial, Sight(2)),
                (Information, Sight(2)),
            ],
            Self::Caravan | Self::Merchant => &[(Industrial, Mobility(40))],
            Self::FishingBoat | Self::TradeShip => {
                &[(Industrial, Mobility(55)), (Industrial, Health(30))]
            }
            Self::Warship => &[
                (Medieval, Health(45)),
                (Gunpowder, Range(6)),
                (Industrial, Range(7)),
                (Industrial, Health(55)),
                (Modern, Oil(25)),
                (Modern, Mobility(45)),
                (Modern, Cooldown(5)),
            ],
        }
    }

    pub fn spec_in(self, age: Age) -> UnitSpec {
        let mut spec = self.spec();
        spec.label = self.era_label(age);
        for (era, upgrade) in self.upgrades() {
            if age >= *era {
                upgrade.apply(&mut spec);
            }
        }
        spec
    }
}

impl World {
    pub fn unit_spec(&self, unit: &Unit) -> UnitSpec {
        unit.kind.spec_in(self.factions[&unit.owner].age)
    }

    pub(super) fn upgrade_force(&mut self, owner: FactionId, previous: Age, age: Age) {
        for u in self
            .units
            .values_mut()
            .filter(|u| u.owner == owner && u.hp > 0)
        {
            let old = u.kind.spec_in(previous).max_hp;
            let new = u.kind.spec_in(age).max_hp;
            u.hp = (u.hp * new + old - 1) / old;
        }
        self.recompute_vision();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BuildingKind, Command, ManagementOrder, Nation, ResearchProject, Resources, Vec2,
        Visibility,
        sim::{Opening, Skirmish},
    };

    const HOME: FactionId = FactionId(0);

    #[test]
    fn an_age_advance_preserves_injuries_and_funds_new_vehicles_with_oil() {
        let settings = Skirmish {
            opening: Opening::Industrial,
            ..Skirmish::default()
        };
        let mut w = World::new_game(17, &[("A", Nation::Rome), ("B", Nation::China)], settings);
        w.factions.get_mut(&HOME).unwrap().resources =
            Resources::new(5000, 5000, 5000, 5000, 5000, 5000);
        let kind = UnitKind::Cavalry;
        let site = w.spawn_building(HOME, BuildingKind::Stable, (11, 9));
        let wounded = w.spawn_unit(HOME, kind, Vec2::from_tile(11, 11));
        w.units.get_mut(&wounded).unwrap().hp = 70;
        let advance = w
            .research_offer(HOME, ResearchProject::AdvanceTo(Age::Modern))
            .unwrap();
        let training = Command::Train {
            building: site,
            kind,
        };
        let oil = w.factions[&HOME].resources.oil;
        w.apply_command(HOME, &training);
        assert_eq!(w.factions[&HOME].resources.oil, oil);
        w.apply_command(HOME, &Command::AdvanceAge);
        for _ in 0..advance.ticks + 1 {
            w.step(&[]);
        }
        assert_eq!(w.factions[&HOME].age, Age::Modern);
        assert_eq!(w.units[&wounded].hp, 96);
        assert!(
            w.units
                .values()
                .any(|u| u.kind == kind && u.id != wounded && u.hp == 240)
        );
        let before = w.factions[&HOME].resources;
        w.apply_command(HOME, &training);
        assert_eq!(w.factions[&HOME].resources.oil, before.oil - 30);
        w.apply_command(
            HOME,
            &Command::Manage(ManagementOrder::CancelTraining(site)),
        );
        assert_eq!(w.factions[&HOME].resources, before);
    }

    #[test]
    fn new_era_scouts_reveal_terrain_beyond_ancient_sight() {
        for (age, expected) in [
            (Age::Ancient, Visibility::Unexplored),
            (Age::Industrial, Visibility::Visible),
        ] {
            let mut w = World::new_skirmish(9, &["A", "B"]);
            w.factions.get_mut(&HOME).unwrap().age = age;
            w.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(24, 24));
            w.recompute_vision();
            assert_eq!(w.visibility_at(HOME, 30, 24), expected);
        }
    }

    #[test]
    fn all_units_can_see_their_full_reach_and_retain_population_cost() {
        for kind in UnitKind::ALL {
            for age in Age::ALL {
                let spec = kind.spec_in(age);
                assert_eq!(spec.label, kind.era_label(age));
                assert_eq!(spec.pop_cost, kind.spec().pop_cost);
                assert!(spec.range <= spec.vision_radius * FIXED_SCALE);
                if age < Age::Modern {
                    assert_eq!(spec.cost.oil, 0);
                }
                if kind.is_combatant() {
                    assert!(spec.cooldown_ticks > 0);
                }
            }
        }
    }
}
