//! Where the work a session was asked to do stands, as its own agent reports it.
//!
//! A turn ending says only that the agent's reply finished; the agent reports whether the work
//! itself is still going, waiting on the person, or done. Reports are append only: every one adds
//! a row, and the latest is the session's work status.

use std::pin::Pin;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::Instrument;

use super::error::{AgentSessionError, Result};
use super::model::AgentSessionId;
use super::ports::AgentSessionRealtime;

#[cfg(test)]
mod test;

/// Where the requested work stands.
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
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum WorkStatus {
    /// The agent is doing the requested work.
    Working,
    /// The agent cannot go on without the person.
    NeedsYou,
    /// Everything asked is finished and checked.
    Done,
}

/// A session's work status and when its agent reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorkStatusReport {
    /// The reported status.
    pub status: WorkStatus,
    /// When it was reported.
    pub at: DateTime<Utc>,
}

/// Report a session's work status. Callers resolve the session from the session's own
/// credential: nothing else may report for it.
pub trait SessionWorkStatus: Send + Sync {
    /// Append `status` as the session's latest work status, even when it is unchanged.
    fn append_status<'a>(
        &'a self,
        session: AgentSessionId,
        status: WorkStatus,
    ) -> Pin<Box<dyn Future<Output = Result<WorkStatusReport>> + Send + 'a>>;
}

/// The append-only store of work status reports.
pub trait SessionWorkStatusRepo: Send + Sync {
    /// Append a report for an existing session; [`AgentSessionError::NotFound`] when there is no
    /// such session.
    fn append_work_status(
        &self,
        session: AgentSessionId,
        status: WorkStatus,
    ) -> impl Future<Output = Result<WorkStatusReport>> + Send;

    /// The session's latest report, if its agent made any.
    fn latest_work_status(
        &self,
        session: AgentSessionId,
    ) -> impl Future<Output = Result<Option<WorkStatusReport>>> + Send;
}

/// Work status reports over the session store and its realtime publisher.
pub struct SessionWorkStatusService<R, Rt> {
    repo: R,
    realtime: Rt,
}

impl<R, Rt> SessionWorkStatusService<R, Rt> {
    /// Build the service over the same store and publisher as session metadata.
    pub fn new(repo: R, realtime: Rt) -> Self {
        Self { repo, realtime }
    }
}

impl<R, Rt> SessionWorkStatus for SessionWorkStatusService<R, Rt>
where
    R: SessionWorkStatusRepo,
    Rt: AgentSessionRealtime + Send + Sync,
{
    fn append_status<'a>(
        &'a self,
        session: AgentSessionId,
        status: WorkStatus,
    ) -> Pin<Box<dyn Future<Output = Result<WorkStatusReport>> + Send + 'a>> {
        let span = tracing::info_span!(
            "agent.session.append_status",
            agent.session.id = %session,
            agent.session.work_status = %status,
            outcome = tracing::field::Empty,
        );
        Box::pin(
            async move {
                let result = self.repo.append_work_status(session, status).await;
                match &result {
                    Ok(_) => {
                        tracing::Span::current().record("outcome", "appended");
                        // Persistence is authoritative; viewers refetch on reconnect.
                        if let Err(error) = self.realtime.publish_updated(session).await {
                            tracing::warn!(?error, "could not publish session work status");
                        }
                    }
                    Err(error) => {
                        let outcome = if matches!(error, AgentSessionError::NotFound(_)) {
                            "rejected"
                        } else {
                            "failed"
                        };
                        tracing::Span::current().record("outcome", outcome);
                        tracing::warn!(?error, "could not append session work status");
                    }
                }
                result
            }
            .instrument(span),
        )
    }
}
