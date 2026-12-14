//! Domain models for account managers.

#[cfg(test)]
mod test;

use std::time::Duration;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use account_manager_scope::{AccountManagerScope, ScopeSet};

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How long a request can wait for a response.
pub const RESPONSE_WINDOW: Duration = Duration::from_secs(7 * DAY.as_secs());

/// How long a legacy approval (from before approval activated grants) can
/// wait for the manager to accept it.
pub const CLAIM_WINDOW: Duration = DAY;

/// How long access lasts from its approval, or from its latest renewal.
pub const ACCESS_WINDOW: Duration = Duration::from_secs(30 * DAY.as_secs());

/// How long active access may go unused before it stops working. Mirrored by
/// the `interval '7 days'` in `macro_authorization`'s `find_owner`.
pub const IDLE_WINDOW: Duration = Duration::from_secs(7 * DAY.as_secs());

/// The window [`REQUESTS_PER_WINDOW`] counts over.
pub const REQUEST_WINDOW: Duration = HOUR;

/// How many requests one account may make in [`REQUEST_WINDOW`].
pub const REQUESTS_PER_WINDOW: u32 = 5;

/// How many open requests may wait on one account's answer at once.
pub const PENDING_PER_TARGET: u32 = 3;

/// Message tag that renders a grant's card. Mirrors `ACCOUNT_MANAGER_REQUEST_TAG`
/// in `packages/lexical-core`.
pub const CARD_TAG: &str = "m-account-manager-request";

/// One side of a grant.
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
    utoipa::ToSchema,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum AccountManagerRole {
    /// The person whose account is being managed.
    Managed,
    /// The agent account doing the managing.
    Manager,
}

/// Where a grant is in its lifecycle.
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
    utoipa::ToSchema,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum AccountManagerGrantStatus {
    /// Waiting for the side that didn't ask.
    Pending,
    /// Approved before approval activated grants, and not yet accepted by
    /// the manager. Only such legacy rows are ever `approved`.
    Approved,
    /// The side that didn't ask said no.
    Declined,
    /// The manager acts for the account.
    Active,
    /// Withdrawn, or replaced by a newer grant for the pair.
    Revoked,
    /// Nobody responded (or accepted a legacy approval) in time.
    Expired,
}

/// A request for manager access and what became of it.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerGrant {
    /// Grant id.
    pub id: Uuid,
    /// The account being managed.
    #[schema(value_type = String)]
    pub managed_user_id: MacroUserIdStr<'static>,
    /// The agent account doing the managing.
    #[schema(value_type = String)]
    pub manager_user_id: MacroUserIdStr<'static>,
    /// The side that asked.
    pub requested_by: AccountManagerRole,
    /// Lifecycle status.
    pub status: AccountManagerGrantStatus,
    /// When this stops being usable: a pending request's (or a legacy
    /// unaccepted approval's) window, or active access's absolute expiry.
    pub expires_at: Option<DateTime<Utc>>,
    /// When active access stops working if nobody uses it first; `null`
    /// unless the grant is active.
    pub idle_expires_at: Option<DateTime<Utc>>,
    /// When the request was made.
    pub created_at: DateTime<Utc>,
    /// When the request was approved.
    pub approved_at: Option<DateTime<Utc>>,
    /// When the managed account last renewed the access.
    pub renewed_at: Option<DateTime<Utc>>,
    /// When the grant became active ("active since").
    pub claimed_at: Option<DateTime<Utc>>,
    /// When the credential was last used, to the minute.
    pub last_used_at: Option<DateTime<Utc>>,
    /// What the grant reaches: the requested scopes while it is pending, the
    /// approved ones from then on. Never empty.
    #[schema(value_type = Vec<AccountManagerScope>)]
    pub scopes: ScopeSet,
    /// Who the manager is beyond its display name, filled on reads that show
    /// a grant to a person (`null` elsewhere, or once the agent left its team).
    #[serde(default)]
    pub manager_profile: Option<AccountManagerProfile>,
}

/// Who an agent teammate is, so a person can tell it apart from an account
/// that only borrowed its display name. Its address is its mailbox's, which
/// the app reads with every account's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerProfile {
    /// The team the agent is a teammate on.
    pub team_id: Uuid,
    /// That team's name.
    pub team_name: String,
    /// The account that created the agent, when it still exists.
    #[schema(value_type = Option<String>)]
    pub created_by_user_id: Option<MacroUserIdStr<'static>>,
}

/// How the caller signed in, as far as a person's decision needs to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerSignIn {
    /// A person in their own signed-in session, with no program attribution.
    PersonalSession,
    /// Anything else: an API key, an API or scoped JWT, a program's credential.
    Other,
}

impl AccountManagerGrant {
    /// The side `user` is on, or `None` when they aren't part of this grant.
    pub fn role_of(&self, user: &MacroUserIdStr<'_>) -> Option<AccountManagerRole> {
        if user.as_ref() == self.managed_user_id.as_ref() {
            return Some(AccountManagerRole::Managed);
        }

        if user.as_ref() == self.manager_user_id.as_ref() {
            return Some(AccountManagerRole::Manager);
        }

        None
    }

    /// The account that may respond: whichever side didn't ask.
    pub fn responder(&self) -> &MacroUserIdStr<'static> {
        match self.requested_by {
            AccountManagerRole::Managed => &self.manager_user_id,
            AccountManagerRole::Manager => &self.managed_user_id,
        }
    }

    /// When active access stops working unless it is used: [`IDLE_WINDOW`]
    /// after the latest of its claim, last use and renewal.
    pub fn idle_deadline(&self) -> Option<DateTime<Utc>> {
        if self.status != AccountManagerGrantStatus::Active {
            return None;
        }
        let idle_since = [self.claimed_at, self.last_used_at, self.renewed_at]
            .into_iter()
            .flatten()
            .max()?;
        Some(idle_since + IDLE_WINDOW)
    }

    /// Show the grant as it stands at `now`: a lapsed request, approval or
    /// access reads as expired before anything has written that down, and
    /// active access carries its idle deadline. Expiry is never stored for
    /// active access; the key lookup refuses it by the same rules.
    pub fn at(mut self, now: DateTime<Utc>) -> Self {
        self.idle_expires_at = self.idle_deadline();
        let lapsed = |deadline: Option<DateTime<Utc>>| deadline.is_some_and(|at| at <= now);
        let expired = match self.status {
            AccountManagerGrantStatus::Pending | AccountManagerGrantStatus::Approved => {
                lapsed(self.expires_at)
            }
            // Access from before expiry existed has no deadline: the key
            // lookup refuses it, so it reads as expired until renewed.
            AccountManagerGrantStatus::Active => {
                self.expires_at.is_none_or(|at| at <= now) || lapsed(self.idle_expires_at)
            }
            _ => false,
        };

        if expired {
            self.status = AccountManagerGrantStatus::Expired;
        }

        self
    }

    /// Whether this is access the manager claimed that has since lapsed, which
    /// the managed account can renew.
    pub fn is_renewable(&self) -> bool {
        self.status == AccountManagerGrantStatus::Expired && self.claimed_at.is_some()
    }
}

/// How many requests are already in flight around a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RequestLoad {
    /// Requests the asking account made in the last [`REQUEST_WINDOW`].
    pub recent_by_requester: u32,
    /// Open requests from anyone waiting on the other account's answer.
    pub pending_for_target: u32,
    /// The pair already has a pending request, which asking again returns.
    pub pair_pending: bool,
}

impl RequestLoad {
    /// Why a new request must wait, or `None` when it may go ahead. Asking
    /// again for the pair's pending request always goes ahead: it posts
    /// nothing new.
    pub fn refusal(&self) -> Option<&'static str> {
        if self.pair_pending {
            return None;
        }
        if self.recent_by_requester >= REQUESTS_PER_WINDOW {
            return Some("too many account manager requests in the last hour; try again later");
        }
        if self.pending_for_target >= PENDING_PER_TARGET {
            return Some(
                "this account already has too many account manager requests waiting for an answer",
            );
        }
        None
    }
}

/// Something that happened to a grant, as recorded in its history.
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
    utoipa::ToSchema,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum AccountManagerEventKind {
    /// One side asked.
    Requested,
    /// The side that didn't ask approved.
    Approved,
    /// The side that didn't ask declined.
    Declined,
    /// The manager claimed the credential.
    Claimed,
    /// Either side ended the grant.
    Revoked,
    /// A request or approval lapsed unanswered.
    Expired,
    /// A newer claim for the same pair ended this grant.
    Replaced,
    /// The person extended the grant.
    Renewed,
    /// The claimed credential made its first request.
    FirstUsed,
}

/// The kind of credential the account behind a grant change used. Recorded
/// with every grant event; mirrors `macro_authorization`'s credential kinds.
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
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ActorCredential {
    /// A personal session.
    Session,
    /// A Macro API JWT (SDK, MCP).
    MacroApiJwt,
    /// A Macro API JWT held to an agent session's or artifact's scope.
    ScopedMacroApiJwt,
    /// The account's own API key.
    UserApiKey,
    /// An account manager credential.
    AccountManager,
    /// A bot acting for the account.
    Bot,
    /// A harness acting for the account.
    Harness,
    /// An internal service acting for the account.
    Internal,
    /// Nobody: the server recorded it on its own, such as a lapsed request.
    System,
}

/// Who made a grant change.
#[derive(Debug, Clone)]
pub struct AccountManagerActor<'a> {
    /// The account that made the change.
    pub user_id: &'a MacroUserIdStr<'a>,
    /// The kind of credential it used.
    pub credential: ActorCredential,
}

/// One entry in the history of the caller's grants.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerGrantEvent {
    /// The grant it happened to.
    pub grant_id: Uuid,
    /// What happened.
    pub kind: AccountManagerEventKind,
    /// The manager, while its account exists; `null` once it is deleted.
    #[schema(value_type = Option<String>)]
    pub manager_user_id: Option<MacroUserIdStr<'static>>,
    /// Which side made the change; `null` when nobody did or someone else did.
    pub actor_role: Option<AccountManagerRole>,
    /// The kind of credential the change was made with.
    pub actor_credential: ActorCredential,
    /// For `replaced`: the grant whose claim ended this one.
    pub related_grant_id: Option<Uuid>,
    /// When it happened.
    pub occurred_at: DateTime<Utc>,
}

/// One request a manager credential made.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerRequestRecord {
    /// The HTTP method.
    pub method: String,
    /// The matched route template (`/documents/{id}`), never the URL;
    /// `null` when the request matched no route.
    pub route: Option<String>,
    /// The response status; `null` when the service didn't report one.
    pub status_code: Option<u16>,
    /// When the request was made.
    pub occurred_at: DateTime<Utc>,
}

/// Where a page of history or activity starts: strictly before this entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryCursor {
    /// The entry's time.
    pub occurred_at: DateTime<Utc>,
    /// The entry's row id, breaking ties in time.
    pub id: i64,
}

impl HistoryCursor {
    /// The opaque form handed to clients.
    pub fn encode(&self) -> String {
        format!("{}_{}", self.occurred_at.timestamp_micros(), self.id)
    }

    /// Parse a cursor from [`Self::encode`]; `None` when it isn't one.
    pub fn decode(cursor: &str) -> Option<Self> {
        let (micros, id) = cursor.split_once('_')?;
        Some(Self {
            occurred_at: DateTime::from_timestamp_micros(micros.parse().ok()?)?,
            id: id.parse().ok()?,
        })
    }
}

/// A page of entries, newest first.
#[derive(Debug, Clone)]
pub struct HistoryPage<T> {
    /// The entries.
    pub items: Vec<T>,
    /// Pass back to get the next page; `None` on the last.
    pub next_cursor: Option<HistoryCursor>,
}

/// The most entries a page holds.
pub const MAX_HISTORY_PAGE: u32 = 100;

/// What a notice tells the managed person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountManagerNoticeKind {
    /// A request was approved: the agent can now claim access.
    Approved,
    /// The agent claimed its credential.
    Claimed,
    /// The agent's credential made its first request.
    FirstUsed,
}

/// A grant event the managed person hasn't been told about yet.
#[derive(Debug, Clone)]
pub struct AccountManagerNotice {
    /// The event's row id; the notice is sent once per event.
    pub event_id: i64,
    /// The grant it happened to.
    pub grant_id: Uuid,
    /// What happened.
    pub kind: AccountManagerNoticeKind,
    /// The person to tell.
    pub managed_user_id: MacroUserIdStr<'static>,
    /// The agent.
    pub manager_user_id: MacroUserIdStr<'static>,
    /// The agent's display name, when its profile has one.
    pub manager_name: Option<String>,
}

/// The most notices one delivery pass sends.
pub const NOTICE_BATCH: u32 = 50;

/// Refusal when the managed person's team has turned account managers off.
pub const TEAM_DISABLED: &str = "Your team's admins have turned off account managers.";

/// A team admin acting on their own team, as proven by the inbound team-role
/// check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamAdmin {
    /// The admin's team.
    pub team_id: Uuid,
}

/// Account managers on a team, as its admins see them.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamAccountManagers {
    /// The team.
    pub team_id: Uuid,
    /// Whether the team's members may be managed.
    pub enabled: bool,
    /// The approved and active grants on members' accounts.
    pub grants: Vec<AccountManagerGrant>,
    /// The team's agent teammates and how many accounts each may manage.
    #[serde(default)]
    pub agents: Vec<AgentAccountManagement>,
}

/// How an agent teammate takes part in account management.
///
/// A single-account manager (the default) manages at most one account, and
/// its own account can't be managed. Multiple account management allows
/// both. A single-account manager may manage a multi-account manager's
/// account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccountManagement {
    /// The agent teammate.
    #[schema(value_type = String)]
    pub agent_user_id: MacroUserIdStr<'static>,
    /// Whether the agent may manage more than one account and have its own
    /// account managed. Off by default.
    pub multiple_account_management: bool,
    /// How many accounts the agent manages or has an open request with:
    /// active grants (lapsed ones included, which the other side can renew)
    /// and unexpired pending ones.
    pub managed_accounts: u32,
    /// How many open grants are on the agent's own account.
    pub managers: u32,
}

impl AgentAccountManagement {
    /// Why multiple account management can't be turned off now, or `None`
    /// when it can.
    pub fn turn_off_refusal(&self) -> Option<String> {
        if self.managed_accounts <= 1 && self.managers == 0 {
            return None;
        }
        let mut uses = Vec::new();
        if self.managed_accounts > 1 {
            uses.push(format!("it manages {} accounts", self.managed_accounts));
        }
        if self.managers > 0 {
            let managers = if self.managers == 1 {
                "an account manager manages its own account".to_string()
            } else {
                format!("{} account managers manage its own account", self.managers)
            };
            uses.push(managers);
        }
        Some(format!(
            "Multiple account management stays on while {}. Revoke all but one of the grants it manages and every grant on its own account first (Settings, Team, Account managers), then turn it off.",
            uses.join(" and ")
        ))
    }
}

/// Who may change an agent teammate's account management setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingAccess {
    /// The agent's owner (its creator, while on its team) or an admin or
    /// owner of its team.
    Configure,
    /// The agent itself: it may read its setting, never change it.
    ReadOwn,
    /// Anyone else, or no such agent teammate.
    None,
}

/// What changing the setting did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetAccountManagement {
    /// The setting as it now stands.
    Set(AgentAccountManagement),
    /// Turning it off was refused: the agent uses it now.
    InUse(AgentAccountManagement),
    /// No such agent teammate.
    NotFound,
}

/// A single-account rule a grant change broke, as the database refused it
/// when a concurrent change got there first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleAccountRule {
    /// A single-account manager would manage a second account.
    ManagerHasAnotherAccount,
    /// A single-account manager's own account would be managed.
    ManagedAgentIsSingle,
    /// Multiple account management was turned off while in use.
    MultipleInUse,
}

/// Refusal when a single-account manager would manage a second account.
pub const SINGLE_ACCOUNT_MANAGER: &str = "This agent is a single-account manager and already manages, or has an open request with, another account. Revoke that grant first, or have the agent's owner or a team admin turn on multiple account management for it.";

/// Refusal when the account to be managed is a single-account manager's.
pub const SINGLE_ACCOUNT_MANAGED: &str = "This agent's own account can't be managed: it is a single-account manager. Its owner or a team admin can turn on multiple account management for it, which allows both managing several accounts and being managed.";

/// Refusal when the account to be managed is an agent that isn't a teammate.
pub const AGENT_NOT_MANAGEABLE: &str = "An agent account can be managed only when it is an agent teammate with multiple account management on.";

/// Refusal when someone other than the agent's owner or a team admin changes
/// the setting.
pub const NOT_CONFIGURER: &str =
    "Only the agent's owner or an admin of its team can change its account management setting.";

/// A response to a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum AccountManagerDecision {
    /// Grant access.
    Approve,
    /// Refuse access.
    Decline,
}

/// Errors returned by the account manager service.
#[derive(Debug, thiserror::Error)]
pub enum AccountManagerError {
    /// The grant doesn't exist, or the caller isn't part of it.
    #[error("account manager grant not found")]
    NotFound,
    /// The caller is part of the grant but it isn't theirs to do this to.
    #[error("{0}")]
    Forbidden(&'static str),
    /// The grant has moved on, for example it expired or was already active.
    #[error("{0}")]
    Conflict(&'static str),
    /// The request was invalid.
    #[error("{0}")]
    BadRequest(&'static str),
    /// The operation no longer exists.
    #[error("{0}")]
    Gone(&'static str),
    /// Too many requests; try again later.
    #[error("{0}")]
    RateLimited(&'static str),
    /// A change refused by what the account uses now, said in full.
    #[error("{0}")]
    InUse(String),
    /// Any other internal error.
    #[error("internal account manager error: {0:?}")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for AccountManagerError {
    fn from(report: rootcause::Report) -> Self {
        AccountManagerError::Internal(report)
    }
}
