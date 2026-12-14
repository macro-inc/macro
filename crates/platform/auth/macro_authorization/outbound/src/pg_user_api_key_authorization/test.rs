use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use macro_authorization_core::ports::UserApiKeyAuthorizationRepo as _;

const API_KEY: &str = "mak_authorization_test_secret";
const USER_EMAIL: &str = "user-api-key-authorization@example.com";
const USER_ID: &str = "macro|user-api-key-authorization@example.com";

async fn insert_user_and_key(pool: &PgPool, user_id: &str, email: &str, key: &str) -> Uuid {
    let macro_user_id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $2, $3)
        "#,
        macro_user_id,
        email,
        format!("stripe_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ($1, $2, $3)
        "#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "UserApiKey" (id, name, user_id, hash)
        VALUES ($1, $2, $3, $4)
        "#,
        Uuid::new_v4(),
        "test key",
        user_id,
        &hash_user_api_key(key)[..],
    )
    .execute(pool)
    .await
    .unwrap();
    macro_user_id
}

/// Put `agent` on a new team as its agent teammate, with `person` a member.
async fn put_on_one_team(pool: &PgPool, agent: &str, person: &str) -> Uuid {
    let team_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team_id,
        person,
    )
    .execute(pool)
    .await
    .unwrap();
    for user_id in [agent, person] {
        sqlx::query!(
            "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
            user_id,
            team_id,
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES ($1, $2, $3, '{}')",
        agent,
        team_id,
        person,
    )
    .execute(pool)
    .await
    .unwrap();
    team_id
}

/// Make `agent` another agent teammate on `team_id`.
async fn add_agent_teammate(pool: &PgPool, agent: &str, team_id: Uuid, created_by: &str) {
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        agent,
        team_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES ($1, $2, $3, '{}')",
        agent,
        team_id,
        created_by,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn finds_owner_from_user_id_and_macro_user_id(pool: PgPool) {
    let fusion_user_id = insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    let owner = repo
        .find_key_owner(API_KEY)
        .await
        .unwrap()
        .expect("valid key");

    assert_eq!(owner.macro_user_id.as_ref(), USER_ID);
    assert_eq!(owner.fusion_user_id, fusion_user_id.to_string());
    assert_eq!(owner.organization_id, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unknown_key_returns_none(pool: PgPool) {
    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    assert!(repo.find_key_owner("mak_unknown").await.unwrap().is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_manager_credential_resolves_to_the_managed_account_until_revoked(pool: PgPool) {
    const MANAGER_KEY: &str = "mak_manager_secret";
    const MANAGER_ID: &str = "macro|manager-credential@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(
        &pool,
        MANAGER_ID,
        "manager-credential@example.com",
        "mak_own",
    )
    .await;
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash,
             claimed_at, access_expires_at)
        VALUES ($1, $2, $3, 'manager', 'active', $4, now(), now() + interval '30 days')
        "#,
        grant_id,
        USER_ID,
        MANAGER_ID,
        &hash_user_api_key(MANAGER_KEY)[..],
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    // Not yet teammates: the credential doesn't resolve.
    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());
    let team_id = put_on_one_team(&pool, MANAGER_ID, USER_ID).await;

    let owner = repo.find_key_owner(MANAGER_KEY).await.unwrap().unwrap();
    let credential = owner.account_manager.unwrap();
    assert_eq!(owner.macro_user_id.as_ref(), USER_ID);
    assert_eq!(credential.grant_id, grant_id);
    assert_eq!(credential.manager_user_id.as_ref(), MANAGER_ID);
    assert_eq!(
        credential.scopes,
        account_manager_scope::ScopeSet::ALL,
        "a grant from before scopes reaches all seven"
    );

    sqlx::query!(
        "UPDATE account_manager_grants SET scopes = '{documents,tasks}' WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let narrowed = repo.find_key_owner(MANAGER_KEY).await.unwrap().unwrap();
    assert_eq!(
        narrowed.account_manager.unwrap().scopes,
        account_manager_scope::ScopeSet::of(&[
            account_manager_scope::AccountManagerScope::Documents,
            account_manager_scope::AccountManagerScope::Tasks,
        ]),
        "a narrowed grant takes effect on the next request"
    );

    let own_key = repo.find_key_owner("mak_own").await.unwrap().unwrap();
    assert_eq!(own_key.macro_user_id.as_ref(), MANAGER_ID);
    assert_eq!(own_key.account_manager, None);

    // The person leaves the team: the credential stops at once.
    sqlx::query!(
        "DELETE FROM team_user WHERE user_id = $1 AND team_id = $2",
        USER_ID,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        USER_ID,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_some());

    sqlx::query!(
        "UPDATE account_manager_grants SET status = 'revoked', key_hash = NULL WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());
}

/// Inserts a grant from `manager_id` over `USER_ID` with `status`, and no key
/// of its own; an active one was claimed just now.
async fn insert_grant(pool: &PgPool, manager_id: &str, status: &str) -> Uuid {
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, expires_at,
             claimed_at)
        VALUES (
            $1, $2, $3, 'manager', $4,
            CASE WHEN $4 IN ('pending', 'approved') THEN now() + interval '1 day' END,
            CASE WHEN $4 = 'active' THEN now() END
        )
        "#,
        grant_id,
        USER_ID,
        manager_id,
        status,
    )
    .execute(pool)
    .await
    .unwrap();
    grant_id
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn any_key_of_the_manager_delegates_through_an_active_grant(pool: PgPool) {
    const MANAGER_ID: &str = "macro|delegating-manager@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(
        &pool,
        MANAGER_ID,
        "delegating-manager@example.com",
        "mak_agent_one",
    )
    .await;
    sqlx::query!(
        r#"INSERT INTO "UserApiKey" (id, name, user_id, hash) VALUES ($1, 'second', $2, $3)"#,
        Uuid::new_v4(),
        MANAGER_ID,
        &hash_user_api_key("mak_agent_two")[..],
    )
    .execute(&pool)
    .await
    .unwrap();
    put_on_one_team(&pool, MANAGER_ID, USER_ID).await;
    let grant_id = insert_grant(&pool, MANAGER_ID, "active").await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    for key in ["mak_agent_one", "mak_agent_two"] {
        let owner = repo
            .find_delegated_owner(key, grant_id)
            .await
            .unwrap()
            .expect("the manager's key delegates");
        let credential = owner.account_manager.expect("a manager credential");
        assert_eq!(owner.macro_user_id.as_ref(), USER_ID, "{key}");
        assert_eq!(credential.grant_id, grant_id);
        assert_eq!(credential.manager_user_id.as_ref(), MANAGER_ID);
        assert_eq!(credential.via, AccountManagerVia::Delegated);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_the_managers_keys_delegate_and_only_through_its_own_grant(pool: PgPool) {
    const MANAGER_ID: &str = "macro|only-manager@example.com";
    const OTHER_ID: &str = "macro|other-agent@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(&pool, MANAGER_ID, "only-manager@example.com", "mak_agent").await;
    insert_user_and_key(&pool, OTHER_ID, "other-agent@example.com", "mak_other").await;
    let team_id = put_on_one_team(&pool, MANAGER_ID, USER_ID).await;
    add_agent_teammate(&pool, OTHER_ID, team_id, USER_ID).await;
    let grant_id = insert_grant(&pool, MANAGER_ID, "active").await;
    let others_grant = insert_grant(&pool, OTHER_ID, "active").await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    // Another account's key, and the managed person's own key, find nothing.
    assert!(
        repo.find_delegated_owner("mak_other", grant_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo.find_delegated_owner(API_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
    // The manager's key, through someone else's grant or an unknown one.
    assert!(
        repo.find_delegated_owner("mak_agent", others_grant)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo.find_delegated_owner("mak_agent", Uuid::now_v7())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo.find_delegated_owner("mak_unknown", grant_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_grant_that_is_not_active_delegates_nothing(pool: PgPool) {
    const MANAGER_ID: &str = "macro|inactive-manager@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(
        &pool,
        MANAGER_ID,
        "inactive-manager@example.com",
        "mak_agent",
    )
    .await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    for status in ["pending", "approved", "declined", "revoked", "expired"] {
        let grant_id = insert_grant(&pool, MANAGER_ID, status).await;
        assert!(
            repo.find_delegated_owner("mak_agent", grant_id)
                .await
                .unwrap()
                .is_none(),
            "{status}"
        );
    }
}

/// The relaxed CHECK: an active grant needs no key, and only an active grant
/// may hold one.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_an_active_grant_may_hold_a_legacy_key(pool: PgPool) {
    const MANAGER_ID: &str = "macro|check-manager@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(&pool, MANAGER_ID, "check-manager@example.com", "mak_agent").await;
    insert_grant(&pool, MANAGER_ID, "active").await;

    let revoked_with_key = sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash)
        VALUES ($1, $2, $3, 'manager', 'revoked', $4)
        "#,
        Uuid::now_v7(),
        USER_ID,
        MANAGER_ID,
        &hash_user_api_key("mak_legacy")[..],
    )
    .execute(&pool)
    .await;
    assert!(revoked_with_key.is_err());
}

fn manager_request(grant_id: Uuid, status_code: Option<u16>) -> AccountManagerRequest {
    AccountManagerRequest {
        grant_id,
        method: "POST".to_owned(),
        route: Some("/documents/{id}".to_owned()),
        status_code,
        occurred_at: chrono::Utc::now(),
    }
}

/// Waits for the writer task to have written `count` rows for `grant_id`.
async fn recorded(
    pool: &PgPool,
    grant_id: Uuid,
    count: i64,
) -> Vec<(String, Option<String>, Option<i16>)> {
    for _ in 0..100 {
        let written = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM account_manager_requests WHERE grant_id = $1"#,
            grant_id,
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if written >= count {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    sqlx::query!(
        "SELECT method, route, status_code FROM account_manager_requests WHERE grant_id = $1 ORDER BY status_code NULLS LAST",
        grant_id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.method, row.route, row.status_code))
    .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manager_requests_are_written_in_the_background(pool: PgPool) {
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());
    let grant_id = Uuid::now_v7();

    repo.record_account_manager_request(manager_request(grant_id, Some(201)));
    repo.clone()
        .record_account_manager_request(manager_request(grant_id, None));

    assert_eq!(
        recorded(&pool, grant_id, 2).await,
        [
            (
                "POST".to_owned(),
                Some("/documents/{id}".to_owned()),
                Some(201)
            ),
            ("POST".to_owned(), Some("/documents/{id}".to_owned()), None),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_batch_of_manager_requests_is_one_insert(pool: PgPool) {
    let grant_id = Uuid::now_v7();
    let batch: Vec<_> = (200..203)
        .map(|status| manager_request(grant_id, Some(status)))
        .collect();

    request_writer::insert(&pool, &batch).await.unwrap();

    assert_eq!(recorded(&pool, grant_id, 3).await.len(), 3);
}

const MANAGER_KEY_2: &str = "mak_manager_secret_two";
const MANAGER_ID_2: &str = "macro|manager-two@example.com";

/// An active grant from `MANAGER_ID_2`, its teammate, on `USER_ID`'s account.
async fn active_manager_grant(pool: &PgPool) -> Uuid {
    insert_user_and_key(pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(pool, MANAGER_ID_2, "manager-two@example.com", "mak_own_two").await;
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash, claimed_at)
        VALUES ($1, $2, $3, 'manager', 'active', $4, now())
        "#,
        grant_id,
        USER_ID,
        MANAGER_ID_2,
        &hash_user_api_key(MANAGER_KEY_2)[..],
    )
    .execute(pool)
    .await
    .unwrap();
    put_on_one_team(pool, MANAGER_ID_2, USER_ID).await;
    grant_id
}

async fn first_used_events(pool: &PgPool, grant_id: Uuid) -> Vec<(String, String)> {
    sqlx::query!(
        r#"
        SELECT e.actor_credential,
            CASE WHEN e.actor_account_id = e.manager_account_id THEN 'manager' ELSE 'other' END
                AS "actor!"
        FROM account_manager_grant_events e
        WHERE e.grant_id = $1 AND e.kind = 'firstUsed'
        "#,
        grant_id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.actor_credential, row.actor))
    .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_grants_first_use_records_first_used(pool: PgPool) {
    let grant_id = active_manager_grant(&pool).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    repo.mark_account_manager_grant_used(grant_id)
        .await
        .unwrap();
    assert_eq!(
        first_used_events(&pool, grant_id).await,
        [("account_manager".to_owned(), "manager".to_owned())]
    );

    // A later use, even once the throttle window has passed, records nothing.
    sqlx::query!(
        "UPDATE account_manager_grants SET last_used_at = now() - interval '1 hour' WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.mark_account_manager_grant_used(grant_id)
        .await
        .unwrap();
    repo.mark_account_manager_grant_used(grant_id)
        .await
        .unwrap();
    assert_eq!(first_used_events(&pool, grant_id).await.len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_first_uses_record_first_used_once(pool: PgPool) {
    let grant_id = active_manager_grant(&pool).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    let mut uses = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let repo = repo.clone();
        uses.spawn(async move { repo.mark_account_manager_grant_used(grant_id).await });
    }
    while let Some(result) = uses.join_next().await {
        result.unwrap().unwrap();
    }

    assert_eq!(first_used_events(&pool, grant_id).await.len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_that_turned_account_managers_off_stops_its_members_grants(pool: PgPool) {
    active_manager_grant(&pool).await;
    // The team the pair shares: the person owns it.
    let team_id = sqlx::query_scalar!(
        "SELECT team_id FROM team_agents WHERE user_id = $1",
        MANAGER_ID_2,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());
    assert!(repo.find_key_owner(MANAGER_KEY_2).await.unwrap().is_some());

    sqlx::query!(
        "UPDATE team SET account_managers_enabled = false WHERE id = $1",
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(repo.find_key_owner(MANAGER_KEY_2).await.unwrap().is_none());
    // The person's own key still works.
    assert!(repo.find_key_owner(API_KEY).await.unwrap().is_some());
}

const MANAGER_KEY: &str = "mak_manager_expiry_secret";
const MANAGER_ID: &str = "macro|manager-expiry@example.com";

/// An active grant between teammates, claimed `claimed_days_ago`, unused
/// since, expiring in `expires_in_days`.
async fn insert_active_grant(pool: &PgPool, claimed_days_ago: i32, expires_in_days: i32) -> Uuid {
    insert_user_and_key(pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(
        pool,
        MANAGER_ID,
        "manager-expiry@example.com",
        "mak_own_expiry",
    )
    .await;
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash,
             claimed_at, access_expires_at)
        VALUES ($1, $2, $3, 'manager', 'active', $4,
            now() - make_interval(days => $5),
            now() + make_interval(days => $6))
        "#,
        grant_id,
        USER_ID,
        MANAGER_ID,
        &hash_user_api_key(MANAGER_KEY)[..],
        claimed_days_ago,
        expires_in_days,
    )
    .execute(pool)
    .await
    .unwrap();
    put_on_one_team(pool, MANAGER_ID, USER_ID).await;
    grant_id
}

/// What `account_manager`'s renew writes.
async fn renew(pool: &PgPool, grant_id: Uuid) {
    sqlx::query!(
        r#"
        UPDATE account_manager_grants
        SET access_expires_at = now() + interval '30 days', renewed_at = now()
        WHERE id = $1 AND status = 'active'
        "#,
        grant_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expired_manager_credential_stops_resolving_until_renewed(pool: PgPool) {
    let grant_id = insert_active_grant(&pool, 1, -1).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());
    assert!(
        repo.find_key_owner("mak_own_expiry")
            .await
            .unwrap()
            .is_some(),
        "the manager's own key is unaffected"
    );

    renew(&pool, grant_id).await;

    let owner = repo.find_key_owner(MANAGER_KEY).await.unwrap().unwrap();
    assert_eq!(owner.account_manager.unwrap().grant_id, grant_id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_idle_manager_credential_stops_resolving_until_renewed(pool: PgPool) {
    let grant_id = insert_active_grant(&pool, 8, 20).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());

    renew(&pool, grant_id).await;

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recent_use_keeps_a_manager_credential_from_going_idle(pool: PgPool) {
    let grant_id = insert_active_grant(&pool, 8, 20).await;
    sqlx::query!(
        "UPDATE account_manager_grants SET last_used_at = now() - interval '1 day' WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_manager_credential_without_an_expiry_lasts_30_days_from_its_claim(pool: PgPool) {
    // Claimed by code from before expiry, after the migration's backfill.
    let grant_id = insert_active_grant(&pool, 1, 20).await;
    sqlx::query!(
        r#"
        UPDATE account_manager_grants
        SET access_expires_at = NULL, last_used_at = now()
        WHERE id = $1
        "#,
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_some());

    sqlx::query!(
        "UPDATE account_manager_grants SET claimed_at = now() - interval '31 days' WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(repo.find_key_owner(MANAGER_KEY).await.unwrap().is_none());
}

const DELEGATING_ID: &str = "macro|delegating-expiry@example.com";
const DELEGATING_KEY: &str = "mak_delegating_own";

/// The agent `DELEGATING_ID` (own key `DELEGATING_KEY`) holding an active
/// grant on `USER_ID`'s account with no key of its own, claimed
/// `claimed_days_ago` and expiring in `expires_in_days`, and the team they
/// share.
async fn delegated_grant(
    pool: &PgPool,
    claimed_days_ago: i32,
    expires_in_days: i32,
) -> (Uuid, Uuid) {
    insert_user_and_key(pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(
        pool,
        DELEGATING_ID,
        "delegating-expiry@example.com",
        DELEGATING_KEY,
    )
    .await;
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, claimed_at,
             access_expires_at)
        VALUES ($1, $2, $3, 'manager', 'active',
            now() - make_interval(days => $4),
            now() + make_interval(days => $5))
        "#,
        grant_id,
        USER_ID,
        DELEGATING_ID,
        claimed_days_ago,
        expires_in_days,
    )
    .execute(pool)
    .await
    .unwrap();
    let team_id = put_on_one_team(pool, DELEGATING_ID, USER_ID).await;
    (grant_id, team_id)
}

/// PR 4's absolute expiry holds for a delegated request too, until renewed.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expired_grant_delegates_nothing_until_renewed(pool: PgPool) {
    let (grant_id, _) = delegated_grant(&pool, 1, -1).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
    renew(&pool, grant_id).await;
    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_some()
    );
}

/// PR 4's idle limit holds for a delegated request too, until renewed.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_idle_grant_delegates_nothing_until_renewed(pool: PgPool) {
    let (grant_id, _) = delegated_grant(&pool, 8, 20).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
    renew(&pool, grant_id).await;
    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_some()
    );
}

/// PR 2's same-team rule holds for a delegated request too: once the person
/// leaves the team they share with the agent, the grant delegates nothing.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_grant_between_people_who_no_longer_share_a_team_delegates_nothing(pool: PgPool) {
    let (grant_id, team_id) = delegated_grant(&pool, 1, 20).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());
    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_some()
    );

    sqlx::query!(
        "DELETE FROM team_user WHERE user_id = $1 AND team_id = $2",
        USER_ID,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
}

/// PR 6's team switch holds for a delegated request too; the agent's own key
/// alone still signs in as the agent.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_that_turned_account_managers_off_stops_delegation(pool: PgPool) {
    let (grant_id, team_id) = delegated_grant(&pool, 1, 20).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    sqlx::query!(
        "UPDATE team SET account_managers_enabled = false WHERE id = $1",
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
    let own = repo.find_key_owner(DELEGATING_KEY).await.unwrap().unwrap();
    assert_eq!(own.macro_user_id.as_ref(), DELEGATING_ID);
    assert!(own.account_manager.is_none());
}

/// PR 7's scopes reach a delegated request through the same lookup as a
/// legacy key: the grant's stored scopes come back on its credential, which
/// is where they are enforced.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_delegated_request_carries_its_grants_scopes(pool: PgPool) {
    let (grant_id, _) = delegated_grant(&pool, 1, 20).await;
    sqlx::query!(
        "UPDATE account_manager_grants SET scopes = ARRAY['documents', 'mail_read'] WHERE id = $1",
        grant_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    let owner = repo
        .find_delegated_owner(DELEGATING_KEY, grant_id)
        .await
        .unwrap()
        .expect("the agent's key delegates");
    let credential = owner.account_manager.expect("a manager credential");

    assert_eq!(credential.via, AccountManagerVia::Delegated);
    assert_eq!(
        credential.scopes,
        ScopeSet::of(&[
            account_manager_scope::AccountManagerScope::Documents,
            account_manager_scope::AccountManagerScope::MailRead,
        ])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rejects_expired_user_api_key_and_accepts_future_or_null_expiration(pool: PgPool) {
    const FUTURE_KEY: &str = "mak_future_expiry_secret";
    const EXPIRED_KEY: &str = "mak_past_expiry_secret";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    sqlx::query!(
        r#"
        INSERT INTO "UserApiKey" (id, name, user_id, hash, expires_at)
        VALUES
            ($1, 'future key', $2, $3, now() + interval '1 day'),
            ($4, 'expired key', $2, $5, now() - interval '1 second')
        "#,
        Uuid::new_v4(),
        USER_ID,
        &hash_user_api_key(FUTURE_KEY)[..],
        Uuid::new_v4(),
        &hash_user_api_key(EXPIRED_KEY)[..],
    )
    .execute(&pool)
    .await
    .unwrap();

    let repo = PgUserApiKeyAuthorizationRepo::new(pool);

    assert_eq!(
        repo.find_key_owner(API_KEY)
            .await
            .unwrap()
            .expect("non-expiring key should authenticate")
            .macro_user_id
            .as_ref(),
        USER_ID
    );
    assert_eq!(
        repo.find_key_owner(FUTURE_KEY)
            .await
            .unwrap()
            .expect("future-expiring key should authenticate")
            .macro_user_id
            .as_ref(),
        USER_ID
    );
    assert!(
        repo.find_key_owner(EXPIRED_KEY).await.unwrap().is_none(),
        "expired key must be rejected"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rejects_expired_manager_key_on_delegated_request(pool: PgPool) {
    let (grant_id, _) = delegated_grant(&pool, 1, 20).await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_some(),
        "active manager key should delegate before expiration"
    );

    sqlx::query!(
        r#"UPDATE "UserApiKey" SET expires_at = now() - interval '1 second' WHERE hash = $1"#,
        &hash_user_api_key(DELEGATING_KEY)[..],
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.find_delegated_owner(DELEGATING_KEY, grant_id)
            .await
            .unwrap()
            .is_none(),
        "expired manager key must not delegate"
    );
}

/// Rows that break the single-account rules, written past the database's
/// trigger as data from before the rule could be: the lookup still refuses
/// to act through them.
async fn without_single_account_trigger(pool: &PgPool, write: impl AsyncFnOnce()) {
    sqlx::query!(
        "ALTER TABLE account_manager_grants DISABLE TRIGGER account_manager_grants_single_account"
    )
    .execute(pool)
    .await
    .unwrap();
    write().await;
    sqlx::query!(
        "ALTER TABLE account_manager_grants ENABLE TRIGGER account_manager_grants_single_account"
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_single_account_manager_acts_for_one_account_only(pool: PgPool) {
    const MANAGER_ID: &str = "macro|single-manager@example.com";
    const MANAGER_KEY: &str = "mak_single_manager";
    const OTHER_ID: &str = "macro|second-person@example.com";

    insert_user_and_key(&pool, USER_ID, USER_EMAIL, API_KEY).await;
    insert_user_and_key(&pool, OTHER_ID, "second-person@example.com", "mak_second").await;
    insert_user_and_key(&pool, MANAGER_ID, "single-manager@example.com", MANAGER_KEY).await;
    let team_id = put_on_one_team(&pool, MANAGER_ID, USER_ID).await;
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        OTHER_ID,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let grant_id = insert_grant(&pool, MANAGER_ID, "active").await;
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());
    assert!(
        repo.find_delegated_owner(MANAGER_KEY, grant_id)
            .await
            .unwrap()
            .is_some()
    );

    without_single_account_trigger(&pool, async || {
        sqlx::query!(
            r#"
            INSERT INTO account_manager_grants
                (id, managed_user_id, manager_user_id, requested_by, status, claimed_at)
            VALUES ($1, $2, $3, 'manager', 'active', now())
            "#,
            Uuid::now_v7(),
            OTHER_ID,
            MANAGER_ID,
        )
        .execute(&pool)
        .await
        .unwrap();
    })
    .await;

    assert!(
        repo.find_delegated_owner(MANAGER_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );

    sqlx::query!(
        "UPDATE team_agents SET multiple_account_management = true WHERE user_id = $1",
        MANAGER_ID,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.find_delegated_owner(MANAGER_KEY, grant_id)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_single_account_managers_own_account_is_never_acted_for(pool: PgPool) {
    const MANAGER_ID: &str = "macro|agent-manager@example.com";
    const MANAGER_KEY: &str = "mak_agent_manager";
    const MANAGED_AGENT_ID: &str = "macro|managed-agent@example.com";

    insert_user_and_key(&pool, MANAGER_ID, "agent-manager@example.com", MANAGER_KEY).await;
    insert_user_and_key(
        &pool,
        MANAGED_AGENT_ID,
        "managed-agent@example.com",
        "mak_managed",
    )
    .await;
    let team_id = put_on_one_team(&pool, MANAGER_ID, MANAGED_AGENT_ID).await;
    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, persona_seed, multiple_account_management) VALUES ($1, $2, '{}', true)",
        MANAGED_AGENT_ID,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let grant_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, claimed_at)
        VALUES ($1, $2, $3, 'manager', 'active', now())
        "#,
        grant_id,
        MANAGED_AGENT_ID,
        MANAGER_ID,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgUserApiKeyAuthorizationRepo::new(pool.clone());
    // A single-account manager acts for a multi-account manager.
    let owner = repo
        .find_delegated_owner(MANAGER_KEY, grant_id)
        .await
        .unwrap()
        .expect("acts for the multi-account manager");
    assert_eq!(owner.macro_user_id.as_ref(), MANAGED_AGENT_ID);

    sqlx::query!("ALTER TABLE team_agents DISABLE TRIGGER team_agents_single_account")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE team_agents SET multiple_account_management = false WHERE user_id = $1",
        MANAGED_AGENT_ID,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.find_delegated_owner(MANAGER_KEY, grant_id)
            .await
            .unwrap()
            .is_none()
    );
}
