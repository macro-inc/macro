use connector_core::model::{ConnectTarget, ProviderId};
use macro_user_id::user_id::MacroUserIdStr;
use url::Url;

use super::*;

fn session(id: &str, expires_at: u64) -> StoredSession {
    StoredSession {
        id: SessionId(id.into()),
        user: MacroUserIdStr::try_from_email("alice@example.com").unwrap(),
        target: ConnectTarget::Provider(ProviderId("acme".into())),
        scopes: Vec::new(),
        callback_url: Url::parse("https://app.example.com/done").unwrap(),
        state: FlowState::default(),
        expires_at,
        outcome: SessionOutcome::Pending,
    }
}

#[tokio::test]
async fn a_session_cannot_finish_as_pending() {
    let repo = MemSessionRepo::new();
    repo.create(session("s1", 10)).await.unwrap();
    assert!(matches!(
        repo.finish(&SessionId("s1".into()), SessionOutcome::Pending)
            .await,
        Err(Error::Invalid(_))
    ));
    assert!(repo.pending(&SessionId("s1".into())).await.is_ok());
}

#[tokio::test]
async fn finishing_a_missing_session_is_not_found() {
    let repo = MemSessionRepo::new();
    assert_eq!(
        repo.finish(&SessionId("nowhere".into()), SessionOutcome::Expired)
            .await
            .unwrap_err(),
        Error::NotFound
    );
}

#[tokio::test]
async fn overdue_lists_the_oldest_expiry_first() {
    let repo = MemSessionRepo::new();
    for (id, at) in [("s1", 30), ("s2", 10), ("s3", 20), ("s0", 20)] {
        repo.create(session(id, at)).await.unwrap();
    }
    let ids: Vec<String> = repo
        .overdue(100, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(ids, ["s2", "s0", "s3", "s1"]);
    assert_eq!(repo.sessions().len(), 4);
}
