use super::*;
use crate::domain::session_status::{SessionWorkStatusRepo, WorkStatus};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn appends_every_report_and_reads_each_sessions_latest(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let first = create_session(&repo, new_session(bot, None, None)).await;
    let second = create_session(&repo, new_session(bot, None, None)).await;

    assert_eq!(repo.latest_work_status(first.id).await.unwrap(), None);
    for status in [
        WorkStatus::Working,
        WorkStatus::NeedsYou,
        WorkStatus::Working,
        WorkStatus::Working,
        WorkStatus::Done,
    ] {
        let report = repo.append_work_status(first.id, status).await.unwrap();
        assert_eq!(report.status, status);
    }
    let second_report = repo
        .append_work_status(second.id, WorkStatus::NeedsYou)
        .await
        .unwrap();

    let latest = repo.latest_work_status(first.id).await.unwrap().unwrap();
    assert_eq!(latest.status, WorkStatus::Done);
    assert_eq!(
        repo.latest_work_status(second.id).await.unwrap(),
        Some(second_report)
    );
    let rows = sqlx::query_scalar!(
        "SELECT count(*) AS \"count!\" FROM agent_session_status WHERE session_id = $1",
        first.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 5);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn refuses_a_missing_session_and_cascades_with_its_session(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let session = create_session(&repo, new_session(bot, None, None)).await;
    let missing = AgentSessionId::new();

    assert!(matches!(
        repo.append_work_status(missing, WorkStatus::Working).await,
        Err(AgentSessionError::NotFound(id)) if id == missing
    ));

    repo.append_work_status(session.id, WorkStatus::Working)
        .await
        .unwrap();
    sqlx::query!(
        "DELETE FROM agent_session WHERE id = $1",
        session.id.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.latest_work_status(session.id).await.unwrap(), None);
}
