use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_channel::{Receiver, Sender};
use iroh::Endpoint;
use iroh::endpoint::{RecvStream, SendStream};

use super::frame::{read_frame, write_frame};
use super::player_id;
use crate::protocol::{PlayerId, ToGuest, ToHost, decode, encode};

type PeerMap = Arc<Mutex<BTreeMap<PlayerId, Sender<ToGuest>>>>;

#[derive(Clone, Debug)]
pub enum HostEvent {
    Message { from: PlayerId, msg: ToHost },
    Disconnected { player: PlayerId },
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
            while let Some(incoming) = endpoint.accept().await {
                if let Ok(conn) = incoming.await {
                    attach_peer(conn, &peers_accept, &event_tx).await;
                }
            }
        });

        Self {
            events: event_rx,
            peers,
        }
    }

    pub fn send_to(&self, player: PlayerId, msg: ToGuest) {
        if let Ok(map) = self.peers.lock()
            && let Some(tx) = map.get(&player)
        {
            let _ = tx.try_send(msg);
        }
    }

    pub fn broadcast(&self, msg: &ToGuest) {
        if let Ok(map) = self.peers.lock() {
            for tx in map.values() {
                let _ = tx.try_send(msg.clone());
            }
        }
    }
}

async fn attach_peer(
    conn: iroh::endpoint::Connection,
    peers: &PeerMap,
    event_tx: &Sender<HostEvent>,
) {
    let player = player_id(conn.remote_id());
    let Ok((send, recv)) = conn.accept_bi().await else {
        return;
    };
    let (out_tx, out_rx) = async_channel::unbounded::<ToGuest>();
    if let Ok(mut map) = peers.lock() {
        map.insert(player, out_tx);
    }
    spawn_reader(player, recv, Arc::clone(peers), event_tx.clone());
    spawn_writer(send, out_rx);
}

fn spawn_reader(
    player: PlayerId,
    mut recv: RecvStream,
    peers: PeerMap,
    event_tx: Sender<HostEvent>,
) {
    n0_future::task::spawn(async move {
        while let Ok(bytes) = read_frame(&mut recv).await {
            let Ok(msg) = decode::<ToHost>(&bytes) else {
                break;
            };
            if event_tx
                .send(HostEvent::Message { from: player, msg })
                .await
                .is_err()
            {
                break;
            }
        }
        if let Ok(mut map) = peers.lock() {
            map.remove(&player);
        }
        let _ = event_tx.send(HostEvent::Disconnected { player }).await;
    });
}

fn spawn_writer(mut send: SendStream, out_rx: Receiver<ToGuest>) {
    n0_future::task::spawn(async move {
        while let Ok(msg) = out_rx.recv().await {
            let Ok(bytes) = encode(&msg) else { break };
            if write_frame(&mut send, &bytes).await.is_err() {
                break;
            }
        }
        let _ = send.finish();
    });
}
