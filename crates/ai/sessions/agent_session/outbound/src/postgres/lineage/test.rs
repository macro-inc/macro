use super::super::test::{create_test_bot, new_session, test_repo};
use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use trigger_context::TriggerOrigin;
use trigger_context::origin::{AgentActor, Caller, Lineage, RoutineCause};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("user@example.com").unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_session_s_chain_keeps_its_root_and_depth(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let asked = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            cascade: None,
            origin: TriggerOrigin::Requested { by: user() },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();

    let acting = repo
        .acting_session(asked.id.as_uuid())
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
            cascade: None,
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

    assert_eq!(
        repo.acting_session(child.id.as_uuid()).await.unwrap(),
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

    assert_eq!(
        repo.acting_session(fired.id.as_uuid()).await.unwrap(),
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
            cascade: None,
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

    assert_eq!(
        repo.acting_session(session.id.as_uuid()).await.unwrap(),
        Some(ActingSession {
            session: session.id.as_uuid(),
            root: Root::Person { user: user() },
            depth: 1,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unknown_session_has_no_chain(pool: PgPool) {
    let repo = test_repo(&pool);

    assert_eq!(
        repo.acting_session(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        None
    );
}

/// An agent teammate's account: a user with a `team_agents` row.
async fn teammate_account(pool: &PgPool, name: &str) -> MacroUserIdStr<'static> {
    let email = format!("{name}@agents.example.com");
    let user = MacroUserIdStr::try_from_email(&email).unwrap();
    let macro_user = macro_uuid::generate_uuid_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(macro_user)
    .bind(name)
    .bind(&email)
    .bind(format!("cus_{name}"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES ($1, $2, $3, TRUE)"#,
    )
    .bind(user.as_ref())
    .bind(&email)
    .bind(macro_user)
    .execute(pool)
    .await
    .unwrap();
    let team = macro_uuid::generate_uuid_v7();
    sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', $2)")
        .bind(team)
        .bind(user.as_ref())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')")
        .bind(user.as_ref())
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    user
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_teammate_s_account_is_a_teammate(pool: PgPool) {
    let repo = test_repo(&pool);
    let teammate = teammate_account(&pool, "ada").await;

    assert!(repo.is_teammate(&teammate).await.unwrap());
    assert!(!repo.is_teammate(&user()).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_s_chain_counts_the_teammate_as_its_first_agent(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot = create_test_bot(&pool).await;
    let teammate = teammate_account(&pool, "ada").await;

    // The teammate assigns a task to an agent; that agent assigns another.
    let assigned = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            cascade: None,
            origin: TriggerOrigin::TaskAssigned {
                by: Caller::Person {
                    user: teammate.clone(),
                },
                task: "task-1".to_owned(),
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    let acting = repo
        .acting_session(assigned.id.as_uuid())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        acting,
        ActingSession {
            session: assigned.id.as_uuid(),
            root: Root::Person {
                user: teammate.clone()
            },
            depth: 1,
        }
    );
    let child = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            cascade: None,
            origin: TriggerOrigin::TaskAssigned {
                by: Caller::Agent(AgentActor {
                    bot,
                    on_behalf_of: teammate.clone(),
                    lineage: acting.lineage(),
                }),
                task: "task-2".to_owned(),
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();
    // An agent acting for the teammate from a session nobody recorded.
    let unattributed = AgentSessionRepo::create(
        &repo,
        CreateAgentSessionParams {
            cascade: None,
            origin: TriggerOrigin::TaskAssigned {
                by: Caller::Agent(AgentActor {
                    bot,
                    on_behalf_of: teammate.clone(),
                    lineage: Lineage::Unattributed,
                }),
                task: "task-3".to_owned(),
            },
            ..new_session(bot, None, None)
        },
    )
    .await
    .unwrap();

    let depth = |session: AgentSessionId| {
        let repo = &repo;
        async move {
            repo.acting_session(session.as_uuid())
                .await
                .unwrap()
                .unwrap()
                .depth
        }
    };
    assert_eq!(depth(child.id).await, 2);
    assert_eq!(depth(unattributed.id).await, 2);
}
