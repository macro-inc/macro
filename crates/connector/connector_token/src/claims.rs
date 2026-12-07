//! What a connector token says.

use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::sign::MintError;

/// The longest a connector token may live (`exp - iat`). The verifier
/// refuses longer ones.
pub const MAX_LIFETIME_SECS: u64 = 300;

/// A connector token's claims.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// Who minted it (configured; e.g. `authentication-service-dev.macro.com`).
    pub iss: String,
    /// The Macro user the bearer acts for (`macro|<email>`).
    pub sub: MacroUserIdStr<'static>,
    /// The one connector deployment it is for (`connector-service-<env>`).
    pub aud: String,
    /// Issued at, seconds since the Unix epoch.
    pub iat: u64,
    /// Expires at, seconds since the Unix epoch.
    pub exp: u64,
    /// The token's own ID (UUIDv7), for the audit.
    pub jti: Uuid,
    /// The agent acting for the user, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<Uuid>,
    /// The agent session the call is part of, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_session_id: Option<Uuid>,
    /// The routine the call is part of, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_id: Option<Uuid>,
}

/// What a minter asks for; [`Claims::issue`] fills in the times and the ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// `iss`.
    pub issuer: String,
    /// `aud`.
    pub audience: String,
    /// `sub`.
    pub user: MacroUserIdStr<'static>,
    /// `agent_id`.
    pub agent_id: Option<Uuid>,
    /// `agent_session_id`.
    pub agent_session_id: Option<Uuid>,
    /// `routine_id`.
    pub routine_id: Option<Uuid>,
    /// Lifetime in seconds: 1 to [`MAX_LIFETIME_SECS`].
    pub ttl_secs: u64,
}

impl Claims {
    /// Claims for `issue`, issued at `now` (seconds since the Unix epoch),
    /// with a fresh UUIDv7 `jti`. Refuses a lifetime of zero or over
    /// [`MAX_LIFETIME_SECS`], and an empty issuer or audience.
    pub fn issue(issue: Issue, now: u64) -> Result<Claims, MintError> {
        if issue.issuer.is_empty() {
            return Err(MintError::Empty("issuer"));
        }
        if issue.audience.is_empty() {
            return Err(MintError::Empty("audience"));
        }
        if issue.ttl_secs == 0 || issue.ttl_secs > MAX_LIFETIME_SECS {
            return Err(MintError::Lifetime);
        }
        Ok(Claims {
            iss: issue.issuer,
            sub: issue.user,
            aud: issue.audience,
            iat: now,
            exp: now.saturating_add(issue.ttl_secs),
            jti: Uuid::now_v7(),
            agent_id: issue.agent_id,
            agent_session_id: issue.agent_session_id,
            routine_id: issue.routine_id,
        })
    }

    /// `exp - iat`, if `exp` is after `iat`.
    pub fn lifetime(&self) -> Option<u64> {
        self.exp.checked_sub(self.iat).filter(|life| *life > 0)
    }
}
