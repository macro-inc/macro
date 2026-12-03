//! Where a session's reviews came from, read from the review and execution
//! records, so the harness can tell a wake the owner's own review decision
//! caused from anyone else's.
use std::sync::Arc;

use agent_code_mode::domain::reviews::{ReviewId, ReviewStore};
use agent_code_mode::domain::{CodeModeError, ExecutionStore};
use agent_harness::domain::owner_wakes::{ReviewOrigin, ReviewOriginFuture, ReviewOrigins};
use agent_runtime_protocol::domain::action::AgentActionId;
use agent_session::domain::error::AgentSessionError;
use agent_session::domain::model::AgentSessionId;
use macro_uuid::Uuid;

/// Reads a review's record and the execution that presented it.
pub struct StoredReviewOrigins {
    /// Saved reviews.
    pub reviews: Arc<dyn ReviewStore>,
    /// Saved code executions, which record the turn they ran in.
    pub executions: Arc<dyn ExecutionStore>,
}

fn storage(error: CodeModeError) -> AgentSessionError {
    AgentSessionError::from(rootcause::Report::new(error).into_dynamic())
}

impl StoredReviewOrigins {
    async fn origin(
        &self,
        session: AgentSessionId,
        review: Uuid,
    ) -> Result<Option<ReviewOrigin>, AgentSessionError> {
        let record = match self.reviews.get(session, ReviewId(review)).await {
            Ok(record) => record,
            Err(CodeModeError::NotFound) => return Ok(None),
            Err(error) => return Err(storage(error)),
        };
        // The turn is the one the server verified was running when the
        // program that presented the review started.
        let raised_in = match record.execution_id {
            Some(execution) => match self.executions.get(session, execution).await {
                Ok(execution) => execution.turn_id.map(AgentActionId::from_uuid),
                Err(CodeModeError::NotFound) => None,
                Err(error) => return Err(storage(error)),
            },
            None => None,
        };
        Ok(Some(ReviewOrigin {
            raised_in,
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
