use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const USER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    parse_user(id).unwrap()
}

fn grant(id: &str) -> GrantId {
    GrantId::parse(id).unwrap()
}

fn repo(pool: PgPool) -> GrantsRepo {
    GrantsRepo::new(pool, cipher())
}

/// The refresh token is sealed at rest and opened only for its own user.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_refresh_token_is_sealed_and_only_its_users(pool: PgPool) {
    let grants = repo(pool.clone());
    grants
        .put(
            &user(USER),
            &grant("g1"),
            "notion-mcp",
            &Secret::new("rt-secret"),
        )
        .await
        .unwrap();

    let stored: Vec<u8> =
        sqlx::query_scalar!("SELECT refresh_token_ciphertext FROM connector_grants")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("rt-secret"));

    let token = grants
        .refresh_token(&user(USER), &grant("g1"))
        .await
        .unwrap();
    assert_eq!(token.unwrap().expose(), "rt-secret");
    assert!(
        grants
            .refresh_token(&user(OTHER), &grant("g1"))
            .await
            .unwrap()
            .is_none()
    );

    let listed = grants
        .of_user(&user(USER), &["g1".to_owned(), "g2".to_owned()])
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].provider_id, "notion-mcp");
    assert_eq!(listed[0].status, GrantStatus::Active);
}

/// Events apply in the grant's order: an older or repeated one changes
/// nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_status_follows_the_grants_event_order(pool: PgPool) {
    let grants = repo(pool);
    grants
        .put(&user(USER), &grant("g1"), "linear", &Secret::new("rt"))
        .await
        .unwrap();

    assert!(
        grants
            .set_status(&grant("g1"), GrantStatus::NeedsReauth, Some(2))
            .await
            .unwrap()
    );
    assert!(
        !grants
            .set_status(&grant("g1"), GrantStatus::Active, Some(1))
            .await
            .unwrap()
    );
    assert!(
        !grants
            .set_status(&grant("g1"), GrantStatus::Active, Some(2))
            .await
            .unwrap()
    );
    let status = |listed: Vec<StoredGrant>| listed[0].status;
    assert_eq!(
        status(
            grants
                .of_user(&user(USER), &["g1".to_owned()])
                .await
                .unwrap()
        ),
        GrantStatus::NeedsReauth
    );

    // Reconnecting the same grant makes it active again.
    grants
        .put(&user(USER), &grant("g1"), "linear", &Secret::new("rt2"))
        .await
        .unwrap();
    assert_eq!(
        status(
            grants
                .of_user(&user(USER), &["g1".to_owned()])
                .await
                .unwrap()
        ),
        GrantStatus::Active
    );

    assert_eq!(grants.delete(&grant("g1")).await.unwrap(), Some(user(USER)));
    assert_eq!(grants.delete(&grant("g1")).await.unwrap(), None);
}

/// Another user's grant id is never taken over.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_grant_stays_with_the_user_who_made_it(pool: PgPool) {
    let grants = repo(pool);
    grants
        .put(&user(USER), &grant("g1"), "linear", &Secret::new("mine"))
        .await
        .unwrap();
    assert!(
        grants
            .put(&user(OTHER), &grant("g1"), "linear", &Secret::new("theirs"))
            .await
            .is_err()
    );
    let token = grants
        .refresh_token(&user(USER), &grant("g1"))
        .await
        .unwrap();
    assert_eq!(token.unwrap().expose(), "mine");
}

/// A cipher over an in-memory KMS.
fn cipher() -> macro_kms::DirectCipher<std::sync::Arc<dyn macro_kms::Kms>> {
    macro_kms::DirectCipher::writer(
        std::sync::Arc::new(macro_kms::FakeKms::new()) as std::sync::Arc<dyn macro_kms::Kms>,
        macro_kms::KmsKeyId::new("alias/test".to_owned()).unwrap(),
    )
}
