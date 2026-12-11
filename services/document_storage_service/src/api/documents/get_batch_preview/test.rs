use super::*;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

const READER: &str = "macro|preview-reader@example.com";
const OTHER: &str = "macro|preview-other@example.com";

const OWN: Uuid = Uuid::from_u128(0xd0c_0001);
const OWN_TRASHED: Uuid = Uuid::from_u128(0xd0c_0002);
const SHARED: Uuid = Uuid::from_u128(0xd0c_0003);
const PUBLIC: Uuid = Uuid::from_u128(0xd0c_0004);
const PRIVATE: Uuid = Uuid::from_u128(0xd0c_0005);
const OTHER_TRASHED: Uuid = Uuid::from_u128(0xd0c_0006);
const MISSING: Uuid = Uuid::from_u128(0xd0c_0099);
const ALL: [Uuid; 7] = [
    OWN,
    OWN_TRASHED,
    SHARED,
    PUBLIC,
    PRIVATE,
    OTHER_TRASHED,
    MISSING,
];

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

async fn insert_document(
    pool: &PgPool,
    document_id: Uuid,
    owner_id: &str,
    public: bool,
    trashed: bool,
) -> anyhow::Result<()> {
    let document_id = document_id.to_string();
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
        r#"INSERT INTO "Document" (id, name, owner, "fileType", "deletedAt")
           VALUES ($1, 'Secret plans', $2, 'md', CASE WHEN $3 THEN NOW() END)"#,
        document_id,
        owner_id,
        trashed,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES ($1, $2)"#,
        document_id,
        share_permission_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn share_with(pool: &PgPool, document_id: Uuid, user_id: &str) -> anyhow::Result<()> {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'document', $2, 'user', 'view')"#,
        document_id,
        user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// The reader owns two documents (one trashed) and can read one shared with
/// them; another user owns a public, a private and a trashed public document.
async fn seed(pool: &PgPool) -> anyhow::Result<()> {
    insert_user(pool, READER).await?;
    insert_user(pool, OTHER).await?;
    insert_document(pool, OWN, READER, false, false).await?;
    insert_document(pool, OWN_TRASHED, READER, false, true).await?;
    insert_document(pool, SHARED, OTHER, false, false).await?;
    share_with(pool, SHARED, READER).await?;
    insert_document(pool, PUBLIC, OTHER, true, false).await?;
    insert_document(pool, PRIVATE, OTHER, false, false).await?;
    insert_document(pool, OTHER_TRASHED, OTHER, true, true).await?;
    Ok(())
}

/// What the route answers `viewer` for every seeded id, as the handler builds it.
async fn previews(pool: &PgPool, viewer: PreviewViewer<'_>) -> anyhow::Result<HashMap<Uuid, Seen>> {
    let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let ids: Vec<String> = ALL.iter().map(Uuid::to_string).collect();
    let viewer_id = match viewer {
        PreviewViewer::User(user_id) => Some(user_id),
        PreviewViewer::Internal | PreviewViewer::Anonymous => None,
    };
    let found =
        macro_db_client::document::preview::batch_get_document_preview_v2(pool, &ids, viewer_id)
            .await?;
    document_previews(&access, viewer, found)
        .await
        .map_err(|error| anyhow::anyhow!("{error:?}"))?
        .into_iter()
        .map(|preview| {
            let (id, seen) = match preview {
                DocumentPreview::Access(data) => (data.document_id, Seen::Access),
                DocumentPreview::NoAccess(document) => (document.document_id, Seen::NoAccess),
                DocumentPreview::DoesNotExist(document) => {
                    (document.document_id, Seen::DoesNotExist)
                }
            };
            Ok((id.parse()?, seen))
        })
        .collect()
}

fn expect(seen: [Seen; 7]) -> HashMap<Uuid, Seen> {
    ALL.into_iter().zip(seen).collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn caller_with_no_credential_sees_only_public_documents(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;

    let seen = previews(&pool, PreviewViewer::Anonymous).await?;

    // Private, trashed and missing documents all look alike.
    use Seen::*;
    assert_eq!(
        seen,
        expect([
            NoAccess, NoAccess, NoAccess, Access, NoAccess, NoAccess, NoAccess
        ])
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn signed_in_caller_sees_documents_they_can_read(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let reader = MacroUserIdStr::try_from(READER.to_owned())?;

    let seen = previews(&pool, PreviewViewer::User(&reader)).await?;

    use Seen::*;
    assert_eq!(
        seen,
        expect([
            Access,
            Access,
            Access,
            Access,
            NoAccess,
            DoesNotExist,
            DoesNotExist
        ])
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn internal_service_sees_every_live_document(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;

    let seen = previews(&pool, PreviewViewer::Internal).await?;

    use Seen::*;
    assert_eq!(
        seen,
        expect([
            Access,
            DoesNotExist,
            Access,
            Access,
            Access,
            DoesNotExist,
            DoesNotExist
        ])
    );
    Ok(())
}

/// A request naming more ids than one batch may is refused before any lookup.
#[test]
fn refuses_more_ids_than_one_batch_may_name() {
    let ids = |count: usize| -> Vec<String> {
        (0..count)
            .map(|i| Uuid::from_u128(i as u128).to_string())
            .collect()
    };

    assert!(refuse_oversized_batch(&ids(MAX_PREVIEW_IDS)).is_none());
    let refusal = refuse_oversized_batch(&ids(MAX_PREVIEW_IDS + 1));
    assert_eq!(
        refusal.map(|response| response.status()),
        Some(StatusCode::BAD_REQUEST)
    );
}
