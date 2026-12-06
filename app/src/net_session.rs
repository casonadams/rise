use iroh::{Endpoint, EndpointId};
use rise_core::{Command, FactionId, Rng};
use rise_net::transport::{
    ALPN, Directory, GuestLink, HostEvent, HostTransport, PkarrDirectory, claim_code, join_room,
    keep_published, player_id, quic_config,
};
use rise_net::{Delivery, HostRoom, RoomCode, SeatInfo, ToGuest, ToHost, TurnBatch};

use crate::match_state::MatchState;

pub(crate) enum SessionMode {
    Solo,
    Host {
        room: HostRoom,
        transport: HostTransport,
    },
    Guest {
        _endpoint: Endpoint,
        link: GuestLink,
        faction: Option<FactionId>,
    },
}

pub(crate) enum NetUpdate {
    LobbySeats(Vec<SeatInfo>),
    MatchStarted {
        seed: u64,
        seats: Vec<SeatInfo>,
        local_faction: FactionId,
    },
    TurnCommitted(TurnBatch),
    Resync(Box<rise_core::World>),
    Notice(String),
    Closed(String),
}

pub(crate) async fn public_lobby() -> Result<(Endpoint, PkarrDirectory), String> {
    let secret = crate::identity::secret_key().map_err(|e| e.to_string())?;
    let endpoint = Endpoint::builder(iroh::endpoint::presets::N0)
        .secret_key(secret)
        .transport_config(quic_config())
        .bind()
        .await
        .map_err(|e| format!("iroh bind failed: {e}"))?;
    let directory = PkarrDirectory::new(&endpoint).map_err(|e| e.to_string())?;
    Ok((endpoint, directory))
}

pub(crate) fn refresh_public_room(directory: PkarrDirectory, code: RoomCode, host_ep: EndpointId) {
    n0_future::task::spawn(async move {
        keep_published(&directory, code, host_ep, |_| {}).await;
    });
}

pub(crate) async fn bind_host<D: Directory>(
    host_name: String,
    network: impl Future<Output = Result<(Endpoint, D), String>>,
    refresh: impl FnOnce(D, RoomCode, EndpointId),
) -> Result<(RoomCode, SessionMode), String> {
    let (endpoint, directory) = network.await?;
    endpoint.set_alpns(vec![ALPN.to_vec()]);
    let host_ep = endpoint.id();
    let mut rng = Rng::from_seed(crate::identity::random_u64().unwrap_or(1));
    let code = claim_code(&directory, &mut rng, host_ep)
        .await
        .map_err(|e| e.to_string())?;
    let room = HostRoom::new(code, player_id(host_ep), host_name);
    let transport = HostTransport::spawn(endpoint);
    refresh(directory, code, host_ep);
    Ok((code, SessionMode::Host { room, transport }))
}

pub(crate) async fn bind_guest<D: Directory>(
    code: RoomCode,
    name: String,
    network: impl Future<Output = Result<(Endpoint, D), String>>,
) -> Result<SessionMode, String> {
    let (endpoint, directory) = network.await?;
    let link = join_room(&endpoint, &directory, code, name)
        .await
        .map_err(|e| e.to_string())?;
    Ok(SessionMode::Guest {
        _endpoint: endpoint,
        link,
        faction: None,
    })
}

impl SessionMode {
    pub(crate) fn is_host(&self) -> bool {
        matches!(self, Self::Host { .. })
    }

    pub(crate) fn seats(&self) -> Vec<SeatInfo> {
        match self {
            Self::Host { room, .. } => room.seats().to_vec(),
            Self::Solo | Self::Guest { .. } => Vec::new(),
        }
    }

    pub(crate) fn add_ai(&mut self) -> Option<Vec<SeatInfo>> {
        let Self::Host { room, transport } = self else {
            return None;
        };
        let label = format!("AI Empire {}", room.seats().len() + 1);
        let deliveries = room.add_ai(label);
        deliver_all(transport, &deliveries);
        Some(room.seats().to_vec())
    }

    pub(crate) fn start_host_match(&mut self, seed: u64) -> Option<NetUpdate> {
        let Self::Host { room, transport } = self else {
            return None;
        };
        let deliveries = room.start_match(seed)?;
        deliver_all(transport, &deliveries);
        Some(NetUpdate::MatchStarted {
            seed,
            seats: room.seats().to_vec(),
            local_faction: FactionId(0),
        })
    }

    pub(crate) fn submit_turn(
        &mut self,
        turn: u64,
        commands: Vec<Command>,
        checksum: Option<[u8; 32]>,
        world: &rise_core::World,
    ) -> Vec<NetUpdate> {
        match self {
            Self::Solo => Vec::new(),
            Self::Host { room, transport } => {
                let deliveries = room.submit_host_turn(turn, commands, checksum, Some(world));
                deliver_all(transport, &deliveries);
                extract_host_updates(deliveries)
            }
            Self::Guest { link, .. } => {
                let _ = link.tx.try_send(ToHost::TurnInput {
                    turn,
                    commands,
                    checksum,
                });
                Vec::new()
            }
        }
    }

    pub(crate) fn poll(&mut self, match_state: Option<&MatchState>) -> Vec<NetUpdate> {
        match self {
            Self::Solo => Vec::new(),
            Self::Host { room, transport } => poll_host(room, transport, match_state),
            Self::Guest { link, faction, .. } => poll_guest(link, faction),
        }
    }
}

fn poll_host(
    room: &mut HostRoom,
    transport: &HostTransport,
    match_state: Option<&MatchState>,
) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    let world = match_state.map(|m| &m.world);
    while let Ok(ev) = transport.events.try_recv() {
        let deliveries = match ev {
            HostEvent::Message { from, msg } => room.handle_message(from, msg, world),
            HostEvent::Disconnected { player } => room.handle_disconnect(player),
        };
        deliver_all(transport, &deliveries);
        updates.extend(extract_host_updates(deliveries));
    }
    updates
}

fn poll_guest(link: &GuestLink, faction: &mut Option<FactionId>) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    while let Ok(msg) = link.rx.try_recv() {
        match msg {
            ToGuest::Welcome {
                faction: assigned,
                seats,
            } => {
                *faction = Some(assigned);
                updates.push(NetUpdate::LobbySeats(seats));
            }
            ToGuest::LobbyUpdate { seats } => updates.push(NetUpdate::LobbySeats(seats)),
            ToGuest::MatchStart { seed, seats } => {
                let local = faction.unwrap_or(FactionId(1));
                updates.push(NetUpdate::MatchStarted {
                    seed,
                    seats,
                    local_faction: local,
                });
            }
            ToGuest::TurnCommit(batch) => updates.push(NetUpdate::TurnCommitted(batch)),
            ToGuest::Resync(world) => updates.push(NetUpdate::Resync(world)),
            ToGuest::Refused(reason) => {
                updates.push(NetUpdate::Closed(format!("Room refused join: {reason:?}")));
            }
            ToGuest::RoomClosed => updates.push(NetUpdate::Closed("Host closed the room".into())),
        }
    }
    updates
}

fn deliver_all(transport: &HostTransport, deliveries: &[Delivery]) {
    for d in deliveries {
        match d {
            Delivery::To(player, msg) => transport.send_to(*player, msg.clone()),
            Delivery::Broadcast(msg) => transport.broadcast(msg),
        }
    }
}

fn extract_host_updates(deliveries: Vec<Delivery>) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    for d in deliveries {
        let Delivery::Broadcast(msg) = d else {
            continue;
        };
        match msg {
            ToGuest::LobbyUpdate { seats } => updates.push(NetUpdate::LobbySeats(seats)),
            ToGuest::TurnCommit(batch) => updates.push(NetUpdate::TurnCommitted(batch)),
            ToGuest::Resync(_) => updates.push(NetUpdate::Notice("Resynced guest state".into())),
            ToGuest::Welcome { .. }
            | ToGuest::MatchStart { .. }
            | ToGuest::Refused(_)
            | ToGuest::RoomClosed => {}
        }
    }
    updates
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests;
