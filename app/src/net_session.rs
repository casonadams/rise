use iroh::{Endpoint, EndpointId};
use rise_core::{Command, FactionId, Nation, Rng};
use rise_net::transport::{
    ALPN, Directory, GuestLink, HostEvent, HostTransport, PkarrDirectory, claim_code, join_room,
    keep_published, player_id, quic_config,
};
use rise_net::{
    Delivery, HostRoom, Lobby, LobbyChange, PlayerId, RoomCode, RoomRules, ToGuest, ToHost,
    TurnBatch,
};

use crate::match_state::MatchState;

pub(crate) enum SessionMode {
    Solo,
    Host {
        room: HostRoom,
        transport: HostTransport,
        listing: Option<async_channel::Receiver<String>>,
    },
    Guest {
        endpoint: Endpoint,
        link: GuestLink,
    },
}

pub(crate) enum NetUpdate {
    Lobby(Lobby),
    MatchStarted {
        seed: u64,
        lobby: Lobby,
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

pub(crate) fn refresh_public_room(
    directory: PkarrDirectory,
    code: RoomCode,
    host_ep: EndpointId,
) -> Option<async_channel::Receiver<String>> {
    let (tx, notices) = async_channel::unbounded();
    n0_future::task::spawn(async move {
        let refresh = keep_published(&directory, code, host_ep, |error| {
            let message = error.map_or_else(
                || "Room code available again".into(),
                |e| format!("Retrying room listing · {e}"),
            );
            if tx.try_send(message).is_err() {
                tx.close();
            }
        });
        n0_future::future::or(tx.closed(), refresh).await;
    });
    Some(notices)
}

pub(crate) async fn bind_host<D: Directory>(
    host_name: String,
    nation: Nation,
    rules: RoomRules,
    network: impl Future<Output = Result<(Endpoint, D), String>>,
    refresh: impl FnOnce(D, RoomCode, EndpointId) -> Option<async_channel::Receiver<String>>,
) -> Result<(RoomCode, SessionMode), String> {
    let (endpoint, directory) = network.await?;
    endpoint.set_alpns(vec![ALPN.to_vec()]);
    let host_ep = endpoint.id();
    let mut rng = Rng::from_seed(crate::identity::random_u64().map_err(|err| err.to_string())?);
    let code = claim_code(&directory, &mut rng, host_ep)
        .await
        .map_err(|e| e.to_string())?;
    let room = HostRoom::new(code, player_id(host_ep), host_name, nation, rules);
    let transport = HostTransport::spawn(endpoint);
    let listing = refresh(directory, code, host_ep);
    Ok((
        code,
        SessionMode::Host {
            room,
            transport,
            listing,
        },
    ))
}

pub(crate) async fn bind_guest<D: Directory>(
    code: RoomCode,
    name: String,
    nation: Nation,
    network: impl Future<Output = Result<(Endpoint, D), String>>,
) -> Result<SessionMode, String> {
    let (endpoint, directory) = network.await?;
    let link = join_room(&endpoint, &directory, code, name, nation)
        .await
        .map_err(|e| e.to_string())?;
    Ok(SessionMode::Guest { endpoint, link })
}

impl SessionMode {
    pub(crate) fn is_host(&self) -> bool {
        matches!(self, Self::Host { .. })
    }

    pub(crate) fn lobby(&self) -> Lobby {
        match self {
            Self::Host { room, .. } => room.lobby().clone(),
            Self::Solo | Self::Guest { .. } => Lobby::default(),
        }
    }

    pub(crate) fn configure(&mut self, change: LobbyChange) -> Option<Lobby> {
        self.edit_room(|room| room.configure(change))
    }

    pub(crate) fn add_ai(&mut self) -> Option<Lobby> {
        self.edit_room(|room| room.add_ai(format!("AI Empire {}", room.seats().len() + 1)))
    }

    fn edit_room(&mut self, edit: impl FnOnce(&mut HostRoom) -> Vec<Delivery>) -> Option<Lobby> {
        let Self::Host {
            room, transport, ..
        } = self
        else {
            return None;
        };
        let deliveries = edit(room);
        transport.deliver(room, &deliveries);
        Some(room.lobby().clone())
    }

    pub(crate) fn start_host_match(&mut self, seed: u64) -> Option<NetUpdate> {
        let Self::Host {
            room,
            transport,
            listing,
        } = self
        else {
            return None;
        };
        *listing = None;
        let deliveries = room.start_match(seed)?;
        transport.deliver(room, &deliveries);
        Some(NetUpdate::MatchStarted {
            seed,
            lobby: room.lobby().clone(),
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
            Self::Host {
                room, transport, ..
            } => {
                let deliveries = room.submit_host_turn(turn, commands, checksum, Some(world));
                transport.deliver(room, &deliveries);
                extract_host_updates(deliveries)
            }
            Self::Guest { link, .. } => {
                if link
                    .tx
                    .try_send(ToHost::TurnInput {
                        turn,
                        commands,
                        checksum,
                    })
                    .is_err()
                {
                    return vec![NetUpdate::Closed("Lost contact with the host".into())];
                }
                Vec::new()
            }
        }
    }

    pub(crate) fn poll(&mut self, match_state: Option<&MatchState>) -> Vec<NetUpdate> {
        match self {
            Self::Solo => Vec::new(),
            Self::Host {
                room,
                transport,
                listing,
            } => {
                let mut updates = poll_host(room, transport, match_state);
                if let Some(rx) = listing {
                    while let Ok(msg) = rx.try_recv() {
                        updates.push(NetUpdate::Notice(msg));
                    }
                }
                updates
            }
            Self::Guest { link, endpoint } => poll_guest(link, player_id(endpoint.id())),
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
            HostEvent::Disconnected { player, result } => {
                let changes = room.handle_disconnect(player, world);
                if let Err(reason) = result
                    && !changes.is_empty()
                    && match_state.is_none()
                {
                    updates.push(NetUpdate::Notice(format!("Guest disconnected · {reason}")));
                }
                changes
            }
        };
        transport.deliver(room, &deliveries);
        updates.extend(extract_host_updates(deliveries));
    }
    updates
}

fn poll_guest(link: &GuestLink, player: PlayerId) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    while let Ok(msg) = link.rx.try_recv() {
        match msg {
            ToGuest::Welcome { faction, lobby } => {
                if lobby.faction_of(player) != Some(faction) {
                    return vec![NetUpdate::Closed(
                        "The host could not assign your seat".into(),
                    )];
                }
                updates.push(NetUpdate::Lobby(lobby));
            }
            ToGuest::LobbyUpdate(lobby) => updates.push(NetUpdate::Lobby(lobby)),
            ToGuest::MatchStart { seed, lobby } => {
                let Some(local_faction) = lobby.faction_of(player).filter(|_| lobby.ready()) else {
                    return vec![NetUpdate::Closed("The match roster is incomplete".into())];
                };
                updates.push(NetUpdate::MatchStarted {
                    seed,
                    lobby,
                    local_faction,
                });
            }
            ToGuest::TurnCommit(batch) => updates.push(NetUpdate::TurnCommitted(batch)),
            ToGuest::Resync(world) => updates.push(NetUpdate::Resync(world)),
            ToGuest::Refused(reason) => {
                updates.push(NetUpdate::Closed(format!("Room refused join: {reason:?}")));
            }
            ToGuest::RoomClosed => return vec![NetUpdate::Closed("Host closed the room".into())],
        }
    }
    if link.rx.is_closed()
        && link.rx.is_empty()
        && !updates
            .iter()
            .any(|event| matches!(event, NetUpdate::Closed(_)))
    {
        updates.push(NetUpdate::Closed("The host left the room".into()));
    }
    updates
}

fn extract_host_updates(deliveries: Vec<Delivery>) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    for d in deliveries {
        let Delivery::Broadcast(msg) = d else {
            continue;
        };
        match msg {
            ToGuest::LobbyUpdate(lobby) => updates.push(NetUpdate::Lobby(lobby)),
            ToGuest::TurnCommit(batch) => updates.push(NetUpdate::TurnCommitted(batch)),
            ToGuest::Resync(_) => updates.push(NetUpdate::Notice("Resynced guest state".into())),
            ToGuest::Welcome { .. } | ToGuest::MatchStart { .. } | ToGuest::Refused(_) => {}
            ToGuest::RoomClosed => updates.push(NetUpdate::Closed(
                "The match could not be synchronized".into(),
            )),
        }
    }
    updates
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests;
