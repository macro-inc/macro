//! A user's per-session choice of which agent session notifications they receive.
//!
//! Every kind is on until the user turns it off for that session. These
//! settings only narrow what notifies: a type turned off for the whole
//! account stays off, and muting the session
//! ([`crate::domain::item_preferences`]) still silences everything.

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
};
use strum::IntoEnumIterator;
use uuid::Uuid;

/// An agent session notification a user can turn off for one session.
///
/// Each kind is one notification event type, which is also its wire form.
/// A ping is a kind here only when it links to the session.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    strum::EnumString,
    strum::IntoStaticStr,
    strum::EnumIter,
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentSessionNotificationKind {
    /// The agent finished a turn.
    #[serde(rename = "agent_session_settled")]
    #[strum(serialize = "agent_session_settled")]
    TurnEnded,
    /// The agent stopped to ask something, including a tool call held for
    /// the owner's approval.
    #[serde(rename = "agent_session_waiting_for_input")]
    #[strum(serialize = "agent_session_waiting_for_input")]
    WaitingForInput,
    /// Someone pinged the user about the session.
    #[serde(rename = "ping")]
    #[strum(serialize = "ping")]
    Ping,
}

/// One user's settings for one session: the kinds that notify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSessionNotificationSettings {
    /// Exactly the kinds the session notifies the user about.
    pub enabled: BTreeSet<AgentSessionNotificationKind>,
}

impl Default for AgentSessionNotificationSettings {
    /// Every kind on, as for a session the user never changed.
    fn default() -> Self {
        Self {
            enabled: AgentSessionNotificationKind::iter().collect(),
        }
    }
}

impl AgentSessionNotificationSettings {
    /// Settings with these kinds off and every other on.
    pub fn with_disabled(disabled: &BTreeSet<AgentSessionNotificationKind>) -> Self {
        Self {
            enabled: AgentSessionNotificationKind::iter()
                .filter(|kind| !disabled.contains(kind))
                .collect(),
        }
    }

    /// The kinds turned off.
    pub fn disabled(&self) -> BTreeSet<AgentSessionNotificationKind> {
        AgentSessionNotificationKind::iter()
            .filter(|kind| !self.enabled.contains(kind))
            .collect()
    }

    /// Whether the user notifies for this kind.
    pub fn allows(&self, kind: AgentSessionNotificationKind) -> bool {
        self.enabled.contains(&kind)
    }
}

/// Persistence of session settings scoped to their owner.
pub trait AgentSessionNotificationSettingsRepository: Send + Sync {
    /// This user's sessions that have any kind turned off, by session.
    fn list(
        &self,
        user: MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<BTreeMap<Uuid, AgentSessionNotificationSettings>, Report>> + Send;

    /// Replace the user's settings for one session and return them. Settings
    /// with every kind on leave no row.
    fn set(
        &self,
        user: MacroUserIdStr<'_>,
        session_id: Uuid,
        settings: &AgentSessionNotificationSettings,
    ) -> impl Future<
        Output = Result<AgentSessionNotificationSettings, AgentSessionSettingsWriteError>,
    > + Send;
}

/// A write the repository could not apply.
#[derive(Debug, thiserror::Error)]
pub enum AgentSessionSettingsWriteError {
    /// The session does not exist.
    #[error("Agent session not found")]
    UnknownSession,
    /// Persistence failed.
    #[error("Could not update agent session notification settings: {0}")]
    Repository(Report),
}

/// Manages a user's own session settings; they never change another user's delivery.
#[derive(Clone)]
pub struct AgentSessionNotificationSettingsService<R> {
    repository: R,
}

impl<R: AgentSessionNotificationSettingsRepository> AgentSessionNotificationSettingsService<R> {
    /// Construct with the owning repository.
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    /// The authenticated user's sessions that have any kind turned off.
    #[tracing::instrument(skip_all, err)]
    pub async fn list(
        &self,
        user: MacroUserIdStr<'_>,
    ) -> Result<BTreeMap<Uuid, AgentSessionNotificationSettings>, Report> {
        self.repository.list(user).await
    }

    /// Choose exactly which kinds one session notifies the authenticated user about.
    #[tracing::instrument(
        skip_all,
        fields(session_id = %session_id, enabled = ?settings.enabled),
        err
    )]
    pub async fn set(
        &self,
        user: MacroUserIdStr<'_>,
        session_id: Uuid,
        settings: AgentSessionNotificationSettings,
    ) -> Result<AgentSessionNotificationSettings, AgentSessionSettingsWriteError> {
        self.repository.set(user, session_id, &settings).await
    }
}

#[cfg(test)]
mod test;
