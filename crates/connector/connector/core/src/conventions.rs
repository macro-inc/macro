//! Conventions the pipelines, the catalog and MCP share without a frozen type
//! to carry them.
//!
//! - OAuth `state`: `SessionRepo` can't find a session by `state`, so every
//!   connect method that redirects makes its `state` with [`oauth_state`],
//!   which starts with the session ID; the callback pipeline reads it back
//!   with [`session_of_state`] and the connect method checks the whole value
//!   against what it kept in its `FlowState`.
//! - The issuing client: `Refresher` and `Revoker` get the connection's
//!   config, not its row, so the pipelines put `StoredConnection::client`
//!   into the config they pass under [`ISSUING_CLIENT_KEY`] (design: "the
//!   refresher picks the client by the connection's
//!   `ConnectionConfig["client_id"]`"). A refresher with a `ClientSet` must
//!   use that client, current or retired, and never another's secret.
//! - Confirming a flow: a finished flow sends the browser to Macro's
//!   callback with the session ID and a one-time code under
//!   [`CONFIRM_PARAM`]; Macro's web app passes that code to
//!   `Connect::confirm`.
//! - Sessions in traces and logs: a session ID is a bearer value (it opens
//!   the hosted page), so spans and logs carry [`session_tag`], never the ID.

use sha2::{Digest, Sha256};

use crate::model::{ClientId, ConnectionConfig, SessionId};
use crate::ports::outbound::Ids;

/// The query parameter Macro's callback gets a finished flow's one-time
/// confirm code in, beside `session`.
pub const CONFIRM_PARAM: &str = "confirm";

/// Config key the pipelines fill with the client that issued the grant.
pub const ISSUING_CLIENT_KEY: &str = "client_id";

/// Separates the session ID from the random part of an OAuth `state`.
const STATE_SEPARATOR: char = '.';

/// Bytes of entropy in the random part of an OAuth `state`.
const STATE_ENTROPY_BYTES: usize = 32;

/// A fresh OAuth `state` for `session`: `{session}.{random}`.
pub fn oauth_state(session: &SessionId, ids: &dyn Ids) -> String {
    format!(
        "{}{STATE_SEPARATOR}{}",
        session.0,
        ids.token(STATE_ENTROPY_BYTES)
    )
}

/// The session an OAuth `state` names, if it has the shape [`oauth_state`] makes.
pub fn session_of_state(state: &str) -> Option<SessionId> {
    let (session, random) = state.rsplit_once(STATE_SEPARATOR)?;
    (!session.is_empty() && !random.is_empty()).then(|| SessionId(session.to_owned()))
}

/// A session as spans and logs name it: the first 4 bytes of its SHA-256,
/// hex. Enough to follow one flow, useless to open its page.
pub fn session_tag(id: &SessionId) -> String {
    let digest = Sha256::digest(id.0.as_bytes());
    hex::encode(&digest[..4])
}

/// `config` with the issuing client filled in, as the pipelines pass it to a
/// connection's spec, refresher and revoker.
pub fn with_issuing_client(
    config: &ConnectionConfig,
    client: Option<&ClientId>,
) -> ConnectionConfig {
    let mut config = config.clone();
    if let Some(client) = client {
        config
            .0
            .insert(ISSUING_CLIENT_KEY.to_owned(), client.0.clone());
    }
    config
}

/// The issuing client the pipelines put in `config`, if any.
pub fn issuing_client(config: &ConnectionConfig) -> Option<ClientId> {
    config.0.get(ISSUING_CLIENT_KEY).cloned().map(ClientId)
}

#[cfg(test)]
mod test;
