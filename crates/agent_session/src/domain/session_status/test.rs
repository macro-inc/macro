use super::*;
use crate::testing::{InMemoryAgentSessionRepo, RecordingRealtime, test_agent_session};

#[tokio::test]
async fn every_report_appends_and_publishes_and_the_latest_one_stands() {
    let repo = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    repo.insert_session(session.clone());
    let realtime = RecordingRealtime::new();
    let service = SessionWorkStatusService::new(repo.clone(), realtime.clone());

    assert_eq!(repo.latest_work_status(session.id).await.unwrap(), None);
    for status in [WorkStatus::Working, WorkStatus::Working, WorkStatus::Done] {
        let report = service.append_status(session.id, status).await.unwrap();
        assert_eq!(report.status, status);
    }

    assert_eq!(
        repo.latest_work_status(session.id)
            .await
            .unwrap()
            .map(|report| report.status),
        Some(WorkStatus::Done)
    );
    assert_eq!(realtime.updated(), [session.id, session.id, session.id]);
}

#[tokio::test]
async fn a_report_for_a_missing_session_is_refused_and_not_published() {
    let repo = InMemoryAgentSessionRepo::new();
    let realtime = RecordingRealtime::new();
    let service = SessionWorkStatusService::new(repo.clone(), realtime.clone());
    let missing = AgentSessionId::new();

    assert!(matches!(
        service.append_status(missing, WorkStatus::NeedsYou).await,
        Err(AgentSessionError::NotFound(id)) if id == missing
    ));
    assert_eq!(repo.latest_work_status(missing).await.unwrap(), None);
    assert!(realtime.updated().is_empty());
}
