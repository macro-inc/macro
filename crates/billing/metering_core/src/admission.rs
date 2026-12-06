//! Admission: the facts a call is checked on, asked one at a time in the
//! gateway's order, and the typed refusal the first failing one gives.
//!
//! Facts are expensive (a key lookup, a hold, a flag, a billing snapshot) and
//! their order is observable, so the core asks for one at a time and stops at
//! the first refusal (sync-cores §3.1 rule 9). Facts gathered across asks are
//! not a snapshot: each is read when it is asked, as the gateways read them
//! today.

use ai_billing_core::AiAdmissionError;
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// One fact a call is checked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Check {
    /// Who is calling, and who pays.
    Authenticated,
    /// A person is not driving the agent's computer.
    NotHeld,
    /// Agent teammates are on for the caller.
    RolloutEnabled,
    /// The session's owner is a person who can spend credits.
    OwnerIsUser,
    /// The session's bot runs where Macro pays for its model.
    OnComputer,
    /// The wake the call names is well formed.
    WakeHeader,
    /// The request's model is on the gateway's list.
    ModelAllowed,
    /// The request keeps to the gateway's request policy.
    RequestPolicy,
    /// The gateway has a key for its provider.
    UpstreamConfigured,
    /// The payer's AI allowance admits the call.
    Allowance,
    /// The caller has a free run slot.
    RunSlot,
}

/// Who pays for a call, and who it is kept against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    /// The user billed: a session's owner, or a teammate's creator.
    pub payer: MacroUserIdStr<'static>,
    /// The agent teammate that made the call, when it is billed to `payer`.
    pub agent: Option<MacroUserIdStr<'static>>,
    /// The entity the call is recorded under (an agent session).
    pub entity: Option<uuid::Uuid>,
}

/// Why a caller could not be identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum AuthFailure {
    /// No credential was sent.
    Missing,
    /// The credential names no caller.
    Unknown,
    /// The lookup failed.
    LookupFailed,
}

/// The model a request names, as the caller sent it. Bounded, since it is
/// echoed in the refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedModel(String);

impl RequestedModel {
    /// The longest model name kept.
    pub const MAX_LEN: usize = 256;

    /// `name`, when it is non-empty and at most [`Self::MAX_LEN`] bytes.
    pub fn new(name: &str) -> Option<Self> {
        (!name.is_empty() && name.len() <= Self::MAX_LEN).then(|| Self(name.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a session's bot runs, as far as the gateway could tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Placement {
    /// Somewhere Macro pays for its model: a Macro computer or sandbox.
    Macro,
    /// Nowhere Macro pays for.
    Elsewhere,
    /// The lookup failed.
    LookupFailed,
}

/// The answer to one [`Check`], gathered by the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckAnswer {
    /// Answers [`Check::Authenticated`].
    Authenticated(Result<Subject, AuthFailure>),
    /// Answers [`Check::NotHeld`]: `Some` with seconds to wait when held.
    NotHeld(Option<u32>),
    /// Answers [`Check::RolloutEnabled`].
    RolloutEnabled(bool),
    /// Answers [`Check::OwnerIsUser`].
    OwnerIsUser(bool),
    /// Answers [`Check::OnComputer`].
    OnComputer(Placement),
    /// Answers [`Check::WakeHeader`].
    WakeHeader(bool),
    /// Answers [`Check::ModelAllowed`]: the model, when it is not allowed.
    ModelAllowed(Result<(), RequestedModel>),
    /// Answers [`Check::RequestPolicy`]: the adapter's reason, when broken.
    RequestPolicy(Result<(), &'static str>),
    /// Answers [`Check::UpstreamConfigured`].
    UpstreamConfigured(bool),
    /// Answers [`Check::Allowance`], in billing's own type.
    Allowance(Result<(), AiAdmissionError>),
    /// Answers [`Check::RunSlot`].
    RunSlot(bool),
}

impl CheckAnswer {
    /// The check this answers.
    pub fn check(&self) -> Check {
        match self {
            Self::Authenticated(_) => Check::Authenticated,
            Self::NotHeld(_) => Check::NotHeld,
            Self::RolloutEnabled(_) => Check::RolloutEnabled,
            Self::OwnerIsUser(_) => Check::OwnerIsUser,
            Self::OnComputer(_) => Check::OnComputer,
            Self::WakeHeader(_) => Check::WakeHeader,
            Self::ModelAllowed(_) => Check::ModelAllowed,
            Self::RequestPolicy(_) => Check::RequestPolicy,
            Self::UpstreamConfigured(_) => Check::UpstreamConfigured,
            Self::Allowance(_) => Check::Allowance,
            Self::RunSlot(_) => Check::RunSlot,
        }
    }

    /// The refusal this answer gives, if any.
    pub fn refusal(&self) -> Option<Refusal> {
        match self {
            Self::Authenticated(Ok(_))
            | Self::NotHeld(None)
            | Self::RolloutEnabled(true)
            | Self::OwnerIsUser(true)
            | Self::OnComputer(Placement::Macro)
            | Self::WakeHeader(true)
            | Self::ModelAllowed(Ok(()))
            | Self::RequestPolicy(Ok(()))
            | Self::UpstreamConfigured(true)
            | Self::Allowance(Ok(()))
            | Self::RunSlot(true) => None,
            Self::Authenticated(Err(failure)) => Some(Refusal::Unauthenticated(*failure)),
            Self::NotHeld(Some(retry_after)) => Some(Refusal::Held {
                retry_after: *retry_after,
            }),
            Self::RolloutEnabled(false) => Some(Refusal::AgentTeammatesOff),
            Self::OwnerIsUser(false) => Some(Refusal::OwnerNotUser),
            Self::OnComputer(placement) => Some(Refusal::NotOnComputer(*placement)),
            Self::WakeHeader(false) => Some(Refusal::BadWakeHeader),
            Self::ModelAllowed(Err(model)) => Some(Refusal::ModelNotAllowed(model.clone())),
            Self::RequestPolicy(Err(reason)) => Some(Refusal::InvalidRequest(reason)),
            Self::UpstreamConfigured(false) => Some(Refusal::NotConfigured),
            Self::Allowance(Err(error)) => Some(Refusal::Billing(*error)),
            Self::RunSlot(false) => Some(Refusal::RunSlotExhausted),
        }
    }
}

/// Why the gateway answered a call itself. The shell says it in the
/// adapter's wire dialect; the typed reason always reaches the span.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Refusal {
    /// The caller could not be identified.
    Unauthenticated(AuthFailure),
    /// A person drives the agent's computer.
    Held {
        /// Seconds to wait before retrying.
        retry_after: u32,
    },
    /// Agent teammates are off for the caller.
    AgentTeammatesOff,
    /// The session's owner cannot spend credits.
    OwnerNotUser,
    /// The session's bot runs nowhere Macro pays for.
    NotOnComputer(Placement),
    /// The named wake is malformed.
    BadWakeHeader,
    /// The model is not on the gateway's list.
    ModelNotAllowed(RequestedModel),
    /// The request breaks the gateway's policy, for the adapter's reason.
    InvalidRequest(&'static str),
    /// The gateway has no key for its provider.
    NotConfigured,
    /// Billing refused the payer, or could not be read; its code is kept.
    Billing(AiAdmissionError),
    /// The caller has no free run slot.
    RunSlotExhausted,
    /// The provider could not be reached.
    UpstreamUnreachable,
}

impl Refusal {
    /// The low-cardinality span value.
    pub fn tag(&self) -> &'static str {
        self.into()
    }

    /// Billing's stable code, for a billing refusal.
    pub fn billing_code(&self) -> Option<&'static str> {
        match self {
            Self::Billing(error) => Some(error.code()),
            _ => None,
        }
    }
}

/// The checks a gateway asks, in its order. Each check appears once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOrder(Vec<Check>);

/// A check order that names a check twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatedCheck(pub Check);

impl CheckOrder {
    /// The order `checks` are asked in.
    pub fn new(checks: Vec<Check>) -> Result<Self, RepeatedCheck> {
        let mut seen = std::collections::BTreeSet::new();
        for check in &checks {
            if !seen.insert(*check) {
                return Err(RepeatedCheck(*check));
            }
        }
        Ok(Self(checks))
    }

    /// The checks, in order.
    pub fn checks(&self) -> &[Check] {
        &self.0
    }

    /// The check asked after `check`, or the first when `None`.
    pub fn after(&self, check: Option<Check>) -> Option<Check> {
        match check {
            None => self.0.first().copied(),
            Some(check) => {
                let at = self.0.iter().position(|asked| *asked == check)?;
                self.0.get(at + 1).copied()
            }
        }
    }
}

/// Where admission stands after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// Ask this check next.
    Next(Check),
    /// Every check passed.
    Admitted,
    /// This answer refused the call.
    Refused(Refusal),
}

/// Admission after `answer` to the open check: refused by it, or on to the
/// next check in `order`, or admitted when none is left.
pub fn admit(order: &CheckOrder, answer: &CheckAnswer) -> Admission {
    if let Some(refusal) = answer.refusal() {
        return Admission::Refused(refusal);
    }
    match order.after(Some(answer.check())) {
        Some(next) => Admission::Next(next),
        None => Admission::Admitted,
    }
}
