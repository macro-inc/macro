//! Where a session's reviews came from, read from the review records, so
//! the harness can tell a wake the owner's own review decision caused from
//! anyone else's.
use std::sync::Arc;

use agent_code_mode::domain::CodeModeError;
use agent_code_mode::domain::reviews::{ReviewId, ReviewStore};
use agent_harness::domain::owner_wakes::{ReviewOrigin, ReviewOriginFuture, ReviewOrigins};
use agent_runtime_protocol::domain::action::AgentActionId;
use agent_session::domain::error::AgentSessionError;
use agent_session::domain::model::AgentSessionId;
use macro_uuid::Uuid;

#[cfg(test)]
mod test;

/// Reads a review's record: the turn running when it was created, who
/// decided it, and whose account it uses.
pub struct StoredReviewOrigins(pub Arc<dyn ReviewStore>);

impl StoredReviewOrigins {
    async fn origin(
        &self,
        session: AgentSessionId,
        review: Uuid,
    ) -> Result<Option<ReviewOrigin>, AgentSessionError> {
        let record = match self.0.get(session, ReviewId(review)).await {
            Ok(record) => record,
            Err(CodeModeError::NotFound) => return Ok(None),
            Err(error) => {
                return Err(AgentSessionError::from(
                    rootcause::Report::new(error).into_dynamic(),
                ));
            }
        };
        Ok(Some(ReviewOrigin {
            raised_in: record.turn_id.map(AgentActionId::from_uuid),
            decided_by: record.decision.map(|decision| decision.by),
            acting_user: record.acting_user,
        }))
    }
}

impl ReviewOrigins for StoredReviewOrigins {
    fn review_origin(&self, session: AgentSessionId, review: Uuid) -> ReviewOriginFuture<'_> {
        Box::pin(self.origin(session, review))
    }
}
