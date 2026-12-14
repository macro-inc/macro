use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

const OWNER: &str = "macro|owner@example.com";
const LINK: &str = "00000000-0000-0000-0000-00000000a001";
const MESSAGE: &str = "00000000-0000-0000-0000-00000000c001";
const OTHER_MESSAGE: &str = "00000000-0000-0000-0000-00000000c002";

const A: &str = "00000000-0000-0000-0000-0000000e0001";
const B: &str = "00000000-0000-0000-0000-0000000e0002";
const B_ELSEWHERE: &str = "00000000-0000-0000-0000-0000000e0003";

/// Imported from A only.
const FROM_A: &str = "0d000000-0000-0000-0000-000000000001";
/// Imported from B and from the same file on another message.
const FROM_B: &str = "0d000000-0000-0000-0000-000000000002";

async fn seed(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';

        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
        VALUES ('{LINK}', '{OWNER}', 'owner', 'owner@example.com', 'OUTLOOK');
        INSERT INTO email_threads (id, link_id)
        VALUES ('00000000-0000-0000-0000-00000000b001', '{LINK}');
        INSERT INTO email_messages (id, thread_id, link_id)
        VALUES ('{MESSAGE}', '00000000-0000-0000-0000-00000000b001', '{LINK}'),
               ('{OTHER_MESSAGE}', '00000000-0000-0000-0000-00000000b001', '{LINK}');
        INSERT INTO email_attachments (id, message_id, filename, upload_claimed_at)
        VALUES ('{A}', '{MESSAGE}', 'a.pdf', now() - interval '1 hour'),
               ('{B}', '{MESSAGE}', 'b.pdf', now() - interval '1 hour'),
               ('{B_ELSEWHERE}', '{OTHER_MESSAGE}', 'b.pdf', now() - interval '1 hour');

        INSERT INTO "Document" (id, name, owner)
        VALUES ('{FROM_A}', 'a', '{OWNER}'), ('{FROM_B}', 'b', '{OWNER}');
        INSERT INTO document_email (document_id, email_attachment_id)
        VALUES ('{FROM_A}', '{A}'), ('{FROM_B}', '{B}'), ('{FROM_B}', '{B_ELSEWHERE}');

        COMMIT;
        "#
    ))
    .execute(pool)
    .await?;

    Ok(())
}

/// The attachments whose imported document was deleted, in id order.
async fn import_deleted(pool: &Pool<Postgres>) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT id::text FROM email_attachments
         WHERE import_deleted_at IS NOT NULL ORDER BY id",
    )
    .fetch_all(pool)
    .await?)
}

async fn delete_document(pool: &Pool<Postgres>, id: &str) -> anyhow::Result<()> {
    sqlx::query(r#"DELETE FROM "Document" WHERE id = $1"#)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_an_imported_document_marks_every_attachment_it_came_from(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed(&pool).await?;

    delete_document(&pool, FROM_B).await?;

    assert_eq!(
        import_deleted(&pool).await?,
        [B, B_ELSEWHERE].map(String::from).to_vec()
    );
    Ok(())
}

// Only a permanent delete removes the link; a document in the Trash keeps it
// and can be restored, and emptying the Trash later deletes it for good.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_document_moved_to_the_trash_is_marked_only_when_deleted_for_good(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed(&pool).await?;

    sqlx::query(r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#)
        .bind(FROM_A)
        .execute(&pool)
        .await?;
    assert!(import_deleted(&pool).await?.is_empty());

    delete_document(&pool, FROM_A).await?;
    assert_eq!(import_deleted(&pool).await?, [A].map(String::from).to_vec());
    Ok(())
}

// A message deleted at the provider takes its attachments and their links;
// the documents stay, so no attachment left is marked.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_message_marks_no_attachment(pool: Pool<Postgres>) -> anyhow::Result<()> {
    seed(&pool).await?;

    sqlx::query("DELETE FROM email_messages WHERE id = $1::uuid")
        .bind(MESSAGE)
        .execute(&pool)
        .await?;

    assert!(import_deleted(&pool).await?.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_a_link_while_its_document_stays_marks_nothing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed(&pool).await?;

    sqlx::query("DELETE FROM document_email WHERE email_attachment_id = $1::uuid")
        .bind(A)
        .execute(&pool)
        .await?;

    assert!(import_deleted(&pool).await?.is_empty());
    Ok(())
}
