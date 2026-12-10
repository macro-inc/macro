use std::collections::HashSet;

use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use agent_permissions_core::model::{Kind, PermissionError};

const ALICE: &str = "macro|alice@example.com";
const BOB: &str = "macro|bob@example.com";

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap()
}

async fn insert_user(pool: &PgPool, id: &str) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user_id,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        id,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_session(pool: &PgPool, session: AgentSessionId, owner: &str) {
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming)
           VALUES ($1, $2, $3, 'model', 'harness', 'workspace', false)"#,
        session.as_uuid(),
        owner,
        BotId::TEST_A.as_uuid(),
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn store(pool: PgPool) -> PgPolicyStore {
    insert_user(&pool, ALICE).await;
    insert_user(&pool, BOB).await;
    PgPolicyStore::new(pool)
}

fn method(key: &str) -> MethodKey {
    MethodKey::parse(key).unwrap()
}

fn method_target(key: &str) -> Target {
    Target::Method {
        method: method(key),
    }
}

/// Apply `writes` to `policy` as `set_by`.
async fn write(
    store: &PgPolicyStore,
    who: &'static str,
    policy: PolicyId,
    set_by: SetBy,
    writes: Vec<EntryWrite>,
) -> WriteOutcome {
    store
        .write_entries(&user(who), policy, set_by, move |_| Ok(writes))
        .await
        .unwrap()
}

fn set(target: Target, state: PermissionState) -> EntryWrite {
    EntryWrite::Set { target, state }
}

fn written(outcome: WriteOutcome) -> Vec<(Target, PermissionState, SetBy)> {
    match outcome {
        WriteOutcome::Written(entries) => entries
            .into_iter()
            .map(|entry| (entry.target, entry.state, entry.set_by))
            .collect(),
        other => panic!("not written: {other:?}"),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ensuring_a_policy_makes_one_once(pool: PgPool) {
    let store = store(pool.clone()).await;

    let first = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    let again = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    assert_eq!(first, again);

    let alice = user(ALICE);
    let (racing_a, racing_b) = tokio::join!(
        store.ensure_agent_policy(&alice, BotId::TEST_B),
        store.ensure_agent_policy(&alice, BotId::TEST_B),
    );
    assert_eq!(racing_a.unwrap(), racing_b.unwrap());

    // No orphans: one policy per agent.
    let policies =
        sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM agent_permission_policy"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(policies, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entries_are_set_replaced_and_cleared(pool: PgPool) {
    let store = store(pool).await;
    let policy = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    let crm_read = Target::EntityKind {
        entity: agent_permissions_core::model::EntityName::parse("crm").unwrap(),
        kind: Kind::Read,
    };

    let entries = written(
        write(
            &store,
            ALICE,
            policy,
            SetBy::Person,
            vec![
                set(Target::Kind { kind: Kind::Send }, PermissionState::Ask),
                set(crm_read.clone(), PermissionState::Deny),
                set(method_target("Task.rename"), PermissionState::Allow),
            ],
        )
        .await,
    );
    assert_eq!(
        entries,
        vec![
            (crm_read.clone(), PermissionState::Deny, SetBy::Person),
            (
                Target::Kind { kind: Kind::Send },
                PermissionState::Ask,
                SetBy::Person
            ),
            (
                method_target("Task.rename"),
                PermissionState::Allow,
                SetBy::Person
            ),
        ]
    );

    let entries = written(
        write(
            &store,
            ALICE,
            policy,
            SetBy::Agent,
            vec![
                set(method_target("Task.rename"), PermissionState::Deny),
                EntryWrite::Clear(crm_read),
            ],
        )
        .await,
    );
    assert_eq!(
        entries,
        vec![
            (
                Target::Kind { kind: Kind::Send },
                PermissionState::Ask,
                SetBy::Person
            ),
            (
                method_target("Task.rename"),
                PermissionState::Deny,
                SetBy::Agent
            ),
        ]
    );

    let inputs = store
        .resolution_inputs(&user(ALICE), BotId::TEST_A, None, &[])
        .await
        .unwrap();
    assert_eq!(inputs.policy.len(), 2);
    assert_eq!(inputs.session, Vec::new());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_plan_writes_nothing(pool: PgPool) {
    let store = store(pool).await;
    let policy = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();

    let outcome = store
        .write_entries(&user(ALICE), policy, SetBy::Agent, |_| {
            Err(PermissionError::NeedsPerson)
        })
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        WriteOutcome::Refused(PermissionError::NeedsPerson)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_persons_rows_are_invisible_to_another(pool: PgPool) {
    let store = store(pool.clone()).await;
    let session = AgentSessionId::TEST_A;
    insert_session(&pool, session, ALICE).await;

    let alices = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    write(
        &store,
        ALICE,
        alices,
        SetBy::Person,
        vec![set(
            Target::Kind { kind: Kind::Write },
            PermissionState::Deny,
        )],
    )
    .await;
    store
        .set_session_entries(
            &user(ALICE),
            session,
            &[method("messages.send")],
            PermissionState::Allow,
            SetBy::Person,
        )
        .await
        .unwrap();

    // Bob reads none of it: not her policy for the same agent, not her
    // session answer in the same session.
    let bobs = store
        .resolution_inputs(
            &user(BOB),
            BotId::TEST_A,
            Some(session),
            &[method("messages.send")],
        )
        .await
        .unwrap();
    assert_eq!(bobs, ResolutionInputs::default());
    assert_eq!(
        store.agent_policy(&user(BOB), BotId::TEST_A).await.unwrap(),
        None
    );

    // Nor writes to her policy by id.
    let outcome = write(
        &store,
        BOB,
        alices,
        SetBy::Person,
        vec![set(
            Target::Kind { kind: Kind::Write },
            PermissionState::Allow,
        )],
    )
    .await;
    assert!(matches!(outcome, WriteOutcome::NotFound));

    // Nor points his agent at it: the composite key refuses.
    assert!(
        store
            .point_agent(&user(BOB), BotId::TEST_A, alices)
            .await
            .is_err()
    );

    let alices_inputs = store
        .resolution_inputs(
            &user(ALICE),
            BotId::TEST_A,
            Some(session),
            &[method("messages.send")],
        )
        .await
        .unwrap();
    assert_eq!(alices_inputs.policy.len(), 1);
    assert_eq!(alices_inputs.policy[0].state, PermissionState::Deny);
    assert_eq!(
        alices_inputs.session,
        vec![SessionEntry {
            method: method("messages.send"),
            state: PermissionState::Allow,
        }]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn session_entries_are_read_only_for_the_methods_asked(pool: PgPool) {
    let store = store(pool.clone()).await;
    insert_session(&pool, AgentSessionId::TEST_A, ALICE).await;
    insert_session(&pool, AgentSessionId::TEST_B, ALICE).await;

    for _ in 0..2 {
        store
            .set_session_entries(
                &user(ALICE),
                AgentSessionId::TEST_A,
                &[method("messages.send"), method("Task.rename")],
                PermissionState::Allow,
                SetBy::Person,
            )
            .await
            .unwrap();
    }

    let read = |session| {
        let store = store.clone();
        async move {
            store
                .resolution_inputs(
                    &user(ALICE),
                    BotId::TEST_A,
                    session,
                    &[method("Task.rename")],
                )
                .await
                .unwrap()
                .session
        }
    };
    assert_eq!(
        read(Some(AgentSessionId::TEST_A)).await,
        vec![SessionEntry {
            method: method("Task.rename"),
            state: PermissionState::Allow,
        }]
    );
    assert_eq!(read(Some(AgentSessionId::TEST_B)).await, Vec::new());
    assert_eq!(read(None).await, Vec::new());

    // Entries die with their session.
    sqlx::query!(
        "DELETE FROM agent_session WHERE id = $1",
        AgentSessionId::TEST_A.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(read(Some(AgentSessionId::TEST_A)).await, Vec::new());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn following_shares_by_reference_and_drops_the_left_policy(pool: PgPool) {
    let store = store(pool.clone()).await;
    let alice = user(ALICE);

    let leader = store
        .ensure_agent_policy(&alice, BotId::TEST_A)
        .await
        .unwrap();
    let left = store
        .ensure_agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap();
    store
        .point_agent(&alice, BotId::TEST_B, leader)
        .await
        .unwrap();

    let stored = store
        .agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.policy_id, leader);
    assert_eq!(
        stored
            .agents
            .iter()
            .map(|on| on.agent)
            .collect::<HashSet<_>>(),
        HashSet::from([BotId::TEST_A, BotId::TEST_B])
    );
    let left_exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM agent_permission_policy WHERE id = $1) AS "exists!""#,
        left.0
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!left_exists);

    // One edit, seen through both agents.
    write(
        &store,
        ALICE,
        leader,
        SetBy::Person,
        vec![set(
            Target::Kind { kind: Kind::Delete },
            PermissionState::Deny,
        )],
    )
    .await;
    for agent in [BotId::TEST_A, BotId::TEST_B] {
        let inputs = store
            .resolution_inputs(&alice, agent, None, &[])
            .await
            .unwrap();
        assert_eq!(inputs.policy.len(), 1, "{agent}");
    }

    // Repointing at the same policy keeps the follower's age.
    let before = store
        .agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap()
        .unwrap();
    store
        .point_agent(&alice, BotId::TEST_B, leader)
        .await
        .unwrap();
    let after = store
        .agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(before.agents, after.agents);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn detaching_copies_a_shared_policy_and_keeps_a_private_one(pool: PgPool) {
    let store = store(pool).await;
    let alice = user(ALICE);

    let leader = store
        .ensure_agent_policy(&alice, BotId::TEST_A)
        .await
        .unwrap();
    write(
        &store,
        ALICE,
        leader,
        SetBy::Agent,
        vec![set(method_target("Task.delete"), PermissionState::Deny)],
    )
    .await;

    // Alone on it: kept.
    assert_eq!(
        store.detach_agent(&alice, BotId::TEST_A).await.unwrap(),
        leader
    );

    store
        .ensure_agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap();
    store
        .point_agent(&alice, BotId::TEST_B, leader)
        .await
        .unwrap();
    let copy = store.detach_agent(&alice, BotId::TEST_B).await.unwrap();
    assert_ne!(copy, leader);

    let copied = store
        .agent_policy(&alice, BotId::TEST_B)
        .await
        .unwrap()
        .unwrap();
    let original = store
        .agent_policy(&alice, BotId::TEST_A)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(copied.entries, original.entries);
    assert_eq!(copied.agents.len(), 1);
    assert_eq!(original.agents.len(), 1);

    // No policy yet: a new empty one.
    let fresh = store.detach_agent(&alice, MACRO_NEW).await.unwrap();
    let stored = store
        .agent_policy(&alice, MACRO_NEW)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((stored.policy_id, stored.entries), (fresh, Vec::new()));
}

const MACRO_NEW: BotId = bot_id::MACRO_NEW_BOT_ID;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn policies_die_with_their_owner(pool: PgPool) {
    let store = store(pool.clone()).await;
    let policy = store
        .ensure_agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    write(
        &store,
        ALICE,
        policy,
        SetBy::Person,
        vec![set(Target::Kind { kind: Kind::Send }, PermissionState::Ask)],
    )
    .await;

    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, ALICE)
        .execute(&pool)
        .await
        .unwrap();

    let rows = sqlx::query_scalar!(
        r#"
        SELECT (SELECT count(*) FROM agent_permission_policy)
             + (SELECT count(*) FROM agent_permission_policy_entry)
             + (SELECT count(*) FROM agent_permission_agent_policy) AS "rows!"
        "#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
}
