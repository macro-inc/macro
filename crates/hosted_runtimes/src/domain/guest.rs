//! The teammate guest daemon's credential and its socket's presence
//! (`docs/design/teammates-control-plane.md`, "The teammate guest daemon").
//!
//! An agent computer's enrollment carries a one-time [`GuestSecret`]; the
//! daemon trades it, once per enrollment generation, for a [`GuestCredential`]
//! (`mgc_…`) it dials `GET /computers/guest/ws` with. The harness stores only
//! hashes. A claim of a newer generation revokes the older credentials, and so
//! does destroying the computer. The socket records presence and the hello's
//! facts, and is an agent computer's presence in its lifecycle
//! (`GuestConnected`, `GuestDisconnected`). [`command`]
//! sends the guest commands and records their outcomes.

use std::collections::HashSet;
use std::time::Duration;

use teammate_guest_protocol::frame::{Hello, PROTOCOL_VERSION};
use uuid::Uuid;

use crate::domain::enrollment::{EnrollmentGeneration, GuestSecret};
use crate::domain::ids::ComputerId;

pub mod command;
#[cfg(test)]
mod test;

/// How long a guest has after the upgrade to send its hello.
pub const HELLO_DEADLINE: Duration = Duration::from_secs(10);
/// How often each side pings.
pub const GUEST_HEARTBEAT: Duration = Duration::from_secs(15);
/// How long a side hears nothing before it closes the socket.
pub const GUEST_SILENCE: Duration = Duration::from_secs(45);
/// How long a socket's presence row counts as live without a renewal.
pub const GUEST_CONNECTION_LEASE: Duration = Duration::from_secs(30);
/// How often a replica renews the presence of the sockets it holds, and
/// checks their credentials are still good.
pub const GUEST_CONNECTION_RENEW_EVERY: Duration = Duration::from_secs(10);

const CREDENTIAL_SCHEME: &str = "mgc_";
const CREDENTIAL_PREFIX_CHARS: usize = 12;
const CREDENTIAL_SECRET_BYTES: usize = 32;

/// SHA-256 of `text`'s UTF-8 bytes.
pub(crate) fn sha256(text: &str) -> [u8; 32] {
    <sha2::Sha256 as sha2::Digest>::digest(text.as_bytes()).into()
}

/// Whether `text` is exactly `length` lowercase hex characters.
pub(crate) fn is_lower_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.chars().all(is_lower_hex_digit)
}

fn is_lower_hex_digit(character: char) -> bool {
    character.is_ascii_digit() || ('a'..='f').contains(&character)
}

/// A computer credential as the guest presents it:
/// `mgc_<12 hex>_<64 hex>`. Exposed only explicitly and wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct GuestCredential(String);

/// A bearer value that is not a guest credential.
#[derive(Debug, thiserror::Error)]
#[error("not a guest credential")]
pub struct InvalidGuestCredential;

impl GuestCredential {
    /// A fresh random credential.
    pub fn generate() -> Self {
        let mut bytes = zeroize::Zeroizing::new([0_u8; CREDENTIAL_SECRET_BYTES]);
        rand::RngCore::fill_bytes(&mut rand::rng(), bytes.as_mut_slice());
        let secret = zeroize::Zeroizing::new(hex::encode(bytes.as_slice()));
        let prefix = &secret[..CREDENTIAL_PREFIX_CHARS];
        Self(format!("{CREDENTIAL_SCHEME}{prefix}_{}", secret.as_str()))
    }

    /// Read a presented credential, refusing anything not of its shape.
    pub fn parse(raw: &str) -> Result<Self, InvalidGuestCredential> {
        use nom::Parser;
        use nom::bytes::complete::{tag, take_while_m_n};
        use nom::combinator::eof;

        let parsed: nom::IResult<&str, _> = (
            tag(CREDENTIAL_SCHEME),
            take_while_m_n(
                CREDENTIAL_PREFIX_CHARS,
                CREDENTIAL_PREFIX_CHARS,
                is_lower_hex_digit,
            ),
            tag("_"),
            take_while_m_n(
                CREDENTIAL_SECRET_BYTES * 2,
                CREDENTIAL_SECRET_BYTES * 2,
                is_lower_hex_digit,
            ),
            eof,
        )
            .parse(raw);
        match parsed {
            Ok(_) => Ok(Self(raw.to_owned())),
            Err(_) => Err(InvalidGuestCredential),
        }
    }

    /// Expose the credential, to hand it to the guest once.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Its SHA-256, which is how it is stored and looked up.
    pub fn hash(&self) -> [u8; 32] {
        sha256(&self.0)
    }

    /// `mgc_<12 hex>`: enough to tell credentials apart, nothing to use.
    pub fn prefix(&self) -> &str {
        &self.0[..CREDENTIAL_SCHEME.len() + CREDENTIAL_PREFIX_CHARS]
    }
}

impl Drop for GuestCredential {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

impl std::fmt::Debug for GuestCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuestCredential(**redacted**)")
    }
}

/// One stored guest credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GuestCredentialId(Uuid);

impl GuestCredentialId {
    /// A new id (UUIDv7).
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }

    /// The id as stored.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// The stored form.
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// One accepted guest socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GuestConnectionId(Uuid);

impl GuestConnectionId {
    /// A new id (UUIDv7).
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }

    /// The id as stored.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// The stored form.
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl std::fmt::Display for GuestConnectionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// The harness replica holding a guest's socket: the process's replica id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HarnessReplica(Uuid);

impl HarnessReplica {
    /// The replica `id`.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// The stored form.
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// A credential as it is stored: never the credential itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCredential {
    /// Its id.
    pub id: GuestCredentialId,
    /// SHA-256 of the credential.
    pub hash: [u8; 32],
    /// `mgc_<12 hex>`.
    pub prefix: String,
}

/// A claim the store settles atomically: [`judge_claim`] on what it holds,
/// then, when granted, the claim marked, `credential` stored and the
/// computer's other credentials of this generation and older revoked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestClaim {
    /// The computer.
    pub computer_id: ComputerId,
    /// The enrollment generation claimed.
    pub generation: EnrollmentGeneration,
    /// SHA-256 of the secret presented.
    pub secret_hash: [u8; 32],
    /// The credential to store when granted.
    pub credential: StoredCredential,
}

/// What the store holds for a claim, read under the enrollment guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimFacts {
    /// The computer's current enrollment generation; none for no computer.
    pub current: Option<EnrollmentGeneration>,
    /// SHA-256 of the secret issued for the generation claimed, if any.
    pub issued: Option<[u8; 32]>,
}

/// How a claim ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ClaimVerdict {
    /// The credential is granted.
    Granted,
    /// No such computer or generation, or the secret is not its.
    WrongSecret,
    /// The computer has a newer generation.
    Superseded,
    /// The enrollment guard stayed held past the claim's lock timeout (an
    /// enrollment is being issued); nothing changed, retry.
    Busy,
}

/// Decide a claim of `generation` with a secret hashing to `presented`.
/// The right secret of the current generation is always granted, even again:
/// a guest that crashed before keeping its credential claims afresh, and the
/// secret, which only the computer reads, still proves it is that computer.
pub fn judge_claim(
    facts: &ClaimFacts,
    generation: EnrollmentGeneration,
    presented: &[u8; 32],
) -> ClaimVerdict {
    let Some(current) = facts.current else {
        return ClaimVerdict::WrongSecret;
    };
    if generation < current {
        return ClaimVerdict::Superseded;
    }
    match &facts.issued {
        Some(issued) if generation == current && issued == presented => ClaimVerdict::Granted,
        _ => ClaimVerdict::WrongSecret,
    }
}

/// Who a live credential belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestIdentity {
    /// The credential.
    pub credential: GuestCredentialId,
    /// Its computer.
    pub computer_id: ComputerId,
    /// The generation it was claimed for.
    pub generation: EnrollmentGeneration,
}

/// An accepted socket and its hello, as presence records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestConnection {
    /// The socket.
    pub id: GuestConnectionId,
    /// Who dialed.
    pub identity: GuestIdentity,
    /// The replica holding it.
    pub replica: HarnessReplica,
    /// What the guest said.
    pub hello: Hello,
}

/// A socket this replica holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveGuest {
    /// The socket.
    pub connection: GuestConnectionId,
    /// Who dialed it.
    pub identity: GuestIdentity,
}

/// Credentials, claims and the presence of guest sockets.
pub trait GuestStore: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Settle `claim` atomically, under the computer's enrollment guard.
    fn claim(
        &self,
        claim: GuestClaim,
    ) -> impl Future<Output = Result<ClaimVerdict, Self::Err>> + Send;

    /// The unrevoked credential hashing to `hash`, marked used.
    fn authenticate(
        &self,
        hash: [u8; 32],
    ) -> impl Future<Output = Result<Option<GuestIdentity>, Self::Err>> + Send;

    /// Which of `credentials` are revoked.
    fn revoked(
        &self,
        credentials: Vec<GuestCredentialId>,
    ) -> impl Future<Output = Result<Vec<GuestCredentialId>, Self::Err>> + Send;

    /// Record `connection` as its computer's socket, replacing any other.
    fn connected(
        &self,
        connection: GuestConnection,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Extend the leases of `live` held by `replica`; returns the sockets
    /// still recorded as their computer's.
    fn renew(
        &self,
        replica: HarnessReplica,
        live: Vec<(ComputerId, GuestConnectionId)>,
    ) -> impl Future<Output = Result<Vec<GuestConnectionId>, Self::Err>> + Send;

    /// Forget `connection` unless another socket replaced it; whether it
    /// was still its computer's socket.
    fn disconnected(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Why a socket is closed, as the close code the guest reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum GuestClose {
    /// The first frame was not a hello, or not this protocol's.
    Protocol,
    /// The credential was revoked, or the hello names another generation
    /// than the one it was claimed for.
    Revoked,
    /// No hello in time, or nothing heard for [`GUEST_SILENCE`].
    TimedOut,
    /// A newer socket of the same computer replaced it.
    Replaced,
}

impl GuestClose {
    /// The WebSocket close code.
    pub fn code(self) -> u16 {
        match self {
            Self::Protocol => 4400,
            Self::Revoked => 4401,
            Self::TimedOut => 4408,
            Self::Replaced => 4409,
        }
    }
}

/// Whether a hello from `identity`'s credential may open a socket: this
/// protocol, and the generation the credential was claimed for (else the
/// guest holds a credential that isn't the one it thinks, and re-claims only
/// if its enrollment is newer).
pub fn admit_hello(hello: &Hello, identity: &GuestIdentity) -> Result<(), GuestClose> {
    if hello.protocol != PROTOCOL_VERSION {
        return Err(GuestClose::Protocol);
    }
    if hello.generation != u64::from(identity.generation.get()) {
        return Err(GuestClose::Revoked);
    }
    Ok(())
}

/// A claim refused or failed.
#[derive(Debug, thiserror::Error)]
pub enum GuestClaimError {
    /// No such computer or generation, or the secret is not its.
    #[error("the claim secret is not valid")]
    WrongSecret,
    /// The computer has a newer generation.
    #[error("this enrollment is superseded")]
    Superseded,
    /// An enrollment is being issued; retry shortly.
    #[error("this computer's enrollment is busy")]
    Busy,
    /// The store failed.
    #[error("guest claim failed")]
    Internal(rootcause::Report),
}

/// What a renewal round found among this replica's sockets.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Renewal {
    /// Sockets whose credential is revoked.
    pub revoked: Vec<GuestConnectionId>,
    /// Sockets another socket of their computer replaced.
    pub replaced: Vec<GuestConnectionId>,
}

/// Claims and authenticates guests, and keeps their presence.
pub struct GuestService<Store> {
    store: Store,
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> rootcause::Report {
    rootcause::Report::new(error).into_dynamic()
}

impl<Store: GuestStore> GuestService<Store> {
    /// Over `store`.
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Trade `secret` for the computer credential of `generation`.
    #[tracing::instrument(
        name = "teammates.guest.claim",
        skip_all,
        fields(computer_id = %computer_id, generation, outcome = tracing::field::Empty)
    )]
    pub async fn claim(
        &self,
        computer_id: ComputerId,
        generation: u64,
        secret: &GuestSecret,
    ) -> Result<GuestCredential, GuestClaimError> {
        // Generations are u32; a larger one names no enrollment.
        let Ok(generation) = u32::try_from(generation).map(EnrollmentGeneration::new) else {
            tracing::Span::current().record("outcome", "wrong_secret");
            return Err(GuestClaimError::WrongSecret);
        };
        let credential = GuestCredential::generate();
        let verdict = self
            .store
            .claim(GuestClaim {
                computer_id,
                generation,
                secret_hash: secret.hash(),
                credential: StoredCredential {
                    id: GuestCredentialId::generate(),
                    hash: credential.hash(),
                    prefix: credential.prefix().to_owned(),
                },
            })
            .await
            .map_err(|error| GuestClaimError::Internal(internal(error)))?;
        tracing::Span::current().record("outcome", <&str>::from(verdict));
        match verdict {
            ClaimVerdict::Granted => Ok(credential),
            ClaimVerdict::WrongSecret => Err(GuestClaimError::WrongSecret),
            ClaimVerdict::Superseded => Err(GuestClaimError::Superseded),
            ClaimVerdict::Busy => Err(GuestClaimError::Busy),
        }
    }

    /// Who `credential` belongs to, if it is live.
    pub async fn authenticate(
        &self,
        credential: &GuestCredential,
    ) -> Result<Option<GuestIdentity>, rootcause::Report> {
        self.store
            .authenticate(credential.hash())
            .await
            .map_err(internal)
    }

    /// Record an admitted socket.
    pub async fn connected(&self, connection: GuestConnection) -> Result<(), rootcause::Report> {
        self.store.connected(connection).await.map_err(internal)
    }

    /// Forget a closed socket; whether it was still its computer's socket
    /// (a socket another one replaced was not).
    pub async fn disconnected(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
    ) -> Result<bool, rootcause::Report> {
        self.store
            .disconnected(computer_id, connection)
            .await
            .map_err(internal)
    }

    /// Renew the presence of `live`, held by `replica`, and say which of
    /// them must close: revoked first, then replaced.
    pub async fn renew(
        &self,
        replica: HarnessReplica,
        live: &[LiveGuest],
    ) -> Result<Renewal, rootcause::Report> {
        if live.is_empty() {
            return Ok(Renewal::default());
        }
        let renewed: HashSet<GuestConnectionId> = self
            .store
            .renew(
                replica,
                live.iter()
                    .map(|guest| (guest.identity.computer_id, guest.connection))
                    .collect(),
            )
            .await
            .map_err(internal)?
            .into_iter()
            .collect();
        let revoked: HashSet<GuestCredentialId> = self
            .store
            .revoked(live.iter().map(|guest| guest.identity.credential).collect())
            .await
            .map_err(internal)?
            .into_iter()
            .collect();

        let mut renewal = Renewal::default();
        for guest in live {
            if revoked.contains(&guest.identity.credential) {
                renewal.revoked.push(guest.connection);
            } else if !renewed.contains(&guest.connection) {
                renewal.replaced.push(guest.connection);
            }
        }
        Ok(renewal)
    }
}
