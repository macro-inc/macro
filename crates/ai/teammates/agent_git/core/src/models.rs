//! Domain models for agent workspace repos.

use std::pin::Pin;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures::Stream;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

pub use agent_credentials::{CloneToken, RepoToken, RepoTokenHash};

/// How long a minted clone token stays usable: long enough to paste the
/// command and clone, short enough that a copied command left in a terminal
/// history is soon worthless.
pub const CLONE_TOKEN_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A stored agent repo.
#[derive(Debug, Clone)]
pub struct AgentRepo {
    /// The agent's Macro user; also the repo's identity.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The team whose admins may read the repo.
    pub team_id: Uuid,
    /// Hash of the repo token.
    pub token_hash: RepoTokenHash,
    /// Size when last measured, before a push.
    pub size_bytes: Option<u64>,
    /// When the repo was created.
    pub created_at: DateTime<Utc>,
    /// When a push was last accepted.
    pub last_push_at: Option<DateTime<Utc>>,
}

/// A repo created or re-keyed by [`crate::ports::AgentGitService::create_repo`].
#[derive(Debug, Clone)]
pub struct CreatedRepo {
    /// The agent's Macro user.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The new token; this is the only time it is readable.
    pub token: RepoToken,
}

/// Who is asking for a repo.
#[derive(Debug, Clone)]
pub enum GitCredential {
    /// A repo token (HTTP Basic password).
    RepoToken(RepoToken),
    /// A Macro user authenticated by session, JWT, or API key.
    User(MacroUserIdStr<'static>),
    /// A clone token (HTTP Basic password): reads one repo, once.
    CloneToken(CloneToken),
}

/// A clone token just minted for a team admin; the only time it is readable.
#[derive(Debug, Clone)]
pub struct MintedCloneToken {
    /// The token.
    pub token: CloneToken,
    /// When it stops working, used or not.
    pub expires_at: DateTime<Utc>,
}

/// A stored clone token, found by its digest.
#[derive(Debug, Clone)]
pub struct StoredCloneToken {
    /// The repo it reads.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The admin who minted it; it works only while they still are one.
    pub minted_by: MacroUserIdStr<'static>,
    /// When it stops working.
    pub expires_at: DateTime<Utc>,
    /// When a clone spent it.
    pub spent_at: Option<DateTime<Utc>>,
}

impl StoredCloneToken {
    /// Whether it may still start a request against `agent_user_id` at `now`.
    pub fn usable_for(&self, agent_user_id: &MacroUserIdStr<'_>, now: DateTime<Utc>) -> bool {
        self.agent_user_id.as_ref() == agent_user_id.as_ref()
            && self.spent_at.is_none()
            && now < self.expires_at
    }
}

/// What a request does to the repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitAccess {
    /// Clone or fetch.
    Read,
    /// Push.
    Push,
}

/// The two smart-HTTP git services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
pub enum GitService {
    /// Clone and fetch.
    #[strum(serialize = "git-upload-pack")]
    UploadPack,
    /// Push.
    #[strum(serialize = "git-receive-pack")]
    ReceivePack,
}

/// A smart-HTTP endpoint of one repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitEndpoint {
    /// `GET info/refs?service=…`: the ref advertisement.
    InfoRefs(GitService),
    /// `POST git-upload-pack` or `POST git-receive-pack`.
    Rpc(GitService),
}

impl GitEndpoint {
    /// The access the endpoint needs.
    pub fn access(self) -> GitAccess {
        let service = match self {
            GitEndpoint::InfoRefs(service) | GitEndpoint::Rpc(service) => service,
        };

        match service {
            GitService::UploadPack => GitAccess::Read,
            GitService::ReceivePack => GitAccess::Push,
        }
    }
}

/// A streamed request or response body.
pub type GitBody = Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>>;

/// A smart-HTTP request, stripped of transport.
pub struct GitRequest {
    /// The endpoint.
    pub endpoint: GitEndpoint,
    /// `Content-Type` of the body.
    pub content_type: Option<String>,
    /// `Content-Encoding` of the body (git gzips large fetch requests).
    pub content_encoding: Option<String>,
    /// `Git-Protocol` header (protocol v2 negotiation).
    pub git_protocol: Option<String>,
    /// The request body.
    pub body: GitBody,
}

/// The backend's answer.
pub struct GitResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response headers.
    pub headers: Vec<(String, String)>,
    /// The response body.
    pub body: GitBody,
    /// For a push the service let through: resolves once git has finished
    /// with the repository, so its new `main` can be read. The backend
    /// leaves it unset; the service sets it.
    pub pushed: Option<PushFinished>,
}

/// Resolves once a push's git process has ended, accepted or not: the
/// sender is dropped with the push's [`GitHold`].
pub struct PushFinished(tokio::sync::oneshot::Receiver<()>);

impl PushFinished {
    /// A pair: the half the hold keeps, and the half that waits.
    pub(crate) fn new() -> (tokio::sync::oneshot::Sender<()>, Self) {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        (sender, Self(receiver))
    }

    /// Waits for the push's process to end.
    pub async fn wait(self) {
        // The sender is never sent on: its drop is the signal.
        let _ = self.0.await;
    }
}

/// What a git request holds while its process runs: its process slot and,
/// for a push, the repo's lock. The backend keeps it until the process ends,
/// not until the response does: a client that stops reading cannot keep it
/// past the deadline, and one that disconnects early cannot release a lock
/// git is still writing under.
pub struct GitHold {
    _held: Box<dyn Send>,
}

impl GitHold {
    pub(crate) fn new(held: impl Send + 'static) -> Self {
        Self {
            _held: Box::new(held),
        }
    }

    /// [`GitHold::new`], for adapter tests in other crates.
    #[cfg(any(test, feature = "test-utils"))]
    #[doc(hidden)]
    pub fn for_test(held: impl Send + 'static) -> Self {
        Self::new(held)
    }
}

/// A repo the caller has been authorized for, at an access level.
///
/// Only the domain service constructs it; backends take it as proof.
#[derive(Debug, Clone)]
pub struct AuthorizedRepo {
    agent_user_id: MacroUserIdStr<'static>,
    access: GitAccess,
    max_input_size: Option<u64>,
}

impl AuthorizedRepo {
    pub(crate) fn new(
        agent_user_id: MacroUserIdStr<'static>,
        access: GitAccess,
        max_input_size: Option<u64>,
    ) -> Self {
        Self {
            agent_user_id,
            access,
            max_input_size,
        }
    }

    /// [`AuthorizedRepo::new`], for adapter tests in other crates.
    #[cfg(any(test, feature = "test-utils"))]
    #[doc(hidden)]
    pub fn for_test(
        agent_user_id: MacroUserIdStr<'static>,
        access: GitAccess,
        max_input_size: Option<u64>,
    ) -> Self {
        Self::new(agent_user_id, access, max_input_size)
    }

    /// The repo.
    pub fn agent_user_id(&self) -> &MacroUserIdStr<'static> {
        &self.agent_user_id
    }

    /// Remaining push bytes, enforced again by git after unpacking the stream.
    pub fn max_input_size(&self) -> Option<u64> {
        self.max_input_size
    }

    /// The granted access.
    pub fn access(&self) -> GitAccess {
        self.access
    }
}

/// Per-repo limits.
#[derive(Debug, Clone, Copy)]
pub struct RepoLimits {
    /// Pushes are rejected once the repo reaches this size; one push may not
    /// carry more than the remaining room.
    pub max_repo_size_bytes: u64,
    /// Bounds on the git processes requests start.
    pub git: GitProcessLimits,
}

/// Bounds on the `git http-backend` processes one replica runs, so a leaked
/// token or a flood of clones cannot exhaust it.
#[derive(Debug, Clone, Copy)]
pub struct GitProcessLimits {
    /// Git processes one replica runs at once, across every repo.
    pub max_processes: usize,
    /// Git processes one replica runs at once for one repo.
    pub max_processes_per_repo: usize,
    /// Most bytes a fetch request body (negotiation) may carry on the wire.
    pub max_fetch_request_bytes: u64,
}

impl Default for GitProcessLimits {
    fn default() -> Self {
        Self {
            max_processes: 32,
            max_processes_per_repo: 4,
            max_fetch_request_bytes: 8 * 1024 * 1024,
        }
    }
}

/// Errors from the agent git domain.
#[derive(Debug, thiserror::Error)]
pub enum AgentGitError {
    /// No repo for this agent.
    #[error("no workspace repo for this agent")]
    NotFound,
    /// The repo token did not match.
    #[error("invalid repo token")]
    InvalidToken,
    /// A clone token its holder presented that was spent or has expired.
    /// Said apart from [`AgentGitError::InvalidToken`] only to a caller
    /// who has the token, so it tells nobody else anything.
    #[error("this clone command was already used or has expired; copy a new one with Clone brain")]
    CloneTokenUsed,
    /// Authenticated, but not allowed this access.
    #[error("not allowed to {0:?} this repo")]
    Forbidden(GitAccess),
    /// The agent already has a repo for a different team.
    #[error("the agent's repo belongs to another team")]
    TeamMismatch,
    /// The repo is at its size cap.
    #[error("repo is {size_bytes} bytes, at its {limit_bytes}-byte limit")]
    RepoTooLarge {
        /// Measured size.
        size_bytes: u64,
        /// The cap.
        limit_bytes: u64,
    },
    /// Receive-pack does not accept content encodings.
    #[error("content encoding is not supported for pushes")]
    EncodedPush,
    /// Too many pushes in the current window.
    #[error("too many pushes; retry in a minute")]
    PushRateLimited,
    /// Another push or a management change holds the repo; retry shortly.
    #[error("the repository is busy; retry shortly")]
    RepoBusy,
    /// Every git process slot, for the replica or for this repo, is taken.
    #[error("too many git requests in progress; retry shortly")]
    ServerBusy,
    /// `main` has no readable `config/voice.json`.
    #[error("the agent's repo has no valid config/voice.json")]
    NoVoice,
    /// The persona seed names no creator to own the agent.
    #[error("the persona seed has no creator to own the agent")]
    MissingCreator,
    /// Anything else.
    #[error("internal error: {0}")]
    Internal(rootcause::Report),
}
