//! Dev's callback forward: a local run takes real vendor consents through
//! the callbacks registered on dev's old Macro Connect.
//!
//! Dev's `/v1/oauth/callback` sends the browser on to
//! `<base of key>:<port>/v1/oauth/callback` with the query as the vendor
//! sent it when the `state` is `fwd.<key>.<port>.<own state>` (runbook:
//! `docs/runbooks/callback-forward.md` in macro-connect). [`ForwardedIds`]
//! starts every session ID with that prefix, so every OAuth `state` (which
//! starts with the session ID, `connector_core::conventions`) carries it.
//! The callback reads the session back from the whole `state`, prefix
//! included, and compares the whole value with what it sent; a callback
//! without the prefix, or with another key or port, names a session that
//! doesn't exist and is refused.

use connector_core::model::{ConnectionId, SessionId};
use connector_core::ports::outbound::Ids;
use nom::bytes::complete::{tag, take_while_m_n};
use nom::character::complete::satisfy;
use nom::combinator::{all_consuming, recognize};
use nom::sequence::{pair, separated_pair};
use nom::{IResult, Parser};

/// The longest allowlist key accepted.
pub const FORWARD_KEY_MAX_LEN: usize = 32;

/// Where dev's forward sends this run's callbacks: one of its allowlist keys
/// (`localhost`, `bigpickle`) and a port. Written `<key>:<port>`, key
/// 1 to [`FORWARD_KEY_MAX_LEN`] of `a-z 0-9`, port 1-65535 without a
/// leading zero (the forward's own rule).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackForward {
    key: String,
    port: u16,
}

impl CallbackForward {
    /// The allowlist key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The port the forward sends the browser to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// What every `state` starts with: `fwd.<key>.<port>.`.
    pub fn prefix(&self) -> String {
        format!("fwd.{}.{}.", self.key, self.port)
    }
}

impl TryFrom<String> for CallbackForward {
    type Error = CallbackForwardError;

    fn try_from(text: String) -> Result<Self, CallbackForwardError> {
        let (key, port) = parse(&text)
            .map(|(_, parsed)| parsed)
            .map_err(|_| CallbackForwardError(text.clone()))?;
        // Five digits can pass 65535.
        let port: u16 = port
            .parse()
            .map_err(|_| CallbackForwardError(text.clone()))?;
        Ok(CallbackForward {
            key: key.to_owned(),
            port,
        })
    }
}

/// `<key>:<port>`, the port's digits not yet range-checked.
fn parse(text: &str) -> IResult<&str, (&str, &str)> {
    let key = take_while_m_n(1, FORWARD_KEY_MAX_LEN, |c: char| {
        c.is_ascii_lowercase() || c.is_ascii_digit()
    });
    let port = recognize(pair(
        satisfy(|c| ('1'..='9').contains(&c)),
        take_while_m_n(0, 4, |c: char| c.is_ascii_digit()),
    ));
    all_consuming(separated_pair(key, tag(":"), port)).parse(text)
}

/// A callback forward that isn't `<key>:<port>`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "a callback forward is <key>:<port>, key 1 to {FORWARD_KEY_MAX_LEN} of a-z 0-9, \
     port 1-65535 without a leading zero; got {0:?}"
)]
pub struct CallbackForwardError(pub String);

/// [`Ids`] whose session IDs start with a [`CallbackForward`]'s prefix;
/// everything else comes from `inner` unchanged.
#[derive(Debug)]
pub struct ForwardedIds<I> {
    inner: I,
    prefix: String,
}

impl<I: Ids> ForwardedIds<I> {
    /// `inner`'s IDs, session IDs prefixed for `forward`.
    pub fn new(inner: I, forward: &CallbackForward) -> Self {
        ForwardedIds {
            inner,
            prefix: forward.prefix(),
        }
    }
}

impl<I: Ids> Ids for ForwardedIds<I> {
    fn connection_id(&self) -> ConnectionId {
        self.inner.connection_id()
    }

    fn session_id(&self) -> SessionId {
        SessionId(format!("{}{}", self.prefix, self.inner.session_id().0))
    }

    fn token(&self, bytes: usize) -> String {
        self.inner.token(bytes)
    }
}

#[cfg(test)]
mod test;
