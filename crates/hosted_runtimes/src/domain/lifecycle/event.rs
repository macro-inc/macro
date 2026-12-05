//! What happens to a computer (events), what may be refused (rejections), and
//! what the lifecycle asks for in return (effects and timers).

use super::*;

/// Something that happened to a computer, or something asked of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The fleet finished creating the instance and started it.
    InstanceStarted,
    /// The fleet finished stopping the instance (or created it stopped).
    InstanceStopped,
    /// A person's computer: macrod connected to the harness service.
    MacrodConnected,
    /// A person's computer: macrod disconnected.
    MacrodDisconnected,
    /// An agent teammate's computer: the teammate guest daemon's socket
    /// (`/computers/guest/ws`) was admitted on its hello.
    GuestConnected,
    /// An agent teammate's computer: the guest daemon's socket closed.
    GuestDisconnected,
    /// Timer: the computer's daemon (macrod, or the guest daemon) has been
    /// gone for [`DAEMON_GRACE`], with a fresh fleet observation.
    DaemonMissing {
        /// Guest status; None means the fleet confirmed the instance is absent.
        instance_status: Option<InstanceStatus>,
    },
    /// The guest stopped unexpectedly.
    VmCrashed,
    /// The guest no longer exists: recreate it on its host.
    InstanceLost,
    /// Timer: the backoff after a crash elapsed.
    RestartDue,
    /// The assigned host is unavailable.
    HostLost,
    /// The computer's disks moved to another host, which is now its host
    /// (`domain::moves`): a guest that ran boots there; any other stays as it is,
    /// and its next start runs there.
    Moved,
    /// Request power on.
    PowerOn,
    /// Request power off.
    PowerOff,
    /// Timer: retry a start that found the host full.
    PowerOnRetry,
    /// Another computer on the host released awake units.
    CapacityChanged,
    /// Retry a computer that gave up restarting.
    OperatorRetry,
    /// The team retried a computer that gave up. Like [`Self::OperatorRetry`],
    /// but a give-up before the computer next boots is not paged: a team
    /// retrying repeatedly must not page on-call each time.
    TeamRetry,
    /// A fleet effect failed after its retries, or for good at once; an
    /// operator looks.
    EffectFailed {
        /// What failed, as the team sees it.
        failure: Failure,
        /// The full error, for the logs and the operator page.
        reason: String,
    },
    /// Release now: destroy the guest and its disks.
    ReleaseNow,
    /// The agent teammate the computer was bought for reported itself
    /// online.
    AgentOnline,
    /// The agent teammate's hand-off ([`Effect::DeliverAgent`]) was sent.
    AgentDelivered,
    /// Timer: [`AGENT_START_DEADLINE`] after the guest daemon connected; an agent that
    /// still hasn't reported online failed its start.
    AgentStartDue,
    /// Timer: hand the agent over again, every [`AGENT_REDELIVERY`] until it
    /// reports online.
    AgentRedeliver,
}

/// Why a requested change does not apply in the computer's state. Only
/// requests are rejected; observations and timers that no longer apply are
/// ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Rejected {
    /// The computer was released.
    #[error("this computer was released")]
    Released,
    /// Only a computer that gave up restarting may be retried.
    #[error("only a failed computer can be retried")]
    NotFailed,
    /// A service-only update or its recovery currently holds the guest.
    #[error("a runtime update or recovery is holding this computer")]
    RuntimeUpdateInProgress,
    /// Only a computer whose guest exists can move to another host.
    #[error("this computer cannot move to another host now")]
    NotMovable,
}

/// Timers a computer can have pending; at most one of each kind.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::AsRefStr,
    strum::EnumString,
)]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "computer_timer_kind", rename_all = "snake_case")
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum TimerKind {
    /// Check whether the computer's daemon exceeded its connection grace
    /// period. Stored under its first name.
    #[serde(rename = "macrod_missing")]
    #[strum(serialize = "macrod_missing")]
    #[cfg_attr(feature = "outbound", sqlx(rename = "macrod_missing"))]
    DaemonMissing,
    /// Retry after the crash backoff.
    RestartDue,
    /// Retry a start blocked by host capacity.
    PowerOnRetry,
    /// Another computer on the host released awake units.
    CapacityChanged,
    /// The agent teammate's time to report online is up.
    AgentStartDue,
    /// Send the agent teammate's hand-off again.
    AgentRedeliver,
}

impl TimerKind {
    /// The event a timer delivers when it fires.
    pub fn event(self, instance_status: Option<InstanceStatus>) -> Event {
        match self {
            Self::DaemonMissing => Event::DaemonMissing { instance_status },
            Self::RestartDue => Event::RestartDue,
            Self::PowerOnRetry => Event::PowerOnRetry,
            Self::CapacityChanged => Event::CapacityChanged,
            Self::AgentStartDue => Event::AgentStartDue,
            Self::AgentRedeliver => Event::AgentRedeliver,
        }
    }
}

/// Something the lifecycle wants done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    /// Create the instance from the base image with its enrollment; start it when `start`.
    Create {
        /// Host holding the computer.
        host: HostId,
        /// Whether creation should also start the guest.
        start: bool,
        /// Enrollment generation reserved for this creation.
        generation: EnrollmentGeneration,
    },
    /// Start the guest.
    Start {
        /// Host holding the computer.
        host: HostId,
    },
    /// Shut down the guest.
    Stop {
        /// Host holding the computer.
        host: HostId,
    },
    /// Recover a crashed guest with an idempotent start.
    Restart {
        /// Host holding the computer.
        host: HostId,
    },
    /// Restart only the computer's daemon (macrod on a person's computer,
    /// the guest daemon on an agent's), preserving the guest and its
    /// sessions. Stored under its first name.
    #[serde(rename = "restart_macrod")]
    RestartDaemon {
        /// Host holding the computer.
        host: HostId,
    },
    /// Delete the guest, its root disk and its data disk.
    Destroy {
        /// Host holding the computer.
        host: HostId,
    },
    /// Delete the computer's harness and its credential.
    RevokeHarness,
    /// Fire `kind` at `at`, replacing a pending timer of that kind. Timers
    /// need no cancel: a timer that fires in a state it no longer applies to
    /// is ignored by [`transition`].
    ScheduleTimer {
        /// Timer event to deliver.
        kind: TimerKind,
        /// Time the operation takes effect.
        at: DateTime<Utc>,
    },
    /// Report a failure requiring operator attention.
    PageOperator {
        /// Reason for this decision or failure.
        reason: String,
    },
    /// Tell the buyer how first setup ended.
    NotifySetup {
        /// Ready, or why it failed.
        outcome: SetupOutcome,
    },
    /// Hand the agent teammate the computer was bought for to its connected
    /// guest daemon (`agent.deliver`), which starts it. Sent on each
    /// connection while the agent hasn't reported online.
    DeliverAgent,
    /// Take back the agent teammate a released computer was bought for, if
    /// it was bought for one: its seat, membership, keys and repository.
    UndoAgentInvite,
}

/// How a computer's first setup ended, as its buyer hears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum SetupOutcome {
    /// The computer's daemon connected for the first time. Happens once per computer.
    Ready,
    /// Setup gave up before the computer's daemon ever connected. A team retry that gives
    /// up again is a new outcome with a later `failed_at`.
    Failed {
        /// Why, as the team sees it.
        failure: Failure,
        /// When setup gave up; tells one attempt's failure from the next.
        failed_at: DateTime<Utc>,
    },
    /// Setup gave up a second time, so the computer was released and an
    /// agent teammate it was bought for taken back.
    Released {
        /// Why the last attempt failed, as the team sees it.
        failure: Failure,
        /// When it gave up.
        failed_at: DateTime<Utc>,
    },
}

impl Effect {
    /// Whether carrying it out brings a guest's memory onto its host: a
    /// started creation, a start or a crash restart. Overcommit counts these
    /// against the host until its next memory report.
    pub fn starts_guest(&self) -> bool {
        matches!(
            self,
            Self::Create { start: true, .. } | Self::Start { .. } | Self::Restart { .. }
        )
    }

    /// Which worker carries the effect out.
    pub fn worker(&self) -> EffectWorker {
        match self {
            Self::ScheduleTimer { .. } => EffectWorker::Timers,
            Self::Create { .. }
            | Self::Start { .. }
            | Self::Stop { .. }
            | Self::Restart { .. }
            | Self::RestartDaemon { .. }
            | Self::Destroy { .. }
            | Self::RevokeHarness
            | Self::PageOperator { .. }
            | Self::NotifySetup { .. }
            | Self::DeliverAgent => EffectWorker::Fleet,
            Self::UndoAgentInvite => EffectWorker::Agents,
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::AsRefStr, strum::EnumString,
)]
/// Worker responsible for an outbox action. Timer effects never reach the
/// outbox: they are stored as timers.
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum EffectWorker {
    /// Executes guest operations.
    Fleet,
    /// Takes back agent teammates; runs where the agent teammates domain is.
    Agents,
    /// Persists scheduled lifecycle events.
    Timers,
}

/// What the fleet observes about an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceStatus {
    /// Guest is running.
    Running,
    /// Guest is powered off.
    Stopped,
}
