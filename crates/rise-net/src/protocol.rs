use rise_core::{Command, FactionId, Nation, World, ai::Difficulty, sim::Skirmish};
use serde::{Deserialize, Serialize};

pub const MAX_FRAME_LEN: usize = 4 * 1024 * 1024;
pub const TICKS_PER_TURN: u64 = 4;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId(pub [u8; 32]);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum SeatKind {
    Human { player: PlayerId, connected: bool },
    Ai,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SeatInfo {
    pub faction: FactionId,
    pub name: String,
    pub kind: SeatKind,
    pub nation: Nation,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomRules {
    pub settings: Skirmish,
    pub difficulty: Difficulty,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Lobby {
    pub rules: RoomRules,
    pub seats: Vec<SeatInfo>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongCode,
    RoomFull,
    AlreadyStarted,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TurnBatch {
    pub turn: u64,
    pub ai_takeovers: Vec<FactionId>,
    pub commands: Vec<(FactionId, Command)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToHost {
    Hello {
        name: String,
        nation: Nation,
        proof: [u8; 32],
    },
    TurnInput {
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
    },
    Leave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToGuest {
    Welcome { faction: FactionId, lobby: Lobby },
    LobbyUpdate(Lobby),
    MatchStart { seed: u64, lobby: Lobby },
    TurnCommit(TurnBatch),
    Resync(Box<World>),
    Refused(Refusal),
    RoomClosed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    TooLarge { len: usize },
    Codec(String),
}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let bytes = postcard::to_allocvec(value).map_err(|e| FrameError::Codec(e.to_string()))?;
    if bytes.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: bytes.len() });
    }
    Ok(bytes)
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, FrameError> {
    if bytes.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: bytes.len() });
    }
    postcard::from_bytes(bytes).map_err(|e| FrameError::Codec(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::TechTrack;
    use rise_core::{BuildingKind, Order, ShelterOrder, TICKS_PER_SECOND, UnitKind};

    #[test]
    fn economic_commands_keep_their_order_across_the_wire() {
        use rise_core::ProductionOrder;
        use rise_core::sim::{CouncilOrder, Law};
        use rise_core::{EntityId, Exchange, ManagementOrder, ResearchProject, ResourceKind};
        let orders = [
            ManagementOrder::Production {
                building: EntityId(5),
                order: ProductionOrder::Repeat(UnitKind::Citizen),
            },
            ManagementOrder::Production {
                building: EntityId(5),
                order: ProductionOrder::FinishQueue,
            },
            ManagementOrder::Production {
                building: EntityId(5),
                order: ProductionOrder::ClearRally,
            },
            ManagementOrder::Council(CouncilOrder::Propose(Law::RoyalGuard)),
            ManagementOrder::Council(CouncilOrder::Withdraw),
            ManagementOrder::Council(CouncilOrder::Propose(Law::TradeBanks)),
            ManagementOrder::Stop(vec![EntityId(8), EntityId(9)]),
            ManagementOrder::Staff(rise_core::Staffing::Fill(EntityId(5))),
            ManagementOrder::Staff(rise_core::Staffing::Release(EntityId(5))),
            ManagementOrder::Dispatch(rise_core::sim::FlightPlan {
                airfield: EntityId(7),
                service: rise_core::sim::AirService::Airlift,
                tile: (32, 13),
            }),
            ManagementOrder::Aid {
                recipient: FactionId(2),
                resource: ResourceKind::Timber,
            },
            ManagementOrder::CancelTraining(EntityId(5)),
            ManagementOrder::CancelResearch(ResearchProject::Technology(TechTrack::Civic)),
            ManagementOrder::Trade(Exchange::Sell(ResourceKind::Metal)),
            ManagementOrder::Route(rise_core::sim::RouteOrder {
                carrier: EntityId(12),
                origin: EntityId(2),
                destination: EntityId(5),
            }),
            ManagementOrder::Staff(rise_core::Staffing::Assist {
                citizen: EntityId(9),
                tile: (6, 8),
            }),
            ManagementOrder::Staff(rise_core::Staffing::NewSite {
                citizen: EntityId(8),
                kind: BuildingKind::Farm,
                tile: (6, 9),
            }),
        ];
        let turn = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 41,
            commands: orders
                .into_iter()
                .map(|order| (FactionId(0), Command::Manage(order)))
                .collect(),
        };
        let wire = encode(&ToGuest::TurnCommit(turn.clone())).unwrap();
        assert!(matches!(decode(&wire),Ok(ToGuest::TurnCommit(decoded)) if decoded==turn));
    }

    #[test]
    fn a_guest_can_accept_a_pending_treaty_after_resync() {
        use rise_core::{
            ManagementOrder,
            sim::{Accord, EnvoyOrder, Opening, Response},
        };
        let a = FactionId(0);
        let b = FactionId(1);
        let mut host = World::new_game(
            22,
            &[("One", Nation::Japan), ("Two", Nation::Greece)],
            Skirmish {
                opening: Opening::Classical,
                ..Skirmish::default()
            },
        );
        let order = |envoy| Command::Manage(ManagementOrder::Envoy(envoy));
        host.step(&[(
            a,
            order(EnvoyOrder::Offer {
                recipient: b,
                terms: Accord::Scholars,
            }),
        )]);
        let bytes = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&bytes).unwrap() else {
            unreachable!()
        };
        let accepted = order(EnvoyOrder::Reply {
            proposal: guest.envoy(b).unwrap().proposal,
            response: Response::Accept,
        });
        let batch = TurnBatch {
            turn: 1,
            commands: vec![(b, accepted)],
            ai_takeovers: Vec::new(),
        };
        let commit = encode(&ToGuest::TurnCommit(batch.clone())).unwrap();
        let ToGuest::TurnCommit(reply) = decode(&commit).unwrap() else {
            unreachable!()
        };
        host.step(&batch.commands);
        guest.step(&reply.commands);
        assert!(host.at_peace(a, b));
        assert_eq!(host.checksum(), guest.checksum());
    }

    #[test]
    fn a_resync_keeps_per_unit_stops_and_formation_pace() {
        use rise_core::{
            Vec2,
            sim::{Formation, March, MarchMode, Queueing},
        };
        let owner = FactionId(0);
        let mut host = World::new_skirmish(42, &["North", "South"]);
        let squad = host
            .units
            .values()
            .filter(|u| u.owner == owner)
            .map(|u| u.id)
            .collect::<Vec<_>>();
        let batch = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 8,
            commands: [(17, 16), (17, 21), (22, 23)]
                .into_iter()
                .map(|(x, y)| {
                    let order = March {
                        formation: Formation::Wedge,
                        face: Some(Vec2::from_tile(x, y + 3)),
                        queueing: Queueing::Append,
                        ..March::new(Vec2::from_tile(x, y), MarchMode::Move)
                    };
                    (owner, order.command(squad.clone()))
                })
                .collect(),
        };
        let bytes = encode(&ToGuest::TurnCommit(batch.clone())).unwrap();
        let ToGuest::TurnCommit(turn) = decode(&bytes).unwrap() else {
            unreachable!()
        };
        assert_eq!(turn, batch);
        host.step(&turn.commands);
        for _ in 0..TICKS_PER_SECOND {
            host.step(&[]);
        }
        let snapshot = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&snapshot).unwrap() else {
            unreachable!()
        };
        for &id in &squad {
            assert_eq!(guest.queued_stops(id).len(), 2);
        }
        for _ in 0..60 * TICKS_PER_SECOND {
            host.step(&[]);
            guest.step(&[]);
        }
        assert_eq!(host.checksum(), guest.checksum());
        for id in squad {
            assert_eq!(guest.queued_stops(id).len(), 0);
            assert_eq!(guest.units[&id].order, Order::Idle);
        }
    }

    #[test]
    fn maneuvers_survive_a_turn_commit() {
        use rise_core::{EntityId, Maneuver, Vec2};
        let orders = [
            Maneuver::Hold,
            Maneuver::Recover,
            Maneuver::Patrol(Vec2::from_tile(9, 21)),
            Maneuver::Explore,
            Maneuver::Repair(EntityId(4)),
            Maneuver::Escort(EntityId(6)),
        ];
        let batch = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 51,
            commands: orders
                .into_iter()
                .map(|action| {
                    (
                        FactionId(0),
                        Command::assign(vec![EntityId(9), EntityId(12)], action),
                    )
                })
                .collect(),
        };
        let bytes = encode(&ToGuest::TurnCommit(batch.clone())).unwrap();
        assert!(matches!(decode(&bytes),Ok(ToGuest::TurnCommit(decoded)) if decoded==batch));
    }

    #[test]
    fn attack_move_survives_a_committed_turn_frame() {
        let batch = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 42,
            commands: vec![(
                FactionId(1),
                Command::AttackMove {
                    units: vec![rise_core::EntityId(8), rise_core::EntityId(12)],
                    target: rise_core::Vec2::from_tile(20, 24),
                },
            )],
        };
        let wire = encode(&ToGuest::TurnCommit(batch.clone())).unwrap();
        assert!(matches!(
            decode(&wire),
            Ok(ToGuest::TurnCommit(decoded)) if decoded == batch
        ));
    }

    #[test]
    fn classical_production_orders_round_trip_and_build_on_both_peers() {
        let owner = FactionId(0);
        let mut host = World::new_skirmish(7, &["Rome"]);
        let faction = host.factions.get_mut(&owner).unwrap();
        faction.age = rise_core::Age::Classical;
        faction.tech.military = 2;
        faction.resources.timber = 500;
        faction.resources.metal = 500;
        let mut guest = host.clone();

        for kind in [BuildingKind::Stable, BuildingKind::SiegeFactory] {
            let tile = (0..host.map.height)
                .flat_map(|y| (0..host.map.width).map(move |x| (x, y)))
                .find(|&tile| host.can_place_building(owner, kind, tile))
                .unwrap();
            let wire = encode(&ToGuest::TurnCommit(TurnBatch {
                ai_takeovers: Vec::new(),
                turn: host.tick.0,
                commands: vec![(owner, Command::Build { kind, tile })],
            }))
            .unwrap();
            let ToGuest::TurnCommit(batch) = decode(&wire).unwrap() else {
                unreachable!("expected turn commit");
            };
            host.step(&batch.commands);
            guest.step(&batch.commands);
            assert!(
                guest
                    .buildings
                    .values()
                    .any(|b| b.kind == kind && b.tile == tile)
            );
        }
        assert_eq!(host.checksum(), guest.checksum());
    }

    fn allied_airfield(owner: FactionId) -> (World, rise_core::EntityId) {
        use rise_core::sim::{Opening, Teams};
        let settings = Skirmish {
            opening: Opening::Industrial,
            teams: Teams::TwoSides,
            ..Skirmish::default()
        };
        let mut host = World::new_game(
            17,
            &[
                ("Home", Nation::Rome),
                ("West", Nation::China),
                ("Coast", Nation::Greece),
            ],
            settings,
        );
        let kind = BuildingKind::Airfield;
        let tile = (11, 8);
        let builder = host
            .units
            .values()
            .find(|u| host.can_start_construction(owner, u.id, kind, tile))
            .unwrap()
            .id;
        host.apply_command(
            owner,
            &Command::Construct {
                kind,
                tile,
                builder,
            },
        );
        for _ in 0..39 * TICKS_PER_SECOND {
            host.step(&[]);
        }
        let airfield = host.buildings.values().find(|b| b.kind == kind).unwrap().id;
        (host, airfield)
    }

    #[test]
    fn resync_during_a_survey_preserves_shared_intelligence_and_fuel() {
        use rise_core::sim::{AirService, FlightPlan};
        let owner = FactionId(0);
        let (mut host, airfield) = allied_airfield(owner);
        let plan = FlightPlan {
            airfield,
            service: AirService::Survey,
            tile: (28, 18),
        };
        host.factions.get_mut(&owner).unwrap().resources.oil = plan.service.price().oil;
        host.step(&[(
            owner,
            Command::Manage(rise_core::ManagementOrder::Dispatch(plan)),
        )]);
        let bytes = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&bytes).unwrap() else {
            unreachable!()
        };
        let ticks = host.flight(airfield).unwrap().travel_ticks();
        for _ in 0..ticks + 4 {
            host.step(&[]);
            guest.step(&[]);
        }
        assert_eq!(guest.factions[&owner].resources.oil, 0);
        assert_eq!(
            guest.visibility_at(FactionId(2), 28, 18),
            rise_core::Visibility::Visible
        );
        assert_eq!(guest.checksum(), host.checksum());
    }

    #[test]
    fn team_requests_and_replies_survive_resync_without_changing_the_other_side() {
        use rise_core::sim::{RequestKind, TeamOrder};
        let home = FactionId(0);
        let ally = FactionId(2);
        let rival = FactionId(1);
        let (mut host, _) = allied_airfield(home);
        let signal = TeamOrder::Request {
            kind: RequestKind::Scout,
            tile: (25, 18),
        }
        .command();
        let request = ToGuest::TurnCommit(TurnBatch {
            turn: 0,
            ai_takeovers: Vec::new(),
            commands: vec![(home, signal)],
        });
        let ToGuest::TurnCommit(order) = decode(&encode(&request).unwrap()).unwrap() else {
            unreachable!()
        };
        host.step(&order.commands);
        let snapshot = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&snapshot).unwrap() else {
            unreachable!()
        };
        assert!(guest.team_requests(rival).next().is_none());
        let id = guest.team_requests(ally).next().unwrap().id;
        let force = guest.response_force(ally, id);
        assert_eq!(force.len(), 1);
        let reply = ToGuest::TurnCommit(TurnBatch {
            turn: 1,
            ai_takeovers: Vec::new(),
            commands: vec![(ally, TeamOrder::Answer(id).command())],
        });
        let ToGuest::TurnCommit(turn) = decode(&encode(&reply).unwrap()).unwrap() else {
            unreachable!()
        };
        assert_eq!(host.step(&turn.commands), guest.step(&turn.commands));
        assert_eq!(host.team_requests(home).next().unwrap().sent_by(ally), 1);
        assert!(guest.response_force(ally, id).is_empty());
        assert_eq!(host.checksum(), guest.checksum());
    }

    #[test]
    fn a_contested_wonder_survives_a_mid_race_resync() {
        use rise_core::{Age, WonderKind};
        let mut host = World::new_skirmish(222, &["West", "East"]);
        let kind = WonderKind::HallOfReason;
        let mut orders = Vec::new();
        for owner in [FactionId(1), FactionId(0)] {
            let f = host.factions.get_mut(&owner).unwrap();
            f.age = Age::Enlightenment;
            f.resources = kind.spec().cost;
            let tile = (0..host.map.width)
                .flat_map(|x| (0..host.map.height).map(move |y| (x, y)))
                .find(|&tile| host.can_build_wonder(owner, kind, tile))
                .unwrap();
            orders.push((owner, Command::BuildWonder { kind, tile }));
        }
        let batch = TurnBatch {
            turn: 0,
            ai_takeovers: Vec::new(),
            commands: orders,
        };
        let wire = encode(&ToGuest::TurnCommit(batch.clone())).unwrap();
        let ToGuest::TurnCommit(turn) = decode(&wire).unwrap() else {
            unreachable!()
        };
        assert_eq!(turn, batch);
        host.step(&turn.commands);
        for _ in 0..12 * TICKS_PER_SECOND {
            host.step(&[]);
        }
        let snapshot = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&snapshot).unwrap() else {
            unreachable!()
        };
        for (owner, _) in turn.commands {
            let project = guest.wonder_project(owner).unwrap();
            assert!(project.percent > 0 && project.percent < 100);
            assert_eq!(host.wonder_project(owner), Some(project));
        }
        for _ in 0..80 * TICKS_PER_SECOND {
            assert_eq!(host.step(&[]), guest.step(&[]));
        }
        assert_eq!(guest.wonder_owner(kind), Some(FactionId(0)));
        assert_eq!(host.checksum(), guest.checksum());
    }

    #[test]
    fn resync_retains_reserved_city_and_farm_bonus() {
        let owner = FactionId(0);
        let mut host = World::new_skirmish(7, &["West", "East"]);
        let faction = host.factions.get_mut(&owner).unwrap();
        faction.age = rise_core::Age::Classical;
        faction.tech.science = 1;
        let builder = host
            .units
            .values()
            .find(|u| u.owner == owner && u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        let kind = BuildingKind::Granary;
        let tile = (8, 11);
        let order = Command::Construct {
            builder,
            kind,
            tile,
        };
        let wire = encode(&ToGuest::TurnCommit(TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 0,
            commands: vec![(owner, order)],
        }))
        .unwrap();
        let ToGuest::TurnCommit(batch) = decode(&wire).unwrap() else {
            unreachable!()
        };
        host.step(&batch.commands);
        let bytes = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&bytes).unwrap() else {
            unreachable!()
        };
        assert!(!guest.can_place_building(owner, kind, (11, 8)));
        for _ in 0..45 * TICKS_PER_SECOND {
            host.step(&[]);
            guest.step(&[]);
        }
        let built = guest.buildings.values().find(|b| b.kind == kind).unwrap();
        assert!(guest.district_effect(built.id).unwrap().active);
        assert_eq!(guest.checksum(), host.checksum());
    }

    #[test]
    fn resynced_research_keeps_its_remaining_time() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        world.step(&[(owner, Command::research(TechTrack::Science))]);
        for _ in 1..250 {
            world.step(&[]);
        }
        let bytes = encode(&ToGuest::Resync(Box::new(world))).unwrap();
        let ToGuest::Resync(mut restored) = decode(&bytes).unwrap() else {
            unreachable!("expected resync frame");
        };
        for _ in 0..16 {
            restored.step(&[]);
        }
        assert_eq!(restored.factions[&owner].tech.science, 0);
        restored.step(&[]);
        assert_eq!(restored.factions[&owner].tech.science, 1);
    }

    #[test]
    fn resync_on_the_return_trip_opens_the_same_trade_road_on_both_peers() {
        use rise_core::{
            ai::decide_at_difficulty,
            sim::{Landscape, Opening},
            types::TradeLeg,
        };
        let owner = FactionId(0);
        let mut host = World::new_game(
            41,
            &[("West", Nation::Rome), ("East", Nation::Greece)],
            Skirmish::new(Landscape::Riverlands, Opening::Industrial),
        );
        let returning = |world: &World| {
            world.trade_carriers(owner).any(|u| {
                u.kind == UnitKind::Caravan
                    && matches!(u.order,Order::Trade(r) if r.leg==TradeLeg::FirstReturn)
            })
        };
        for _ in 0..260 * TICKS_PER_SECOND {
            let orders = decide_at_difficulty(&host, owner, Difficulty::Standard)
                .into_iter()
                .map(|command| (owner, command))
                .collect::<Vec<_>>();
            host.step(&orders);
            if returning(&host) {
                break;
            }
        }
        assert!(returning(&host));
        assert_eq!(host.trade_roads(owner).count(), 0);
        let bytes = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&bytes).unwrap() else {
            unreachable!("expected resync frame");
        };
        for _ in 0..80 * TICKS_PER_SECOND {
            host.step(&[]);
            guest.step(&[]);
            if host.trade_roads(owner).next().is_some() {
                break;
            }
        }
        let path = |w: &World| {
            w.trade_roads(owner)
                .next()
                .unwrap()
                .segments()
                .collect::<Vec<_>>()
        };
        assert_eq!(path(&host), path(&guest));
        assert_eq!(host.checksum(), guest.checksum());
    }

    #[test]
    fn commerce_income_survives_resync_and_continues_in_lockstep() {
        let owner = FactionId(0);
        let mut host = World::new_skirmish(7, &["Rome"]);
        for _ in 0..25 * TICKS_PER_SECOND {
            host.step(&[]);
        }
        let before = host.commerce_income(owner);
        assert!(before[rise_core::ResourceKind::Food as usize].earned > 0);
        let bytes = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&bytes).unwrap() else {
            unreachable!("expected resync frame");
        };
        assert_eq!(guest.commerce_income(owner), before);
        let commands = [(owner, Command::research(TechTrack::Commerce))];
        host.step(&commands);
        guest.step(&commands);
        for _ in 0..35 * TICKS_PER_SECOND {
            host.step(&[]);
            guest.step(&[]);
        }
        let after = guest.commerce_income(owner);
        assert_eq!(
            after[rise_core::ResourceKind::Food as usize].limit,
            Some(100)
        );
        assert_eq!(after, host.commerce_income(owner));
        assert_eq!(guest.checksum(), host.checksum());
    }

    #[test]
    fn resynced_occupation_preserves_both_deadlines() {
        let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
        let (attacker, defender) = (FactionId(0), FactionId(1));
        let city = world
            .buildings
            .values_mut()
            .find(|b| b.owner == defender && b.kind == BuildingKind::City)
            .unwrap();
        city.hp = 1;
        let (city_id, city_center) = (city.id, city.center());
        let infantry = world
            .units
            .values_mut()
            .find(|u| u.owner == attacker)
            .unwrap();
        infantry.kind = UnitKind::Hoplite;
        infantry.pos = city_center;
        let unit = infantry.id;
        world.recompute_vision();
        world.step(&[(
            attacker,
            Command::Attack {
                units: vec![unit],
                target: city_id,
            },
        )]);
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
        }
        let occupation = world.city_status(city_id).unwrap();
        let siege = world.capital_sieges().next().unwrap();
        let frame = encode(&ToGuest::Resync(Box::new(world))).unwrap();
        let ToGuest::Resync(mut restored) = decode(&frame).unwrap() else {
            unreachable!("expected resync frame");
        };
        assert_eq!(restored.city_status(city_id), Some(occupation));
        assert_eq!(restored.capital_sieges().next(), Some(siege));
        for _ in 0..90 * TICKS_PER_SECOND {
            restored.step(&[]);
        }
        assert_eq!(restored.buildings[&city_id].owner, attacker);
        assert_eq!(restored.winner, None);
        for _ in 0..60 * TICKS_PER_SECOND {
            restored.step(&[]);
        }
        assert_eq!(restored.winner, Some(attacker));
    }

    #[test]
    fn garrison_resync_preserves_the_worker_and_their_assignment() {
        let mut host = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let city = host
            .buildings
            .values()
            .find(|b| b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let worker = host
            .units
            .values()
            .find(|u| matches!(u.order, Order::Work(_)))
            .unwrap();
        let (id, assignment) = (worker.id, worker.order);
        let enter = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 1,
            commands: vec![(
                owner,
                Command::Shelter {
                    city,
                    order: ShelterOrder::Enter(vec![id]),
                },
            )],
        };
        let wire = encode(&ToGuest::TurnCommit(enter)).unwrap();
        let ToGuest::TurnCommit(entered) = decode(&wire).unwrap() else {
            unreachable!("expected turn commit");
        };
        host.step(&entered.commands);
        for _ in 0..10 * TICKS_PER_SECOND {
            host.step(&[]);
        }
        assert!(!host.units.contains_key(&id));
        let frame = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&frame).unwrap() else {
            unreachable!("expected resync frame");
        };
        assert_eq!(guest.city_garrison(city).unwrap().occupied, 1);
        let leave = [(
            owner,
            Command::Shelter {
                city,
                order: ShelterOrder::Release,
            },
        )];
        host.step(&leave);
        guest.step(&leave);
        assert_eq!(guest.units[&id].order, assignment);
        assert_eq!(guest.checksum(), host.checksum());
    }

    fn start_watchtower(owner: FactionId) -> (World, (i32, i32)) {
        let mut host = World::new_skirmish(7, &["Rome"]);
        let worker = host
            .units
            .values()
            .find(|u| u.kind == UnitKind::Citizen)
            .unwrap();
        let (id, pos) = (worker.id, worker.pos);
        let kind = BuildingKind::Watchtower;
        let tile = (0..host.map.height)
            .flat_map(|y| (0..host.map.width).map(move |x| (x, y)))
            .filter(|&tile| host.can_start_construction(owner, id, kind, tile))
            .min_by_key(|&(x, y)| rise_core::Vec2::from_tile(x, y).distance_sq(pos))
            .unwrap();
        host.step(&[(
            owner,
            Command::Construct {
                builder: id,
                kind,
                tile,
            },
        )]);
        (host, tile)
    }

    #[test]
    fn watchtower_construction_continues_after_resync() {
        let owner = FactionId(0);
        let (mut host, tile) = start_watchtower(owner);
        let kind = BuildingKind::Watchtower;
        assert!(
            host.construction_sites(owner)
                .any(|(job, site, _)| job == kind && site == tile)
        );
        let frame = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&frame).unwrap() else {
            unreachable!("expected resync frame");
        };
        for _ in 0..40 * TICKS_PER_SECOND {
            host.step(&[]);
            guest.step(&[]);
        }
        assert!(
            guest
                .buildings
                .values()
                .any(|b| b.owner == owner && b.kind == kind && b.tile == tile)
        );
        assert_eq!(guest.checksum(), host.checksum());
    }

    #[test]
    fn allegiance_resync_completes_at_the_same_tick_on_both_peers() {
        use rise_core::sim::AllegianceStatus;

        let owner = FactionId(0);
        let (mut host, _) = start_watchtower(owner);
        for _ in 0..40 * TICKS_PER_SECOND {
            host.step(&[]);
        }
        let tower = host
            .buildings
            .values()
            .find(|b| b.kind == BuildingKind::Watchtower)
            .unwrap()
            .id;
        let batch = TurnBatch {
            ai_takeovers: Vec::new(),
            turn: 1,
            commands: vec![(
                owner,
                Command::Research(rise_core::ResearchOrder::Allegiance { tower }),
            )],
        };
        let wire = encode(&ToGuest::TurnCommit(batch)).unwrap();
        let ToGuest::TurnCommit(batch) = decode(&wire).unwrap() else {
            unreachable!("expected turn commit");
        };
        host.step(&batch.commands);
        let AllegianceStatus::Researching(remaining) = host.allegiance(owner) else {
            unreachable!("tower research should have started");
        };
        assert_eq!(host.border_attrition_damage(owner), 0);
        let frame = encode(&ToGuest::Resync(Box::new(host.clone()))).unwrap();
        let ToGuest::Resync(mut guest) = decode(&frame).unwrap() else {
            unreachable!("expected resync frame");
        };
        for _ in 1..remaining {
            host.step(&[]);
            guest.step(&[]);
        }
        assert_eq!(guest.border_attrition_damage(owner), 0);
        host.step(&[]);
        guest.step(&[]);
        assert_eq!(guest.allegiance(owner), AllegianceStatus::Complete);
        assert_eq!(guest.border_attrition_damage(owner), 6);
        assert_eq!(guest.checksum(), host.checksum());
    }
}
