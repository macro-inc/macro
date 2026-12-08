//! The Macro credential an external runtime's running agent holds.
//!
//! An external runtime (macrod) launches a native agent with the session's
//! MCP servers, each carrying the session's egress token, and that agent keeps
//! the token for as long as it runs. When the session binds again (the
//! runtime reconnected, or the session was released and prompted later), the
//! service would mint a new token and the running agent's one would stop
//! working. These extensions let the two ends keep it instead, and say so
//! when they cannot.
//!
//! - [`SESSION_CREDENTIAL_CAPABILITY`] in the runtime's `initialize`
//!   `agentCapabilities._meta` says it answers [`SESSION_CREDENTIAL_METHOD`].
//! - [`SESSION_CREDENTIAL_METHOD`], service to runtime before a session binds:
//!   the token the session's running agent was launched with, if one runs.
//!   The service restores it only when it matches the session's stored hash.
//! - [`RuntimeCredentialStaleNotification`], runtime to service: whether the
//!   running agent still holds a token the session has since replaced.

use agent_client_protocol::JsonRpcNotification;
use agent_client_protocol::schema::v1::SessionId;
use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::Zeroize as _;

#[cfg(test)]
mod test;

/// The `agentCapabilities._meta` key a runtime sets to `true` when it answers
/// [`SESSION_CREDENTIAL_METHOD`]. A runtime without it is never asked.
pub const SESSION_CREDENTIAL_CAPABILITY: &str = "macro.dev/sessionCredential";

/// The ACP extension request asking a runtime for the credential its running
/// agent holds for one session: params [`SessionCredentialRequest`], result
/// [`SessionCredentialResponse`].
pub const SESSION_CREDENTIAL_METHOD: &str = "_session/credential";

/// Params of [`SESSION_CREDENTIAL_METHOD`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCredentialRequest {
    /// The ACP session asked about.
    pub session_id: SessionId,
}

/// Result of [`SESSION_CREDENTIAL_METHOD`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCredentialResponse {
    /// The token the session's agent was launched with, while that agent
    /// still runs; `None` when no agent runs or the runtime cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<PresentedCredential>,
}

/// A session egress token as a runtime presents it.
///
/// Redacted in `Debug` and wiped on drop: it is a live credential, and it
/// passes through code that logs and traces.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PresentedCredential(String);

impl PresentedCredential {
    /// Wrap a token a runtime holds.
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token as presented.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for PresentedCredential {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for PresentedCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PresentedCredential([REDACTED])")
    }
}

/// The method of [`RuntimeCredentialStaleNotification`].
pub const SESSION_CREDENTIAL_STALE_METHOD: &str = "_session/credential_stale";

/// Whether the agent a runtime runs for a session still holds a credential the
/// session has since replaced, so its Macro calls are rejected until the
/// runtime relaunches it.
///
/// Sent after the session loads, and again when the runtime relaunches the
/// agent with the current credential. Receivers keep the latest value.
#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcNotification)]
#[notification(method = "_session/credential_stale")]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCredentialStaleNotification {
    /// ACP session the fact is about.
    pub session_id: SessionId,
    /// `true` while the running agent holds a replaced credential.
    pub stale: bool,
}
