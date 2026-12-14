use chrono::{Duration, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use account_manager_core::models::AccountManagerScope;

use super::*;

const AGENT: &str = "macro|agent@example.com";
const PERSON: &str = "macro|person@example.com";

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap()
}

static AGENT_ID: std::sync::LazyLock<MacroUserIdStr<'static>> =
    std::sync::LazyLock::new(|| user(AGENT));
static PERSON_ID: std::sync::LazyLock<MacroUserIdStr<'static>> =
    std::sync::LazyLock::new(|| user(PERSON));

/// The agent, acting with its own API key.
fn by_agent() -> AccountManagerActor<'static> {
    AccountManagerActor {
        user_id: &AGENT_ID,
        credential: ActorCredential::UserApiKey,
    }
}

/// The person, acting from their session.
fn by_person() -> AccountManagerActor<'static> {
    AccountManagerActor {
        user_id: &PERSON_ID,
        credential: ActorCredential::Session,
    }
}

async fn seed_users(pool: &PgPool) {
    seed(pool, &[(AGENT, true), (PERSON, false)]).await;
}

async fn seed(pool: &PgPool, users: &[(&str, bool)]) {
    for &(id, is_agent) in users {
        let email = id.trim_start_matches("macro|");
        let macro_user_id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
            macro_user_id,
            email,
            format!("stripe_{macro_user_id}"),
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES ($1, $2, $3, $4)"#,
            id,
            email,
            macro_user_id,
            is_agent,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn open(repo: &PgAccountManagerRepo, expires_at: DateTime<Utc>) -> OpenedRequest {
    repo.open_request(
        Uuid::now_v7(),
        &user(PERSON),
        &user(AGENT),
        AccountManagerRole::Manager,
        ScopeSet::DEFAULT_REQUEST,
        false,
        expires_at,
        &by_agent(),
    )
    .await
    .unwrap()
}

async fn approve(repo: &PgAccountManagerRepo, id: Uuid) -> AccountManagerGrant {
    repo.respond(
        id,
        AccountManagerDecision::Approve,
        ScopeSet::DEFAULT_REQUEST,
        Utc::now() + Duration::days(30),
        Utc::now(),
        &by_person(),
    )
    .await
    .unwrap()
    .unwrap()
}

/// A grant approved before approval activated grants: `approved`, with an
/// unaccepted window, and no key.
async fn legacy_approval(pool: &PgPool, repo: &PgAccountManagerRepo) -> Uuid {
    let grant = open(repo, Utc::now() + Duration::days(7)).await.grant;
    sqlx::query!(
        "UPDATE account_manager_grants SET status = 'approved' WHERE id = $1",
        grant.id,
    )
    .execute(pool)
    .await
    .unwrap();
    grant.id
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn is_agent_reads_the_account_flag(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);

    assert_eq!(repo.is_agent(&user(AGENT)).await.unwrap(), Some(true));
    assert_eq!(repo.is_agent(&user(PERSON)).await.unwrap(), Some(false));
    assert_eq!(
        repo.is_agent(&user("macro|nobody@example.com"))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_pending_request_per_pair_until_it_expires(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());

    let first = open(&repo, Utc::now() + Duration::days(7)).await;
    let second = open(&repo, Utc::now() + Duration::days(7)).await;
    assert!(first.created);
    assert!(!second.created);
    assert_eq!(first.grant.id, second.grant.id);

    sqlx::query!(
        "UPDATE account_manager_grants SET expires_at = now() - interval '1 minute' WHERE id = $1",
        first.grant.id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let third = open(&repo, Utc::now() + Duration::days(7)).await;
    assert!(third.created);
    let lapsed = repo.get(first.grant.id).await.unwrap().unwrap();
    assert_eq!(lapsed.status, AccountManagerGrantStatus::Expired);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lapsed_request_cannot_be_approved(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let grant = open(&repo, Utc::now() - Duration::minutes(1)).await.grant;

    let now = Utc::now();
    let response = repo
        .respond(
            grant.id,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            now + Duration::days(30),
            now,
            &by_person(),
        )
        .await
        .unwrap();

    assert!(response.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approval_activates_once_with_no_key_and_replaces_the_pairs_earlier_grant(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());

    let earlier = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    let active = approve(&repo, earlier.id).await;
    assert_eq!(active.status, AccountManagerGrantStatus::Active);
    // An active grant's `expires_at` is its access expiry.
    assert!(active.expires_at.is_some());
    assert!(active.claimed_at.is_some());
    assert!(
        repo.respond(
            earlier.id,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_person(),
        )
        .await
        .unwrap()
        .is_none()
    );
    let hash = sqlx::query_scalar!(
        "SELECT key_hash FROM account_manager_grants WHERE id = $1",
        earlier.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(hash.is_none());

    let later = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, later.id).await;

    let replaced = repo.get(earlier.id).await.unwrap().unwrap();
    assert_eq!(replaced.status, AccountManagerGrantStatus::Revoked);
    let current = repo.get(later.id).await.unwrap().unwrap();
    assert_eq!(current.status, AccountManagerGrantStatus::Active);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn declining_ends_a_request_without_activating_it(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    let declined = repo
        .respond(
            grant.id,
            AccountManagerDecision::Decline,
            ScopeSet::DEFAULT_REQUEST,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_person(),
        )
        .await
        .unwrap()
        .unwrap();

    assert_eq!(declined.status, AccountManagerGrantStatus::Declined);
    assert_eq!(declined.claimed_at, None);
    assert!(
        repo.accept(
            grant.id,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_agent()
        )
        .await
        .unwrap()
        .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_approvals_activate_exactly_once(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    let now = Utc::now();
    let actor = by_person();
    let (first, second) = tokio::join!(
        repo.respond(
            grant.id,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            now + Duration::days(30),
            now,
            &actor,
        ),
        repo.respond(
            grant.id,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            now + Duration::days(30),
            now,
            &actor,
        ),
    );

    assert!(first.unwrap().is_some() != second.unwrap().is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_legacy_approval_is_accepted_once_and_replaces_the_active_grant(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let earlier = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, earlier.id).await;
    let legacy = legacy_approval(&pool, &repo).await;

    // A pending request is not a legacy approval.
    let pending = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    assert!(
        repo.accept(
            pending.id,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_agent()
        )
        .await
        .unwrap()
        .is_none()
    );

    let accepted = repo
        .accept(
            legacy,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_agent(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(accepted.status, AccountManagerGrantStatus::Active);
    assert!(accepted.expires_at.is_some());
    assert!(
        repo.accept(
            legacy,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_agent()
        )
        .await
        .unwrap()
        .is_none()
    );
    let replaced = repo.get(earlier.id).await.unwrap().unwrap();
    assert_eq!(replaced.status, AccountManagerGrantStatus::Revoked);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lapsed_legacy_approval_cannot_be_accepted(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let legacy = legacy_approval(&pool, &repo).await;
    sqlx::query!(
        "UPDATE account_manager_grants SET expires_at = now() - interval '1 minute' WHERE id = $1",
        legacy,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.accept(
            legacy,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_agent()
        )
        .await
        .unwrap()
        .is_none()
    );
}

/// Only an active grant may hold a (legacy) key; an active grant need not.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_an_active_grant_holds_a_key(pool: PgPool) {
    seed_users(&pool).await;
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status)
        VALUES ($1, $2, $3, 'manager', 'active')
        "#,
        Uuid::now_v7(),
        PERSON,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();

    let revoked_with_key = sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, key_hash)
        VALUES ($1, $2, $3, 'manager', 'revoked', $4)
        "#,
        Uuid::now_v7(),
        PERSON,
        AGENT,
        &[7_u8; 32][..],
    )
    .execute(&pool)
    .await;
    assert!(revoked_with_key.is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn revoking_clears_a_legacy_key_and_list_hides_it(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, grant.id).await;
    sqlx::query!(
        "UPDATE account_manager_grants SET key_hash = $2 WHERE id = $1",
        grant.id,
        &[4_u8; 32][..],
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.list_for_managed(&user(PERSON)).await.unwrap().len(), 1);

    repo.revoke(grant.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();

    let hash = sqlx::query_scalar!(
        "SELECT key_hash FROM account_manager_grants WHERE id = $1",
        grant.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(hash.is_none());
    assert!(
        repo.list_for_managed(&user(PERSON))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.revoke(grant.id, Some(&by_person()))
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_either_account_removes_the_grant(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, AGENT)
        .execute(&pool)
        .await
        .unwrap();

    assert!(repo.get(grant.id).await.unwrap().is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_pair_reads_the_newest_grant_from_either_side(pool: PgPool) {
    const OTHER_AGENT: &str = "macro|other-agent@example.com";
    seed_users(&pool).await;
    seed(&pool, &[(OTHER_AGENT, true)]).await;
    let repo = PgAccountManagerRepo::new(pool);

    assert!(
        repo.latest_between(&user(PERSON), &user(AGENT))
            .await
            .unwrap()
            .is_none()
    );

    let old = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    for (caller, counterparty) in [(PERSON, AGENT), (AGENT, PERSON)] {
        let pair = repo
            .latest_between(&user(caller), &user(counterparty))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pair.id, old.id, "{caller}");
        assert_eq!(pair.status, AccountManagerGrantStatus::Pending);
    }

    repo.revoke(old.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();
    let new = repo
        .open_request(
            Uuid::now_v7(),
            &user(PERSON),
            &user(AGENT),
            AccountManagerRole::Managed,
            ScopeSet::DEFAULT_REQUEST,
            false,
            Utc::now() + Duration::days(7),
            &by_person(),
        )
        .await
        .unwrap()
        .grant;
    repo.open_request(
        Uuid::now_v7(),
        &user(PERSON),
        &user(OTHER_AGENT),
        AccountManagerRole::Manager,
        ScopeSet::DEFAULT_REQUEST,
        false,
        Utc::now() + Duration::days(7),
        &by_agent(),
    )
    .await
    .unwrap();

    for (caller, counterparty) in [(PERSON, AGENT), (AGENT, PERSON)] {
        let pair = repo
            .latest_between(&user(caller), &user(counterparty))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pair.id, new.id, "{caller}");
        assert_eq!(pair.requested_by, AccountManagerRole::Managed);
    }
    assert!(
        repo.latest_between(&user(AGENT), &user(OTHER_AGENT))
            .await
            .unwrap()
            .is_none()
    );
}

/// The kinds recorded for a grant, oldest first.
async fn kinds(pool: &PgPool, grant_id: Uuid) -> Vec<(String, String, Option<Uuid>)> {
    sqlx::query!(
        r#"
        SELECT kind, actor_credential, related_grant_id
        FROM account_manager_grant_events
        WHERE grant_id = $1
        ORDER BY id
        "#,
        grant_id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.actor_credential, row.related_grant_id))
    .collect()
}

fn kind(kind: &str, credential: &str) -> (String, String, Option<Uuid>) {
    (kind.to_string(), credential.to_string(), None)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn each_lifecycle_change_records_an_event_with_its_actor(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());

    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, grant.id).await;
    repo.revoke(grant.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();
    // A change that doesn't happen records nothing.
    assert!(
        repo.revoke(grant.id, Some(&by_person()))
            .await
            .unwrap()
            .is_none()
    );

    assert_eq!(
        kinds(&pool, grant.id).await,
        vec![
            kind("requested", "user_api_key"),
            kind("approved", "session"),
            kind("revoked", "session"),
        ]
    );

    let roles = sqlx::query_scalar!(
        r#"
        SELECT CASE
            WHEN actor_account_id = managed_account_id THEN 'managed'
            WHEN actor_account_id = manager_account_id THEN 'manager'
        END AS "role!"
        FROM account_manager_grant_events
        WHERE grant_id = $1
        ORDER BY id
        "#,
        grant.id,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(roles, ["manager", "managed", "managed"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn renewing_records_renewed_with_its_actor(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, grant.id).await;
    let now = Utc::now();

    repo.renew(grant.id, now + Duration::days(30), now, &by_person())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        kinds(&pool, grant.id).await.last(),
        Some(&kind("renewed", "session"))
    );
}

/// A revoke no one made (the pair stopped sharing a team) is the system's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_revoke_with_no_actor_records_the_system(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    repo.revoke(grant.id, None).await.unwrap().unwrap();

    assert_eq!(
        kinds(&pool, grant.id).await,
        vec![kind("requested", "user_api_key"), kind("revoked", "system")]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn declining_records_declined(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    let now = Utc::now();
    repo.respond(
        grant.id,
        AccountManagerDecision::Decline,
        ScopeSet::DEFAULT_REQUEST,
        now,
        now,
        &by_person(),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        kinds(&pool, grant.id).await,
        vec![
            kind("requested", "user_api_key"),
            kind("declined", "session")
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lapsed_request_records_expired_with_no_actor(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let lapsed = open(&repo, Utc::now() - Duration::minutes(1)).await.grant;

    open(&repo, Utc::now() + Duration::days(7)).await;

    assert_eq!(
        kinds(&pool, lapsed.id).await,
        vec![kind("requested", "user_api_key"), kind("expired", "system")]
    );
    let actor = sqlx::query_scalar!(
        "SELECT actor_account_id FROM account_manager_grant_events WHERE grant_id = $1 AND kind = 'expired'",
        lapsed.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(actor.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_newer_approval_records_replaced_on_the_earlier_grant(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let earlier = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, earlier.id).await;
    let later = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, later.id).await;

    let events = kinds(&pool, earlier.id).await;
    assert_eq!(
        events.last(),
        Some(&(
            "replaced".to_string(),
            "session".to_string(),
            Some(later.id)
        ))
    );
    assert!(!events.iter().any(|(kind, _, _)| kind == "revoked"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn history_survives_deleting_either_account(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, grant.id).await;
    sqlx::query!(
        "INSERT INTO account_manager_requests (grant_id, method, route, status_code, occurred_at) VALUES ($1, 'GET', '/documents/{id}', 200, now())",
        grant.id,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, AGENT)
        .execute(&pool)
        .await
        .unwrap();

    // The person still reads the history; the deleted manager reads as null.
    let history = repo
        .list_events_for_managed(&user(PERSON), None, 10)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert!(
        history
            .iter()
            .all(|(_, event)| event.manager_user_id.is_none())
    );
    assert_eq!(history[0].1.kind, AccountManagerEventKind::Approved);
    assert_eq!(history[0].1.actor_role, Some(AccountManagerRole::Managed));
    assert!(
        repo.is_managed_grant(&user(PERSON), grant.id)
            .await
            .unwrap()
    );
    assert_eq!(
        repo.list_requests(grant.id, None, 10).await.unwrap().len(),
        1
    );

    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, PERSON)
        .execute(&pool)
        .await
        .unwrap();
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM account_manager_grant_events WHERE grant_id = $1"#,
        grant.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn history_pages_newest_first_and_only_shows_the_managed_side(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    approve(&repo, grant.id).await;
    repo.revoke(grant.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();

    let first = repo
        .list_events_for_managed(&user(PERSON), None, 2)
        .await
        .unwrap();
    let kinds: Vec<_> = first.iter().map(|(_, event)| event.kind).collect();
    assert_eq!(
        kinds,
        [
            AccountManagerEventKind::Revoked,
            AccountManagerEventKind::Approved
        ]
    );
    assert_eq!(
        first[0].1.manager_user_id.as_ref().map(|id| id.as_ref()),
        Some(AGENT)
    );

    let rest = repo
        .list_events_for_managed(&user(PERSON), Some(first[1].0), 2)
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].1.kind, AccountManagerEventKind::Requested);

    assert!(
        repo.list_events_for_managed(&user(AGENT), None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!repo.is_managed_grant(&user(AGENT), grant.id).await.unwrap());
}

const ADMIN: &str = "macro|admin@example.com";

/// A team owned by `ADMIN` with `PERSON` as a member.
async fn seed_team(pool: &PgPool) -> Uuid {
    seed(pool, &[(ADMIN, false)]).await;
    let team_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team_id,
        ADMIN,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member'), ($1, $3, 'owner')",
        team_id,
        PERSON,
        ADMIN,
    )
    .execute(pool)
    .await
    .unwrap();
    team_id
}

async fn active_grant(repo: &PgAccountManagerRepo) -> Uuid {
    let grant = open(repo, Utc::now() + Duration::days(7)).await.grant;
    approve(repo, grant.id).await;
    grant.id
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn turning_a_team_off_revokes_its_members_grants_and_refuses_new_ones(pool: PgPool) {
    seed_users(&pool).await;
    let team_id = seed_team(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let active = active_grant(&repo).await;
    let pending = open(&repo, Utc::now() + Duration::days(7)).await.grant.id;

    assert!(repo.team_allows(&user(PERSON)).await.unwrap());
    let team = repo.team_account_managers(team_id).await.unwrap().unwrap();
    assert!(team.enabled);
    assert_eq!(
        team.grants.iter().map(|grant| grant.id).collect::<Vec<_>>(),
        [active]
    );

    let admin_id = user(ADMIN);
    let by_admin = AccountManagerActor {
        user_id: &admin_id,
        credential: ActorCredential::Session,
    };
    let mut revoked = repo
        .set_team_enabled(team_id, false, &by_admin)
        .await
        .unwrap()
        .unwrap();
    revoked.sort();
    let mut expected = vec![active, pending];
    expected.sort();
    assert_eq!(revoked, expected);

    assert!(!repo.team_allows(&user(PERSON)).await.unwrap());
    let grant = repo.get(active).await.unwrap().unwrap();
    assert_eq!(grant.status, AccountManagerGrantStatus::Revoked);
    let key_hash = sqlx::query_scalar!(
        "SELECT key_hash FROM account_manager_grants WHERE id = $1",
        active
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(key_hash.is_none());
    // The admin is neither side of the grant, so the history names no role.
    let history = repo
        .list_events_for_managed(&user(PERSON), None, 1)
        .await
        .unwrap();
    assert_eq!(history[0].1.kind, AccountManagerEventKind::Revoked);
    assert_eq!(history[0].1.actor_role, None);

    let team = repo.team_account_managers(team_id).await.unwrap().unwrap();
    assert!(!team.enabled);
    assert!(team.grants.is_empty());

    // Turning it back on revokes nothing and allows new grants.
    let revoked = repo
        .set_team_enabled(team_id, true, &by_admin)
        .await
        .unwrap()
        .unwrap();
    assert!(revoked.is_empty());
    assert!(repo.team_allows(&user(PERSON)).await.unwrap());

    assert!(
        repo.team_account_managers(Uuid::now_v7())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo.set_team_enabled(Uuid::now_v7(), false, &by_admin)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_on_no_team_may_be_managed(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);

    assert!(repo.team_allows(&user(PERSON)).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approvals_wait_to_be_told_once(pool: PgPool) {
    seed_users(&pool).await;
    sqlx::query!(
        r#"INSERT INTO macro_user_info (macro_user_id, first_name, last_name)
        SELECT macro_user_id, 'Helper', 'Bot' FROM "User" WHERE id = $1"#,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgAccountManagerRepo::new(pool);
    let grant = active_grant(&repo).await;

    let notices = repo.unnotified(10).await.unwrap();
    assert_eq!(
        notices
            .iter()
            .map(|notice| (notice.grant_id, notice.kind))
            .collect::<Vec<_>>(),
        // Approval activates the grant: there is no separate claim to tell.
        [(grant, AccountManagerNoticeKind::Approved)]
    );
    assert_eq!(notices[0].managed_user_id.as_ref(), PERSON);
    assert_eq!(notices[0].manager_user_id.as_ref(), AGENT);
    assert_eq!(notices[0].manager_name.as_deref(), Some("Helper Bot"));

    repo.mark_notified(notices[0].event_id).await.unwrap();
    assert!(repo.unnotified(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_notice_for_a_deleted_account_leaves_the_queue_unsent(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    active_grant(&repo).await;
    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, AGENT)
        .execute(&pool)
        .await
        .unwrap();

    assert!(repo.unnotified(10).await.unwrap().is_empty());
    let unsent = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM account_manager_grant_events WHERE notified_at IS NULL AND kind IN ('approved', 'claimed', 'firstUsed')"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unsent, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approval_is_stamped_and_claimed_access_carries_its_deadlines(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;

    let access_expires_at = Utc::now() + Duration::days(30);
    let claimed = repo
        .respond(
            grant.id,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            access_expires_at,
            Utc::now(),
            &by_person(),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(claimed.approved_at.is_some());

    assert_eq!(claimed.status, AccountManagerGrantStatus::Active);
    assert_eq!(
        claimed.expires_at.map(|at| at.timestamp_micros()),
        Some(access_expires_at.timestamp_micros())
    );
    assert!(claimed.idle_expires_at.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn renewing_extends_only_active_access(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let grant = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    assert!(
        repo.renew(
            grant.id,
            Utc::now() + Duration::days(30),
            Utc::now(),
            &by_person()
        )
        .await
        .unwrap()
        .is_none(),
        "a pending request isn't renewable"
    );
    // Approved with access that has already lapsed.
    repo.respond(
        grant.id,
        AccountManagerDecision::Approve,
        ScopeSet::DEFAULT_REQUEST,
        Utc::now() - Duration::days(1),
        Utc::now(),
        &by_person(),
    )
    .await
    .unwrap()
    .unwrap();

    let now = Utc::now();
    let renewed = repo
        .renew(grant.id, now + Duration::days(30), now, &by_person())
        .await
        .unwrap()
        .unwrap();

    assert!(renewed.expires_at.unwrap() > now);
    assert_eq!(
        renewed.renewed_at.map(|at| at.timestamp_micros()),
        Some(now.timestamp_micros())
    );
    repo.revoke(grant.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo.renew(grant.id, now + Duration::days(30), now, &by_person())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn request_load_counts_recent_requests_and_open_ones_waiting_on_the_target(pool: PgPool) {
    const OTHER_AGENT: &str = "macro|other-agent@example.com";
    seed_users(&pool).await;
    seed(&pool, &[(OTHER_AGENT, true), (OTHER_PERSON, false)]).await;
    let repo = PgAccountManagerRepo::new(pool);
    let now = Utc::now();
    let since = now - Duration::hours(1);

    // The agent asks the person; another agent also asks the person; the
    // person asks the other agent. A lapsed request to the person counts for
    // neither the target nor the pair.
    open(&repo, now + Duration::days(7)).await;
    repo.open_request(
        Uuid::now_v7(),
        &user(PERSON),
        &user(OTHER_AGENT),
        AccountManagerRole::Manager,
        ScopeSet::DEFAULT_REQUEST,
        false,
        now + Duration::days(7),
        &by_agent(),
    )
    .await
    .unwrap();
    repo.open_request(
        Uuid::now_v7(),
        &user(OTHER_PERSON),
        &user(AGENT),
        AccountManagerRole::Managed,
        ScopeSet::DEFAULT_REQUEST,
        false,
        now - Duration::minutes(1),
        &by_agent(),
    )
    .await
    .unwrap();

    let agent_to_person = repo
        .request_load(&user(AGENT), &user(PERSON), since, now)
        .await
        .unwrap();
    assert_eq!(agent_to_person.recent_by_requester, 1);
    assert_eq!(agent_to_person.pending_for_target, 2);
    assert!(agent_to_person.pair_pending);

    // The other person's request to the agent lapsed, so it waits on nobody.
    let person_to_agent = repo
        .request_load(&user(OTHER_PERSON), &user(AGENT), since, now)
        .await
        .unwrap();
    assert_eq!(person_to_agent.recent_by_requester, 1);
    assert_eq!(person_to_agent.pending_for_target, 0);
    assert!(!person_to_agent.pair_pending);

    let later = repo
        .request_load(&user(AGENT), &user(PERSON), now + Duration::minutes(1), now)
        .await
        .unwrap();
    assert_eq!(later.recent_by_requester, 0);
}

const OTHER_PERSON: &str = "macro|other-person@example.com";
const CREATOR: &str = "macro|creator@example.com";

async fn new_team(pool: &PgPool, name: &str, owner: &str) -> Uuid {
    let team_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, $2, $3)",
        team_id,
        name,
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    team_id
}

async fn join(pool: &PgPool, user_id: &str, team_id: Uuid) {
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        user_id,
        team_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn make_teammate(pool: &PgPool, agent: &str, team_id: Uuid, created_by: &str) {
    join(pool, agent, team_id).await;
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
async fn share_team_needs_an_agent_teammate_on_the_persons_team(pool: PgPool) {
    seed(
        &pool,
        &[
            (AGENT, true),
            (PERSON, false),
            (OTHER_PERSON, false),
            (CREATOR, false),
        ],
    )
    .await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let team = new_team(&pool, "Ours", CREATOR).await;
    let other_team = new_team(&pool, "Theirs", OTHER_PERSON).await;
    join(&pool, PERSON, team).await;
    join(&pool, OTHER_PERSON, other_team).await;

    // A plain member that is an agent account, but not the team's agent.
    join(&pool, AGENT, team).await;
    assert!(!repo.share_team(&user(AGENT), &user(PERSON)).await.unwrap());

    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES ($1, $2, $3, '{}')",
        AGENT,
        team,
        CREATOR,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.share_team(&user(AGENT), &user(PERSON)).await.unwrap());
    assert!(
        !repo
            .share_team(&user(AGENT), &user(OTHER_PERSON))
            .await
            .unwrap()
    );

    // The person leaves: they no longer share a team.
    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", PERSON)
        .execute(&pool)
        .await
        .unwrap();
    assert!(!repo.share_team(&user(AGENT), &user(PERSON)).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_that_left_its_team_shares_none(pool: PgPool) {
    seed(&pool, &[(AGENT, true), (PERSON, false), (CREATOR, false)]).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let team = new_team(&pool, "Ours", CREATOR).await;
    join(&pool, PERSON, team).await;
    make_teammate(&pool, AGENT, team, CREATOR).await;
    assert!(repo.share_team(&user(AGENT), &user(PERSON)).await.unwrap());

    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", AGENT)
        .execute(&pool)
        .await
        .unwrap();

    assert!(!repo.share_team(&user(AGENT), &user(PERSON)).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manager_profile_reads_the_team_and_creator(pool: PgPool) {
    seed(&pool, &[(AGENT, true), (PERSON, false), (CREATOR, false)]).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let team = new_team(&pool, "Ours", CREATOR).await;
    make_teammate(&pool, AGENT, team, CREATOR).await;

    let profile = repo.manager_profile(&user(AGENT)).await.unwrap().unwrap();

    assert_eq!(profile.team_id, team);
    assert_eq!(profile.team_name, "Ours");
    assert_eq!(profile.created_by_user_id.unwrap().as_ref(), CREATOR);
    assert!(repo.manager_profile(&user(PERSON)).await.unwrap().is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_grant_stores_and_reads_its_scopes(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let asked = ScopeSet::of(&[AccountManagerScope::MailRead, AccountManagerScope::Tasks]);
    let grant = repo
        .open_request(
            Uuid::now_v7(),
            &user(PERSON),
            &user(AGENT),
            AccountManagerRole::Manager,
            asked,
            true,
            Utc::now() + Duration::days(7),
            &by_agent(),
        )
        .await
        .unwrap()
        .grant;
    assert_eq!(grant.scopes, asked);
    assert_eq!(repo.get(grant.id).await.unwrap().unwrap().scopes, asked);

    let wider = ScopeSet::ALL;
    let again = repo
        .open_request(
            Uuid::now_v7(),
            &user(PERSON),
            &user(AGENT),
            AccountManagerRole::Manager,
            wider,
            true,
            Utc::now() + Duration::days(7),
            &by_agent(),
        )
        .await
        .unwrap();
    assert!(!again.created);
    assert_eq!(again.grant.scopes, wider, "the same side re-asks in place");

    let other_side = repo
        .open_request(
            Uuid::now_v7(),
            &user(PERSON),
            &user(AGENT),
            AccountManagerRole::Managed,
            asked,
            true,
            Utc::now() + Duration::days(7),
            &by_person(),
        )
        .await
        .unwrap();
    assert_eq!(other_side.grant.scopes, wider, "the other side's ask stays");

    let repeat = repo
        .open_request(
            Uuid::now_v7(),
            &user(PERSON),
            &user(AGENT),
            AccountManagerRole::Manager,
            asked,
            false,
            Utc::now() + Duration::days(7),
            &by_agent(),
        )
        .await
        .unwrap();
    assert_eq!(repeat.grant.scopes, wider, "a repeat without rescope reads");

    let chosen = ScopeSet::of(&[AccountManagerScope::Calendar]);
    let now = Utc::now();
    let approved = repo
        .respond(
            grant.id,
            AccountManagerDecision::Approve,
            chosen,
            now + Duration::days(7),
            now,
            &by_person(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(approved.scopes, chosen);

    let narrower = ScopeSet::of(&[AccountManagerScope::Documents]);
    let changed = repo
        .set_scopes(grant.id, narrower, Utc::now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(changed.scopes, narrower);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_approved_or_active_scopes_change(pool: PgPool) {
    seed_users(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let pending = open(&repo, Utc::now() + Duration::days(7)).await.grant;
    let narrower = ScopeSet::of(&[AccountManagerScope::Documents]);

    assert!(
        repo.set_scopes(pending.id, narrower, Utc::now())
            .await
            .unwrap()
            .is_none()
    );

    // A legacy approval (from before approval activated grants) whose
    // window has lapsed.
    sqlx::query!(
        "UPDATE account_manager_grants SET status = 'approved' WHERE id = $1",
        pending.id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let later = Utc::now() + Duration::days(8);
    assert!(
        repo.set_scopes(pending.id, narrower, later)
            .await
            .unwrap()
            .is_none(),
        "a lapsed approval"
    );

    repo.revoke(pending.id, Some(&by_person()))
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo.set_scopes(pending.id, narrower, Utc::now())
            .await
            .unwrap()
            .is_none()
    );
}

/// Rows written by code from before scopes name none: they get all seven, so
/// grants that already work keep working.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_written_without_scopes_reaches_all_seven(pool: PgPool) {
    seed_users(&pool).await;
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grants
            (id, managed_user_id, manager_user_id, requested_by, status, expires_at)
        VALUES ($1, $2, $3, 'manager', 'pending', now() + interval '7 days')
        "#,
        id,
        PERSON,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgAccountManagerRepo::new(pool.clone());

    assert_eq!(repo.get(id).await.unwrap().unwrap().scopes, ScopeSet::ALL);

    let empty = sqlx::query!(
        "UPDATE account_manager_grants SET scopes = '{}' WHERE id = $1",
        id
    )
    .execute(&pool)
    .await;
    let unknown = sqlx::query!(
        "UPDATE account_manager_grants SET scopes = '{crm}' WHERE id = $1",
        id
    )
    .execute(&pool)
    .await;
    assert!(empty.is_err() && unknown.is_err(), "the check refuses both");
}

// Single-account managers.

const AGENT_2: &str = "macro|agent2@example.com";
const MEMBER: &str = "macro|member@example.com";

/// Two agent teammates made by `CREATOR` on a team with `PERSON` and
/// `OTHER_PERSON`, `ADMIN` its owner and `MEMBER` a plain member. Both agents
/// are single-account managers.
async fn seed_agents(pool: &PgPool) -> Uuid {
    seed(
        pool,
        &[
            (AGENT, true),
            (AGENT_2, true),
            (PERSON, false),
            (OTHER_PERSON, false),
            (CREATOR, false),
            (ADMIN, false),
            (MEMBER, false),
        ],
    )
    .await;
    let team_id = new_team(pool, "Team", ADMIN).await;
    for member in [PERSON, OTHER_PERSON, CREATOR, MEMBER] {
        join(pool, member, team_id).await;
    }
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'owner')",
        ADMIN,
        team_id,
    )
    .execute(pool)
    .await
    .unwrap();
    make_teammate(pool, AGENT, team_id, CREATOR).await;
    make_teammate(pool, AGENT_2, team_id, CREATOR).await;
    team_id
}

async fn ask_for(
    repo: &PgAccountManagerRepo,
    manager: &'static str,
    managed: &'static str,
) -> Result<OpenedRequest, PgAccountManagerRepoError> {
    repo.open_request(
        Uuid::now_v7(),
        &user(managed),
        &user(manager),
        AccountManagerRole::Manager,
        ScopeSet::DEFAULT_REQUEST,
        false,
        Utc::now() + Duration::days(7),
        &by_agent(),
    )
    .await
}

fn by_creator() -> AccountManagerActor<'static> {
    static CREATOR_ID: std::sync::LazyLock<MacroUserIdStr<'static>> =
        std::sync::LazyLock::new(|| user(CREATOR));
    AccountManagerActor {
        user_id: &CREATOR_ID,
        credential: ActorCredential::Session,
    }
}

async fn set_multiple(
    repo: &PgAccountManagerRepo,
    agent: &'static str,
    on: bool,
) -> SetAccountManagement {
    repo.set_multiple_account_management(&user(agent), on, Utc::now(), &by_creator())
        .await
        .unwrap()
}

fn rule(
    result: Result<impl std::fmt::Debug, PgAccountManagerRepoError>,
) -> Option<SingleAccountRule> {
    PgAccountManagerRepo::broken_rule(&result.expect_err("the database should refuse it"))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_database_holds_a_single_account_manager_to_one_account(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let first = ask_for(&repo, AGENT, PERSON).await.unwrap().grant;
    approve(&repo, first.id).await;

    assert_eq!(
        rule(ask_for(&repo, AGENT, OTHER_PERSON).await),
        Some(SingleAccountRule::ManagerHasAnotherAccount)
    );
    assert!(
        repo.manages_another(&user(AGENT), &user(OTHER_PERSON), Utc::now())
            .await
            .unwrap()
    );
    // The same account again is fine: approval replaces the active grant.
    let again = ask_for(&repo, AGENT, PERSON).await.unwrap();
    assert!(again.created);
    approve(&repo, again.grant.id).await;

    repo.revoke(again.grant.id, None).await.unwrap();
    assert!(ask_for(&repo, AGENT, OTHER_PERSON).await.is_ok());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lapsed_request_does_not_hold_a_single_account_managers_account(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let lapsed = ask_for(&repo, AGENT, PERSON).await.unwrap().grant;
    sqlx::query!(
        "UPDATE account_manager_grants SET expires_at = now() - interval '1 minute' WHERE id = $1",
        lapsed.id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(ask_for(&repo, AGENT, OTHER_PERSON).await.is_ok());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_requests_for_two_accounts_open_one(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);

    let (first, second) = tokio::join!(
        ask_for(&repo, AGENT, PERSON),
        ask_for(&repo, AGENT, OTHER_PERSON)
    );

    assert!(first.is_ok() != second.is_ok(), "{first:?} {second:?}");
    let refused = if first.is_ok() { second } else { first };
    assert_eq!(
        rule(refused),
        Some(SingleAccountRule::ManagerHasAnotherAccount)
    );
}

/// Two requests to different accounts, open from before the rule.
async fn two_open_requests(pool: &PgPool, repo: &PgAccountManagerRepo) -> (Uuid, Uuid) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query!(
        "ALTER TABLE account_manager_grants DISABLE TRIGGER account_manager_grants_single_account"
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let first = ask_for(repo, AGENT, PERSON).await.unwrap().grant.id;
    let second = ask_for(repo, AGENT, OTHER_PERSON).await.unwrap().grant.id;
    sqlx::query!(
        "ALTER TABLE account_manager_grants ENABLE TRIGGER account_manager_grants_single_account"
    )
    .execute(pool)
    .await
    .unwrap();
    (first, second)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_approvals_give_a_single_account_manager_one_account(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    let (first, second) = two_open_requests(&pool, &repo).await;

    let now = Utc::now();
    let actor = by_person();
    let (a, b) = tokio::join!(
        repo.respond(
            first,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            now + Duration::days(30),
            now,
            &actor,
        ),
        repo.respond(
            second,
            AccountManagerDecision::Approve,
            ScopeSet::DEFAULT_REQUEST,
            now + Duration::days(30),
            now,
            &actor,
        ),
    );

    // Each approval sees the other request still open, so the one that
    // takes the lock second is refused; neither may leave two active.
    let active = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM account_manager_grants WHERE manager_user_id = $1 AND status = 'active'"#,
        AGENT,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(active <= 1, "{a:?} {b:?}");
    for result in [a, b] {
        if let Err(error) = result {
            assert_eq!(
                PgAccountManagerRepo::broken_rule(&error),
                Some(SingleAccountRule::ManagerHasAnotherAccount)
            );
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_database_refuses_managing_a_single_account_managers_account(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);

    assert_eq!(
        rule(ask_for(&repo, AGENT_2, AGENT).await),
        Some(SingleAccountRule::ManagedAgentIsSingle)
    );

    set_multiple(&repo, AGENT, true).await;
    // A single-account manager may manage a multi-account manager.
    let grant = ask_for(&repo, AGENT_2, AGENT).await.unwrap().grant;
    assert_eq!(
        approve(&repo, grant.id).await.status,
        AccountManagerGrantStatus::Active
    );
    // ... which is its one account.
    assert_eq!(
        rule(ask_for(&repo, AGENT_2, PERSON).await),
        Some(SingleAccountRule::ManagerHasAnotherAccount)
    );
    // The managed multi-account manager still manages others.
    let first = ask_for(&repo, AGENT, PERSON).await.unwrap().grant;
    approve(&repo, first.id).await;
    let second = ask_for(&repo, AGENT, OTHER_PERSON).await.unwrap().grant;
    approve(&repo, second.id).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn turning_multiple_off_waits_for_the_agent_to_use_one_account(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    set_multiple(&repo, AGENT, true).await;
    let first = ask_for(&repo, AGENT, PERSON).await.unwrap().grant;
    approve(&repo, first.id).await;
    let second = ask_for(&repo, AGENT, OTHER_PERSON).await.unwrap().grant;

    let SetAccountManagement::InUse(in_use) = set_multiple(&repo, AGENT, false).await else {
        panic!("turning it off should be refused");
    };
    assert_eq!(in_use.managed_accounts, 2);
    assert!(in_use.multiple_account_management);
    // A direct write is refused too.
    let direct = sqlx::query!(
        "UPDATE team_agents SET multiple_account_management = false WHERE user_id = $1",
        AGENT,
    )
    .execute(&pool)
    .await;
    assert_eq!(
        PgAccountManagerRepo::broken_rule(&PgAccountManagerRepoError::Database(
            direct.unwrap_err()
        )),
        Some(SingleAccountRule::MultipleInUse)
    );

    repo.revoke(second.id, None).await.unwrap();
    let SetAccountManagement::Set(off) = set_multiple(&repo, AGENT, false).await else {
        panic!("turning it off should succeed");
    };
    assert!(!off.multiple_account_management);
    assert_eq!(off.managed_accounts, 1);

    let events = sqlx::query!(
        r#"
        SELECT e.kind, e.actor_credential, actor.id AS "actor?"
        FROM account_manager_setting_events e
        JOIN "User" agent ON agent.macro_user_id = e.agent_account_id
        LEFT JOIN "User" actor ON actor.macro_user_id = e.actor_account_id
        WHERE agent.id = $1
        ORDER BY e.id
        "#,
        AGENT,
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.actor_credential, row.actor))
    .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            (
                "multipleAccountManagementOn".to_string(),
                "session".to_string(),
                Some(CREATOR.to_string())
            ),
            (
                "multipleAccountManagementOff".to_string(),
                "session".to_string(),
                Some(CREATOR.to_string())
            ),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn turning_multiple_off_is_refused_while_the_agent_is_managed(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    set_multiple(&repo, AGENT, true).await;
    ask_for(&repo, AGENT_2, AGENT).await.unwrap();

    let SetAccountManagement::InUse(in_use) = set_multiple(&repo, AGENT, false).await else {
        panic!("turning it off should be refused");
    };
    assert_eq!(in_use.managers, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn turning_multiple_off_racing_a_second_account_leaves_the_rule_whole(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    set_multiple(&repo, AGENT, true).await;
    let first = ask_for(&repo, AGENT, PERSON).await.unwrap().grant;
    approve(&repo, first.id).await;

    let agent = user(AGENT);
    let creator = by_creator();
    let (off, second) = tokio::join!(
        repo.set_multiple_account_management(&agent, false, Utc::now(), &creator),
        ask_for(&repo, AGENT, OTHER_PERSON),
    );

    let setting = repo
        .account_management(&user(AGENT), Utc::now())
        .await
        .unwrap()
        .unwrap();
    assert!(
        setting.multiple_account_management || setting.managed_accounts <= 1,
        "{off:?} {second:?} {setting:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_owner_and_team_admins_configure_an_agent_and_the_agent_reads_its_own(pool: PgPool) {
    seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    let access = |caller: &'static str| {
        let repo = repo.clone();
        async move {
            repo.setting_access(&user(caller), &user(AGENT))
                .await
                .unwrap()
        }
    };

    assert_eq!(access(CREATOR).await, SettingAccess::Configure);
    assert_eq!(access(ADMIN).await, SettingAccess::Configure);
    assert_eq!(access(AGENT).await, SettingAccess::ReadOwn);
    assert_eq!(access(MEMBER).await, SettingAccess::None);
    assert_eq!(access(AGENT_2).await, SettingAccess::None);
    assert_eq!(
        repo.setting_access(&user(PERSON), &user(PERSON))
            .await
            .unwrap(),
        SettingAccess::None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_creator_who_left_the_team_no_longer_configures_the_agent(pool: PgPool) {
    let team_id = seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool.clone());
    sqlx::query!(
        "DELETE FROM team_user WHERE user_id = $1 AND team_id = $2",
        CREATOR,
        team_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        repo.setting_access(&user(CREATOR), &user(AGENT))
            .await
            .unwrap(),
        SettingAccess::None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_team_view_lists_each_agents_setting(pool: PgPool) {
    let team_id = seed_agents(&pool).await;
    let repo = PgAccountManagerRepo::new(pool);
    set_multiple(&repo, AGENT, true).await;
    ask_for(&repo, AGENT, PERSON).await.unwrap();
    ask_for(&repo, AGENT_2, AGENT).await.unwrap();

    let team = repo.team_account_managers(team_id).await.unwrap().unwrap();
    let mut agents = team
        .agents
        .into_iter()
        .map(|agent| {
            (
                agent.agent_user_id.as_ref().to_string(),
                agent.multiple_account_management,
                agent.managed_accounts,
                agent.managers,
            )
        })
        .collect::<Vec<_>>();
    agents.sort();

    assert_eq!(
        agents,
        [
            (AGENT_2.to_string(), false, 1, 0),
            (AGENT.to_string(), true, 1, 1),
        ]
    );
    assert_eq!(
        repo.multiple_account_management(&user(PERSON))
            .await
            .unwrap(),
        None
    );
    assert!(matches!(
        set_multiple(&repo, PERSON, true).await,
        SetAccountManagement::NotFound
    ));
}
