//! A finished flow's grant, parked in its session until the Macro user who
//! started the flow confirms it (RFC 9700 §4.7).
//!
//! It lives in the session's `FlowState`, which the `SessionRepo` adapter
//! seals at rest, so the credential is never stored unsealed. The confirm
//! code itself is never kept: only its SHA-256.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::{Account, ClientId, ConnectionConfig, Credential, ProviderId, Scope, Secret};

/// Bytes of entropy in a confirm code.
pub(super) const CONFIRM_ENTROPY_BYTES: usize = 32;

/// What the callback learned, kept for `confirm`. No `Debug`: it holds the
/// credential.
#[derive(Serialize, Deserialize)]
pub(super) struct Parked {
    /// SHA-256 of the confirm code, hex.
    pub confirm: String,
    pub provider: ProviderId,
    pub account: Account,
    /// The grant's config with what identify learned.
    pub config: ConnectionConfig,
    pub credential: KeptCredential,
    pub scopes: Vec<Scope>,
    pub client: Option<ClientId>,
}

/// SHA-256 of a confirm code, hex.
pub(super) fn digest(code: &str) -> String {
    hex::encode(Sha256::digest(code.as_bytes()))
}

/// `Credential` as the session keeps it. `Credential` and `Secret` are
/// never serialized to callers, so the shape lives here, private to the
/// sealed flow state. No `Debug`.
#[derive(Serialize, Deserialize)]
pub(super) enum KeptCredential {
    Token {
        access: String,
        refresh: Option<String>,
        expires_at: Option<u64>,
    },
    Key(String),
    Basic {
        username: String,
        password: String,
    },
    SigningSecret {
        key_id: String,
        secret: String,
    },
    ClientCredentials {
        client_id: String,
        client_secret: String,
        token: Option<(String, u64)>,
    },
}

impl From<&Credential> for KeptCredential {
    fn from(c: &Credential) -> Self {
        match c {
            Credential::Token {
                access,
                refresh,
                expires_at,
            } => KeptCredential::Token {
                access: access.0.clone(),
                refresh: refresh.as_ref().map(|r| r.0.clone()),
                expires_at: *expires_at,
            },
            Credential::Key(key) => KeptCredential::Key(key.0.clone()),
            Credential::Basic { username, password } => KeptCredential::Basic {
                username: username.clone(),
                password: password.0.clone(),
            },
            Credential::SigningSecret { key_id, secret } => KeptCredential::SigningSecret {
                key_id: key_id.clone(),
                secret: secret.0.clone(),
            },
            Credential::ClientCredentials {
                client_id,
                client_secret,
                token,
            } => KeptCredential::ClientCredentials {
                client_id: client_id.clone(),
                client_secret: client_secret.0.clone(),
                token: token.as_ref().map(|(t, at)| (t.0.clone(), *at)),
            },
        }
    }
}

impl From<KeptCredential> for Credential {
    fn from(c: KeptCredential) -> Self {
        match c {
            KeptCredential::Token {
                access,
                refresh,
                expires_at,
            } => Credential::Token {
                access: Secret(access),
                refresh: refresh.map(Secret),
                expires_at,
            },
            KeptCredential::Key(key) => Credential::Key(Secret(key)),
            KeptCredential::Basic { username, password } => Credential::Basic {
                username,
                password: Secret(password),
            },
            KeptCredential::SigningSecret { key_id, secret } => Credential::SigningSecret {
                key_id,
                secret: Secret(secret),
            },
            KeptCredential::ClientCredentials {
                client_id,
                client_secret,
                token,
            } => Credential::ClientCredentials {
                client_id,
                client_secret: Secret(client_secret),
                token: token.map(|(t, at)| (Secret(t), at)),
            },
        }
    }
}
