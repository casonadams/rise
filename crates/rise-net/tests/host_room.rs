use rise_core::{Command, FactionId, Nation, Rng};
use rise_net::{
    Delivery, HostRoom, LobbyChange, MAX_PLAYERS, PlayerId, Refusal, RoomCode, RoomRules, SeatKind,
    ToGuest, ToHost, TurnBatch,
};

fn test_room() -> (HostRoom, PlayerId, PlayerId, RoomCode) {
    let mut rng = Rng::from_seed(77);
    let code = RoomCode::generate(&mut rng);
    let host = PlayerId([1; 32]);
    let guest = PlayerId([2; 32]);
    let room = HostRoom::new(
        code,
        host,
        "Rome".into(),
        Nation::Rome,
        RoomRules::default(),
    );
    (room, host, guest, code)
}

#[test]
fn adding_ai_broadcasts_each_new_seat_but_never_overfills_the_room() {
    let (mut room, ..) = test_room();
    for slot in 1..MAX_PLAYERS {
        let name = format!("Rival {slot}");
        let deliveries = room.add_ai(name.clone());
        let seats = room.seats();
        assert!(
            matches!(deliveries.as_slice(), [Delivery::Broadcast(ToGuest::LobbyUpdate(broadcast))] if broadcast.seats == seats)
        );
        assert_eq!(seats.len(), slot + 1);
        assert_eq!(seats[slot].faction, FactionId(slot as u8));
        assert_eq!(seats[slot].name, name);
        assert_eq!(seats[slot].kind, SeatKind::Ai);
    }
    let full = room.seats().to_vec();
    assert!(room.add_ai("Overflow".into()).is_empty());
    assert_eq!(room.seats(), full);
}

#[test]
fn match_start_freezes_roster_and_reconstructs_the_same_world_for_each_peer()
-> Result<(), &'static str> {
    let (mut room, host, guest, code) = test_room();
    room.add_ai("Carthage".into());
    room.handle_message(
        guest,
        ToHost::Hello {
            nation: Nation::Greece,
            name: "Sparta".into(),
            proof: code.join_proof(&host.0, &guest.0),
        },
        None,
    );
    let start = room.start_match(99).unwrap();
    let [Delivery::Broadcast(ToGuest::MatchStart { seed, lobby })] = start.as_slice() else {
        return Err("expected a match start for every guest");
    };
    assert!(room.add_ai("Latecomer".into()).is_empty());
    let host_world = room.lobby().world(99);
    let guest_world = lobby.world(*seed);
    assert_eq!(host_world.checksum(), guest_world.checksum());
    assert_eq!(guest_world.seed, 99);
    assert_eq!(guest_world.factions.len(), 3);
    for (slot, name) in ["Rome", "Carthage", "Sparta"].into_iter().enumerate() {
        assert_eq!(guest_world.factions[&FactionId(slot as u8)].name, name);
    }
    Ok(())
}

#[test]
fn guest_joins_with_valid_proof_and_is_refused_with_bad_proof() {
    let (mut room, host, guest, code) = test_room();
    let bad = room.handle_message(
        guest,
        ToHost::Hello {
            nation: Nation::Greece,
            name: "Egypt".into(),
            proof: [0; 32],
        },
        None,
    );
    assert_eq!(
        bad,
        vec![Delivery::To(guest, ToGuest::Refused(Refusal::WrongCode))]
    );

    let proof = code.join_proof(&host.0, &guest.0);
    let ok = room.handle_message(
        guest,
        ToHost::Hello {
            nation: Nation::Greece,
            name: "Egypt".into(),
            proof,
        },
        None,
    );
    assert!(matches!(
        ok.first(),
        Some(Delivery::To(p, ToGuest::Welcome { faction: FactionId(1), .. })) if *p == guest
    ));
    assert_eq!(room.seats().len(), 2);
}

#[test]
fn match_start_and_lockstep_turn_commit_across_host_and_guest() {
    let (mut room, host, guest, code) = test_room();
    let proof = code.join_proof(&host.0, &guest.0);
    room.handle_message(
        guest,
        ToHost::Hello {
            nation: Nation::Greece,
            name: "Egypt".into(),
            proof,
        },
        None,
    );
    let start = room.start_match(99).expect("lobby should start");
    assert!(matches!(
        start.as_slice(),
        [Delivery::Broadcast(ToGuest::MatchStart { seed: 99, .. })]
    ));

    let waiting = room.submit_host_turn(0, vec![Command::AdvanceAge], Some([5; 32]), None);
    assert!(waiting.is_empty());

    let committed = room.handle_message(
        guest,
        ToHost::TurnInput {
            turn: 0,
            commands: vec![],
            checksum: Some([5; 32]),
        },
        None,
    );
    assert!(matches!(
        committed.as_slice(),
        [Delivery::Broadcast(ToGuest::TurnCommit(TurnBatch {
            turn: 0,
            ..
        }))]
    ));
}

fn joined() -> (HostRoom, PlayerId) {
    let (mut room, host, guest, code) = test_room();
    room.handle_message(
        guest,
        ToHost::Hello {
            name: "West".into(),
            nation: Nation::China,
            proof: code.join_proof(&host.0, &guest.0),
        },
        None,
    );
    (room, guest)
}

#[test]
fn team_lobby_swaps_update_human_identity_and_balance_at_match_start() -> Result<(), &'static str> {
    use rise_core::sim::{Landscape, Opening, Skirmish, Teams, VictoryRule};
    let (mut room, guest) = joined();
    let rules = RoomRules {
        settings: Skirmish {
            landscape: Landscape::default().next(),
            opening: Opening::Industrial,
            teams: Teams::TwoSides,
            victory: VictoryRule::Dominion,
        },
        difficulty: rise_core::ai::Difficulty::Veteran,
    };
    room.configure(LobbyChange::Rules(rules));
    room.configure(LobbyChange::SwitchSide(FactionId(1)));
    assert_eq!(room.faction_of(guest), Some(FactionId(2)));
    assert_eq!(room.seats()[2].nation, Nation::China);
    assert_eq!(room.lobby().players_at_start(), 4);
    let start = room.start_match(84).unwrap();
    let [Delivery::Broadcast(msg)] = start.as_slice() else {
        return Err("expected start");
    };
    let bytes = rise_net::encode(msg).unwrap();
    let ToGuest::MatchStart { seed, lobby } = rise_net::decode(&bytes).unwrap() else {
        return Err("expected whole roster");
    };
    assert!(lobby.ready());
    assert_eq!(&lobby, room.lobby());
    assert_eq!(lobby.seats.len(), 4);
    assert_eq!(lobby.rules, rules);
    let w = lobby.world(seed);
    assert_eq!(w.factions[&FactionId(2)].age, rise_core::Age::Industrial);
    assert_eq!(w.factions[&FactionId(2)].nation, Nation::China);
    assert!(w.allied(FactionId(0), FactionId(2)));
    assert!(
        room.configure(LobbyChange::RemoveAi(FactionId(1)))
            .is_empty()
    );
    let snapshot = ToGuest::Resync(Box::new(w.clone()));
    let encoded = rise_net::encode(&snapshot).unwrap();
    let ToGuest::Resync(recovered) = rise_net::decode(&encoded).unwrap() else {
        return Err("expected world");
    };
    assert_eq!(recovered.checksum(), w.checksum());
    assert_eq!(recovered.settings(), rules.settings);
    Ok(())
}

#[test]
fn mismatched_checksums_recover_and_commit_the_same_turn_without_resubmission() {
    let (mut room, guest) = joined();
    room.start_match(81).unwrap();
    let w = room.lobby().world(81);
    for turn in 0..=1 {
        let checksum = Some(w.checksum());
        let theirs = if turn == 0 { Some([4; 32]) } else { checksum };
        assert!(
            room.submit_host_turn(turn, vec![], checksum, Some(&w))
                .is_empty()
        );
        let out = room.handle_message(
            guest,
            ToHost::TurnInput {
                turn,
                commands: vec![Command::AdvanceAge],
                checksum: theirs,
            },
            Some(&w),
        );
        if turn == 0 {
            assert!(
                matches!(out.first(),Some(Delivery::Broadcast(ToGuest::Resync(snapshot))) if snapshot.checksum()==w.checksum())
            );
        }
        assert_eq!(out.len(), if turn == 0 { 2 } else { 1 });
        assert_eq!(
            out.last(),
            Some(&Delivery::Broadcast(ToGuest::TurnCommit(TurnBatch {
                turn,
                ai_takeovers: Vec::new(),
                commands: vec![(FactionId(1), Command::AdvanceAge)]
            })))
        );
    }
}

#[test]
fn a_player_leaving_mid_turn_cannot_trigger_a_resync_or_double_command() {
    let (mut room, guest) = joined();
    room.start_match(321).unwrap();
    assert!(
        room.handle_message(
            guest,
            ToHost::TurnInput {
                turn: 0,
                commands: vec![Command::AdvanceAge],
                checksum: Some([3; 32])
            },
            None
        )
        .is_empty()
    );
    room.handle_disconnect(guest, None);
    let deliveries = room.submit_host_turn(0, vec![], Some([2; 32]), None);
    assert!(
        matches!(deliveries.as_slice(),[Delivery::Broadcast(ToGuest::TurnCommit(batch))] if batch.turn == 0 && batch.commands.is_empty() && batch.ai_takeovers == [FactionId(1)])
    );
    assert!(room.handle_disconnect(guest, None).is_empty());
}
