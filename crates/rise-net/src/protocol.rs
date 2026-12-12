use rise_core::{Command, FactionId, World};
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
    pub commands: Vec<(FactionId, Command)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToHost {
    Hello {
        name: String,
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
    Welcome {
        faction: FactionId,
        seats: Vec<SeatInfo>,
    },
    LobbyUpdate {
        seats: Vec<SeatInfo>,
    },
    MatchStart {
        seed: u64,
        seats: Vec<SeatInfo>,
    },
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
    fn attack_move_survives_a_committed_turn_frame() {
        let batch = TurnBatch {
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
