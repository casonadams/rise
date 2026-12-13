use std::fmt;

use iroh::SecretKey;
use nsh_core::storage::Storage;

const IDENTITY_KEY: &str = "rise.identity";
const NAME_KEY: &str = "rise.name";

#[derive(Debug)]
pub(crate) enum StoreError {
    Entropy(getrandom::Error),
    StorageFull,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entropy(e) => write!(f, "no secure randomness available: {e}"),
            Self::StorageFull => f.write_str("browser storage is full"),
        }
    }
}

pub(crate) fn secret_key() -> Result<SecretKey, StoreError> {
    if let Some(bytes) = Storage::get_item(IDENTITY_KEY)
        .as_deref()
        .and_then(decode_hex)
    {
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(StoreError::Entropy)?;
    Storage::set_item(IDENTITY_KEY, encode_hex(&bytes)).map_err(|_| StoreError::StorageFull)?;
    Ok(SecretKey::from_bytes(&bytes))
}

pub(crate) fn random_u64() -> Result<u64, StoreError> {
    getrandom::u64().map_err(StoreError::Entropy)
}

pub(crate) fn saved_name() -> String {
    Storage::get_item(NAME_KEY).unwrap_or_else(|| "Commander".to_owned())
}

pub(crate) fn save_name(name: &str) -> Result<(), StoreError> {
    Storage::set_item(NAME_KEY, name.to_owned()).map_err(|_| StoreError::StorageFull)
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0; 32];
    for (slot, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}
