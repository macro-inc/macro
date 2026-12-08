use super::super::test::{create_test_bot, new_session, test_repo};
use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use trigger_context::TriggerOrigin;
use trigger_context::origin::RoutineCause;

/// A routine run's session keeps the run's cascade on its source; the first
/// one recorded stands, and a session with no source keeps none.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_session_keeps_its_runs_cascade(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let routine = macro_uuid::generate_uuid_v7();
    let fired = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            cascade: None,
            origin: TriggerOrigin::Routine {
                routine,
                firing: RoutineCause::Scheduled,
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let session = fired.id.as_uuid();
    assert_eq!(repo.cascade(session).await.unwrap(), None);

    let cascade = Cascade::root(
        macro_uuid::generate_uuid_v7(),
        macro_uuid::generate_uuid_v7(),
    )
    .child(session, routine)
    .unwrap();
    repo.record(session, Some(cascade)).await.unwrap();
    assert_eq!(repo.cascade(session).await.unwrap(), Some(cascade));

    // Each turn sets its own: another run's, then a person's (none).
    let other = Cascade::root(macro_uuid::generate_uuid_v7(), routine);
    repo.record(session, Some(other)).await.unwrap();
    assert_eq!(repo.cascade(session).await.unwrap(), Some(other));
    repo.record(session, None).await.unwrap();
    assert_eq!(repo.cascade(session).await.unwrap(), None);

    // No source row: an unknown origin keeps nothing.
    let unknown = AgentSessionRepo::create(&repo, new_session(bot, None, None))
        .await
        .unwrap();
    repo.record(unknown.id.as_uuid(), Some(cascade))
        .await
        .unwrap();
    assert_eq!(repo.cascade(unknown.id.as_uuid()).await.unwrap(), None);
    assert_eq!(
        repo.cascade(macro_uuid::generate_uuid_v7()).await.unwrap(),
        None
    );
}
