//! The encryption contexts sealed grants, clients, keys and bots open with.
//! A changed value makes every stored envelope unreadable.

use uuid::Uuid;

pub(super) fn state_context(state: &str) -> Uuid {
    use sha2::Digest as _;
    let digest: [u8; 32] = sha2::Sha256::digest(state.as_bytes()).into();
    // A 32-byte digest always has a first 16: the fallback can't happen.
    Uuid::from_bytes(*digest.first_chunk::<16>().unwrap_or(&[0; 16]))
}

/// A Slack bot's envelope opens only as that connection's bot: never as its
/// grant (whose context is the bare connection id), nor the reverse.
pub(super) fn slack_bot_context(connection_id: Uuid) -> Uuid {
    state_context(&format!("slack_bot\0{connection_id}"))
}

pub(super) fn client_context(issuer: &str, redirect_uri: &str) -> Uuid {
    state_context(&format!("{issuer}\0{redirect_uri}"))
}

pub(super) fn tenant_client_context(app_id: &str, tenant: &str, client_id: &str) -> Uuid {
    state_context(&format!("tenant_client\0{app_id}\0{tenant}\0{client_id}"))
}

/// A pasted API key opens only with the connect session it was pasted in,
/// until a consent moves it to its connection's own context.
pub(super) fn api_key_context(session_token: &str) -> Uuid {
    state_context(&format!("api_key\0{session_token}"))
}

pub(super) fn customer_client_context(app_id: &str, client_id: &str) -> Uuid {
    state_context(&format!("customer_client\0{app_id}\0{client_id}"))
}

#[cfg(test)]
mod test;
