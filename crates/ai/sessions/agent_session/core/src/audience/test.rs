use super::*;
use crate::testing::InMemoryAgentSessionRepo;
use entity_access_core::ports::NoOpEntityAccessService;

/// Fails the test if asked: a missing session has no candidates to look up.
struct NoSubscriptions;

impl SessionSubscriptions for NoSubscriptions {
    async fn candidates(
        &self,
        _: AgentSessionId,
        _: Option<&MessageParent>,
    ) -> Result<HashSet<String>, rootcause::Report> {
        Err(rootcause::report!("candidates looked up for a missing session").into())
    }
}

#[tokio::test]
async fn a_deleted_session_has_no_viewers() {
    let audience = AuthorizedSessionAudience::new(
        InMemoryAgentSessionRepo::default(),
        NoOpEntityAccessService,
        NoSubscriptions,
    );

    let viewers = audience.viewers(AgentSessionId::new()).await.unwrap();

    assert!(viewers.is_empty());
}
