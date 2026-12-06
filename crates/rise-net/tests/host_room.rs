use rise_core::{Command, FactionId, Rng};
use rise_net::{
    Delivery, HostRoom, MAX_PLAYERS, PlayerId, Refusal, RoomCode, SeatKind, ToGuest, ToHost,
    TurnBatch, build_world_from_seats,
};

fn test_room() -> (HostRoom, PlayerId, PlayerId, RoomCode) {
    let mut rng = Rng::from_seed(77);
    let code = RoomCode::generate(&mut rng);
    let host = PlayerId([1; 32]);
    let guest = PlayerId([2; 32]);
    let room = HostRoom::new(code, host, "Rome".into());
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
            matches!(deliveries.as_slice(), [Delivery::Broadcast(ToGuest::LobbyUpdate { seats: broadcast })] if broadcast == seats)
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
            name: "Sparta".into(),
            proof: code.join_proof(&host.0, &guest.0),
        },
        None,
    );
    let start = room.start_match(99).unwrap();
    let [Delivery::Broadcast(ToGuest::MatchStart { seed, seats })] = start.as_slice() else {
        return Err("expected a match start for every guest");
    };
    assert!(room.add_ai("Latecomer".into()).is_empty());
    let host_world = build_world_from_seats(99, room.seats());
    let guest_world = build_world_from_seats(*seed, seats);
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
