//! The session an agent acted from, so a session its action opens can name it.

use crate::domain::error::Result;
use trigger_context::origin::{Lineage, Root};
use uuid::Uuid;

/// The session an agent invocation ran in, and where its work began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActingSession {
    /// The session.
    pub session: Uuid,
    /// The first non-agent cause of its work: its own root when an agent
    /// opened it, else whoever opened it.
    pub root: Root,
    /// How many agent sessions stand between it and its root, itself
    /// included when an agent opened it (`agent_session_source.depth`).
    pub depth: u8,
}

impl ActingSession {
    /// The lineage of work this session's agent causes.
    #[must_use]
    pub fn lineage(&self) -> Lineage {
        Lineage::Session {
            session: self.session,
            root: self.root.clone(),
        }
    }

    /// The depth of a session this one's agent opens.
    #[must_use]
    pub fn child_depth(&self) -> u8 {
        self.depth.saturating_add(1)
    }
}

/// Reads which session an agent invocation ran in.
#[cfg_attr(feature = "test-utils", mockall::automock)]
pub trait SessionLineageRepo: Send + Sync + 'static {
    /// The session behind a code-mode invocation, or `None` when no session
    /// recorded it or the session is gone.
    fn acting_session(
        &self,
        correlation: Uuid,
    ) -> impl Future<Output = Result<Option<ActingSession>>> + Send;
}
