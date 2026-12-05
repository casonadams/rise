use std::time::Duration;

use iroh::address_lookup::{EndpointInfo, N0_DNS_PKARR_RELAY_PROD, PkarrRelayClient, UserData};
use iroh::{Endpoint, EndpointId, SecretKey};
use rise_core::Rng;

use super::NetError;
use crate::code::RoomCode;

const RECORD_TTL_SECS: u32 = 30;
pub const RECORD_REFRESH: Duration = Duration::from_secs(20);
const CLAIM_ATTEMPTS: usize = 5;

pub trait Directory {
    fn publish(
        &self,
        code: RoomCode,
        host: EndpointId,
    ) -> impl Future<Output = Result<(), NetError>>;
    fn resolve(&self, code: RoomCode) -> impl Future<Output = Result<EndpointId, NetError>>;
}

#[derive(Clone, Debug)]
pub struct PkarrDirectory {
    client: PkarrRelayClient,
}

fn lobby_key(code: RoomCode) -> SecretKey {
    SecretKey::from_bytes(&code.lobby_secret())
}

impl PkarrDirectory {
    pub fn new(endpoint: &Endpoint) -> Result<Self, NetError> {
        let url: url::Url = N0_DNS_PKARR_RELAY_PROD
            .parse()
            .map_err(|e: url::ParseError| NetError::Publish(e.to_string()))?;
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        let client = {
            let _ = endpoint;
            PkarrRelayClient::new(url)
        };
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        let client = {
            let dns = endpoint
                .dns_resolver()
                .map_err(|e| NetError::Publish(e.to_string()))?
                .clone();
            PkarrRelayClient::new(url, endpoint.tls_config().clone(), dns)
        };
        Ok(Self { client })
    }
}

impl Directory for PkarrDirectory {
    async fn publish(&self, code: RoomCode, host: EndpointId) -> Result<(), NetError> {
        let key = lobby_key(code);
        let user_data: UserData = host
            .to_string()
            .parse()
            .map_err(|e| NetError::Publish(format!("{e}")))?;
        let packet = EndpointInfo::new(key.public())
            .with_user_data(Some(user_data))
            .to_pkarr_signed_packet(&key, RECORD_TTL_SECS)
            .map_err(|e| NetError::Publish(e.to_string()))?;
        self.client
            .publish(&packet)
            .await
            .map_err(|e| NetError::Publish(e.to_string()))
    }

    async fn resolve(&self, code: RoomCode) -> Result<EndpointId, NetError> {
        let packet = self
            .client
            .resolve(lobby_key(code).public())
            .await
            .map_err(|e| NetError::Lookup(e.to_string()))?;
        let info = EndpointInfo::from_pkarr_signed_packet(&packet)
            .map_err(|e| NetError::Lookup(e.to_string()))?;
        info.user_data()
            .ok_or_else(|| NetError::Lookup("record names no host".into()))?
            .as_ref()
            .parse()
            .map_err(|e| NetError::Lookup(format!("{e}")))
    }
}

pub async fn claim_code(
    directory: &impl Directory,
    rng: &mut Rng,
    host: EndpointId,
) -> Result<RoomCode, NetError> {
    let mut last_error = NetError::Publish("no free room code".into());
    for _ in 0..CLAIM_ATTEMPTS {
        let code = RoomCode::generate(rng);
        if directory
            .resolve(code)
            .await
            .is_ok_and(|owner| owner != host)
        {
            continue;
        }
        match directory.publish(code, host).await {
            Ok(()) => return Ok(code),
            Err(err) => last_error = err,
        }
    }
    Err(last_error)
}

pub async fn keep_published(
    directory: &impl Directory,
    code: RoomCode,
    host: EndpointId,
    mut report: impl FnMut(Option<NetError>),
) {
    let mut failures = 0u32;
    loop {
        let wait = match directory.publish(code, host).await {
            Ok(()) => {
                if failures > 0 {
                    report(None);
                }
                failures = 0;
                RECORD_REFRESH
            }
            Err(err) => {
                report(Some(err));
                failures = failures.saturating_add(1);
                Duration::from_secs(u64::from(failures).min(10))
            }
        };
        n0_future::time::sleep(wait).await;
    }
}
