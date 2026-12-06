use super::*;
use crate::{BuildingKind, Command, TechTrack};

fn site(world: &mut World, tile: (i32, i32), kind: RareKind) -> RareSite {
    let id = world.alloc_id();
    let site = RareSite {
        id,
        kind,
        pos: Vec2::from_tile(tile.0, tile.1),
    };
    world.rare_sites.insert(id, site);
    site
}

fn elapse(world: &mut World, ticks: u32) {
    for _ in 0..ticks {
        world.step(&[]);
    }
}

#[test]
fn markets_train_merchants_without_a_second_city_at_ramping_cost() {
    let mut world = World::new_skirmish(7, &["Rome"]);
    let owner = FactionId(0);
    let market = world.spawn_building(owner, BuildingKind::Market, (8, 11));
    let train = Command::Train {
        building: market,
        kind: UnitKind::Merchant,
    };
    let before = world.factions[&owner].resources;
    world.step(&[(owner, train.clone()), (owner, train)]);
    let after = world.factions[&owner].resources;
    assert_eq!(before.timber - after.timber, 70);
    assert_eq!(before.wealth - after.wealth, 30);
    elapse(&mut world, 415);
    assert_eq!(
        world
            .units
            .values()
            .filter(|u| u.kind == UnitKind::Merchant)
            .count(),
        2
    );
}

#[test]
fn sites_must_be_discovered_and_allow_one_merchant_per_faction() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let owner = FactionId(0);
    let rival = FactionId(1);
    let rare = site(&mut world, (24, 24), RareKind::Silk);
    let a = world.spawn_unit(owner, UnitKind::Merchant, rare.pos);
    let b = world.spawn_unit(owner, UnitKind::Merchant, rare.pos);
    let c = world.spawn_unit(rival, UnitKind::Merchant, rare.pos);
    let claim = |merchant| Command::DeployMerchant {
        merchant,
        site: rare.id,
    };
    world.step(&[(owner, claim(a))]);
    assert!(!world.discovered_rares(owner).any(|site| site.id == rare.id));
    assert!(world.merchant_assignment(a).is_none());
    elapse(&mut world, 3);
    assert!(world.discovered_rares(owner).any(|site| site.id == rare.id));
    world.step(&[(owner, claim(a)), (owner, claim(b)), (rival, claim(c))]);
    elapse(&mut world, u32::from(DEPLOY_TICKS));
    assert_eq!(
        world.connected_rares(owner).collect::<Vec<_>>(),
        [RareKind::Silk]
    );
    assert_eq!(
        world.connected_rares(rival).collect::<Vec<_>>(),
        [RareKind::Silk]
    );
    assert!(world.merchant_assignment(b).is_none());
}

#[test]
fn deployment_pays_only_at_completion_and_stops_after_packing() {
    let mut world = World::new_skirmish(7, &["Rome"]);
    let owner = FactionId(0);
    let rare = site(&mut world, (8, 14), RareKind::Papyrus);
    let merchant = world.spawn_unit(owner, UnitKind::Merchant, rare.pos);
    let mut control = world.clone();
    world.step(&[(
        owner,
        Command::DeployMerchant {
            merchant,
            site: rare.id,
        },
    )]);
    elapse(&mut world, u32::from(DEPLOY_TICKS) - 1);
    elapse(&mut control, u32::from(DEPLOY_TICKS));
    assert_eq!(
        world.factions[&owner].resources,
        control.factions[&owner].resources
    );
    assert_eq!(
        world.merchant_assignment(merchant),
        Some((RareKind::Papyrus, MerchantDeployment::SettingUp(1)))
    );
    elapse(&mut world, 30 * TICKS_PER_SECOND);
    elapse(&mut control, 30 * TICKS_PER_SECOND);
    let trading = world.factions[&owner].resources;
    let idle = control.factions[&owner].resources;
    assert_eq!(trading.timber - idle.timber, 10);
    assert_eq!(trading.knowledge, idle.knowledge);
    let research = Command::Research(TechTrack::Science);
    world.step(&[(owner, research.clone())]);
    control.step(&[(owner, research)]);
    assert_eq!(trading.timber - world.factions[&owner].resources.timber, 90);
    assert_eq!(idle.timber - control.factions[&owner].resources.timber, 120);
    world.step(&[(
        owner,
        Command::Move {
            units: vec![merchant],
            target: Vec2::from_tile(9, 14),
        },
    )]);
    control.step(&[]);
    assert!(world.connected_rares(owner).next().is_none());
    elapse(&mut world, 30 * TICKS_PER_SECOND);
    elapse(&mut control, 30 * TICKS_PER_SECOND);
    assert_eq!(
        world.factions[&owner].resources.timber - control.factions[&owner].resources.timber,
        40
    );
}
