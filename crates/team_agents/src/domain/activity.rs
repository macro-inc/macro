//! An agent teammate's live status line: a short present-tense line saying
//! what it is doing, written by the agent and shown under its screen viewer
//! and in the header of a 1:1 direct message with it.
//!
//! The agent reports its line with its own API key and learns whether
//! anyone watches (its screen, or a 1:1 direct message with it), so it only
//! composes a line someone will see. A changed line is stored once per
//! agent; its store tells every replica ([`ActivityChanges`]), whose screen
//! sockets pass it on, and the report pushes it to the people who have a
//! 1:1 direct message with the agent open.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::StreamExt as _;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Longest status line, in characters.
pub const MAX_LINE_CHARS: usize = 80;

/// How many 1:1 direct messages' viewers are looked up at once.
const VIEWER_LOOKUPS_IN_FLIGHT: usize = 8;

/// How long an unchanged report answers who watched at the last report
/// that looked, instead of looking again.
pub const WATCHING_REUSED_FOR: Duration = Duration::from_secs(3);

/// How long an agent's 1:1 direct messages are kept before they are read
/// again; a new one is seen within it.
pub const DIRECT_MESSAGES_KEPT_FOR: Duration = Duration::from_secs(60);

/// Whether the agent is at work or waiting.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::AsRefStr,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "inbound", schema(as = TeamAgentActivityKind))]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "text", rename_all = "snake_case")
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ActivityKind {
    /// A wake is running.
    Working,
    /// No wake is running.
    Idle,
}

/// Why a status line was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidActivityLine {
    /// Nothing is left after trimming.
    #[error("the line is empty")]
    Empty,
    /// More than [`MAX_LINE_CHARS`] characters after trimming.
    #[error("the line is longer than {MAX_LINE_CHARS} characters")]
    TooLong,
    /// A control character (a newline, say).
    #[error("the line has a control character")]
    ControlCharacter,
}

/// A status line: trimmed, 1 to [`MAX_LINE_CHARS`] characters, no control
/// characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ActivityLine(String);

impl ActivityLine {
    /// Trim `value` and check it.
    pub fn try_new(value: &str) -> Result<Self, InvalidActivityLine> {
        let line = value.trim();
        if line.is_empty() {
            return Err(InvalidActivityLine::Empty);
        }

        if line.chars().count() > MAX_LINE_CHARS {
            return Err(InvalidActivityLine::TooLong);
        }

        if line.chars().any(char::is_control) {
            return Err(InvalidActivityLine::ControlCharacter);
        }

        Ok(Self(line.to_owned()))
    }

    /// Borrow the line.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ActivityLine {
    type Error = InvalidActivityLine;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(&value)
    }
}

impl From<ActivityLine> for String {
    fn from(line: ActivityLine) -> Self {
        line.0
    }
}

/// The agent's last status line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "inbound", schema(as = TeamAgentActivity))]
pub struct Activity {
    /// What the agent is doing, in at most eight words.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub line: ActivityLine,
    /// Whether a wake is running.
    pub kind: ActivityKind,
    /// When the line was written.
    pub at: DateTime<Utc>,
    /// Until when the agent listens to its computer's sound, while a
    /// listening session runs: every viewer shows it listening until then.
    /// An agent that stops reporting stops showing as listening on its own.
    #[serde(
        rename = "listeningUntil",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub listening_until: Option<DateTime<Utc>>,
}

/// An agent's changed line, as every replica hears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityChange {
    /// The agent.
    pub user_id: MacroUserIdStr<'static>,
    /// Its new line.
    pub activity: Activity,
    /// W3C context of the span that relayed it, so whatever shows the line
    /// joins the report's trace. In the notification it is the report's.
    #[serde(default)]
    pub traceparent: Option<String>,
}

/// What the agent reports: a line to show, or only the question of who
/// watches (`line: None` writes nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityReport {
    /// The line, when there is one to write.
    pub line: Option<ActivityLine>,
    /// Whether a wake is running.
    pub kind: ActivityKind,
    /// The end of the listening session running now, if one is.
    pub listening_until: Option<DateTime<Utc>>,
}

/// Who sees the agent's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watching {
    /// Someone has the agent's screen open.
    pub screen: bool,
    /// Someone other than the agent has a 1:1 direct message with it open.
    pub dm: bool,
}

impl Watching {
    /// Whether anyone sees the line.
    pub fn watched(self) -> bool {
        self.screen || self.dm
    }
}

/// What a report did, for its caller's span: counts and outcomes only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reported {
    /// Who sees the line.
    pub watching: Watching,
    /// Whether the stored line or kind changed.
    pub changed: bool,
    /// The agent's 1:1 direct messages looked at.
    pub dm_channels: usize,
    /// Direct messages whose viewers couldn't be read; counted as unwatched.
    pub failed_lookups: usize,
    /// Direct messages the changed line was pushed to, in one batch.
    pub pushed: usize,
    /// Whether that batch failed.
    pub push_failed: bool,
    /// Whether the answer is the one a report a moment ago computed: an
    /// unchanged line within [`WATCHING_REUSED_FOR`] looks nothing up.
    pub reused: bool,
}

/// A changed line, pushed to the people viewing one of the agent's 1:1
/// direct messages: realtime message `team_agent_activity`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "inbound", schema(as = TeamAgentActivityPush))]
pub struct DmActivity {
    /// The agent (its user id, the team agent's id).
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub team_agent_id: MacroUserIdStr<'static>,
    /// The direct message.
    pub channel_id: Uuid,
    /// The new line.
    pub activity: Activity,
}

/// A changed line and the people viewing one direct message, who get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmPush {
    /// The direct message's viewers, the agent left out.
    pub users: Vec<MacroUserIdStr<'static>>,
    /// What they get.
    pub activity: DmActivity,
}

/// What every replica hears about agents' lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivityEvent {
    /// An agent's line changed.
    Changed(ActivityChange),
    /// Changes may have been missed (the listener reconnected): read the
    /// lines shown again.
    Resync,
}

/// Why a report failed.
#[derive(Debug, thiserror::Error)]
pub enum ActivityError {
    /// Storage or a lookup failed.
    #[error("agent activity failed: {0:?}")]
    Internal(rootcause::Report),
}

/// The agents' lines, one row per agent.
pub trait ActivityStore: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Store the agent's line, kind and listening session unless they are
    /// what is stored, and tell every replica. The stored activity when it
    /// changed.
    fn write(
        &self,
        agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: ActivityKind,
        listening_until: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<Option<Activity>, Self::Err>> + Send;

    /// The agent's last line, if it ever wrote one.
    fn read(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Activity>, Self::Err>> + Send;
}

/// Changed lines from every replica.
pub trait ActivityChanges: Send + Sync + 'static {
    /// Every change from now on. A lagging receiver, or one told
    /// [`ActivityEvent::Resync`], reads again what it shows.
    fn subscribe(&self) -> tokio::sync::broadcast::Receiver<ActivityEvent>;
}

/// The agent's 1:1 direct messages and who has each open: the people a
/// teammate's live updates (its line, its tasks) reach.
pub trait DirectMessageViewers: Send + Sync + 'static {
    /// Lookup or delivery failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The agent's 1:1 direct messages (it and one other member), a bounded
    /// number of them. The reports keep the answer for
    /// [`DIRECT_MESSAGES_KEPT_FOR`].
    fn direct_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// The users who have the direct message open now.
    fn viewers(
        &self,
        channel: Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// Who watches the agent, and how to reach them.
pub trait ActivityAudience: DirectMessageViewers {
    /// Whether someone has the screen of the team's computer that runs the
    /// agent open.
    fn screen_watched(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Push the changed line to every direct message's viewers, in one
    /// call.
    fn push(&self, pushes: Vec<DmPush>) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Reports from agents.
pub struct ActivityReports<Store, Audience> {
    store: Store,
    audience: Audience,
    /// Per agent: who watched at the last report that looked, and when.
    watching: Mutex<HashMap<MacroUserIdStr<'static>, (Instant, Watching)>>,
    /// Per agent: its 1:1 direct messages, and when they were read.
    direct_messages: Mutex<HashMap<MacroUserIdStr<'static>, (Instant, Vec<Uuid>)>>,
}

impl<Store: ActivityStore, Audience: ActivityAudience> ActivityReports<Store, Audience> {
    /// Build on storage and the audience.
    pub fn new(store: Store, audience: Audience) -> Self {
        Self {
            store,
            audience,
            watching: Mutex::default(),
            direct_messages: Mutex::default(),
        }
    }

    /// Store the agent's line when it changed, push a changed line to the
    /// viewers of its 1:1 direct messages, and say who watches. An
    /// unchanged report within [`WATCHING_REUSED_FOR`] of one that looked
    /// answers what that one found, so a chatty agent costs one write.
    pub async fn report(
        &self,
        agent: &MacroUserIdStr<'static>,
        team_id: Uuid,
        report: ActivityReport,
    ) -> Result<Reported, ActivityError> {
        let changed = match &report.line {
            Some(line) => self
                .store
                .write(agent, line, report.kind, report.listening_until)
                .await
                .map_err(internal)?,
            None => None,
        };

        if changed.is_none()
            && let Some(watching) = recent(&self.watching, agent, WATCHING_REUSED_FOR)
        {
            return Ok(Reported {
                watching,
                changed: false,
                dm_channels: 0,
                failed_lookups: 0,
                pushed: 0,
                push_failed: false,
                reused: true,
            });
        }

        let screen = self
            .audience
            .screen_watched(team_id, agent)
            .await
            .map_err(internal)?;
        let channels = self.direct_messages(agent).await?;

        let viewed = viewed_direct_messages(&self.audience, &channels, agent).await;

        let mut reported = Reported {
            watching: Watching { screen, dm: false },
            changed: changed.is_some(),
            dm_channels: channels.len(),
            failed_lookups: 0,
            pushed: 0,
            push_failed: false,
            reused: false,
        };
        let mut pushes = Vec::new();
        for (channel, viewers) in viewed {
            let Some(viewers) = viewers else {
                reported.failed_lookups += 1;
                continue;
            };
            if viewers.is_empty() {
                continue;
            }
            reported.watching.dm = true;

            if let Some(activity) = &changed {
                pushes.push(DmPush {
                    users: viewers,
                    activity: DmActivity {
                        team_agent_id: agent.clone(),
                        channel_id: channel,
                        activity: activity.clone(),
                    },
                });
            }
        }

        // A failed push is logged, not answered: the line is stored, and
        // the viewers get it on their next load.
        if !pushes.is_empty() {
            let count = pushes.len();
            match self.audience.push(pushes).await {
                Ok(()) => reported.pushed = count,
                Err(error) => {
                    tracing::warn!(error = ?error, "could not push an agent's line");
                    reported.push_failed = true;
                }
            }
        }

        remember(
            &self.watching,
            agent,
            reported.watching,
            WATCHING_REUSED_FOR,
        );
        Ok(reported)
    }

    /// The agent's 1:1 direct messages, read at most every
    /// [`DIRECT_MESSAGES_KEPT_FOR`]: the read grows with the agent's
    /// memberships, the reports come every few seconds.
    async fn direct_messages(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<Uuid>, ActivityError> {
        if let Some(channels) = recent(&self.direct_messages, agent, DIRECT_MESSAGES_KEPT_FOR) {
            return Ok(channels);
        }

        let channels = self
            .audience
            .direct_messages(agent)
            .await
            .map_err(internal)?;
        remember(
            &self.direct_messages,
            agent,
            channels.clone(),
            DIRECT_MESSAGES_KEPT_FOR,
        );
        Ok(channels)
    }
}

/// Each direct message's viewers, the agent itself left out, a few looked up
/// at once; `None` when they couldn't be read, which counts the direct
/// message as unwatched: one failing channel never fails the caller.
pub(crate) async fn viewed_direct_messages<Audience: DirectMessageViewers>(
    audience: &Audience,
    channels: &[Uuid],
    agent: &MacroUserIdStr<'_>,
) -> Vec<(Uuid, Option<Vec<MacroUserIdStr<'static>>>)> {
    let lookups: Vec<_> = channels
        .iter()
        .map(|channel| viewers_besides(audience, *channel, agent))
        .collect();
    futures::stream::iter(lookups)
        .buffer_unordered(VIEWER_LOOKUPS_IN_FLIGHT)
        .collect()
        .await
}

async fn viewers_besides<Audience: DirectMessageViewers>(
    audience: &Audience,
    channel: Uuid,
    agent: &MacroUserIdStr<'_>,
) -> (Uuid, Option<Vec<MacroUserIdStr<'static>>>) {
    let viewers = match audience.viewers(channel).await {
        Ok(viewers) => Some(
            viewers
                .into_iter()
                .filter(|viewer| viewer != agent)
                .collect(),
        ),
        Err(error) => {
            tracing::warn!(error = ?error, "could not read a direct message's viewers");
            None
        }
    };
    (channel, viewers)
}

/// The agent's entry in `kept` if it is younger than `fresh_for`.
fn recent<Value: Clone>(
    kept: &Mutex<HashMap<MacroUserIdStr<'static>, (Instant, Value)>>,
    agent: &MacroUserIdStr<'static>,
    fresh_for: Duration,
) -> Option<Value> {
    let kept = kept.lock().ok()?;
    let (at, value) = kept.get(agent)?;
    (at.elapsed() < fresh_for).then(|| value.clone())
}

/// Keep `value` for the agent, dropping every entry older than `fresh_for`
/// so agents that stopped reporting don't pile up.
fn remember<Value>(
    kept: &Mutex<HashMap<MacroUserIdStr<'static>, (Instant, Value)>>,
    agent: &MacroUserIdStr<'static>,
    value: Value,
    fresh_for: Duration,
) {
    let Ok(mut kept) = kept.lock() else {
        return;
    };
    kept.retain(|_, (at, _)| at.elapsed() < fresh_for);
    kept.insert(agent.clone(), (Instant::now(), value));
}

/// The current line and its changes, for the screen viewer.
pub struct ActivityFeed<Store, Changes> {
    store: Store,
    changes: Changes,
}

impl<Store: ActivityStore, Changes: ActivityChanges> ActivityFeed<Store, Changes> {
    /// Build on storage and the change listener.
    pub fn new(store: Store, changes: Changes) -> Self {
        Self { store, changes }
    }

    /// The agent's last line.
    pub async fn current(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<Activity>, ActivityError> {
        self.store.read(agent).await.map_err(internal)
    }

    /// Every changed line from now on, of every agent, and the resyncs.
    pub fn changes(&self) -> tokio::sync::broadcast::Receiver<ActivityEvent> {
        self.changes.subscribe()
    }
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> ActivityError {
    ActivityError::Internal(rootcause::Report::new(error).into_dynamic())
}
