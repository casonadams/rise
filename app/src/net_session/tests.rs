use std::cell::Cell;
use std::future::ready;
use std::rc::Rc;
use std::time::Duration;

use iroh::address_lookup::memory::MemoryLookup;
use iroh::endpoint::presets;
use rise_core::TechTrack;
use rise_net::transport::NetError;
use rise_net::{SeatInfo, SeatKind};

use super::*;

#[derive(Clone, Default)]
struct MemoryDirectory(Rc<Cell<Option<(RoomCode, EndpointId)>>>);

impl Directory for MemoryDirectory {
    async fn publish(&self, code: RoomCode, host: EndpointId) -> Result<(), NetError> {
        self.0.set(Some((code, host)));
        Ok(())
    }

    async fn resolve(&self, code: RoomCode) -> Result<EndpointId, NetError> {
        self.0
            .get()
            .filter(|(published, _)| *published == code)
            .map(|(_, host)| host)
            .ok_or_else(|| NetError::Lookup("room not found".into()))
    }
}

async fn endpoint(lookup: &MemoryLookup) -> Result<Endpoint, Box<dyn std::error::Error>> {
    Ok(Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")?
        .address_lookup(lookup.clone())
        .transport_config(quic_config())
        .bind()
        .await?)
}

async fn until<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    loop {
        if let Some(value) = poll() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn lobby_seats(update: NetUpdate) -> Option<Vec<SeatInfo>> {
    if let NetUpdate::Lobby(lobby) = update {
        Some(lobby.seats)
    } else {
        None
    }
}

#[tokio::test]
async fn real_loopback_host_guest_session_roundtrip() {
    tokio::time::timeout(Duration::from_secs(20), async {
        let Pair { mut host,mut guest,guest_player,host_endpoint,rules,seats }=connected().await.unwrap();
        let match_update = host.start_host_match(77).unwrap();
        assert!(matches!(
            match_update,
            NetUpdate::MatchStarted { seed: 77, local_faction: FactionId(0), lobby: roster } if roster.seats == seats && roster.rules==rules
        ));
        let started = until(|| guest.poll(None).into_iter().find(|u| matches!(u, NetUpdate::MatchStarted { .. }))).await;
        assert!(matches!(
            started,
            NetUpdate::MatchStarted { seed: 77, local_faction: FactionId(2), lobby: roster } if roster.seats == seats && roster.rules==rules
        ));

        let state = MatchState::online(77,&host.lobby(),FactionId(0));
        assert_eq!(state.difficulty,rules.difficulty);
        assert_eq!(state.world.settings(),rules.settings);
        assert_eq!(state.world.factions[&FactionId(0)].nation,Nation::Persia);
        assert_eq!(state.world.factions[&FactionId(2)].nation,Nation::China);
        commit_research_turn(&mut host,&mut guest,&state).await;
        drop(guest);
        let disconnected = until(|| host.poll(Some(&state)).into_iter().find_map(lobby_seats)).await;
        let mut expected = seats;
        expected[2].kind = SeatKind::Human { player: guest_player, connected: false };
        assert_eq!(disconnected, expected);
        host_endpoint.close().await;
    })
    .await
    .unwrap();
}

fn assert_online_speed(host: &SessionMode, guest: &SessionMode) {
    use crate::game::{Panel, Speed};
    for panel in [
        Panel::Battlefield,
        Panel::Menu,
        Panel::Display,
        Panel::Saves,
        Panel::Guide,
        Panel::Standings,
        Panel::Diplomacy,
        Panel::Wonders,
        Panel::Research,
    ] {
        assert_eq!(panel.running(host, None), Some(Speed::Normal));
        assert_eq!(
            panel.running(guest, Some(Speed::Rapid)),
            Some(Speed::Normal)
        );
    }
}

async fn commit_research_turn(host: &mut SessionMode, guest: &mut SessionMode, state: &MatchState) {
    let host_command = Command::AdvanceAge;
    let guest_command = Command::research(TechTrack::Military);
    assert!(
        host.submit_turn(0, vec![host_command.clone()], None, &state.world)
            .is_empty()
    );
    assert!(
        guest
            .submit_turn(0, vec![guest_command.clone()], None, &state.world)
            .is_empty()
    );
    let committed = until(|| {
        host.poll(Some(state));
        guest.poll(None).into_iter().find_map(|u| {
            if let NetUpdate::TurnCommitted(batch) = u {
                Some(batch)
            } else {
                None
            }
        })
    })
    .await;
    assert_eq!(committed.turn, 0);
    assert_eq!(
        committed.commands,
        vec![(FactionId(0), host_command), (FactionId(2), guest_command),]
    );
}

struct Pair {
    host: SessionMode,
    guest: SessionMode,
    guest_player: PlayerId,
    host_endpoint: Endpoint,
    rules: RoomRules,
    seats: Vec<SeatInfo>,
}

async fn connected() -> Result<Pair, Box<dyn std::error::Error>> {
    let lookup = MemoryLookup::new();
    let directory = MemoryDirectory::default();
    let host_endpoint = endpoint(&lookup).await?;
    let guest_endpoint = endpoint(&lookup).await?;
    let guest_player = player_id(guest_endpoint.id());
    lookup.add_endpoint_info(host_endpoint.addr());
    let mut advertised = None;
    let mut rules = RoomRules::default();
    rules.settings.opening = rise_core::sim::Opening::Classical;
    rules.settings.victory = rise_core::sim::VictoryRule::Prestige;
    rules.difficulty = rise_core::ai::Difficulty::Relaxed;
    let (code, mut host) = bind_host(
        "Host".into(),
        Nation::Persia,
        rules,
        ready(Ok((host_endpoint.clone(), directory.clone()))),
        |_, code, id| {
            advertised = Some((code, id));
            None
        },
    )
    .await?;
    assert_eq!(advertised, Some((code, host_endpoint.id())));
    assert_eq!(directory.resolve(code).await?, host_endpoint.id());
    assert!(host.add_ai().is_some());
    let mut guest = bind_guest(
        code,
        "Guest".into(),
        Nation::China,
        ready(Ok((guest_endpoint, directory))),
    )
    .await?;

    assert_online_speed(&host, &guest);
    let seats = until(|| host.poll(None).into_iter().find_map(lobby_seats)).await;
    assert_eq!(
        seats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Host", "AI Empire 2", "Guest"]
    );
    let welcome = until(|| guest.poll(None).into_iter().find_map(lobby_seats)).await;
    assert_eq!(welcome, seats);

    Ok(Pair {
        host,
        guest,
        guest_player,
        host_endpoint,
        rules,
        seats,
    })
}

#[tokio::test]
async fn leaving_the_room_closes_the_host_and_informs_waiting_players() {
    tokio::time::timeout(Duration::from_secs(6), async {
        let Pair {
            host,
            mut guest,
            host_endpoint,
            ..
        } = connected().await.unwrap();
        drop(host);
        until(|| {
            guest
                .poll(None)
                .into_iter()
                .find(|u| matches!(u, NetUpdate::Closed(_)))
        })
        .await;
        until(|| host_endpoint.is_closed().then_some(())).await;
    })
    .await
    .unwrap();
}

async fn team_session() -> Result<(SessionMode, SessionMode, Lobby), Box<dyn std::error::Error>> {
    let Pair {
        mut host,
        mut guest,
        mut rules,
        ..
    } = connected().await?;
    rules.settings.teams = rise_core::sim::Teams::TwoSides;
    rules.settings.victory = rise_core::sim::VictoryRule::Dominion;
    host.configure(LobbyChange::Rules(rules)).ok_or("rules")?;
    let reassigned = host
        .configure(LobbyChange::SwitchSide(FactionId(2)))
        .ok_or("side")?;
    until(|| {
        guest
            .poll(None)
            .into_iter()
            .find(|u| matches!(u,NetUpdate::Lobby(roster) if *roster==reassigned))
    })
    .await;
    assert_eq!(reassigned.seats[1].nation, Nation::China);
    host.start_host_match(88).ok_or("start")?;
    let lobby = until(|| {
        guest.poll(None).into_iter().find_map(|u| {
            let NetUpdate::MatchStarted {
                seed,
                lobby,
                local_faction,
            } = u
            else {
                return None;
            };
            assert_eq!(local_faction, FactionId(1));
            assert_eq!(seed, 88);
            Some(lobby)
        })
    })
    .await;
    assert_eq!(lobby, host.lobby());
    assert_eq!(lobby.seats.len(), 4);
    Ok((host, guest, lobby))
}

fn collect_turn(session: &mut SessionMode, state: &mut MatchState) -> bool {
    for change in session.poll(Some(state)) {
        match change {
            NetUpdate::TurnCommitted(batch) => state.committed_turns.push_back(batch),
            NetUpdate::Resync(snapshot) => state.resync_world(*snapshot),
            NetUpdate::Notice(_)
            | NetUpdate::Lobby(_)
            | NetUpdate::Closed(_)
            | NetUpdate::MatchStarted { .. } => {}
        }
    }
    !state.committed_turns.is_empty()
}

#[tokio::test]
async fn live_team_peers_recover_a_diverged_snapshot_and_keep_their_orders() {
    tokio::time::timeout(Duration::from_secs(15), async {
        let (mut host, mut guest, lobby) = team_session().await.unwrap();
        let mut home = MatchState::online(88, &lobby, FactionId(0));
        let mut remote = MatchState::online(88, &lobby, FactionId(1));
        for turn in 0..12 {
            assert_eq!(home.take_submission_turn(), Some(turn));
            assert_eq!(remote.take_submission_turn(), Some(turn));
            let mut orders = Vec::new();
            if turn == 5 {
                remote
                    .world
                    .factions
                    .get_mut(&FactionId(1))
                    .unwrap()
                    .resources
                    .food += 900;
                orders.push(Command::Manage(rise_core::ManagementOrder::Aid {
                    recipient: FactionId(3),
                    resource: rise_core::ResourceKind::Timber,
                }));
            }
            assert!(
                host.submit_turn(turn, vec![], Some(home.world.checksum()), &home.world)
                    .is_empty()
            );
            assert!(
                guest
                    .submit_turn(
                        turn,
                        orders.clone(),
                        Some(remote.world.checksum()),
                        &remote.world
                    )
                    .is_empty()
            );
            until(|| {
                let local = collect_turn(&mut host, &mut home);
                let peer = collect_turn(&mut guest, &mut remote);
                (local && peer).then_some(())
            })
            .await;
            let expected: Vec<_> = orders
                .into_iter()
                .map(|order| (FactionId(1), order))
                .collect();
            assert_eq!(home.committed_turns[0].commands, expected);
            assert_eq!(home.committed_turns, remote.committed_turns);
            for _ in 0..rise_net::TICKS_PER_TURN {
                assert!(home.tick_lockstep() && remote.tick_lockstep());
            }
            assert_eq!(home.world.checksum(), remote.world.checksum());
        }
        assert_eq!(home.world.tick.0, 12 * rise_net::TICKS_PER_TURN);
    })
    .await
    .unwrap();
}

async fn visitor(
    host_endpoint: &Endpoint,
    code: RoomCode,
) -> Result<SessionMode, Box<dyn std::error::Error>> {
    let lookup = MemoryLookup::new();
    lookup.add_endpoint_info(host_endpoint.addr());
    let directory = MemoryDirectory::default();
    directory.publish(code, host_endpoint.id()).await?;
    Ok(bind_guest(
        code,
        "East".into(),
        Nation::Greece,
        ready(Ok((endpoint(&lookup).await?, directory))),
    )
    .await?)
}

#[tokio::test]
async fn refused_visitors_receive_no_rosters_or_matches() {
    tokio::time::timeout(Duration::from_secs(10), async {
        let Pair {
            mut host,
            host_endpoint,
            ..
        } = connected().await.unwrap();
        let SessionMode::Host { room, .. } = &host else {
            unreachable!()
        };
        let wrong = ["ABCDEF", "UVWXYZ"]
            .into_iter()
            .map(|name| RoomCode::parse(name).unwrap())
            .find(|&id| id != room.code())
            .unwrap();
        let mut visitor = visitor(&host_endpoint, wrong).await.unwrap();
        let rejection = until(|| {
            host.poll(None);
            visitor.poll(None).into_iter().next()
        })
        .await;
        assert!(matches!(rejection,NetUpdate::Closed(reason) if reason.contains("WrongCode")));
        host.add_ai().unwrap();
        host.start_host_match(93).unwrap();
        let SessionMode::Guest { link, .. } = &visitor else {
            unreachable!()
        };
        link.tx
            .send(ToHost::Hello {
                name: "East".into(),
                nation: Nation::Greece,
                proof: [0; 32],
            })
            .await
            .unwrap();
        let next = until(|| {
            host.poll(None);
            link.rx.try_recv().ok()
        })
        .await;
        assert_eq!(next, ToGuest::Refused(rise_net::Refusal::WrongCode));
    })
    .await
    .unwrap();
}

async fn start_trio()
-> Result<(SessionMode, SessionMode, SessionMode, Lobby), Box<dyn std::error::Error>> {
    let Pair {
        mut host,
        mut guest,
        host_endpoint,
        ..
    } = connected().await?;
    let SessionMode::Host { room, .. } = &host else {
        return Err("missing host".into());
    };
    let mut east = visitor(&host_endpoint, room.code()).await?;
    until(|| {
        host.poll(None)
            .into_iter()
            .find_map(lobby_seats)
            .filter(|s| s.len() == 4)
    })
    .await;
    host.start_host_match(526).ok_or("start")?;
    let lobby = host.lobby();
    for peer in [&mut guest, &mut east] {
        let roster = until(|| {
            peer.poll(None).into_iter().find_map(|u| {
                let NetUpdate::MatchStarted { lobby, .. } = u else {
                    return None;
                };
                Some(lobby)
            })
        })
        .await;
        assert_eq!(roster, lobby);
    }
    Ok((host, guest, east, lobby))
}

#[tokio::test]
async fn three_players_handoff_a_departed_empire_on_one_committed_turn() {
    tokio::time::timeout(Duration::from_secs(15), async {
        let (mut host, mut guest, east, lobby) = start_trio().await.unwrap();
        let mut home = MatchState::online(526, &lobby, FactionId(0));
        let mut remote = MatchState::online(526, &lobby, FactionId(2));
        let mut expected = MatchState::online(526, &lobby, FactionId(0));
        assert!(host.submit_turn(0, vec![], None, &home.world).is_empty());
        assert!(guest.submit_turn(0, vec![], None, &remote.world).is_empty());
        drop(east);
        expected.ai_factions.push(FactionId(3));
        for turn in 0..18 {
            if turn > 0 {
                assert!(
                    host.submit_turn(turn, vec![], Some(home.world.checksum()), &home.world)
                        .is_empty()
                );
                assert!(
                    guest
                        .submit_turn(turn, vec![], Some(remote.world.checksum()), &remote.world)
                        .is_empty()
                );
            }
            until(|| {
                let local = collect_turn(&mut host, &mut home);
                let client = collect_turn(&mut guest, &mut remote);
                (local && client).then_some(())
            })
            .await;
            assert_eq!(home.committed_turns, remote.committed_turns);
            assert_eq!(home.committed_turns[0].ai_takeovers, [FactionId(3)]);
            for _ in 0..rise_net::TICKS_PER_TURN {
                assert!(home.tick_lockstep() && remote.tick_lockstep());
                expected.tick_solo();
            }
            for peer in [&home, &remote] {
                assert_eq!(peer.ai_factions, expected.ai_factions);
                assert_eq!(peer.world.checksum(), expected.world.checksum());
                if turn == 0 {
                    assert!(
                        peer.hud()
                            .bulletins
                            .iter()
                            .any(|item| item.title.contains("East left"))
                    );
                }
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_guest_leaving_the_room_delivers_a_clean_departure_before_endpoint_shutdown()
-> Result<(), Box<dyn std::error::Error>> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let Pair {
            host,
            guest,
            guest_player,
            ..
        } = connected().await.unwrap();
        let SessionMode::Host { transport, .. } = host else {
            return Err("missing host".into());
        };
        drop(guest);
        let event = transport.events.recv().await.unwrap();
        let HostEvent::Disconnected { player, result } = event else {
            return Err("missing leave event".into());
        };
        assert_eq!(player, guest_player);
        assert_eq!(result, Ok(()));
        Ok(())
    })
    .await?
}
