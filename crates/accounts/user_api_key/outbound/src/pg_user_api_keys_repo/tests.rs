use chrono::{Duration, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgUserApiKeysRepo;
use user_api_key_core::models::UserApiKey;
use user_api_key_core::models::UserApiKeyId;
use user_api_key_core::ports::{UserApiKeyService, UserApiKeysRepo};
use user_api_key_core::service::UserApiKeyServiceImpl;

const USER_A: &str = "macro|user-a@macro.com";
const USER_B: &str = "macro|user-b@macro.com";

fn user(id: &str) -> MacroUserIdStr<'_> {
    MacroUserIdStr::parse_from_str(id).expect("valid user id")
}

async fn insert_user(pool: &PgPool, id: &str) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#,
    )
    .bind(macro_user_id)
    .bind(id)
    .execute(pool)
    .await
    .expect("macro_user should insert");
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(id)
        .bind(macro_user_id)
        .execute(pool)
        .await
        .expect("user should insert");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn insert_and_list_return_id_name_and_created_at_scoped_per_user(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let key = UserApiKey::from_raw(
        "mak_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );
    let id = UserApiKeyId::generate();

    let inserted = repo
        .insert_key(&user(USER_A), id, "Laptop", &key.hash(), None)
        .await
        .expect("insert should succeed");
    assert_eq!(inserted.id, id);
    assert_eq!(inserted.name, "Laptop");
    assert!(inserted.created_at <= chrono::Utc::now());
    assert_eq!(inserted.expires_at, None);

    let a_keys = repo.list_keys(&user(USER_A)).await.expect("list A");
    let b_keys = repo.list_keys(&user(USER_B)).await.expect("list B");
    assert_eq!(a_keys.len(), 1);
    assert_eq!(a_keys[0].id, id);
    assert_eq!(a_keys[0].name, "Laptop");
    assert_eq!(a_keys[0].created_at, inserted.created_at);
    assert_eq!(a_keys[0].expires_at, None);
    assert!(b_keys.is_empty());

    let stored_hash: Vec<u8> = sqlx::query_scalar(r#"SELECT hash FROM "UserApiKey" WHERE id = $1"#)
        .bind(id.as_uuid())
        .fetch_one(&pool)
        .await
        .expect("hash should persist");
    assert_eq!(stored_hash, key.hash());

    let key_column_exists: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM information_schema.columns
            WHERE table_name = 'UserApiKey' AND column_name = 'key'
        )
        "#,
    )
    .fetch_one(&pool)
    .await
    .expect("column probe should run");
    assert!(!key_column_exists);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn user_scoped_reads_use_composite_created_at_index(pool: PgPool) {
    let indexes: Vec<(String, String)> = sqlx::query_as(
        r#"
        SELECT indexname, indexdef
        FROM pg_indexes
        WHERE tablename = 'UserApiKey'
        ORDER BY indexname
        "#,
    )
    .fetch_all(&pool)
    .await
    .expect("index catalog should load");

    let composite = indexes
        .iter()
        .find(|(name, _)| name == "UserApiKey_user_id_created_at_id_idx");
    let (name, definition) = composite.expect("user-scoped list/count index should exist");
    assert_eq!(name, "UserApiKey_user_id_created_at_id_idx");
    assert!(
        definition.contains("(user_id, created_at DESC, id DESC)"),
        "composite index should match list/count order: {definition}"
    );
    assert!(
        indexes
            .iter()
            .all(|(index_name, _)| index_name != "UserApiKey_user_id_idx"),
        "user_id-only index is redundant with the composite prefix"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn count_keys_counts_only_caller_rows(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = PgUserApiKeysRepo::new(pool);

    repo.insert_key(
        &user(USER_A),
        UserApiKeyId::generate(),
        "a-1",
        &UserApiKey::from_raw("key-a-1").hash(),
        None,
    )
    .await
    .expect("insert A");
    repo.insert_key(
        &user(USER_A),
        UserApiKeyId::generate(),
        "a-2",
        &UserApiKey::from_raw("key-a-2").hash(),
        None,
    )
    .await
    .expect("insert A again");
    repo.insert_key(
        &user(USER_B),
        UserApiKeyId::generate(),
        "b-1",
        &UserApiKey::from_raw("key-b-1").hash(),
        None,
    )
    .await
    .expect("insert B");

    assert_eq!(
        repo.count_keys(&user(USER_A))
            .await
            .expect("count A should run"),
        2
    );
    assert_eq!(
        repo.count_keys(&user(USER_B))
            .await
            .expect("count B should run"),
        1
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_key_is_scoped_to_owner(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = PgUserApiKeysRepo::new(pool);
    let key = UserApiKey::from_raw("shared-looking-but-owned-by-a");
    let id = UserApiKeyId::generate();

    repo.insert_key(&user(USER_A), id, "owned", &key.hash(), None)
        .await
        .expect("insert should succeed");

    assert!(
        !repo
            .delete_key(&user(USER_B), id)
            .await
            .expect("delete as B should run")
    );
    assert!(
        !repo
            .delete_key(&user(USER_A), UserApiKeyId::generate())
            .await
            .expect("delete unknown should run")
    );
    assert!(
        repo.delete_key(&user(USER_A), id)
            .await
            .expect("delete as A should run")
    );
    assert!(
        repo.list_keys(&user(USER_A))
            .await
            .expect("list A")
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn find_user_id_by_key_looks_up_hash(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = PgUserApiKeysRepo::new(pool);
    let key = UserApiKey::from_raw("lookup-key");

    repo.insert_key(
        &user(USER_A),
        UserApiKeyId::generate(),
        "lookup",
        &key.hash(),
        None,
    )
    .await
    .expect("insert should succeed");

    let owner = repo
        .find_user_id_by_key(&key)
        .await
        .expect("lookup should run")
        .expect("owner should exist");
    assert_eq!(owner.as_ref(), USER_A);

    assert!(
        repo.find_user_id_by_key(&UserApiKey::from_raw("missing"))
            .await
            .expect("missing lookup should run")
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn insert_same_hash_for_second_user_is_rejected(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = PgUserApiKeysRepo::new(pool);
    let key = UserApiKey::from_raw("globally-unique-key");
    let hash = key.hash();

    repo.insert_key(&user(USER_A), UserApiKeyId::generate(), "a", &hash, None)
        .await
        .expect("first insert should succeed");
    let err = repo
        .insert_key(&user(USER_B), UserApiKeyId::generate(), "b", &hash, None)
        .await
        .expect_err("duplicate hash should fail");
    assert!(matches!(err, super::UserApiKeysRepoErr::Db(_)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_replacements_leave_exactly_one_live_key(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let user = user(USER_A);
    let (first_id, second_id) = (UserApiKeyId::generate(), UserApiKeyId::generate());
    let (first_hash, second_hash) = (UserApiKey::generate().hash(), UserApiKey::generate().hash());

    let (first, second) = tokio::join!(
        repo.replace_keys_named(&user, first_id, "Agent signup", &first_hash),
        repo.replace_keys_named(&user, second_id, "Agent signup", &second_hash),
    );
    first.unwrap();
    second.unwrap();

    let live = repo.list_keys(&user).await.unwrap();
    assert_eq!(live.len(), 1);
    assert!(live[0].id == first_id || live[0].id == second_id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn repeating_a_one_time_key_keeps_the_first_live_until_replaced(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let service = UserApiKeyServiceImpl::new(repo.clone());
    let user = user(USER_A);

    let first = service
        .create_key_once(&user, "Agent signup")
        .await
        .unwrap()
        .expect("the first call mints a key");
    let repeat = service
        .create_key_once(&user, "Agent signup")
        .await
        .unwrap();

    assert!(repeat.is_none());
    let first_key = UserApiKey::from_raw(first.key.clone());
    let first_owner = repo.find_user_id_by_key(&first_key).await.unwrap();
    assert_eq!(
        first_owner.as_ref().map(|owner| owner.as_ref()),
        Some(USER_A)
    );

    let replaced = service.replace_key(&user, "Agent signup").await.unwrap();

    assert!(
        repo.find_user_id_by_key(&first_key)
            .await
            .unwrap()
            .is_none()
    );
    let replaced_owner = repo
        .find_user_id_by_key(&UserApiKey::from_raw(replaced.key))
        .await
        .unwrap();
    assert_eq!(
        replaced_owner.as_ref().map(|owner| owner.as_ref()),
        Some(USER_A)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn racing_one_time_keys_mint_exactly_one(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let user = user(USER_A);
    let (first_hash, second_hash) = (UserApiKey::generate().hash(), UserApiKey::generate().hash());

    let (first, second) = tokio::join!(
        repo.insert_key_unless_named(&user, UserApiKeyId::generate(), "Agent signup", &first_hash),
        repo.insert_key_unless_named(
            &user,
            UserApiKeyId::generate(),
            "Agent signup",
            &second_hash
        ),
    );

    let minted = [first.unwrap(), second.unwrap()];
    assert_eq!(minted.iter().flatten().count(), 1);
    assert_eq!(repo.list_keys(&user).await.unwrap().len(), 1);
}

// A key minted beside the ones it replaces retires them once it is
// presented: the older keys of its name go; it, a newer one and the user's
// other keys stay, and an older or someone else's key revokes nothing.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn presenting_a_key_revokes_only_the_older_keys_of_its_name(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let service = UserApiKeyServiceImpl::new(repo.clone());
    let user_a = user(USER_A);
    let other_name = service.create_key(&user_a, "Laptop", None).await.unwrap();
    let oldest = service.create_key(&user_a, "Brain", None).await.unwrap();
    let presented = service.create_key(&user_a, "Brain", None).await.unwrap();
    let newer = service.create_key(&user_a, "Brain", None).await.unwrap();
    let someone_elses = service
        .create_key(&user(USER_B), "Brain", None)
        .await
        .unwrap();
    let live = |key: &str| {
        let repo = repo.clone();
        let key = UserApiKey::from_raw(key.to_owned());
        async move { repo.find_user_id_by_key(&key).await.unwrap().is_some() }
    };

    let by_the_oldest = service
        .revoke_named_before(&user_a, "Brain", &UserApiKey::from_raw(oldest.key.clone()))
        .await
        .unwrap();
    let by_another_user = service
        .revoke_named_before(
            &user_a,
            "Brain",
            &UserApiKey::from_raw(someone_elses.key.clone()),
        )
        .await
        .unwrap();
    assert_eq!((by_the_oldest, by_another_user), (0, 0));

    let revoked = service
        .revoke_named_before(
            &user_a,
            "Brain",
            &UserApiKey::from_raw(presented.key.clone()),
        )
        .await
        .unwrap();

    assert_eq!(revoked, 1);
    assert!(!live(&oldest.key).await);
    assert!(live(&presented.key).await);
    assert!(live(&newer.key).await);
    assert!(live(&other_name.key).await);
    assert!(live(&someone_elses.key).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn expiration_is_persisted_enforced_on_lookup_and_deletable(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = PgUserApiKeysRepo::new(pool.clone());
    let service = UserApiKeyServiceImpl::new(repo.clone());
    let user_a = user(USER_A);

    let never = service
        .create_key(&user_a, "Permanent", None)
        .await
        .expect("permanent key should create");
    assert_eq!(never.expires_at, None);

    let future = Utc::now() + Duration::days(30);
    let expiring = service
        .create_key(&user_a, "Short-lived", Some(future))
        .await
        .expect("future key should create");
    assert_eq!(
        expiring.expires_at.map(|ts| ts.timestamp()),
        Some(future.timestamp())
    );

    let past = Utc::now() - Duration::minutes(5);
    let past_err = service
        .create_key(&user_a, "Already expired", Some(past))
        .await
        .expect_err("past expiration must reject");
    assert!(matches!(
        past_err,
        user_api_key_core::models::UserApiKeyError::BadRequest(_)
    ));

    // Both permanent and future keys resolve via find_user_id_by_key.
    assert_eq!(
        repo.find_user_id_by_key(&UserApiKey::from_raw(&never.key))
            .await
            .unwrap()
            .as_ref()
            .map(|owner| owner.as_ref()),
        Some(USER_A)
    );
    assert_eq!(
        repo.find_user_id_by_key(&UserApiKey::from_raw(&expiring.key))
            .await
            .unwrap()
            .as_ref()
            .map(|owner| owner.as_ref()),
        Some(USER_A)
    );

    // Move the expiring key into the past directly in Postgres to simulate expiry.
    sqlx::query!(
        r#"UPDATE "UserApiKey" SET expires_at = now() - interval '1 second' WHERE id = $1"#,
        expiring.id.as_uuid(),
    )
    .execute(&pool)
    .await
    .expect("backdate expires_at");

    // Expired key is rejected on lookup, still appears in list_keys and count_keys.
    assert!(
        repo.find_user_id_by_key(&UserApiKey::from_raw(&expiring.key))
            .await
            .unwrap()
            .is_none()
    );
    let listed = service.list_keys(&user_a).await.unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(repo.count_keys(&user_a).await.unwrap(), 2);
    let expired_entry = listed.iter().find(|k| k.id == expiring.id).unwrap();
    assert!(expired_entry.expires_at.is_some_and(|ts| ts <= Utc::now()));

    // Deleting an expired key succeeds cleanly.
    service
        .delete_key(&user_a, expiring.id)
        .await
        .expect("delete expired key should succeed");
    assert_eq!(service.list_keys(&user_a).await.unwrap().len(), 1);
}
