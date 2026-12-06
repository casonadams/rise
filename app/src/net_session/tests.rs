use std::cell::Cell;
use std::future::ready;
use std::rc::Rc;
use std::time::Duration;

use iroh::address_lookup::memory::MemoryLookup;
use iroh::endpoint::presets;
use rise_core::TechTrack;
use rise_net::SeatKind;
use rise_net::transport::NetError;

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
    if let NetUpdate::LobbySeats(seats) = update {
        Some(seats)
    } else {
        None
    }
}

#[tokio::test]
async fn real_loopback_host_guest_session_roundtrip() {
    tokio::time::timeout(Duration::from_secs(20), async {
        let lookup = MemoryLookup::new();
        let directory = MemoryDirectory::default();
        let host_endpoint = endpoint(&lookup).await.unwrap();
        let guest_endpoint = endpoint(&lookup).await.unwrap();
        lookup.add_endpoint_info(host_endpoint.addr());
        let mut advertised = None;
        let (code, mut host) = bind_host(
            "Host".into(), ready(Ok((host_endpoint.clone(), directory.clone()))),
            |_, code, id| advertised = Some((code, id)),
        ).await.unwrap();
        assert_eq!(advertised, Some((code, host_endpoint.id())));
        assert_eq!(directory.resolve(code).await.unwrap(), host_endpoint.id());
        host.add_ai().unwrap();
        let mut guest = bind_guest(code, "Guest".into(), ready(Ok((guest_endpoint.clone(), directory)))).await.unwrap();

        let seats = until(|| host.poll(None).into_iter().find_map(lobby_seats)).await;
        assert_eq!(seats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Host", "AI Empire 2", "Guest"]);
        let welcome = until(|| guest.poll(None).into_iter().find_map(lobby_seats)).await;
        assert_eq!(welcome, seats);

        let match_update = host.start_host_match(77).unwrap();
        assert!(matches!(
            match_update,
            NetUpdate::MatchStarted { seed: 77, local_faction: FactionId(0), seats: roster } if roster == seats
        ));
        let started = until(|| guest.poll(None).into_iter().find(|u| matches!(u, NetUpdate::MatchStarted { .. }))).await;
        assert!(matches!(
            started,
            NetUpdate::MatchStarted { seed: 77, local_faction: FactionId(2), seats: roster } if roster == seats
        ));

        let state = MatchState::from_seats(77, &host.seats(), FactionId(0));
        let host_command = Command::AdvanceAge;
        let guest_command = Command::Research(TechTrack::Military);
        assert!(host.submit_turn(0, vec![host_command.clone()], None, &state.world).is_empty());
        guest.submit_turn(0, vec![guest_command.clone()], None, &state.world);
        let committed = until(|| {
            host.poll(Some(&state));
            guest.poll(None).into_iter().find_map(|u| {
                if let NetUpdate::TurnCommitted(batch) = u { Some(batch) } else { None }
            })
        }).await;
        assert_eq!(committed.turn, 0);
        assert_eq!(
            committed.commands,
            vec![(FactionId(0), host_command), (FactionId(2), guest_command),]
        );

        let guest_player = player_id(guest_endpoint.id());
        guest_endpoint.close().await;
        let disconnected = until(|| host.poll(Some(&state)).into_iter().find_map(lobby_seats)).await;
        let mut expected = seats;
        expected[2].kind = SeatKind::Human { player: guest_player, connected: false };
        assert_eq!(disconnected, expected);
        host_endpoint.close().await;
    })
    .await
    .unwrap();
}
