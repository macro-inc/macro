use super::*;
use agent_permissions::domain::service::AgentPermissionsService;
use agent_permissions::outbound::pg::PgPolicyStore;
use agent_session::testing::{InMemoryAgentSessionRepo, test_agent_session};

const OWNER: &str = "macro|owner@example.com";
const SESSION: u128 = 1;

async fn policies(
    pool: sqlx::PgPool,
) -> StorePolicies<
    AgentPermissionsService<
        PgPolicyStore,
        agent_permissions::outbound::memory_catalog::MemoryCatalog,
        SessionAgents,
    >,
    InMemoryAgentSessionRepo,
> {
    sqlx::raw_sql(&format!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id)
           VALUES ('00000000-0000-0000-0000-0000000000aa', '{OWNER}', '{OWNER}', '{OWNER}');
           INSERT INTO "User" (id, email, macro_user_id)
           VALUES ('{OWNER}', '{OWNER}', '00000000-0000-0000-0000-0000000000aa');
           INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming)
           VALUES ('00000000-0000-0000-0000-000000000001', '{OWNER}', '00000000-0000-0000-0000-000000000b07', 'model', 'harness', 'workspace', false);"#
    ))
    .execute(&pool)
    .await
    .unwrap();
    let sessions = InMemoryAgentSessionRepo::new();
    sessions.insert_session(test_agent_session(session()));
    StorePolicies {
        permissions: AgentPermissionsService::new(
            PgPolicyStore::new(pool),
            agent_permissions::outbound::sdk_catalog::embedded().unwrap(),
            SessionAgents,
        ),
        sessions,
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()
}

fn session() -> AgentSessionId {
    AgentSessionId::new_from_uuid(macro_uuid::Uuid::from_u128(SESSION))
}

fn agent() -> BotId {
    test_agent_session(session()).bot_id
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn the_gate_resolves_tightens_and_allows_through_the_policy_store(pool: sqlx::PgPool) {
    let policies = policies(pool).await;
    let rename: MethodKey = "Task.rename".into();
    let fly: MethodKey = "Task.fly".into();
    let resolved = policies
        .resolve(&owner(), agent(), session(), &[rename.clone(), fly.clone()])
        .await
        .unwrap();
    assert_eq!(
        resolved,
        [
            Resolved {
                method: rename.clone(),
                state: PermissionState::Allow,
                level: Level::Default,
            },
            Resolved {
                method: fly,
                state: PermissionState::Deny,
                level: Level::Unknown,
            },
        ]
    );

    let tasks_write = Target::EntityKind {
        entity: "tasks".into(),
        kind: Kind::Write,
    };
    let view = policies
        .tighten(
            &owner(),
            agent(),
            &[(tasks_write.clone(), PermissionState::Ask)],
        )
        .await
        .unwrap();
    assert_eq!(view.entries.len(), 1);
    assert_eq!(view.entries[0].target, tasks_write);
    assert_eq!(view.entries[0].set_by, SetBy::Agent);
    assert_eq!(policies.view(&owner(), agent()).await.unwrap(), view);
    let effective = policies
        .effective(
            &owner(),
            agent(),
            session(),
            &[
                Target::Kind { kind: Kind::Write },
                tasks_write.clone(),
                Target::Method {
                    method: rename.clone(),
                },
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        effective
            .iter()
            .map(|effective| (effective.state, effective.level))
            .collect::<Vec<_>>(),
        [
            (PermissionState::Allow, Level::Default),
            (PermissionState::Ask, Level::EntityKind),
            (PermissionState::Ask, Level::EntityKind),
        ]
    );
    // An agent can't loosen.
    assert!(matches!(
        policies
            .tighten(&owner(), agent(), &[(tasks_write, PermissionState::Allow)])
            .await,
        Err(PermissionsError::NotStricter { .. })
    ));

    // "Allow in this session" outranks the policy, for this session only.
    policies
        .allow_for_session(session(), std::slice::from_ref(&rename))
        .await
        .unwrap();
    let resolved = policies
        .resolve(&owner(), agent(), session(), std::slice::from_ref(&rename))
        .await
        .unwrap();
    assert_eq!(resolved[0].state, PermissionState::Allow);
    assert_eq!(resolved[0].level, Level::Session);
}
