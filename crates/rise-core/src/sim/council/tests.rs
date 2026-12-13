use super::*;
use crate::{
    BuildingKind, Command, ManagementOrder, Nation, ResearchProject, ResourceKind, TechTrack,
    UnitKind, Vec2,
    sim::{Landscape, Opening, Skirmish},
};

const OWNER: FactionId = FactionId(0);

fn game(opening: Opening) -> World {
    let mut world = World::new_game(
        63,
        &[("A", Nation::Rome), ("B", Nation::China)],
        Skirmish::new(Landscape::Heartland, opening),
    );
    world.factions.get_mut(&OWNER).unwrap().resources =
        Resources::new(5000, 5000, 5000, 5000, 5000, 5000);
    world
}

fn proposal(law: Law) -> Command {
    Command::Manage(ManagementOrder::Council(CouncilOrder::Propose(law)))
}

fn vote(world: &mut World, law: Law) {
    let ticks = world.council_offer(OWNER, law).unwrap().ticks;
    world.apply_command(OWNER, &proposal(law));
    for _ in 1..ticks {
        world.step(&[]);
    }
    assert_ne!(world.factions[&OWNER].council.active(law.seat()), Some(law));
    let report = world.step(&[]);
    assert!(report.events.contains(&(OWNER, Event::Adopted(law))));
    assert!(world.factions[&OWNER].council.has(law));
}

#[test]
fn the_two_seats_have_independent_age_civic_and_constitution_requirements() {
    let mut world = game(Opening::Ancient);
    for seat in Seat::ALL {
        for law in seat.options() {
            assert_eq!(law.seat(), seat);
            assert_eq!(world.council_offer(OWNER, law), Err(CouncilBlock::Locked));
        }
    }
    world.factions.get_mut(&OWNER).unwrap().age = Age::Industrial;
    assert_eq!(
        world.council_offer(OWNER, Law::ScholarsCourt),
        Err(CouncilBlock::Locked)
    );
    world.factions.get_mut(&OWNER).unwrap().tech.civic = 3;
    assert_eq!(
        world.council_offer(OWNER, Law::PublicWorks),
        Err(CouncilBlock::NoCharter)
    );
    vote(&mut world, Law::FreeCities);
    assert_eq!(
        world.council_offer(OWNER, Law::FreeCities),
        Err(CouncilBlock::Active)
    );
    vote(&mut world, Law::PublicWorks);
    assert!(world.factions[&OWNER].council.has(Law::FreeCities));
}

#[test]
fn unfunded_or_competing_proposals_cannot_spend_and_a_withdrawal_refunds_once() {
    let mut world = game(Opening::Classical);
    let charter = Law::MerchantLeague;
    let cost = world.council_offer(OWNER, charter).unwrap().cost;
    let mut short = cost;
    short.wealth -= 1;
    world.factions.get_mut(&OWNER).unwrap().resources = short;
    world.apply_command(OWNER, &proposal(charter));
    assert!(world.factions[&OWNER].council.pending().is_none());
    assert_eq!(world.factions[&OWNER].resources, short);
    let reserve = cost.scaled_percent(200);
    world.factions.get_mut(&OWNER).unwrap().resources = reserve;
    world.step(&[
        (OWNER, proposal(charter)),
        (OWNER, proposal(Law::RoyalGuard)),
    ]);
    assert_eq!(
        world.factions[&OWNER].council.pending().unwrap().law,
        charter
    );
    assert_eq!(
        world.council_offer(OWNER, Law::RoyalGuard),
        Err(CouncilBlock::InSession)
    );
    assert_eq!(world.factions[&OWNER].resources, cost);
    let withdraw = Command::Manage(ManagementOrder::Council(CouncilOrder::Withdraw));
    for _ in 0..2 {
        world.apply_command(OWNER, &withdraw);
    }
    assert_eq!(world.factions[&OWNER].resources, reserve);
    assert!(world.factions[&OWNER].council.pending().is_none());
}

#[test]
fn an_insecure_capital_suspends_deliberation() {
    let mut world = game(Opening::Industrial);
    world.apply_command(OWNER, &proposal(Law::MerchantLeague));
    let bill = world.factions[&OWNER].council.pending();
    let city = world.capitals[&OWNER];
    world.breach_city(city);
    assert_eq!(
        world.council_offer(OWNER, Law::RoyalGuard),
        Err(CouncilBlock::Capital)
    );
    world.step(&[]);
    assert_eq!(world.factions[&OWNER].council.pending(), bill);
}

#[test]
fn replacing_free_cities_redraws_borders_and_applies_the_new_commerce_cap() {
    let mut world = game(Opening::Classical);
    let limit = world.city_limit(OWNER);
    let price = world.building_cost(OWNER, BuildingKind::City);
    let claims = world.map.owners.clone();
    let first = world.council_offer(OWNER, Law::FreeCities).unwrap();
    vote(&mut world, Law::FreeCities);
    assert_eq!(world.city_limit(OWNER), limit + 1);
    assert_ne!(world.map.owners, claims);
    assert_eq!(
        world.building_cost(OWNER, BuildingKind::City),
        price.scaled_percent(60)
    );
    let second = world.council_offer(OWNER, Law::MerchantLeague).unwrap();
    assert_eq!(second.ticks, first.ticks * 2);
    assert_eq!(second.cost, first.cost.scaled_percent(200));
    vote(&mut world, Law::MerchantLeague);
    assert_eq!(world.city_limit(OWNER), limit);
    assert_eq!(world.map.owners, claims);
    assert_eq!(world.building_cost(OWNER, BuildingKind::City), price);
    let ledger = world.commerce_income(OWNER);
    assert_eq!(ledger[ResourceKind::Food as usize].limit, Some(106));
    assert_eq!(ledger[ResourceKind::Knowledge as usize].limit, None);
    assert_eq!(world.next_commerce_limit(OWNER), Some(159));
}

#[test]
fn the_court_and_schools_change_the_quoted_research_duration_and_price() {
    let mut world = game(Opening::Industrial);
    for project in [
        ResearchProject::Technology(TechTrack::Military),
        ResearchProject::AdvanceTo(Age::Modern),
    ] {
        let base = game(Opening::Industrial)
            .research_offer(OWNER, project)
            .unwrap();
        if !world.factions[&OWNER].council.has(Law::ScholarsCourt) {
            vote(&mut world, Law::ScholarsCourt);
            vote(&mut world, Law::PublicSchools);
        }
        let offer = world.research_offer(OWNER, project).unwrap();
        assert!(offer.ticks < base.ticks);
        assert_eq!(offer.cost, base.cost.scaled_percent(80));
        let order = match project {
            ResearchProject::Technology(track) => Command::research(track),
            ResearchProject::AdvanceTo(_) => Command::AdvanceAge,
            ResearchProject::Allegiance => unreachable!(),
        };
        let mut bank = world.factions[&OWNER].resources;
        assert!(bank.spend(offer.cost));
        world.apply_command(OWNER, &order);
        assert_eq!(world.factions[&OWNER].resources, bank);
        for _ in 1..offer.ticks {
            world.step(&[]);
        }
        assert_eq!(world.research_jobs(OWNER).next(), Some((project, Some(1))));
        let report = world.step(&[]);
        assert!(report.events.contains(&(OWNER, Event::Discovered(project))));
    }
}

#[test]
fn guard_recruits_faster_and_rail_speeds_home_travel_only() {
    let mut world = game(Opening::Industrial);
    let city = world.capitals[&OWNER];
    let quote = world
        .training_offer(OWNER, city, UnitKind::Citizen)
        .unwrap();
    let barracks = world.spawn_building(OWNER, BuildingKind::Barracks, (12, 13));
    let cap = world.population_cap(OWNER);
    let recruit = world
        .training_offer(OWNER, barracks, UnitKind::Hoplite)
        .unwrap();
    vote(&mut world, Law::RoyalGuard);
    let cheaper = world
        .training_offer(OWNER, barracks, UnitKind::Hoplite)
        .unwrap();
    assert_eq!(cheaper.cost, recruit.cost.scaled_percent(90));
    assert_eq!(world.population_cap(OWNER), cap + 10);
    let next = world
        .training_offer(OWNER, city, UnitKind::Citizen)
        .unwrap();
    assert_eq!(next.ticks, quote.ticks * 75 / 100);
    assert_eq!(next.cost, quote.cost);
    let home = world.buildings[&city].center();
    let scout = world.spawn_unit(OWNER, UnitKind::Scout, home);
    let baseline = world.effective_speed(&world.units[&scout]);
    vote(&mut world, Law::RailNetwork);
    assert_eq!(
        world.effective_speed(&world.units[&scout]),
        baseline * 3 / 2
    );
    world.units.get_mut(&scout).unwrap().pos = Vec2::from_tile(30, 30);
    assert_eq!(world.effective_speed(&world.units[&scout]), baseline);
}

#[test]
fn works_and_trade_banks_replace_each_other_without_stacking() {
    let mut world = game(Opening::Industrial);
    vote(&mut world, Law::FreeCities);
    let before = world.site_cost(OWNER, BuildingKind::Farm, (8, 10));
    let merchant = world.factions[&OWNER].merchant_rate(ResourceKind::Food);
    vote(&mut world, Law::PublicWorks);
    assert_eq!(
        world.site_cost(OWNER, BuildingKind::Farm, (8, 10)),
        before.scaled_percent(75)
    );
    vote(&mut world, Law::TradeBanks);
    assert_eq!(world.site_cost(OWNER, BuildingKind::Farm, (8, 10)), before);
    assert_eq!(
        world.factions[&OWNER].merchant_rate(ResourceKind::Food),
        merchant * 3 / 2
    );
}

#[test]
fn intercity_roads_add_to_rail_movement_once_and_do_not_speed_up_vessels() {
    use crate::sim::{ROAD_SPEED_BONUS, RouteOrder};
    let mut world = game(Opening::Industrial);
    vote(&mut world, Law::FreeCities);
    let origin = world.cities(OWNER).next().unwrap().id;
    let home = world.buildings[&origin].center();
    let scout = world.spawn_unit(OWNER, UnitKind::Scout, home);
    let ship = world.spawn_unit(OWNER, UnitKind::TradeShip, home);
    let land_pace = world.effective_speed(&world.units[&scout]);
    let sea_pace = world.effective_speed(&world.units[&ship]);
    vote(&mut world, Law::RailNetwork);
    for tile in [(15, 5), (8, 15)] {
        let destination = world.spawn_building(OWNER, BuildingKind::City, tile);
        let carrier = world.spawn_unit(OWNER, UnitKind::Caravan, home);
        world.apply_command(
            OWNER,
            &RouteOrder {
                carrier,
                origin,
                destination,
            }
            .command(),
        );
    }
    for _ in 0..30 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert_eq!(world.trade_roads(OWNER).count(), 2);
    assert_eq!(
        world.effective_speed(&world.units[&scout]),
        land_pace * (100 + Law::RAIL_BONUS + ROAD_SPEED_BONUS) / 100
    );
    assert_eq!(world.effective_speed(&world.units[&ship]), sea_pace);
}
