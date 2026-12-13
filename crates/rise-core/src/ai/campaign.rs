use crate::Visibility;
use crate::sim::World;
use crate::types::{BuildingKind, Command, FactionId, Order, UnitKind};
use crate::{Age, vision::KnownBuilding};

pub(super) fn expedition(
    world: &World,
    faction: FactionId,
    difficulty: super::Difficulty,
) -> Option<Command> {
    if let Some(command) = defend(world, faction) {
        return Some(command);
    }
    if let Some(order) = support_allies(world, faction, difficulty) {
        return Some(order);
    }
    let leader = super::survey::leader(world);
    if leader.is_some_and(|(id, _)| world.allied(id, faction)) {
        return None;
    }
    if leader.is_none()
        && let Some(order) = regroup(world, faction)
    {
        return Some(order);
    }
    let objective = priority_target(world, faction);
    let army = world.units.values().filter(|u| u.owner == faction);
    if objective.is_none()
        && leader.is_none()
        && let Some(scout) = army.clone().find(|u| u.kind == UnitKind::Scout)
    {
        return scout_ahead(world, scout);
    }

    if world.tick.0 < u64::from(difficulty.opening_seconds() * crate::TICKS_PER_SECOND) {
        return None;
    }
    let ready: Vec<_> = army
        .filter(|u| u.kind.is_land_combatant() && u.order == Order::Idle)
        .collect();
    let army_size = if objective.is_some() && leader.is_none() {
        expedition_size(world, &world.factions[&faction])
    } else {
        3
    };
    let guards = if world.city_count(faction) >= 3 && leader.is_none() {
        2
    } else {
        0
    };
    if ready.len() < army_size + guards {
        return None;
    }
    let march = ready.len() - guards;
    let units = ready.into_iter().take(march).map(|u| u.id).collect();
    advance(world, faction, objective, units)
}

fn support_allies(
    world: &World,
    owner: FactionId,
    difficulty: super::Difficulty,
) -> Option<Command> {
    use crate::sim::{RequestKind, TeamOrder};
    let opening = world.tick.0 < u64::from(difficulty.opening_seconds() * crate::TICKS_PER_SECOND);
    let call = world
        .team_requests(owner)
        .filter(|call| call.id.sender != owner && call.sent_by(owner) == 0)
        .filter(|call| {
            !opening
                || match call.kind {
                    RequestKind::Scout => true,
                    RequestKind::Defend => {
                        let (x, y) = call.tile;
                        world.visibility_at(owner, x, y) == Visibility::Visible
                            && world
                                .map
                                .owner_at(x, y)
                                .is_some_and(|id| world.allied(owner, id))
                    }
                    RequestKind::Advance => false,
                }
        })
        .find(|call| {
            let minimum = if call.kind == RequestKind::Advance {
                3
            } else {
                1
            };
            world.response_force(owner, call.id).len() >= minimum
        })?;
    Some(TeamOrder::Answer(call.id).command())
}

fn regroup(world: &World, owner: FactionId) -> Option<Command> {
    let troops: Vec<_> = world
        .units
        .values()
        .filter(|u| u.owner == owner && u.kind.is_land_combatant() && u.order == Order::Idle)
        .filter(|u| {
            let threshold = match u.service.rank() {
                crate::sim::Rank::Regular => 4,
                crate::sim::Rank::Seasoned
                | crate::sim::Rank::Veteran
                | crate::sim::Rank::Elite => 2,
            };
            u.hp * threshold < world.unit_spec(u).max_hp
        })
        .filter(|u| {
            let (x, y) = u.pos.to_tile();
            world.map.owner_at(x, y) == Some(owner) && world.recovery_site(u).is_some()
        })
        .map(|u| u.id)
        .collect();
    (!troops.is_empty()).then(|| Command::assign(troops, crate::Maneuver::Recover))
}

pub(super) fn aid(world: &World, owner: FactionId) -> Option<Command> {
    const INTERVAL: u64 = 30 * crate::TICKS_PER_SECOND as u64;
    use crate::sim::AID_SIZE;
    let time = world.tick.0;
    if time < INTERVAL
        || time % INTERVAL != u64::from(owner.0) * super::DECISION_TICKS
        || world.capital_sieges().any(|siege| siege.defender == owner)
    {
        return None;
    }
    let donor = world.factions.get(&owner)?.resources;
    let (recipient, resource) = world
        .side_members(owner)
        .filter(|&id| id != owner)
        .filter_map(|id| world.urgent_need(id).map(|kind| (id, kind)))
        .filter(|&(id, kind)| {
            donor.amount(kind) >= 5 * AID_SIZE && world.can_send_aid(owner, id, kind)
        })
        .min_by_key(|&(id, kind)| (world.factions[&id].resources.amount(kind), id))?;
    Some(Command::Manage(crate::ManagementOrder::Aid {
        recipient,
        resource,
    }))
}

fn defend(world: &World, faction: FactionId) -> Option<Command> {
    if let Some(siege) = world
        .capital_sieges()
        .filter(|s| world.allied(s.defender, faction))
        .min_by_key(|s| (s.remaining_ticks, s.city))
    {
        return super::counterattack::retake_capital(world, faction, siege);
    }
    if super::strategy::contested(world.settings().victory)
        && let Some(command) = reinforce(world, faction)
    {
        return Some(command);
    }
    intercept(world, faction, world.border_threat(faction)?)
}

fn scout_ahead(world: &World, scout: &crate::sim::Unit) -> Option<Command> {
    if super::strategy::contested(world.settings().victory) || scout.order != Order::Idle {
        return None;
    }
    Some(Command::Move {
        target: world.scout_target(scout.owner, scout.pos)?,
        units: vec![scout.id],
    })
}

fn advance(
    world: &World,
    faction: FactionId,
    objective: Option<KnownBuilding>,
    units: Vec<crate::EntityId>,
) -> Option<Command> {
    match objective {
        Some(city) if super::strategy::contested(world.settings().victory) => {
            Some(Command::AttackMove {
                units,
                target: city.center(),
            })
        }
        Some(city) => Some(Command::Attack {
            units,
            target: city.id,
        }),
        None => Some(Command::Move {
            target: world.exploration_target(faction, world.units.get(units.first()?)?.pos)?,
            units,
        }),
    }
}

fn reinforce(world: &World, faction: FactionId) -> Option<Command> {
    let siege = world
        .capital_sieges()
        .filter(|s| world.allied(faction, s.occupier))
        .min_by_key(|s| (s.remaining_ticks, s.city))?;
    let target = world.buildings.get(&siege.city)?.center();
    let units: Vec<_> = world
        .units
        .values()
        .filter(|u| {
            u.owner == faction
                && u.kind.is_land_combatant()
                && u.order == Order::Idle
                && !crate::sim::in_capture_range(target, u.pos)
        })
        .map(|u| u.id)
        .collect();
    (!units.is_empty()).then_some(Command::AttackMove { units, target })
}

fn intercept(world: &World, faction: FactionId, raider: &crate::sim::Unit) -> Option<Command> {
    let mut reserve: Vec<_> = world
        .units
        .values()
        .filter(|u| {
            u.owner == faction && u.hp > 0 && u.kind.is_land_combatant() && u.order == Order::Idle
        })
        .collect();
    reserve.sort_unstable_by_key(|u| (u.pos.distance_sq(raider.pos), u.id));
    let units: Vec<_> = reserve.into_iter().take(6).map(|u| u.id).collect();
    (!units.is_empty()).then_some(Command::AttackMove {
        units,
        target: raider.pos,
    })
}

pub(super) fn supply(
    world: &World,
    faction: FactionId,
    march: Option<&Command>,
) -> Option<Command> {
    let ours = world
        .units
        .values()
        .filter(|u| u.owner == faction && u.hp > 0);
    let wagon = ours
        .clone()
        .find(|u| u.kind == UnitKind::SupplyWagon && u.order == Order::Idle)?;
    let marching =
        if let Some(Command::Attack { units, .. } | Command::AttackMove { units, .. }) = march {
            units.as_slice()
        } else {
            &[]
        };
    let leader = ours
        .filter(|u| u.kind.is_land_combatant())
        .filter(|u| {
            marching.contains(&u.id)
                || matches!(u.order, Order::Attack(_) | Order::AttackMove { .. })
        })
        .min_by_key(|u| (!marching.contains(&u.id), u.kind != UnitKind::Hoplite, u.id))?;
    Some(Command::assign(
        vec![wagon.id],
        crate::Maneuver::Escort(leader.id),
    ))
}

fn expedition_size(world: &World, faction: &crate::Faction) -> usize {
    if let Some(extra) = super::strategy::mobilization(world, faction) {
        return 14 + extra;
    }
    match faction.age {
        Age::Ancient => 3,
        Age::Classical => 4,
        Age::Medieval => 6,
        Age::Gunpowder | Age::Enlightenment => 8,
        Age::Industrial | Age::Modern | Age::Information => 9,
    }
}

fn held_by_our_side(world: &World, owner: FactionId, site: KnownBuilding) -> bool {
    site.kind == BuildingKind::City
        && matches!(
            world.visible_city_status(owner,site.id),
            Some(crate::sim::CityStatus::Occupied{occupier,..}) if world.allied(owner,occupier)
        )
}

fn priority_target(world: &World, owner: FactionId) -> Option<KnownBuilding> {
    let home = world
        .buildings
        .values()
        .find(|b| b.owner == owner && b.kind == BuildingKind::City)?
        .center();
    let threats: Vec<_> = world
        .victory_bids()
        .filter(|(id, _)| world.hostile(*id, owner))
        .collect();
    world
        .known_buildings(owner)
        .filter(|b| world.hostile(b.owner, owner) && !held_by_our_side(world, owner, *b))
        .filter_map(|b| {
            let threat = threats
                .iter()
                .find(|(id, _)| *id == b.owner)
                .map(|(_, bid)| bid);
            let objective = threat
                .map(|bid| super::survey::objective(bid.kind))
                .unwrap_or(BuildingKind::City);
            if b.kind != objective && b.kind != BuildingKind::City {
                return None;
            }
            let priority = (
                threat.map_or(u32::MAX, |bid| bid.remaining),
                b.kind != objective,
                b.wonder.is_some_and(|w| w.spec().patronage.is_none()),
                world
                    .capital_sieges()
                    .any(|siege| siege.city == b.id || siege.defender == b.owner),
                !b.capital
                    && (world.factions[&owner].age >= Age::Industrial
                        || !super::strategy::contested(world.settings().victory)),
                home.distance_sq(b.center()),
                b.id,
            );
            Some((priority, b))
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, b)| b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::decide_commands;

    fn island_power(owner: FactionId) -> (World, crate::sim::Unit) {
        use crate::{
            EntityId, Nation,
            sim::{Landscape, Opening, Skirmish, VictoryRule},
        };
        let mut world = World::new_game(
            41,
            &[("Home", Nation::Greece), ("Away", Nation::Egypt)],
            Skirmish {
                victory: VictoryRule::Conquest,
                ..Skirmish::new(Landscape::Archipelago, Opening::Industrial)
            },
        );
        world.factions.get_mut(&owner).unwrap().tech.military = crate::MAX_TECH_LEVEL;
        let mut city = world
            .buildings
            .values()
            .find(|b| b.owner == owner && b.kind == BuildingKind::City)
            .unwrap()
            .clone();
        for x in 0..5 {
            city.id = EntityId(1000 + x);
            city.tile = (2 + i32::try_from(x).unwrap() * 6, 30);
            world.buildings.insert(city.id, city.clone());
        }
        let target = world
            .buildings
            .values()
            .find(|b| b.owner != owner && b.kind == BuildingKind::City)
            .unwrap()
            .center();
        let soldier = world
            .units
            .values_mut()
            .find(|u| u.owner == owner && u.kind == UnitKind::Scout)
            .unwrap();
        let formation = soldier.pos;
        soldier.pos = target;
        let mut recruit = soldier.clone();
        recruit.kind = UnitKind::Hoplite;
        recruit.pos = formation;
        world.recompute_vision();
        (world, recruit)
    }

    #[test]
    fn a_visible_patrol_changes_the_crossing_but_a_hidden_one_does_not() {
        use crate::EntityId;
        let owner = FactionId(0);
        let (mut world, mut recruit) = island_power(owner);
        for n in 1..=18 {
            recruit.id = EntityId(2000 + n);
            world.units.insert(recruit.id, recruit.clone());
        }
        let route = |world: &World| {
            decide_commands(world, owner)
                .into_iter()
                .filter(|order| matches!(order,
                    Command::Move {units,..} | Command::AttackMove {units,..}
                        | Command::Manage(crate::ManagementOrder::March {units,..}) if units.len()==16))
                .collect::<Vec<_>>()
        };
        let clear = route(&world);
        assert!(matches!(&clear[..], [Command::AttackMove { .. }]));
        let rival = FactionId(1);
        let (x, y) = (20..44)
            .map(|i| (i, i))
            .find(|&(x, y)| {
                world.map.navigable(x, y)
                    && world.visibility_at(owner, x, y) == Visibility::Unexplored
            })
            .unwrap();
        recruit.kind = UnitKind::Warship;
        recruit.owner = rival;
        recruit.id = EntityId(5000);
        recruit.pos = crate::Vec2::from_tile(x, y);
        world.units.insert(recruit.id, recruit);
        assert_eq!(route(&world), clear);
        world
            .vision
            .get_mut(&owner)
            .unwrap()
            .reveal_circle(&world.map, x, y, 2);
        let detour = route(&world);
        assert!(
            matches!(&detour[..], [Command::Move { .. },Command::Manage(crate::ManagementOrder::March {plan, ..})]
             if plan.queueing == crate::sim::Queueing::Append && plan.mode == crate::sim::MarchMode::AttackMove)
        );
    }

    #[test]
    fn mixed_expeditions_cross_the_sea_at_a_shared_pace() {
        use crate::{EntityId, ManagementOrder, sim::Formation};
        let owner = FactionId(0);
        let (mut world, mut recruit) = island_power(owner);
        for n in 1..=18 {
            recruit.id = EntityId(2000 + n);
            recruit.kind = if n % 2 == 0 {
                UnitKind::Cavalry
            } else {
                UnitKind::Siege
            };
            world.units.insert(recruit.id, recruit.clone());
        }
        let orders = decide_commands(&world, owner);
        let first = orders.iter().find(|order| {
            matches!(
                order,
                Command::AttackMove { .. }
                    | Command::Move { .. }
                    | Command::Manage(ManagementOrder::March { .. })
            )
        });
        assert!(
            matches!(first,Some(Command::Manage(ManagementOrder::March {units,plan})) if units.len()==16 && plan.formation!=Formation::Block)
        );
    }

    #[test]
    fn expanded_nations_muster_larger_forces_before_sailing_again() {
        let owner = FactionId(0);
        let (mut world, mut recruit) = island_power(owner);
        let wave = |world: &World| {
            decide_commands(world, owner)
                .iter()
                .filter_map(|cmd| {
                    if let Command::AttackMove { units, .. } | Command::Move { units, .. } = cmd {
                        Some(units.len())
                    } else {
                        None
                    }
                })
                .max()
                .unwrap_or_default()
        };
        for count in 1..=18 {
            recruit.id = crate::EntityId(2000 + count);
            world.units.insert(recruit.id, recruit.clone());
            if count == 16 {
                assert!(wave(&world) < 14);
            }
        }
        assert_eq!(wave(&world), 16);
    }

    #[test]
    fn losing_the_scout_does_not_strand_the_rival_army() {
        let rival = FactionId(1);
        let mut world = World::new_skirmish(17, &["Player", "Rival"]);
        world
            .units
            .retain(|_, u| u.owner != rival || u.kind != UnitKind::Scout);
        let city = world
            .buildings
            .values()
            .find(|b| b.owner != rival && b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let attacked = (0..360 * crate::TICKS_PER_SECOND).any(|_| {
            let orders: Vec<_> = decide_commands(&world, rival)
                .into_iter()
                .map(|cmd| (rival, cmd))
                .collect();
            let attacking = orders
                .iter()
                .any(|(_, cmd)| matches!(cmd, Command::Attack { target, .. } if *target == city));
            world.step(&orders);
            attacking
        });
        assert!(attacked);
        let (x, y) = world.buildings[&city].tile;
        assert_ne!(world.visibility_at(rival, x, y), Visibility::Unexplored);
    }

    #[test]
    fn ready_army_waits_for_recon_before_attacking_a_city() {
        let mut world = World::new_skirmish(17, &["Player", "Rival"]);
        let rival = FactionId(1);
        let city = world
            .buildings
            .values()
            .find(|b| b.owner != rival && b.kind == BuildingKind::City)
            .unwrap()
            .clone();
        let scout = world
            .units
            .values()
            .find(|u| u.owner == rival && u.kind == UnitKind::Scout)
            .unwrap()
            .id;
        for unit in world
            .units
            .values_mut()
            .filter(|u| u.owner == rival && u.kind == UnitKind::Citizen)
            .take(3)
        {
            unit.kind = UnitKind::Hoplite;
            unit.order = Order::Idle;
        }
        let opening = decide_commands(&world, rival);
        assert!(
            opening
                .iter()
                .all(|cmd| !matches!(cmd, Command::Attack { .. }))
        );
        let target = opening
            .iter()
            .find_map(|cmd| {
                let Command::Move { units, target } = cmd else {
                    return None;
                };
                (units == &[scout]).then(|| target.to_tile())
            })
            .unwrap();
        assert_eq!(
            world.visibility_at(rival, target.0, target.1),
            Visibility::Unexplored
        );

        world.units.get_mut(&scout).unwrap().pos = city.center();
        world.recompute_vision();
        check_opening_protection(&mut world, rival);
        assert!(decide_commands(&world, rival).iter().any(|cmd| {
            matches!(cmd, Command::Attack { units, target } if units.len() == 3 && *target == city.id)
        }));
    }

    fn check_opening_protection(world: &mut World, rival: FactionId) {
        for difficulty in [
            crate::ai::Difficulty::Standard,
            crate::ai::Difficulty::Relaxed,
        ] {
            let attack = |world: &World| {
                crate::ai::decide_at_difficulty(world, rival, difficulty)
                    .iter()
                    .any(|cmd| matches!(cmd, Command::Attack { .. }))
            };
            world.tick.0 = u64::from(difficulty.opening_seconds() * crate::TICKS_PER_SECOND) - 40;
            assert!(!attack(world));
            world.tick.0 += 40;
            assert!(attack(world));
        }
        world.tick.0 = 0;
    }
}
