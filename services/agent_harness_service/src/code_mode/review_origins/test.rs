use std::sync::Mutex;

use agent_code_mode::domain::ExecutionId;
use agent_code_mode::domain::reviews::{CreateReview, ReviewDecisionContext, ReviewRecord, decode};
use agent_runtime_protocol::domain::notification::DecisionVia;
use agent_session::domain::notifications::PendingNotification;
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

/// One saved review, or a store that fails.
struct Store(Mutex<Option<ReviewRecord>>, bool);

#[async_trait]
impl ReviewStore for Store {
    async fn create(&self, _: &ReviewRecord, _: u16) -> Result<(), CodeModeError> {
        Err(CodeModeError::Unavailable)
    }
    async fn get(
        &self,
        session: AgentSessionId,
        id: ReviewId,
    ) -> Result<ReviewRecord, CodeModeError> {
        if self.1 {
            return Err(CodeModeError::Unavailable);
        }
        self.0
            .lock()
            .unwrap()
            .clone()
            .filter(|record| record.session_id == session && record.id == id)
            .ok_or(CodeModeError::NotFound)
    }
    async fn list(
        &self,
        _: AgentSessionId,
        _: ExecutionId,
    ) -> Result<Vec<ReviewRecord>, CodeModeError> {
        Err(CodeModeError::Unavailable)
    }
    async fn save(
        &self,
        _: i64,
        _: &ReviewRecord,
        _: Option<&PendingNotification>,
    ) -> Result<(), CodeModeError> {
        Err(CodeModeError::Unavailable)
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn record(session: AgentSessionId, turn: Option<AgentActionId>) -> ReviewRecord {
    let input: CreateReview = decode(
        &serde_json::to_vec(&serde_json::json!({
            "title": "Drafts",
            "kind": "email",
            "drafts": [{"subject": "x", "body": "Hello", "to": [{"email": "ada@example.com"}]}],
        }))
        .unwrap(),
    )
    .unwrap();
    ReviewRecord {
        id: ReviewId(Uuid::now_v7()),
        session_id: session,
        acting_user: owner(),
        execution_id: None,
        turn_id: turn.map(|turn| turn.as_uuid()),
        presented_at: Some(0),
        title: input.title,
        revision: 1,
        updated_at: 0,
        decision: Some(ReviewDecisionContext {
            by: owner().to_string(),
            via: DecisionVia::Card,
            revision: 1,
            items: Vec::new(),
        }),
        items: input.drafts.into(),
    }
}

#[tokio::test]
async fn a_review_traces_to_the_turn_it_was_created_in() {
    let session = AgentSessionId::new();
    let turn = AgentActionId::mint();
    let saved = record(session, Some(turn));
    let id = saved.id.0;
    let origins = StoredReviewOrigins(Arc::new(Store(Mutex::new(Some(saved)), false)));
    assert_eq!(
        origins.review_origin(session, id).await.unwrap(),
        Some(ReviewOrigin {
            raised_in: Some(turn),
            decided_by: Some(owner().to_string()),
            acting_user: owner(),
        })
    );
    // Another session's review, or none at all, has no origin here.
    assert_eq!(
        origins
            .review_origin(AgentSessionId::new(), id)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        origins
            .review_origin(session, Uuid::now_v7())
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn a_failing_store_is_an_error() {
    let origins = StoredReviewOrigins(Arc::new(Store(Mutex::new(None), true)));
    assert!(
        origins
            .review_origin(AgentSessionId::new(), Uuid::now_v7())
            .await
            .is_err()
    );
}
