use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_channel::{Receiver, Sender};
use iroh::Endpoint;
use iroh::endpoint::{RecvStream, SendStream};

use super::frame::{read_frame, write_frame};
use super::{NetError, player_id};
use crate::protocol::{PlayerId, ToGuest, ToHost, decode, encode};
use crate::{Delivery, HostRoom};

type PeerMap = Arc<Mutex<BTreeMap<PlayerId, Sender<ToGuest>>>>;

#[derive(Clone, Debug)]
pub enum HostEvent {
    Message {
        from: PlayerId,
        msg: ToHost,
    },
    Disconnected {
        player: PlayerId,
        result: Result<(), NetError>,
    },
}

pub struct HostTransport {
    pub events: Receiver<HostEvent>,
    peers: PeerMap,
}

impl HostTransport {
    pub fn spawn(endpoint: Endpoint) -> Self {
        let (event_tx, event_rx) = async_channel::unbounded();
        let peers: PeerMap = Arc::new(Mutex::new(BTreeMap::new()));
        let peers_accept = Arc::clone(&peers);

        n0_future::task::spawn(async move {
            let listen = async {
                while let Some(incoming) = endpoint.accept().await {
                    let peers = Arc::clone(&peers_accept);
                    let events = event_tx.clone();
                    n0_future::task::spawn(async move {
                        if let Ok(conn) = incoming.await {
                            attach_peer(conn, &peers, &events).await;
                        }
                    });
                }
            };
            n0_future::future::or(event_tx.closed(), listen).await;
            endpoint.close().await;
        });

        Self {
            events: event_rx,
            peers,
        }
    }

    pub fn deliver(&self, room: &HostRoom, deliveries: &[Delivery]) {
        let peers = self
            .peers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let route = |player: PlayerId, msg: &ToGuest| {
            if let Some(tx) = peers.get(&player)
                && tx.try_send(msg.clone()).is_err()
            {
                tx.close();
            }
        };
        for outgoing in deliveries {
            match outgoing {
                Delivery::To(player, msg) => route(*player, msg),
                Delivery::Broadcast(msg) => {
                    for player in room.guests() {
                        route(player, msg);
                    }
                }
            }
        }
    }
}

async fn attach_peer(
    conn: iroh::endpoint::Connection,
    peers: &PeerMap,
    events: &Sender<HostEvent>,
) {
    let player = player_id(conn.remote_id());
    let Ok((send, recv)) = conn.accept_bi().await else {
        return;
    };
    let (tx, rx) = async_channel::unbounded::<ToGuest>();
    {
        let mut map = peers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let std::collections::btree_map::Entry::Vacant(slot) = map.entry(player) else {
            conn.close(0u8.into(), b"Already connected");
            return;
        };
        slot.insert(tx);
    }
    let result =
        n0_future::future::or(read_messages(recv, player, events), send_messages(send, rx)).await;
    let mut map = peers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.remove(&player);
    if events
        .try_send(HostEvent::Disconnected { player, result })
        .is_err()
    {
        events.close();
    }
}

async fn read_messages(
    mut recv: RecvStream,
    from: PlayerId,
    events: &Sender<HostEvent>,
) -> Result<(), NetError> {
    loop {
        let msg = decode::<ToHost>(&read_frame(&mut recv).await?)?;
        if msg == ToHost::Leave {
            return Ok(());
        }
        events
            .send(HostEvent::Message { from, msg })
            .await
            .map_err(|_| NetError::Closed)?;
    }
}

async fn send_messages(mut send: SendStream, rx: Receiver<ToGuest>) -> Result<(), NetError> {
    while let Ok(msg) = rx.recv().await {
        write_frame(&mut send, &encode(&msg)?).await?;
    }
    send.finish().map_err(|e| NetError::Stream(e.to_string()))
}
