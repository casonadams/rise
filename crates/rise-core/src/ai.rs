mod aviation;
mod campaign;
mod counterattack;
mod diplomacy;
mod fleet;
mod hazards;
mod landings;
mod planner;
mod shelter;
mod sites;
mod strategy;
mod survey;
mod workers;
#[cfg(test)]
use crate::{Age, BuildingKind, UnitKind};
use crate::{Command, FactionId, World};

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Difficulty {
    Relaxed,
    #[default]
    Standard,
    Veteran,
}

impl Difficulty {
    pub const fn next(self) -> Self {
        match self {
            Self::Relaxed => Self::Standard,
            Self::Standard => Self::Veteran,
            Self::Veteran => Self::Relaxed,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Relaxed => "Relaxed",
            Self::Standard => "Standard",
            Self::Veteran => "Veteran",
        }
    }

    pub const fn opening_seconds(self) -> u32 {
        match self {
            Self::Relaxed => 420,
            Self::Standard => 180,
            Self::Veteran => 0,
        }
    }
}

const DECISION_TICKS: u64 = 2 * crate::TICKS_PER_SECOND as u64;

pub fn decide_commands(world: &World, faction: FactionId) -> Vec<Command> {
    decide_at_difficulty(world, faction, Difficulty::Veteran)
}

pub fn decide_at_difficulty(
    world: &World,
    faction: FactionId,
    difficulty: Difficulty,
) -> Vec<Command> {
    if world.winner.is_some() || !world.tick.0.is_multiple_of(DECISION_TICKS) {
        return Vec::new();
    }
    let Some(state) = world.factions.get(&faction) else {
        return Vec::new();
    };
    if state.defeated {
        return Vec::new();
    }

    if let Some(response) = diplomacy::answer(world, state) {
        return vec![response];
    }
    let shelter = shelter::Plan::for_raids(world, faction);
    let search = survey::Search::plan(world, faction);
    let planner = planner::Planner::new(world, state, &shelter);
    let (purchase, military) =
        if let Some(siege) = world.capital_sieges().find(|s| s.defender == faction) {
            (
                planner.mobilize(),
                counterattack::retake_capital(world, faction, siege),
            )
        } else {
            (
                planner.purchase(difficulty, search),
                campaign::expedition(world, faction, difficulty),
            )
        };
    let mut commands = workers::assignments(world, faction, purchase.as_ref(), &shelter);
    commands.extend(shelter.orders);
    commands.extend(purchase);
    commands.extend(aviation::dispatch(world, state));
    commands.extend(search.scout(world, faction));
    commands.extend(campaign::supply(world, faction, military.as_ref()));
    if let Some(order) = military {
        landings::deploy(world, faction, order, &mut commands);
    }
    commands.extend(fleet::orders(world, faction, difficulty));
    commands.extend(campaign::aid(world, faction));
    commands.extend(diplomacy::approach(world, state));
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rival_completes_an_opening_from_both_seats() {
        for (seed, seat) in [(7, 0), (17, 1), (42, 0), (91, 1)] {
            let mut world = World::new_skirmish(seed, &["One", "Two"]);
            let faction = FactionId(seat);
            let starting_citizens = world
                .units
                .values()
                .filter(|u| u.owner == faction && u.kind == UnitKind::Citizen)
                .count();
            let starting_territory = (0..world.map.height)
                .flat_map(|y| (0..world.map.width).map(move |x| (x, y)))
                .filter(|&(x, y)| world.map.owner_at(x, y) == Some(faction))
                .count();
            let mut trained_citizen = false;
            let mut built_army = false;
            let mut expanded = false;
            let mut classical = false;
            for _ in 0..360 * crate::TICKS_PER_SECOND {
                let commands: Vec<_> = decide_commands(&world, faction)
                    .into_iter()
                    .map(|command| (faction, command))
                    .collect();
                world.step(&commands);
                let citizens = world
                    .units
                    .values()
                    .filter(|u| u.owner == faction && u.kind == UnitKind::Citizen)
                    .count();
                trained_citizen |= citizens > starting_citizens;
                built_army |= world
                    .units
                    .values()
                    .filter(|u| u.owner == faction && u.kind.is_combatant())
                    .count()
                    >= 3;
                expanded |= world.city_count(faction) >= 2;
                classical |= world.factions[&faction].age >= Age::Classical;
                if trained_citizen && built_army && expanded && classical {
                    break;
                }
            }
            assert!(
                trained_citizen && built_army && expanded && classical,
                "seed {seed}, seat {seat}: citizen={trained_citizen}, army={built_army}, city={expanded}, classical={classical}, bank={:?}",
                world.factions[&faction].resources,
            );
            assert!(
                world.factions[&faction].tech.civic > 0
                    && world.factions[&faction].tech.military > 0
            );
            let territory = (0..world.map.height)
                .flat_map(|y| (0..world.map.width).map(move |x| (x, y)))
                .filter(|&(x, y)| world.map.owner_at(x, y) == Some(faction))
                .count();
            assert!(
                territory > starting_territory,
                "seed {seed}, seat {seat}: frontier did not expand"
            );
        }
    }

    #[test]
    fn rival_fields_an_army_after_losing_its_library() {
        let mut world = World::new_skirmish(7, &["One", "Two"]);
        let faction = FactionId(1);
        world
            .buildings
            .retain(|_, b| b.owner != faction || b.kind != BuildingKind::Library);
        for _ in 0..240 * crate::TICKS_PER_SECOND {
            let commands: Vec<_> = decide_commands(&world, faction)
                .into_iter()
                .map(|command| (faction, command))
                .collect();
            world.step(&commands);
            if has_combat_unit(&world, faction) {
                break;
            }
        }
        assert!(has_combat_unit(&world, faction));
    }

    fn has_combat_unit(world: &World, faction: FactionId) -> bool {
        world
            .units
            .values()
            .any(|u| u.owner == faction && u.kind.is_combatant())
    }
}

#[cfg(test)]
mod development_tests;
