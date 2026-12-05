use crate::sim::{Faction, World};
use crate::types::{BuildingKind, Command, FactionId, Order, UnitKind};

pub fn decide_commands(world: &World, faction: FactionId) -> Vec<Command> {
    if !world.tick.0.is_multiple_of(40) {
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
    if let Some(cmd) = maybe_build_barracks(world, faction, state) {
        commands.push(cmd);
    }
    if let Some(cmd) = maybe_train_hoplite(world, faction, state) {
        commands.push(cmd);
    }
    if let Some(cmd) = maybe_launch_attack(world, faction) {
        commands.push(cmd);
    }
    commands
}

fn assign_idle_citizens(world: &World, faction: FactionId, commands: &mut Vec<Command>) {
    let idle_citizens = world
        .units
        .values()
        .filter(|u| u.owner == faction && u.kind == UnitKind::Citizen && u.order == Order::Idle)
        .map(|u| (u.id, u.pos));

    for (cid, pos) in idle_citizens {
        if let Some(nearest) = world.nodes.values().min_by_key(|n| pos.distance_sq(n.pos)) {
            commands.push(Command::Gather {
                units: vec![cid],
                node: nearest.id,
            });
        }
    }
}

fn maybe_build_barracks(world: &World, faction: FactionId, state: &Faction) -> Option<Command> {
    let has_barracks = world
        .buildings
        .values()
        .any(|b| b.owner == faction && b.kind == BuildingKind::Barracks);
    if has_barracks
        || !state
            .resources
            .can_afford(BuildingKind::Barracks.spec().cost)
    {
        return None;
    }
    let city = world
        .buildings
        .values()
        .find(|b| b.owner == faction && b.kind == BuildingKind::City)?;
    let spot = (city.tile.0 + 3, city.tile.1);
    world
        .can_place_building(faction, BuildingKind::Barracks, spot)
        .then_some(Command::Build {
            kind: BuildingKind::Barracks,
            tile: spot,
        })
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

fn maybe_launch_attack(world: &World, faction: FactionId) -> Option<Command> {
    let army: Vec<_> = world
        .units
        .values()
        .filter(|u| u.owner == faction && u.kind != UnitKind::Citizen && u.order == Order::Idle)
        .map(|u| u.id)
        .collect();
    if army.len() < 3 {
        return None;
    }
    let target = world
        .buildings
        .values()
        .find(|b| b.owner != faction)
        .map(|b| b.id)?;
    Some(Command::Attack {
        units: army,
        target,
    })
}
