use super::super::test::{create_test_bot, new_session, test_repo};
use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use trigger_context::TriggerOrigin;
use trigger_context::origin::{AgentActor, Caller, Lineage, RoutineCause};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("user@example.com").unwrap()
}

async fn correlate(pool: &PgPool, session: AgentSessionId) -> Uuid {
    let correlation = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO agent_correlations (id, agent_session_id) VALUES ($1, $2)",
        correlation,
        session.as_uuid(),
    )
    .execute(pool)
    .await
    .unwrap();
    correlation
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_invocation_names_its_session_and_the_chain_keeps_its_root(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let asked = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            origin: TriggerOrigin::Requested { by: user() },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let asked_invocation = correlate(&pool, asked.id).await;

    let acting = repo
        .acting_session(asked_invocation)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        acting,
        ActingSession {
            session: asked.id.as_uuid(),
            root: Root::Person { user: user() },
            depth: 0,
        }
    );

    let child = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            origin: TriggerOrigin::TaskAssigned {
                by: Caller::Agent(AgentActor {
                    bot,
                    on_behalf_of: user(),
                    lineage: acting.lineage(),
                }),
                task: "task-1".to_owned(),
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let child_invocation = correlate(&pool, child.id).await;

    assert_eq!(
        repo.acting_session(child_invocation).await.unwrap(),
        Some(ActingSession {
            session: child.id.as_uuid(),
            root: Root::Person { user: user() },
            depth: 1,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_s_session_is_rooted_at_the_routine(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let routine = macro_uuid::generate_uuid_v7();
    let fired = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            origin: TriggerOrigin::Routine {
                routine,
                firing: RoutineCause::Scheduled,
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let invocation = correlate(&pool, fired.id).await;

    assert_eq!(
        repo.acting_session(invocation).await.unwrap(),
        Some(ActingSession {
            session: fired.id.as_uuid(),
            root: Root::Routine { routine },
            depth: 0,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unattributed_agent_s_session_is_rooted_at_the_person_it_acted_for(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let session = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            origin: TriggerOrigin::ProjectInherited {
                by: Caller::Agent(AgentActor {
                    bot,
                    on_behalf_of: user(),
                    lineage: Lineage::Unattributed,
                }),
                task: "task-1".to_owned(),
                project: macro_uuid::generate_uuid_v7(),
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let invocation = correlate(&pool, session.id).await;

    assert_eq!(
        repo.acting_session(invocation).await.unwrap(),
        Some(ActingSession {
            session: session.id.as_uuid(),
            root: Root::Person { user: user() },
            depth: 1,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unknown_invocation_names_no_session(pool: PgPool) {
    let repo = test_repo(&pool);

    assert_eq!(
        repo.acting_session(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        None
    );
}
