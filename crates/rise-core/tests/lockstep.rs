use rise_core::Rng;

#[test]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bounded_draw_uses_the_same_bits_on_native_and_web() {
    assert_eq!(Rng::from_seed(1).below(37), 27);
}

use rise_core::sim::{Opening, Skirmish, VICTORY_HOLD_SECONDS, Victory};
use rise_core::{BuildingKind, Command, FactionId, Nation, TICKS_PER_SECOND, WonderKind, World};

#[test]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn industrial_victory_requires_real_income_and_a_full_countdown() {
    let player = FactionId(0);
    let rules = Skirmish {
        opening: Opening::Industrial,
        ..Skirmish::default()
    };
    let mut world = World::new_game(
        41,
        &[("Player", Nation::Greece), ("Rival", Nation::Rome)],
        rules,
    );
    earn_classical_wonders(&mut world, player);
    fund_city_project(&mut world, player);
    let forecast = world.wonder_project(player).unwrap().forecast;
    assert_eq!(forecast.sponsors, 1);
    for _ in 0..forecast.seconds * TICKS_PER_SECOND {
        assert!(!world.has_world_project(player));
        assert!(world.victory_bids().next().is_none());
        world.step(&[]);
    }
    assert!(world.has_world_project(player));
    let (owner, bid) = world.victory_bids().next().unwrap();
    assert_eq!(owner, player);
    assert_eq!(bid.kind, Victory::Wonders);
    assert_eq!(bid.remaining, VICTORY_HOLD_SECONDS * TICKS_PER_SECOND - 1);
    for _ in 1..bid.remaining {
        world.step(&[]);
    }
    assert_eq!(world.winner, None);
    world.step(&[]);
    assert_eq!(world.winner, Some(player));
    assert_eq!(world.victory_method(), Some(Victory::Wonders));
}

fn fund_city_project(world: &mut World, player: FactionId) {
    let kind = WonderKind::HallOfReason;
    let tile = (5, 3);
    for _ in 0..300 * TICKS_PER_SECOND {
        if world.can_build_wonder(player, kind, tile) {
            break;
        }
        world.step(&[]);
    }
    assert!(
        world.can_build_wonder(player, kind, tile),
        "{:?}",
        world.check_wonder(player, kind, tile)
    );
    world.step(&[(player, Command::BuildWonder { kind, tile })]);
}

fn earn_classical_wonders(world: &mut World, player: FactionId) {
    let wonders = [
        WonderKind::Pyramids,
        WonderKind::Colossus,
        WonderKind::Colosseum,
    ];
    let orders = [(5, 8), (8, 11), (13, 10)];
    let commands = std::array::from_fn::<_, 3, _>(|i| {
        (
            player,
            Command::BuildWonder {
                kind: wonders[i],
                tile: orders[i],
            },
        )
    });
    world.step(&commands);
    assert_eq!(world.victory_bids().count(), 0);
    world.step(&[(
        player,
        Command::Build {
            kind: BuildingKind::Mine,
            tile: (11, 8),
        },
    )]);
    for _ in 0..300 {
        for _ in 0..TICKS_PER_SECOND - 1 {
            world.step(&[]);
        }
        world.step(&commands);
        assert!(world.victory_bids().next().is_none());
        if world.wonder_points(player) >= rise_core::WONDER_VICTORY_POINTS {
            break;
        }
    }
    assert_eq!(
        world.wonder_points(player),
        rise_core::WONDER_VICTORY_POINTS
    );
    assert!(!world.has_world_project(player));
}

#[test]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_established_road_has_identical_traffic_after_resynchronization() {
    use rise_core::ai::{Difficulty, decide_at_difficulty};
    let player = FactionId(0);
    let mut world = World::new_game(
        41,
        &[("Player", Nation::Rome), ("Rival", Nation::Greece)],
        Skirmish {
            opening: Opening::Industrial,
            ..Skirmish::default()
        },
    );
    for _ in 0..260 * TICKS_PER_SECOND {
        let orders = decide_at_difficulty(&world, player, Difficulty::Standard)
            .into_iter()
            .map(|command| (player, command))
            .collect::<Vec<_>>();
        world.step(&orders);
        if world.trade_roads(player).next().is_some() {
            break;
        }
    }
    assert!(world.trade_roads(player).next().is_some());
    let data = postcard::to_allocvec(&world).unwrap();
    let mut peer: World = postcard::from_bytes(&data).unwrap();
    for _ in 0..10 * TICKS_PER_SECOND {
        world.step(&[]);
        peer.step(&[]);
    }
    assert_eq!(world.checksum(), peer.checksum());
    assert_eq!(world, peer);
}
