use super::*;
use crate::{
    BuildingKind, Command, Maneuver, Nation, TICKS_PER_SECOND, Terrain,
    sim::{INCOME_SECONDS, Landscape, Opening, PlacementBlock, Skirmish},
};

const A: FactionId = FactionId(0);
const B: FactionId = FactionId(1);

fn game() -> World {
    World::new_skirmish(421, &["A", "B"])
}

fn sites(w: &World) -> Vec<Landmark> {
    let mut seen = w.clone();
    seen.vision.get_mut(&A).unwrap().reveal_circle(
        &w.map,
        w.map.width / 2,
        w.map.height / 2,
        w.map.width,
    );
    seen.known_landmarks(A)
        .map(|(landmark, _)| landmark)
        .collect()
}

#[test]
fn each_start_has_the_same_kind_of_cache_and_the_center_adds_variety() {
    for landscape in [
        Landscape::Heartland,
        Landscape::Highlands,
        Landscape::Woodlands,
        Landscape::Riverlands,
        Landscape::Archipelago,
    ] {
        for players in 2..=8 {
            for seed in 3..12 {
                let w = World::new_game(
                    seed,
                    &vec![("Test", Nation::Greece); players],
                    Skirmish::new(landscape, Opening::Ancient),
                );
                check_sites(
                    &w,
                    players,
                    &format!("{landscape:?} {players} players, seed {seed}"),
                );
            }
        }
    }
}

fn check_sites(w: &World, players: usize, info: &str) {
    let places = sites(w);
    assert!(places.len() >= players + 3, "{info}");
    for kind in LandmarkKind::ALL {
        assert!(places.iter().any(|s| s.kind == kind), "{info}");
    }
    let homes = w
        .buildings
        .values()
        .filter(|b| b.kind == BuildingKind::City);
    for town in homes {
        let pos = town.center();
        let site = places
            .iter()
            .min_by_key(|p| p.pos.distance_sq(pos))
            .unwrap();
        assert_eq!(site.kind, places[0].kind, "{info}, {pos:?}");
        assert!(site.pos.within(pos, 16 * FIXED_SCALE), "{info}, {pos:?}");
        assert!(w.map.same_landmass(town.tile, site.pos.to_tile()), "{info}");
    }
    for site in &places {
        let (x, y) = site.pos.to_tile();
        assert_eq!(w.map.terrain_at(x, y), Terrain::Grass);
        assert!(!w.nodes.values().any(|d| d.pos == site.pos));
        assert!(!w.rare_sites.values().any(|d| d.pos == site.pos));
    }
}

fn state(w: &World, site: Landmark, viewer: FactionId) -> Option<LandmarkStatus> {
    w.known_landmarks(viewer)
        .find_map(|(p, s)| (site.id == p.id).then_some(s))
}

fn work_until_final_tick(w: &mut World, site: Landmark, owner: FactionId) {
    for elapsed in 1..Landmark::SURVEY_TICKS {
        assert!(w.step(&[]).events.is_empty());
        assert_eq!(
            w.survey_remaining(owner, site.id),
            Some(Landmark::SURVEY_TICKS - elapsed)
        );
    }
}

#[test]
fn leaving_cancels_partial_work_and_a_one_tick_lead_wins_the_whole_cache() {
    let mut w = game();
    let site = sites(&w)[2];
    let first = w.spawn_unit(B, UnitKind::Scout, site.pos);
    work_until_final_tick(&mut w, site, B);
    w.units.remove(&first);
    w.spawn_unit(A, UnitKind::Scout, site.pos);
    assert!(w.step(&[]).events.is_empty());
    assert_eq!(w.survey_remaining(B, site.id), None);
    w.spawn_unit(B, UnitKind::Scout, site.pos);
    for _ in 2..Landmark::SURVEY_TICKS {
        assert!(w.step(&[]).events.is_empty());
    }
    assert_eq!(
        w.step(&[]).events,
        [(
            A,
            Event::Surveyed {
                site,
                reward: Landmark::CACHE
            }
        )]
    );
    assert_eq!(w.survey_remaining(B, site.id), None);
}

#[test]
fn first_scout_claims_one_cache_and_a_hidden_rival_only_knows_the_last_sighting() {
    let mut w = game();
    let site = sites(&w)[2];
    let kind = site.kind.resource();
    assert_eq!(state(&w, site, A), None);
    let visitor = w.spawn_unit(A, UnitKind::Citizen, site.pos);
    w.recompute_vision();
    assert_eq!(state(&w, site, A), Some(LandmarkStatus::Lost));
    assert!(w.step(&[]).events.is_empty());
    w.units.remove(&visitor);
    w.recompute_vision();
    let scout = w.spawn_unit(B, UnitKind::Scout, site.pos);
    w.recompute_vision();
    work_until_final_tick(&mut w, site, B);
    let before = w.factions[&B].resources.amount(kind);
    let news = w.step(&[]).events;
    assert_eq!(
        news,
        [(
            B,
            Event::Surveyed {
                site,
                reward: Landmark::CACHE
            }
        )]
    );
    assert_eq!(state(&w, site, A), Some(LandmarkStatus::Lost));
    assert_eq!(state(&w, site, B), Some(LandmarkStatus::Surveyed));
    assert!(w.step(&[]).events.is_empty());
    assert_eq!(
        w.factions[&B].resources.amount(kind),
        before + Landmark::CACHE
    );
    w.units.remove(&scout);
    w.spawn_unit(A, UnitKind::Scout, site.pos);
    w.recompute_vision();
    assert_eq!(state(&w, site, A), Some(LandmarkStatus::Surveyed));
    assert!(w.step(&[]).events.is_empty());
}

#[test]
fn the_split_uses_nations_and_the_inclusive_radius_even_with_multiple_scouts() {
    let mut w = game();
    let site = sites(&w)[3];
    let edge = Vec2::new(site.pos.x + Landmark::REACH, site.pos.y);
    let outside = Vec2::new(edge.x + 1, edge.y);
    let first = w.spawn_unit(B, UnitKind::Scout, outside);
    assert!(w.step(&[]).events.is_empty());
    w.units.get_mut(&first).unwrap().pos = edge;
    w.spawn_unit(B, UnitKind::Scout, site.pos);
    w.spawn_unit(A, UnitKind::Scout, site.pos);
    work_until_final_tick(&mut w, site, A);
    assert_eq!(
        w.step(&[]).events,
        [A, B].map(|owner| (
            owner,
            Event::Surveyed {
                site,
                reward: Landmark::CACHE / 2
            }
        ))
    );
}

#[test]
fn territorial_yield_moves_with_borders_and_is_exposed_as_regular_income() {
    let mut w = game();
    let site = sites(&w)
        .into_iter()
        .find(|s| s.kind == LandmarkKind::Court)
        .unwrap();
    let (x, y) = site.pos.to_tile();
    let first = w.spawn_building(A, BuildingKind::Fort, (x - 2, y));
    w.recompute_borders();
    w.recompute_vision();
    let income = |world: &World, owner| {
        world
            .income_sources(owner, site.kind.resource())
            .find(|s| s.id == site.id)
            .map(|s| s.rate)
    };
    assert_eq!(income(&w, A), None);
    assert_eq!(
        w.check_site(A, BuildingKind::Farm, (x, y)),
        Err(PlacementBlock::Crowded)
    );
    w.buildings.remove(&first);
    w.recompute_borders();
    w.spawn_unit(B, UnitKind::Scout, site.pos);
    work_until_final_tick(&mut w, site, B);
    w.step(&[]);
    assert_eq!(income(&w, B), None);
    let first = w.spawn_building(A, BuildingKind::Fort, (x - 2, y));
    w.recompute_borders();
    assert_eq!(income(&w, A), Some(SupplyRate::Regular(Landmark::RATE)));
    assert_eq!(income(&w, B), None);
    let mut baseline = w.clone();
    baseline.buildings.remove(&first);
    baseline.recompute_borders();
    for _ in 0..INCOME_SECONDS * u64::from(TICKS_PER_SECOND) {
        w.step(&[]);
        baseline.step(&[]);
    }
    assert_eq!(
        w.factions[&A].resources.knowledge - baseline.factions[&A].resources.knowledge,
        Landmark::RATE
    );
    w.spawn_building(B, BuildingKind::Fort, (x + 2, y));
    w.recompute_borders();
    assert_eq!(income(&w, A), None);
    assert_eq!(income(&w, B), None);
    w.buildings.remove(&first);
    w.recompute_borders();
    assert_eq!(income(&w, B), Some(SupplyRate::Regular(Landmark::RATE)));
    assert_eq!(income(&w, A), None);
}

#[test]
fn automatic_exploration_claims_visible_caches_and_continues_past_them() {
    let mut w = game();
    let site = sites(&w)[0];
    let scout = w
        .units
        .values()
        .find(|u| u.owner == A && u.kind == UnitKind::Scout)
        .unwrap()
        .id;
    let start = Vec2::new(site.pos.x - 4 * FIXED_SCALE, site.pos.y);
    w.units.get_mut(&scout).unwrap().pos = start;
    w.recompute_vision();
    assert_eq!(state(&w, site, A), Some(LandmarkStatus::Lost));
    w.apply_command(A, &Command::assign(vec![scout], Maneuver::Explore));
    for _ in 0..Landmark::SURVEY_TICKS + TICKS_PER_SECOND * 5 {
        w.step(&[]);
    }
    assert_eq!(state(&w, site, A), Some(LandmarkStatus::Surveyed));
    assert!(!site.pos.within(w.units[&scout].pos, Landmark::REACH));
}
