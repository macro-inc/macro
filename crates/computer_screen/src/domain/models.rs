//! What a screen session is made of: who may watch or drive which computer,
//! over which transport, and the driver lease.

use chrono::{DateTime, Utc};
use computer_id::ComputerId;
use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// How the screen reaches the browser.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum Transport {
    /// Raw RFB from the guest's Xvnc, drawn by noVNC.
    Vnc,
}

/// What on the agent's computer is shown.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum Surface {
    /// The agent's whole virtual desktop `:1`.
    Desktop,
}

/// What a ticket lets its holder do.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum Mode {
    /// Watch only; needs `View` on the computer.
    View,
    /// Watch, and take over when nobody else drives; needs `Manage`.
    Drive,
}

/// One authorized viewer of one computer, as a ticket records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenGrant {
    /// The computer's harness.
    pub harness_id: HarnessId,
    /// The computer.
    pub computer_id: ComputerId,
    /// The agent teammate the computer runs, if any; it is held while a
    /// person drives.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// Who watches.
    pub user_id: MacroUserIdStr<'static>,
    /// How the screen reaches them.
    pub transport: Transport,
    /// What they see first.
    pub surface: Surface,
    /// What they may do.
    pub mode: Mode,
}

/// The secret a browser presents to open the screen socket. Shown once;
/// only its hash is stored.
#[derive(Clone, PartialEq, Eq)]
pub struct TicketSecret(String);

impl TicketSecret {
    /// Wrap a ticket a caller presented.
    pub fn new(secret: String) -> Self {
        Self(secret)
    }

    /// The secret, for the one response that hands it out.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for TicketSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TicketSecret(<redacted>)")
    }
}

/// A freshly issued ticket.
#[derive(Debug, Clone)]
pub struct IssuedTicket {
    /// The secret for the socket's `ticket` query parameter.
    pub secret: TicketSecret,
    /// When it stops working.
    pub expires_at: DateTime<Utc>,
}

/// A ticket a browser used up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedeemedTicket {
    /// What it allows.
    pub grant: ScreenGrant,
    /// The W3C context of the request that issued it.
    pub traceparent: Option<String>,
}

/// One screen socket, and its audit row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(Uuid);

impl SessionId {
    /// A new, time-ordered id.
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap a stored id.
    pub const fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// The id's UUID.
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The person driving a computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    /// Their Macro user id.
    pub user_id: MacroUserIdStr<'static>,
    /// Their name, when their profile has one.
    pub name: Option<String>,
}

/// A computer's driver lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// The computer.
    pub computer_id: ComputerId,
    /// The socket that drives.
    pub session_id: SessionId,
    /// Who drives.
    pub driver: Driver,
    /// The agent held while it lasts, if the computer runs one.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// When this driver took over.
    pub started_at: DateTime<Utc>,
    /// When it lapses without input.
    pub expires_at: DateTime<Utc>,
}

impl Lease {
    /// The drive this lease belongs to: a take-over starts the lease anew,
    /// a renewal or a move to another tab of the driver keeps its start.
    pub fn drive_id(&self) -> DriveId {
        DriveId::of(self.computer_id, self.started_at)
    }

    /// Whether it still holds at `now`.
    pub fn is_live(&self, now: DateTime<Utc>) -> bool {
        self.expires_at > now
    }
}

/// A notice not yet delivered, claimed for one request: acknowledged by its
/// claim once that request succeeded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNotice {
    /// Its row and the claim on it.
    pub claim: NoticeClaim,
    /// The notice.
    pub notice: AgentNotice,
    /// The W3C traceparent of the span that recorded it (the take-over or
    /// hand-back), when one was recording.
    pub traceparent: Option<String>,
}

/// Notices [`crate::domain::service::ScreenService::wait_for_notices`]
/// claimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitedNotices {
    /// The claimed notices, oldest first; none when the wait ran out.
    pub notices: Vec<PendingNotice>,
    /// Whether it waited for a change before answering.
    pub waited: bool,
}

/// One request's claim on a notice: given back or acknowledged by it, so a
/// request whose claim ran out never gives back a later request's claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeClaim {
    /// The notice's row.
    pub id: Uuid,
    /// When the claim runs out; a later claim of the same notice always
    /// runs out later.
    pub until: DateTime<Utc>,
}

/// What the screen needs to know about a person.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Person {
    /// Their name, when their profile has one.
    pub name: Option<String>,
    /// Whether the account is an agent teammate's.
    pub is_agent: bool,
}

/// Whether a caller may use a harness's screen, as the harness decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// They may; the harness runs on this computer.
    Granted(ComputerId),
    /// They may not.
    Denied,
    /// There is no such harness.
    NotFound,
    /// The harness is not a Macro computer's.
    NotAComputer,
}

/// A request for a ticket, as the caller made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRequest {
    /// The harness whose computer to show.
    pub harness_id: HarnessId,
    /// Who asks.
    pub user_id: MacroUserIdStr<'static>,
    /// A person, or a program run with their credentials (an agent's or a
    /// routine's run).
    pub caller: Caller,
    /// How the screen reaches the browser.
    pub transport: Transport,
    /// What to show.
    pub surface: Surface,
    /// Watch or drive.
    pub mode: Mode,
}

/// What a take-over came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakeOver {
    /// The caller drives now.
    Taken(Lease),
    /// Someone else drives.
    Busy(Driver),
}

/// Why a screen socket ended; the socket's `ended` message says it too.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum EndReason {
    /// The viewer stopped it.
    Stopped,
    /// The computer is asleep, off, moving or unreachable.
    ComputerOff,
    /// The viewer lost access to the computer.
    AccessRevoked,
    /// The harness is shutting down; a new ticket reconnects.
    Shutdown,
    /// Anything else.
    Error,
    /// The viewer's tab was hidden, or said nothing, for too long; shown
    /// again, it reconnects.
    Idle,
    /// Only in the audit: the process serving the socket went away without
    /// closing its row (a crash or a redeploy). Never sent to a viewer.
    Lost,
}

/// The two notices an agent gets about its screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeName {
    /// A person took over the agent's computer; the agent is held.
    #[serde(rename = "computer.screen.takeOver")]
    TakeOver,
    /// The person handed the computer back; the agent resumes.
    #[serde(rename = "computer.screen.handBack")]
    HandBack,
}

/// A runtime notice for the agent, delivered with its next brain request
/// that succeeds. It names the driver by name only: their user id is an
/// email, which the prompt never carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentNotice {
    /// Which notice.
    pub name: NoticeName,
    /// The driver's name, when their profile has one.
    pub driver_name: Option<String>,
    /// When they took over.
    pub started_at: DateTime<Utc>,
    /// When they handed back; absent on a take-over.
    pub ended_at: Option<DateTime<Utc>>,
    /// What the driver wrote for the agent on hand-back.
    pub note: Option<String>,
    /// Why the computer came back; only on a hand-back, and absent from
    /// notices recorded before it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<HandBackReason>,
}

/// Why a drive ended with a hand-back notice, when the agent is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum HandBackReason {
    /// The driver pressed hand back.
    HandBack,
    /// The driver's socket saw no input for its idle limit.
    Idle,
    /// The lease lapsed: nobody renewed it in time, its socket closed and
    /// the grace ran out, say.
    Lapsed,
}

impl HandBackReason {
    /// Its wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HandBack => "handBack",
            Self::Idle => "idle",
            Self::Lapsed => "lapsed",
        }
    }
}

/// Who asks for a screen ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// A person, in their browser.
    Person,
    /// A program run with the person's credentials (a script, code mode).
    Program,
}

/// How a lease was let go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Release {
    /// The driver handed back, optionally with a note, from any of their
    /// sockets (the lease may have moved to another tab of theirs).
    HandBack {
        /// The user who drives.
        user_id: MacroUserIdStr<'static>,
        /// The note for the agent.
        note: Option<String>,
        /// The drive the hand-back is for, when the driver's tab named one:
        /// a tab that missed a newer drive of theirs never ends it.
        drive: Option<DriveId>,
        /// Why it is handed back, as the agent's notice says; `None` for a
        /// reason the agent has no word for (lost access, a lost freeze).
        reason: Option<HandBackReason>,
    },
    /// Nobody touched it for the idle limit, or its socket closed and the
    /// grace ran out.
    Lapsed,
    /// The take-over by `session` couldn't pause the agent, so it never
    /// started: no hand-back is recorded and its take-over notice goes.
    Refused {
        /// The socket that took over.
        session_id: SessionId,
    },
    /// The agent couldn't be kept paused mid-drive: the drive that started
    /// at `started_at` ends, with its hand-back notice.
    Unpaused {
        /// When the drive started.
        started_at: DateTime<Utc>,
    },
}

/// How a drive ended, as its audit row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr, strum::EnumString)]
#[strum(serialize_all = "camelCase")]
pub enum DriveEnd {
    /// The driver handed back.
    HandBack,
    /// The lease lapsed.
    Lapsed,
    /// The agent couldn't be paused, so the take-over was refused.
    Refused,
    /// The agent couldn't be kept paused mid-drive, so the drive ended.
    Unpaused,
}

/// How an owed thaw was settled, as its drive's audit row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "camelCase")]
pub enum ThawSettled {
    /// The guest thawed the agent (or it wasn't running).
    Thawed,
    /// A newer drive had frozen it since.
    Superseded,
    /// The guest kept failing while it ran, for longer than its own timer
    /// takes to thaw the agent.
    DeadMan,
    /// Too long ago to matter: the computer thaws itself on resume.
    Expired,
}

impl From<&Release> for DriveEnd {
    fn from(release: &Release) -> Self {
        match release {
            Release::HandBack { .. } => Self::HandBack,
            Release::Lapsed => Self::Lapsed,
            Release::Refused { .. } => Self::Refused,
            Release::Unpaused { .. } => Self::Unpaused,
        }
    }
}

/// An opaque id for one drive of a computer, from its start: what viewers
/// see as `leaseId`, and what fences the guest's freeze and thaw. Lowercase
/// hex.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DriveId(String);

impl DriveId {
    /// The drive of `computer` that started at `started_at`.
    pub fn of(computer: ComputerId, started_at: DateTime<Utc>) -> Self {
        use sha2::Digest as _;
        let mut hash = sha2::Sha256::new();
        hash.update(computer.as_uuid().as_bytes());
        hash.update(started_at.timestamp_micros().to_be_bytes());
        Self(
            hash.finalize()
                .iter()
                .take(12)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }

    /// Its hex.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A drive id a viewer sent back, if it has a drive id's shape.
    pub fn parse(value: &str) -> Option<Self> {
        let hex = value.len() == 24
            && value
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        hex.then(|| Self(value.to_owned()))
    }
}

/// A drive whose agent was not yet confirmed thawed: ended, refused or
/// lapsed, and the guest hasn't answered a thaw for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwedThaw {
    /// The drive's audit row.
    pub row: Uuid,
    /// The computer.
    pub computer_id: ComputerId,
    /// Which drive it was.
    pub drive: DriveId,
    /// When the drive ended.
    pub ended_at: DateTime<Utc>,
    /// Thaws that failed while the computer ran.
    pub failures: u32,
    /// When the first of them failed.
    pub first_failed_at: Option<DateTime<Utc>>,
}

/// How a thaw the guest answered came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thawed {
    /// The agent runs (or wasn't running).
    Running,
    /// A newer drive froze it since: this one owes nothing.
    Superseded,
}

/// Why a thaw didn't land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ThawFailed {
    /// The computer is asleep or off: it is thawed once it runs (and its own
    /// timer thaws it on resume).
    #[error("the computer isn't running")]
    NotRunning,
    /// The guest didn't answer, or couldn't thaw.
    #[error("the agent couldn't be thawed")]
    Failed,
}

/// The agent on a computer couldn't be frozen for a take-over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the agent on this computer couldn't be paused")]
pub struct AgentNotPaused;
