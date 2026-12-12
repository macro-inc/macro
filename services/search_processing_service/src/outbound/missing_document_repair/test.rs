use super::*;

const OWNER: &str = "macro|owner@example.com";

async fn seed_owner(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        INSERT INTO public."macro_user" ("id", "username", "email", "stripe_customer_id")
        VALUES ('a1111111-1111-1111-1111-111111111111', 'owner@example.com', 'owner@example.com', 'stripe_id');
        INSERT INTO public."User" ("id", "email", "stripeCustomerId", "macro_user_id")
        VALUES ('macro|owner@example.com', 'owner@example.com', 'stripe_id', 'a1111111-1111-1111-1111-111111111111');
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A document written an hour ago, live and ready unless the caller changes it.
async fn seed_document(pool: &PgPool, id: &str, file_type: Option<&str>) {
    sqlx::query!(
        r#"
        INSERT INTO "Document" (id, name, owner, "fileType", "contentState", "createdAt", "updatedAt")
        VALUES ($1, 'name', $2, $3, 'ready',
                (now() AT TIME ZONE 'UTC') - interval '1 hour',
                (now() AT TIME ZONE 'UTC') - interval '1 hour')
        "#,
        id,
        OWNER,
        file_type,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn run(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

async fn seed_instance(pool: &PgPool, id: i64, document_id: &str, created_at: &str) {
    sqlx::query!(
        r#"
        INSERT INTO "DocumentInstance" (id, "documentId", sha, "revisionName", "createdAt", "updatedAt")
        VALUES ($1, $2, 'sha', 'name', $3::text::timestamp, $3::text::timestamp)
        "#,
        id,
        document_id,
        created_at,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn ids(documents: &[LiveDocument]) -> Vec<&str> {
    documents
        .iter()
        .map(|document| document.id.as_str())
        .collect()
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn live_documents_are_paged_in_id_order_after_the_cursor(pool: PgPool) {
    seed_owner(&pool).await;
    for (id, file_type) in [
        ("doc-a", Some("pdf")),
        ("doc-b", Some("pdf")),
        ("doc-c", Some("md")),
        ("doc-d", None),
        ("doc-e", Some("docx")),
        ("doc-f", Some("txt")),
        ("doc-g", Some("pdf")),
    ] {
        seed_document(&pool, id, file_type).await;
    }
    run(
        &pool,
        r#"
        UPDATE "Document" SET "deletedAt" = now() WHERE id = 'doc-b';
        UPDATE "Document" SET "contentState" = 'pending' WHERE id = 'doc-c';
        UPDATE "Document" SET "updatedAt" = now() AT TIME ZONE 'UTC' WHERE id = 'doc-e';
        "#,
    )
    .await;
    let live = PgLiveDocuments::new(pool);
    let page_size = PageSize::try_from(2).unwrap();

    let first = live.page_after(None, page_size).await.unwrap();
    let second = live.page_after(Some("doc-f"), page_size).await.unwrap();
    let past_the_end = live.page_after(Some("doc-g"), page_size).await.unwrap();

    assert_eq!(ids(&first), ["doc-a", "doc-f"]);
    assert_eq!(first[0].file_type, "pdf");
    assert_eq!(ids(&second), ["doc-g"]);
    assert!(past_the_end.is_empty());
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn a_full_index_reads_the_version_each_file_type_is_indexed_from(pool: PgPool) {
    seed_owner(&pool).await;
    for (id, file_type) in [
        ("pdf-1", "pdf"),
        ("docx-1", "docx"),
        ("txt-1", "txt"),
        ("trashed-1", "pdf"),
        ("new-1", "pdf"),
        ("versionless-1", "pdf"),
        ("unknown-1", "not-a-file-type"),
    ] {
        seed_document(&pool, id, Some(file_type)).await;
    }
    seed_instance(&pool, 11, "pdf-1", "2026-01-01 00:00:00").await;
    seed_instance(&pool, 12, "pdf-1", "2026-02-01 00:00:00").await;
    seed_instance(&pool, 21, "txt-1", "2026-01-01 00:00:00").await;
    seed_instance(&pool, 22, "txt-1", "2026-02-01 00:00:00").await;
    seed_instance(&pool, 31, "trashed-1", "2026-01-01 00:00:00").await;
    seed_instance(&pool, 41, "new-1", "2026-01-01 00:00:00").await;
    seed_instance(&pool, 51, "unknown-1", "2026-01-01 00:00:00").await;
    run(
        &pool,
        r#"
        INSERT INTO "DocumentBom" (id, "documentId", "createdAt", "updatedAt")
        VALUES (61, 'docx-1', '2026-01-01 00:00:00', '2026-01-01 00:00:00'),
               (62, 'docx-1', '2026-02-01 00:00:00', '2026-02-01 00:00:00');
        UPDATE "Document" SET "deletedAt" = now() WHERE id = 'trashed-1';
        UPDATE "Document" SET "createdAt" = now() AT TIME ZONE 'UTC' WHERE id = 'new-1';
        "#,
    )
    .await;
    let asked: Vec<String> = [
        "pdf-1",
        "docx-1",
        "txt-1",
        "trashed-1",
        "new-1",
        "versionless-1",
        "unknown-1",
        "never-existed",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    let mut found: Vec<(String, i64, FileType)> = documents_to_index(&pool, &asked)
        .await
        .unwrap()
        .into_iter()
        .map(|document| {
            assert_eq!(document.owner, OWNER);
            (
                document.document_id,
                document.document_version_id,
                document.file_type,
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));

    // A PDF from the version it is served from, its first; a DOCX from its
    // latest BOM; anything else from its latest version.
    assert_eq!(
        found,
        [
            ("docx-1".to_owned(), 62, FileType::Docx),
            ("pdf-1".to_owned(), 11, FileType::Pdf),
            ("txt-1".to_owned(), 22, FileType::Txt),
        ]
    );
}
