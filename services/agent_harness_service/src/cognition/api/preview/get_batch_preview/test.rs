use super::*;
use crate::cognition::api::{api_router, context, mount_router};
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use std::collections::HashMap;
use tower::ServiceExt;
use uuid::Uuid;

const PATH: &str = "/cognition/preview";
const VIEWER: &str = context::test::ADMISSION_TEST_USER;
const OTHER: &str = "macro|chat-preview-other@example.com";

const OWN: Uuid = Uuid::from_u128(0xc0de_0001);
const OWN_TRASHED: Uuid = Uuid::from_u128(0xc0de_0002);
const SHARED: Uuid = Uuid::from_u128(0xc0de_0003);
const PUBLIC: Uuid = Uuid::from_u128(0xc0de_0004);
const PRIVATE: Uuid = Uuid::from_u128(0xc0de_0005);
const OTHER_TRASHED: Uuid = Uuid::from_u128(0xc0de_0006);
const MISSING: Uuid = Uuid::from_u128(0xc0de_0099);

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Access,
    NoAccess,
    DoesNotExist,
}

async fn insert_user(pool: &PgPool, user_id: &str) -> anyhow::Result<()> {
    let macro_user_id = Uuid::now_v7();
    let email = user_id.trim_start_matches("macro|");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2)",
        macro_user_id,
        user_id,
        email,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn insert_chat(
    pool: &PgPool,
    chat_id: Uuid,
    owner_id: &str,
    public: bool,
    trashed: bool,
) -> anyhow::Result<()> {
    let chat_id = chat_id.to_string();
    let share_permission_id = Uuid::now_v7().to_string();
    let (link_share, link_access_level) = if public {
        (Some("PUBLIC"), Some("view"))
    } else {
        (None, None)
    };
    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel")
           VALUES ($1, $2, $3::text::"AccessLevel")"#,
        share_permission_id,
        link_share,
        link_access_level,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "Chat" (id, "userId", name, "deletedAt")
           VALUES ($1, $2, 'Secret plans', CASE WHEN $3 THEN NOW() END)"#,
        chat_id,
        owner_id,
        trashed,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "ChatPermission" ("chatId", "sharePermissionId") VALUES ($1, $2)"#,
        chat_id,
        share_permission_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn share_with(pool: &PgPool, chat_id: Uuid, user_id: &str) -> anyhow::Result<()> {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'chat', $2, 'user', 'view')"#,
        chat_id,
        user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// The viewer owns two chats (one trashed) and can read one shared with them;
/// another user owns a public, a private and a trashed chat.
async fn seed(pool: &PgPool) -> anyhow::Result<()> {
    insert_user(pool, VIEWER).await?;
    insert_user(pool, OTHER).await?;
    insert_chat(pool, OWN, VIEWER, false, false).await?;
    insert_chat(pool, OWN_TRASHED, VIEWER, false, true).await?;
    insert_chat(pool, SHARED, OTHER, false, false).await?;
    share_with(pool, SHARED, VIEWER).await?;
    insert_chat(pool, PUBLIC, OTHER, true, false).await?;
    insert_chat(pool, PRIVATE, OTHER, false, false).await?;
    insert_chat(pool, OTHER_TRASHED, OTHER, true, true).await?;
    Ok(())
}

fn body() -> serde_json::Value {
    let chat_ids: Vec<String> = [
        OWN,
        OWN_TRASHED,
        SHARED,
        PUBLIC,
        PRIVATE,
        OTHER_TRASHED,
        MISSING,
    ]
    .iter()
    .map(Uuid::to_string)
    .collect();
    serde_json::json!({ "chat_ids": chat_ids })
}

fn anonymous_request() -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(PATH)
        .header("content-type", "application/json")
        .body(Body::from(body().to_string()))
        .unwrap()
}

fn internal_request() -> Request<Body> {
    let mut request = context::test::authorized_request(PATH, body());
    request.headers_mut().remove("x-internal-macro-user-id");
    request
}

async fn previews(pool: PgPool, request: Request<Body>) -> anyhow::Result<HashMap<Uuid, Seen>> {
    let state = (*context::test::test_api_context(pool).await).clone();
    let response = mount_router(api_router(state)).oneshot(request).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await?.to_bytes();
    let response: GetBatchPreviewResponse = serde_json::from_slice(&bytes)?;
    response
        .previews
        .into_iter()
        .map(|preview| {
            let (id, seen) = match preview {
                ChatPreview::Access(data) => (data.chat_id, Seen::Access),
                ChatPreview::NoAccess(chat) => (chat.chat_id, Seen::NoAccess),
                ChatPreview::DoesNotExist(chat) => (chat.chat_id, Seen::DoesNotExist),
            };
            Ok((id.parse()?, seen))
        })
        .collect()
}

fn expect(pairs: [(Uuid, Seen); 7]) -> HashMap<Uuid, Seen> {
    pairs.into_iter().collect()
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn caller_with_no_credential_sees_only_public_chats(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;

    let seen = previews(pool, anonymous_request()).await?;

    // Private, trashed and missing chats all look alike.
    assert_eq!(
        seen,
        expect([
            (OWN, Seen::NoAccess),
            (OWN_TRASHED, Seen::NoAccess),
            (SHARED, Seen::NoAccess),
            (PUBLIC, Seen::Access),
            (PRIVATE, Seen::NoAccess),
            (OTHER_TRASHED, Seen::NoAccess),
            (MISSING, Seen::NoAccess),
        ])
    );
    Ok(())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn signed_in_caller_sees_chats_they_can_read(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;

    let seen = previews(pool, context::test::authorized_request(PATH, body())).await?;

    assert_eq!(
        seen,
        expect([
            (OWN, Seen::Access),
            (OWN_TRASHED, Seen::Access),
            (SHARED, Seen::Access),
            (PUBLIC, Seen::Access),
            (PRIVATE, Seen::NoAccess),
            (OTHER_TRASHED, Seen::DoesNotExist),
            (MISSING, Seen::DoesNotExist),
        ])
    );
    Ok(())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn internal_service_sees_every_live_chat(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;

    let seen = previews(pool, internal_request()).await?;

    assert_eq!(
        seen,
        expect([
            (OWN, Seen::Access),
            (OWN_TRASHED, Seen::DoesNotExist),
            (SHARED, Seen::Access),
            (PUBLIC, Seen::Access),
            (PRIVATE, Seen::Access),
            (OTHER_TRASHED, Seen::DoesNotExist),
            (MISSING, Seen::DoesNotExist),
        ])
    );
    Ok(())
}

/// A request naming more ids than one batch may is refused before any lookup.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn more_ids_than_one_batch_may_name_are_refused(pool: PgPool) -> anyhow::Result<()> {
    let chat_ids: Vec<String> = (0..=MAX_PREVIEW_IDS)
        .map(|i| Uuid::from_u128(i as u128).to_string())
        .collect();
    let request = Request::builder()
        .method("POST")
        .uri(PATH)
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({ "chat_ids": chat_ids }).to_string(),
        ))?;
    let state = (*context::test::test_api_context(pool).await).clone();

    let response = mount_router(api_router(state)).oneshot(request).await?;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    Ok(())
}
