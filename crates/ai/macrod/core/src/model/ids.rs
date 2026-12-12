//! Validated session, request, and terminal identifiers.
//!
//! Invariants are checked on construction and during deserialization so path
//! traversal, control characters, and cross-namespace collisions are rejected
//! before touching any filesystem or terminal backend.

use std::fmt;
use std::path::{Component, Path};
use std::str::FromStr;

use agent_client_protocol::schema::v1::{RequestId, SessionId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Prefix shared by every adopted ACP session ID so adopted sessions can never
/// collide with IDs minted by a primary ACP harness subprocess.
pub const ADOPTED_SESSION_PREFIX: &str = "adopted:";

/// Prefix for agent->client JSON-RPC request IDs minted by
/// `AdoptedSessionManager` (e.g. `session/request_permission`).
pub const ADOPTED_REQUEST_PREFIX: &str = "macrod-adopted-";

const MAX_NATIVE_SESSION_ID_LEN: usize = 256;
const MAX_TERMINAL_ADDRESS_LEN: usize = 128;

/// Validation error returned when constructing a domain newtype from raw input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    #[error("adopted session id must have the form `adopted:<uuid>`")]
    InvalidAdoptedSessionId,
    #[error("identifier must be non-empty and free of control characters")]
    InvalidIdentifier,
    #[error("native session id must be a single safe filename component (1..=256 chars)")]
    InvalidNativeSessionId,
    #[error(
        "terminal address must be 1..=128 printable ASCII characters without whitespace or control chars"
    )]
    InvalidTerminalAddress,
    #[error("model slug must be non-empty, without leading `/`, whitespace, or control chars")]
    InvalidModelSlug,
    #[error("unknown reasoning effort `{0}`")]
    InvalidReasoningEffort(String),
    #[error("socket path is invalid: {0}")]
    InvalidSocketPath(&'static str),
    #[error("working directory path is invalid: {0}")]
    InvalidWorkdirPath(&'static str),
    #[error("profile name must be a single safe path segment")]
    InvalidProfileName,
    #[error("transcript batch limit must be between 1 and {max} bytes, got {value}")]
    InvalidBatchLimit { value: u64, max: u64 },
}

/// Validated adopted ACP session ID (`adopted:<uuid>`).
///
/// The backing `Uuid` makes persistence filenames (`<uuid>.json`) safe by
/// construction and prevents path traversal when indexing the adopted store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AdoptedSessionId(Uuid);

impl AdoptedSessionId {
    /// Mint a fresh random adopted session ID.
    #[must_use]
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4())
    }

    /// Construct from an already-parsed UUID.
    #[must_use]
    pub const fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    /// Parse `adopted:<uuid>`, rejecting missing prefixes, extra characters,
    /// path separators, or malformed UUIDs.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let uuid_part = raw
            .strip_prefix(ADOPTED_SESSION_PREFIX)
            .ok_or(DomainError::InvalidAdoptedSessionId)?;
        let uuid = Uuid::parse_str(uuid_part).map_err(|_| DomainError::InvalidAdoptedSessionId)?;
        Ok(Self(uuid))
    }

    /// Underlying UUID.
    #[must_use]
    pub const fn uuid(self) -> Uuid {
        self.0
    }

    /// Canonical wire string `adopted:<uuid>`.
    #[must_use]
    pub fn as_wire_string(self) -> String {
        format!("{ADOPTED_SESSION_PREFIX}{}", self.0)
    }

    /// Safe single-component JSON filename (`<uuid>.json`).
    #[must_use]
    pub fn filename(self) -> String {
        format!("{}.json", self.0)
    }

    /// Convert to the ACP wire [`SessionId`].
    #[must_use]
    pub fn to_acp_session_id(self) -> SessionId {
        SessionId::new(self.as_wire_string())
    }
}

impl fmt::Display for AdoptedSessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ADOPTED_SESSION_PREFIX}{}", self.0)
    }
}

impl FromStr for AdoptedSessionId {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for AdoptedSessionId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<AdoptedSessionId> for String {
    fn from(value: AdoptedSessionId) -> Self {
        value.as_wire_string()
    }
}

/// Non-empty, control-character-free identifier for primary ACP sessions.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct NonEmptyId(String);

impl NonEmptyId {
    /// Validate that `raw` is non-empty and free of control characters.
    pub fn try_new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let value = raw.into();
        if value.is_empty() || value.chars().any(char::is_control) {
            return Err(DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NonEmptyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for NonEmptyId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<NonEmptyId> for String {
    fn from(value: NonEmptyId) -> Self {
        value.0
    }
}

/// Namespaced ACP session identifier routed by [`crate::mux::MuxRouter`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AcpSessionId {
    /// Session owned in-process by `AdoptedSessionManager`.
    Adopted(AdoptedSessionId),
    /// Session owned by the primary ACP subprocess.
    Primary(NonEmptyId),
}

impl AcpSessionId {
    /// Classify a raw wire session ID into either the adopted or primary
    /// namespace. Any `adopted:`-prefixed string with an invalid UUID is
    /// rejected rather than falling through to primary!
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        if raw.starts_with(ADOPTED_SESSION_PREFIX) {
            return AdoptedSessionId::parse(raw).map(Self::Adopted);
        }
        NonEmptyId::try_new(raw).map(Self::Primary)
    }

    #[must_use]
    pub const fn is_adopted(&self) -> bool {
        matches!(self, Self::Adopted(_))
    }

    #[must_use]
    pub const fn adopted_id(&self) -> Option<AdoptedSessionId> {
        match self {
            Self::Adopted(id) => Some(*id),
            Self::Primary(_) => None,
        }
    }
}

impl fmt::Display for AcpSessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Adopted(id) => write!(f, "{id}"),
            Self::Primary(id) => write!(f, "{id}"),
        }
    }
}

/// Monotonic agent->client JSON-RPC request ID minted for adopted sessions
/// (`macrod-adopted-<n>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdoptedRequestId(u64);

impl AdoptedRequestId {
    #[must_use]
    pub const fn new(seq: u64) -> Self {
        Self(seq)
    }

    #[must_use]
    pub const fn sequence(self) -> u64 {
        self.0
    }

    /// Encode as an ACP JSON-RPC [`RequestId`].
    #[must_use]
    pub fn to_request_id(self) -> RequestId {
        RequestId::Str(format!("{ADOPTED_REQUEST_PREFIX}{}", self.0))
    }

    /// Parse back from an ACP JSON-RPC [`RequestId`], returning `None` for any
    /// request ID belonging to the primary subprocess.
    #[must_use]
    pub fn from_request_id(id: &RequestId) -> Option<Self> {
        let RequestId::Str(text) = id else {
            return None;
        };
        let rest = text.strip_prefix(ADOPTED_REQUEST_PREFIX)?;
        let seq = rest.parse::<u64>().ok()?;
        Some(Self(seq))
    }

    /// Whether `id` belongs to the adopted request namespace.
    #[must_use]
    pub fn is_adopted_request_id(id: &RequestId) -> bool {
        matches!(id, RequestId::Str(text) if text.starts_with(ADOPTED_REQUEST_PREFIX))
    }
}

impl fmt::Display for AdoptedRequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ADOPTED_REQUEST_PREFIX}{}", self.0)
    }
}

/// Validated single-component native session identifier (path-traversal-proof).
///
/// Enforces at construction and deserialization that the identifier cannot
/// escape a transcript directory via `..`, `/`, `\`, NUL bytes, control
/// characters, Windows drive prefixes (`C:\...`), or excessive length.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct NativeSessionId(String);

impl NativeSessionId {
    /// Validate `raw` as a single safe filename component.
    pub fn try_new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let value = raw.into();
        if value.is_empty()
            || value.len() > MAX_NATIVE_SESSION_ID_LEN
            || value == "."
            || value == ".."
            || value.contains(['/', '\\', '\0', ':'])
            || value.chars().any(char::is_control)
        {
            return Err(DomainError::InvalidNativeSessionId);
        }
        let mut components = Path::new(&value).components();
        let is_single_normal =
            matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
        if !is_single_normal {
            return Err(DomainError::InvalidNativeSessionId);
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NativeSessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for NativeSessionId {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl TryFrom<String> for NativeSessionId {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<NativeSessionId> for String {
    fn from(value: NativeSessionId) -> Self {
        value.0
    }
}

/// Validated terminal, pane, or Herdr agent address (e.g. `t7`, `w1:p2`,
/// `%42`, `macro-<12hex>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TerminalAddress(String);

impl TerminalAddress {
    /// Validate that `raw` is 1..=128 printable ASCII non-whitespace chars
    /// and does not start with `'-'` (preventing CLI flag injection).
    pub fn try_new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let value = raw.into();
        if value.is_empty()
            || value.len() > MAX_TERMINAL_ADDRESS_LEN
            || value.starts_with('-')
            || !value.chars().all(|ch| ch.is_ascii_graphic())
        {
            return Err(DomainError::InvalidTerminalAddress);
        }
        Ok(Self(value))
    }

    /// Derive a deterministic Herdr agent name (`macro-<12alnum>`) from a
    /// session ID (`[a-z][a-z0-9_-]{0,31}`).
    #[must_use]
    pub fn for_session(session_id: &str) -> Self {
        let short: String = session_id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(12)
            .collect::<String>()
            .to_ascii_lowercase();
        Self(format!("macro-{short}"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TerminalAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for TerminalAddress {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl TryFrom<String> for TerminalAddress {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<TerminalAddress> for String {
    fn from(value: TerminalAddress) -> Self {
        value.0
    }
}
