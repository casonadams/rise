use super::*;
use crate::{FactionId, sim::Opening};
const HOME: House = House::Player;
const EAST: House = House::Rival(Rival::East);

fn reign() -> Reign {
    Reign::new(500, Nation::Rome, Difficulty::Standard)
}

#[test]
fn every_route_is_bidirectional_and_all_provinces_can_be_reached_from_home() {
    let mut sites = std::collections::BTreeSet::from([Province::Highcourt]);
    for _ in Province::ALL {
        let more = sites.iter().flat_map(|p| p.neighbors()).collect::<Vec<_>>();
        sites.extend(more);
    }
    assert_eq!(sites.len(), Province::ALL.len());
    let mut undirected = std::collections::BTreeSet::new();
    for &(a, b) in ROUTES {
        assert_ne!(a, b);
        assert!(undirected.insert((a.min(b), a.max(b))));
        assert!(a.neighbors().any(|p| p == b));
        assert!(b.neighbors().any(|p| p == a));
    }
    for p in Province::ALL {
        assert_eq!(p.home().is_some(), reign().ruler(p).is_some());
        assert!(!p.spec().name.is_empty());
    }
}

#[test]
fn charters_need_neutral_reachable_ground_and_reserve_the_new_port_this_season() {
    let mut s = reign();
    let start = s.clone();
    for (p, block) in [
        (Province::Meridian, Block::RequiresBattle),
        (Province::Solara, Block::NotIndependent),
        (Province::Lyre, Block::OutOfReach),
    ] {
        assert_eq!(s.dispatch(Dispatch::Charter(p)), Err(block));
        assert_eq!(s, start);
    }
    let order = Dispatch::Charter(Province::Haven);
    s.dispatch(order).unwrap();
    assert_eq!(s.ruler(Province::Haven), Some(HOME));
    assert_eq!(s.season(), 2);
    assert_eq!(s.renown(HOME), 2);
    assert_eq!(
        s.treasury().0,
        start.treasury().0 - order.cost().0 + PORT_REVENUE.0 + HOME_REVENUE.0
    );
    assert_eq!(s.dispatch(order), Err(Block::NotIndependent));
    let next = Dispatch::Charter(Province::Dawnwood);
    assert_eq!(s.dispatch(next), Err(Block::NotEnoughCoins(next.cost())));
    assert_eq!(s.season(), 2);
}

fn win(s: &Reign, p: Province) -> Reign {
    let expedition = s.launch(p, Funding::Standard).unwrap();
    let mut w = expedition.world("Ruler");
    w.winner = Some(FactionId(0));
    expedition.finish(&w).unwrap()
}

#[test]
fn opening_and_victory_rules_follow_the_destination_and_year() {
    let mut s = reign();
    assert_eq!(s.operation(Province::Highcourt), Err(Block::HomePort));
    assert_eq!(s.operation(Province::Redcliff), Err(Block::OutOfReach));
    assert_eq!(s.operation(Province::Haven), Ok(Operation::Settle));
    for (season, opening) in [
        (1, Opening::Ancient),
        (4, Opening::Ancient),
        (5, Opening::Classical),
        (8, Opening::Classical),
        (9, Opening::Industrial),
        (SEASONS, Opening::Industrial),
    ] {
        s.season = season;
        for p in [Province::TwinFalls, Province::Dawnwood, Province::Haven] {
            let battle = s.battle(p, Funding::Standard).unwrap();
            assert_ne!(battle.enemy, s.nation(HOME));
            assert_eq!(battle.settings.opening, opening);
            assert_eq!(battle.settings.victory, p.spec().victory);
            assert_eq!(battle.settings.landscape, p.spec().terrain);
        }
    }
}

#[test]
fn provisions_and_holdings_apply_once_and_only_the_right_battle_can_resolve() {
    let s = win(&reign(), Province::Dawnwood);
    let p = Province::Haven;
    let funded = s.launch(p, Funding::Provisions).unwrap();
    let basic = s.launch(p, Funding::Standard).unwrap();
    let player = FactionId(0);
    let mut w = funded.world("Player");
    let mut expected = Resources::starting();
    expected.refund(s.stores(HOME));
    expected.refund(Funding::Provisions.bonus());
    assert_eq!(w.factions[&player].resources, expected);
    assert_eq!(w.seed, basic.world("Player").seed);
    assert_eq!(funded.finish(&w), Err(Block::InProgress));
    let other = s
        .launch(Province::TwinFalls, Funding::Standard)
        .unwrap()
        .world("Player");
    assert_eq!(funded.finish(&other), Err(Block::WrongBattle));
    w.winner = Some(player);
    let result = funded.finish(&w).unwrap();
    assert_eq!(result.ruler(p), Some(HOME));
    assert_eq!(
        result.treasury().0,
        s.treasury().0 + result.revenue().0 - Funding::Provisions.cost().0
    );
    assert!(result.events().contains(&Report::Victory(p)));
    w.winner = Some(FactionId(1));
    assert_eq!(funded.finish(&w).unwrap(), funded.withdraw());
    assert_ne!(funded.withdraw().ruler(p), Some(HOME));
    assert_eq!(funded.origin(), &s);
}

fn frontier() -> (Reign, Advance) {
    let s = win(
        &Reign::new(156, Nation::Greece, Difficulty::Veteran),
        Province::Dawnwood,
    );
    let step = s.threat(Province::Dawnwood).expect("Exposed frontier");
    (s, step)
}

#[test]
fn garrison_rebuffs_one_announced_occupation_without_spending_a_season() {
    let (mut s, step) = frontier();
    let p = step.to;
    let action = Decree::Fortify(p);
    let mut loss = s.clone();
    loss.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(loss.ruler(p), Some(House::Rival(step.rival)));
    assert_eq!(loss.may_decree(action), Err(Block::NotHeld));
    assert_eq!(
        s.may_decree(Decree::Fortify(Province::Highcourt)),
        Err(Block::HomePort)
    );
    let bank = s.treasury();
    s.decree(action).unwrap();
    assert_eq!(s.treasury().0 + action.cost().0, bank.0);
    assert_eq!(s.season(), 2);
    assert!(s.fortified(p));
    assert_eq!(s.threat(p), Some(step));
    assert_eq!(s.decree(action), Err(Block::AlreadyFortified));
    s.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(s.ruler(p), Some(HOME));
    assert!(s.events().contains(&Report::Repelled(step.rival, p)));
    assert!(!s.fortified(p));
}

#[test]
fn the_province_can_be_defended_or_both_sides_can_agree_to_a_truce() {
    let (mut s, step) = frontier();
    assert_eq!(s.operation(step.to), Ok(Operation::Defend(step.rival)));
    let saved = win(&s, step.to);
    assert_eq!(saved.ruler(step.to), Some(HOME));
    assert!(
        saved
            .events()
            .contains(&Report::Blocked(step.rival, step.to))
    );
    let order = Decree::Truce(step.rival);
    s.decree(order).unwrap();
    assert_eq!(s.decree(order), Err(Block::Truce));
    for left in (1..=TRUCE_SEASONS).rev() {
        assert_eq!(s.truce(step.rival), left);
        assert!(
            s.plans()
                .all(|a| a.rival != step.rival || s.ruler(a.to) != Some(HOME))
        );
        assert_eq!(s.operation(step.from), Err(Block::Truce));
        s.dispatch(Dispatch::Trade).unwrap();
    }
    assert_eq!(s.truce(step.rival), 0);
}

#[test]
fn two_consecutive_claims_win_and_a_lost_claim_resets_the_clock() {
    let mut s = reign();
    for target in [
        Province::Haven,
        Province::Dawnwood,
        Province::TwinFalls,
        Province::Meridian,
    ] {
        s.provinces[target as usize].ruler = Some(HOME);
    }
    s.treasury = Coins(20);
    for rival in Rival::ALL {
        s.decree(Decree::Truce(rival)).unwrap();
    }
    s.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(s.claim(), Some(HOME));
    assert_eq!(s.outcome(), None);
    assert_eq!(
        s.season_score(HOME),
        REQUIRED_PROVINCES as u16 + CROWN_BONUS
    );
    let mut broken = s.clone();
    broken.provinces[Province::Meridian as usize].ruler = Some(EAST);
    broken.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(broken.claim(), None);
    s.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(s.outcome(), Some(Outcome::Crowned(HOME)));
    let end = s.clone();
    assert_eq!(s.dispatch(Dispatch::Trade), Err(Block::GameOver));
    assert_eq!(s.operation(Province::Redcliff), Err(Block::GameOver));
    assert_eq!(s.plans().count(), 0);
    assert_eq!(s, end);
}

#[test]
fn final_renown_breaks_a_deadlock_but_a_tie_is_shared() {
    let mut end = reign();
    end.season = SEASONS;
    let mut tied = end.clone();
    tied.renown[0] = 1;
    tied.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(tied.outcome(), Some(Outcome::Draw));
    end.renown[EAST.index()] = 10;
    end.dispatch(Dispatch::Trade).unwrap();
    assert_eq!(end.outcome(), Some(Outcome::Renown(EAST)));
}
