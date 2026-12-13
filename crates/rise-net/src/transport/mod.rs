mod directory;
mod frame;
mod host;

use std::fmt;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use iroh::endpoint::{QuicTransportConfig, SendStream};
use iroh::{Endpoint, EndpointId};

pub use directory::{Directory, PkarrDirectory, RECORD_REFRESH, claim_code, keep_published};
pub use frame::{read_frame, write_frame};
pub use host::{HostEvent, HostTransport};

use crate::code::RoomCode;
use crate::protocol::{FrameError, PlayerId, ToGuest, ToHost, decode, encode};

pub const ALPN: &[u8] = b"rise/37";
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(10);

pub fn quic_config() -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .max_idle_timeout(IDLE_TIMEOUT.try_into().ok())
        .build()
}

pub fn player_id(endpoint: EndpointId) -> PlayerId {
    PlayerId(*endpoint.as_bytes())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetError {
    Lookup(String),
    Publish(String),
    Connect(String),
    Stream(String),
    Frame(FrameError),
    Closed,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lookup(e) => write!(f, "could not find the room: {e}"),
            Self::Publish(e) => write!(f, "could not announce the room: {e}"),
            Self::Connect(e) => write!(f, "could not reach the host: {e}"),
            Self::Stream(e) => write!(f, "connection error: {e}"),
            Self::Frame(e) => write!(f, "bad message: {e:?}"),
            Self::Closed => f.write_str("connection closed"),
        }
    }
}

impl std::error::Error for NetError {}

impl From<FrameError> for NetError {
    fn from(err: FrameError) -> Self {
        Self::Frame(err)
    }
}

pub struct GuestLink {
    pub tx: Sender<ToHost>,
    pub rx: Receiver<ToGuest>,
}

pub async fn join_room(
    endpoint: &Endpoint,
    directory: &impl Directory,
    code: RoomCode,
    name: String,
    nation: rise_core::Nation,
) -> Result<GuestLink, NetError> {
    let host_id = directory.resolve(code).await?;
    let conn = endpoint
        .connect(host_id, ALPN)
        .await
        .map_err(|e| NetError::Connect(e.to_string()))?;
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| NetError::Stream(e.to_string()))?;

    let proof = code.join_proof(host_id.as_bytes(), endpoint.id().as_bytes());
    let hello = encode(&ToHost::Hello {
        name,
        nation,
        proof,
    })?;
    write_frame(&mut send, &hello).await?;

    let (out_tx, out_rx) = async_channel::unbounded::<ToHost>();
    let (in_tx, in_rx) = async_channel::unbounded::<ToGuest>();

    let endpoint = endpoint.clone();
    n0_future::task::spawn(async move {
        if let Err(error) = send_orders(&mut send, &out_rx).await {
            conn.close(1u8.into(), error.to_string().as_bytes());
        }
        // The endpoint must outlive the last queued frame and its acknowledgement.
        drop(endpoint);
    });

    n0_future::task::spawn(async move {
        while let Ok(bytes) = read_frame(&mut recv).await {
            let Ok(msg) = decode::<ToGuest>(&bytes) else {
                break;
            };
            if in_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    Ok(GuestLink {
        tx: out_tx,
        rx: in_rx,
    })
}

async fn send_orders(send: &mut SendStream, orders: &Receiver<ToHost>) -> Result<(), NetError> {
    loop {
        let order = match orders.recv().await {
            Ok(order) => order,
            Err(async_channel::RecvError) => ToHost::Leave,
        };
        write_frame(send, &encode(&order)?).await?;
        if order == ToHost::Leave {
            break;
        }
    }
    send.finish().map_err(|e| NetError::Stream(e.to_string()))?;
    match send.stopped().await {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(NetError::Closed),
        Err(error) => Err(NetError::Stream(error.to_string())),
    }
}
