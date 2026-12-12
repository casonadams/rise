mod campaign;
mod counterattack;

use crate::Vec2;
use crate::sim::{Faction, ResearchProject, World};
use crate::tech::TechTrack;
use crate::types::{Age, BuildingKind, Command, FactionId, Order, UnitKind};

pub fn decide_commands(world: &World, faction: FactionId) -> Vec<Command> {
    if world.winner.is_some() || !world.tick.0.is_multiple_of(40) {
        return Vec::new();
    }
    let Some(state) = world.factions.get(&faction) else {
        return Vec::new();
    };
    if state.defeated {
        return Vec::new();
    }

    let mut commands = Vec::new();
    assign_idle_citizens(world, faction, &mut commands);
    let (purchase, military) =
        if let Some(siege) = world.capital_sieges().find(|s| s.defender == faction) {
            (
                maybe_train_hoplite(world, faction, state)
                    .or_else(|| maybe_build_barracks(world, faction, state)),
                counterattack::retake_capital(world, siege),
            )
        } else {
            (
                opening_purchase(world, faction, state),
                campaign::expedition(world, faction),
            )
        };
    commands.extend(purchase);
    commands.extend(military);
    commands
}

fn assign_idle_citizens(world: &World, faction: FactionId, commands: &mut Vec<Command>) {
    for citizen in world
        .units
        .values()
        .filter(|u| u.owner == faction && u.kind == UnitKind::Citizen && u.order == Order::Idle)
    {
        if let Some(nearest) = world
            .nodes
            .values()
            .filter(|n| {
                let (x, y) = n.pos.to_tile();
                n.remaining > 0
                    && world.visibility_at(faction, x, y) != crate::Visibility::Unexplored
            })
            .min_by_key(|n| citizen.pos.distance_sq(n.pos))
        {
            commands.push(Command::Gather {
                units: vec![citizen.id],
                node: nearest.id,
            });
        }
    }
}

fn opening_purchase(world: &World, faction: FactionId, state: &Faction) -> Option<Command> {
    if world.city_count(faction) < 2
        && world.city_limit(faction) > world.city_count(faction)
        && !world
            .construction_sites(faction)
            .any(|(kind, _, _)| kind == BuildingKind::City)
        && let Some((builder, tile)) = city_expansion_site(world, faction)
    {
        return world
            .can_start_construction(faction, builder, BuildingKind::City, tile)
            .then_some(Command::Construct {
                builder,
                kind: BuildingKind::City,
                tile,
            });
    }
    if let Some(cmd) = next_opening_research(world, state) {
        return Some(cmd);
    }

    let citizens = world
        .units
        .values()
        .filter(|u| u.owner == faction && u.kind == UnitKind::Citizen)
        .count()
        + world
            .buildings
            .values()
            .filter(|b| b.owner == faction)
            .flat_map(|b| &b.queue)
            .filter(|order| order.kind == UnitKind::Citizen)
            .count();
    let citizen_target = if state.age == Age::Ancient { 6 } else { 9 };
    if citizens < citizen_target
        && state.resources.can_afford(UnitKind::Citizen.spec().cost)
        && let Some(city) = world
            .buildings
            .values()
            .find(|b| b.owner == faction && b.kind == BuildingKind::City && b.queue.is_empty())
    {
        return Some(Command::Train {
            building: city.id,
            kind: UnitKind::Citizen,
        });
    }

    if let Some(cmd) = maybe_build_barracks(world, faction, state) {
        return Some(cmd);
    }
    maybe_train_hoplite(world, faction, state)
}

fn next_opening_research(world: &World, state: &Faction) -> Option<Command> {
    if state.age != Age::Ancient
        || !world
            .buildings
            .values()
            .any(|b| b.owner == state.id && b.kind == BuildingKind::Library)
    {
        return None;
    }
    let project = if state.tech.civic == 0 {
        ResearchProject::Technology(TechTrack::Civic)
    } else if state.tech.military == 0 {
        ResearchProject::Technology(TechTrack::Military)
    } else {
        ResearchProject::AdvanceTo(Age::Classical)
    };
    if world
        .research_jobs(state.id)
        .any(|(queued, _)| queued == project)
    {
        return None;
    }
    Some(match project {
        ResearchProject::Technology(track) => Command::research(track),
        ResearchProject::AdvanceTo(_) => Command::AdvanceAge,
        ResearchProject::Allegiance => return None,
    })
}

fn city_expansion_site(world: &World, faction: FactionId) -> Option<(crate::EntityId, (i32, i32))> {
    let home = home_center(world, faction)?;
    let center = Vec2::from_tile(world.map.width / 2, world.map.height / 2);
    let builder = world
        .units
        .values()
        .filter(|u| {
            u.owner == faction && u.kind == UnitKind::Citizen && u.order != Order::Construct
        })
        .min_by_key(|u| (matches!(u.order, Order::Work(_)), u.pos.distance_sq(home)))?;
    let tile = closest_site(world, center, |tile| {
        world.can_place_building(faction, BuildingKind::City, tile)
    })?;
    Some((builder.id, tile))
}

fn maybe_build_barracks(world: &World, faction: FactionId, state: &Faction) -> Option<Command> {
    if world
        .buildings
        .values()
        .any(|b| b.owner == faction && b.kind == BuildingKind::Barracks)
        || !state
            .resources
            .can_afford(BuildingKind::Barracks.spec().cost)
    {
        return None;
    }
    let tile = closest_site(world, home_center(world, faction)?, |tile| {
        world.can_place_building(faction, BuildingKind::Barracks, tile)
    })?;
    Some(Command::Build {
        kind: BuildingKind::Barracks,
        tile,
    })
}

fn home_center(world: &World, faction: FactionId) -> Option<Vec2> {
    world
        .buildings
        .values()
        .find(|b| b.owner == faction && b.kind == BuildingKind::City)
        .map(crate::Building::center)
}

fn closest_site(
    world: &World,
    target: Vec2,
    valid: impl Fn((i32, i32)) -> bool,
) -> Option<(i32, i32)> {
    (0..world.map.height)
        .flat_map(|y| (0..world.map.width).map(move |x| (x, y)))
        .filter(|&tile| valid(tile))
        .min_by_key(|&(x, y)| Vec2::from_tile(x, y).distance_sq(target))
}

fn maybe_train_hoplite(world: &World, faction: FactionId, state: &Faction) -> Option<Command> {
    if !state.resources.can_afford(UnitKind::Hoplite.spec().cost) {
        return None;
    }
    let barracks = world
        .buildings
        .values()
        .find(|b| b.owner == faction && b.kind == BuildingKind::Barracks && b.queue.is_empty())?;
    Some(Command::Train {
        building: barracks.id,
        kind: UnitKind::Hoplite,
    })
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
