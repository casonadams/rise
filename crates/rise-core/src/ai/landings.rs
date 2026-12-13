use crate::{
    Command, FactionId, Vec2, World,
    sim::{Formation, Landscape, March, MarchMode, Queueing},
};

pub(super) fn deploy(world: &World, owner: FactionId, order: Command, actions: &mut Vec<Command>) {
    let Command::AttackMove { units, target } = order else {
        actions.push(order);
        return;
    };
    let mut landing = March::new(target, MarchMode::AttackMove);
    if world.settings().landscape == Landscape::Archipelago
        && units.len() >= 3
        && let Some(lead) = units.first().and_then(|id| world.units.get(id))
        && !world
            .map
            .same_landmass(lead.pos.to_tile(), target.to_tile())
    {
        let speed = world.unit_spec(lead).speed_per_tick;
        if units
            .iter()
            .filter_map(|id| world.units.get(id))
            .any(|u| world.unit_spec(u).speed_per_tick != speed)
        {
            landing.formation = Formation::Wedge;
        }
        if let Some(approach) = detour(world, owner, lead.pos, target) {
            let approach = March {
                formation: landing.formation,
                ..March::new(approach, MarchMode::Move)
            };
            actions.push(approach.command(units.clone()));
            landing.queueing = Queueing::Append;
        }
    }
    actions.push(landing.command(units));
}

fn detour(world: &World, owner: FactionId, start: Vec2, target: Vec2) -> Option<Vec2> {
    let defenses = super::hazards::Hazards::crossing(world, owner);
    let risk = defenses.exposure(start, target);
    if risk == 0 {
        return None;
    }
    let direct = start.distance(target);
    candidates(world, target)
        .filter_map(|via| {
            let distance = start.distance(via) + via.distance(target);
            if distance > direct * 2 {
                return None;
            }
            let danger = defenses.exposure(start, via) + defenses.exposure(via, target);
            (danger < risk).then_some((danger, distance, via))
        })
        .min()
        .map(|(_, _, via)| via)
}

fn candidates(world: &World, target: Vec2) -> impl Iterator<Item = Vec2> + '_ {
    let (x, y) = target.to_tile();
    (-4_i32..=4)
        .flat_map(move |i| {
            (-4_i32..=4)
                .filter(move |j| i.abs().max(j.abs()) >= 2)
                .map(move |j| (x + i * 4, y + j * 4))
        })
        .filter(|&(tx, ty)| world.map.in_bounds(tx, ty))
        .map(|(tx, ty)| Vec2::from_tile(tx, ty))
}
