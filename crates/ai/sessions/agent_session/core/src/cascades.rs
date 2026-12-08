//! The routine run's cascade a session's work is part of.
//!
//! A routine run's Ask AI session, and a session a run's change opened or
//! asked for a turn (an @mention, a task assignment), keep the run's cascade
//! on their source row while that turn runs, so the tokens the session's
//! work signs carry it and what that work triggers knows which run started
//! it. A person's turn clears it. An agent hop adds no depth; only a
//! routine run does.

use agent_attribution::Cascade;
use uuid::Uuid;

use crate::error::Result;

/// Stores and reads a session's cascade. `async_trait` keeps it
/// object-safe: hosts hold it as `Arc<dyn SessionCascades>`.
#[async_trait::async_trait]
pub trait SessionCascades: Send + Sync + 'static {
    /// Keep `cascade` on `session`'s source as the cascade of the turn it is
    /// running, replacing the last one; `None` clears it (a person's turn).
    /// A session with no source (an unknown origin) keeps none.
    async fn record(&self, session: Uuid, cascade: Option<Cascade>) -> Result<()>;

    /// The cascade `session`'s work is part of: `None` for a session no run
    /// opened, or one that is gone.
    async fn cascade(&self, session: Uuid) -> Result<Option<Cascade>>;
}
