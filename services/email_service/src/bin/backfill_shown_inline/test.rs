use clap::Parser as _;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::backfill;
use crate::inbound::{Cli, Mode, Outcome, Summary};

const SIGNATURE: &str = r#"<p>Regards</p><img src="cid:logo@example.com">"#;

/// One message showing `logo@example.com` inline, and attachments linked to
/// documents: the logo, a report it never shows, one without a Content-ID,
/// and one already decided. Returns the attachment ids in id order.
async fn seed(pool: &PgPool) -> anyhow::Result<[Uuid; 4]> {
    let mut transaction = pool.begin().await?;
    sqlx::raw_sql("SET LOCAL session_replication_role = 'replica'")
        .execute(&mut *transaction)
        .await?;
    let message = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, body_html_sanitized) VALUES ($1, $2, $3, $4)",
        message,
        Uuid::now_v7(),
        Uuid::now_v7(),
        SIGNATURE,
    )
    .execute(&mut *transaction)
    .await?;
    let mut ids = [(); 4].map(|()| Uuid::now_v7());
    ids.sort();
    for (id, content_id, shown_inline) in [
        (ids[0], Some("<logo@example.com>"), None),
        (ids[1], Some("<report@example.com>"), None),
        (ids[2], None, None),
        (ids[3], Some("<logo@example.com>"), Some(false)),
    ] {
        sqlx::query!(
            "INSERT INTO email_attachments (id, message_id, content_id, shown_inline) VALUES ($1, $2, $3, $4)",
            id,
            message,
            content_id,
            shown_inline,
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "INSERT INTO document_email (document_id, email_attachment_id) VALUES ($1, $2)",
            id.to_string(),
            id,
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(ids)
}

async fn stored(pool: &PgPool, ids: &[Uuid]) -> anyhow::Result<Vec<Option<bool>>> {
    let rows = sqlx::query!(
        "SELECT id, shown_inline FROM email_attachments WHERE id = ANY($1) ORDER BY id",
        ids,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| row.shown_inline).collect())
}

fn cli(args: &[&str]) -> Cli {
    Cli::try_parse_from(
        ["backfill_shown_inline", "--env", "local"]
            .iter()
            .chain(args),
    )
    .expect("valid arguments")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn previews_then_fills_pending_attachments_in_resumable_pages(
    pool: PgPool,
) -> anyhow::Result<()> {
    let ids = seed(&pool).await?;

    let (preview, outcome) = backfill(&pool, &cli(&[])).await;
    assert_eq!(outcome, Outcome::Success);
    assert_eq!(
        preview,
        Summary {
            mode: Some(Mode::DryRun),
            batches: 1,
            scanned: 4,
            pending: 2,
            complete: true,
            ..Summary::default()
        }
    );
    assert_eq!(stored(&pool, &ids).await?, [None, None, None, Some(false)]);

    let (first, outcome) = backfill(
        &pool,
        &cli(&[
            "--execute",
            "--yes",
            "--batch-size",
            "1",
            "--max-batches",
            "1",
        ]),
    )
    .await;
    assert_eq!(outcome, Outcome::Success);
    assert_eq!((first.filled, first.complete), (1, false));
    assert_eq!(first.next_after, Some(ids[0]));
    assert_eq!(
        stored(&pool, &ids).await?,
        [Some(true), None, None, Some(false)]
    );

    let resume = ids[0].to_string();
    let (rest, outcome) = backfill(
        &pool,
        &cli(&[
            "--execute",
            "--yes",
            "--batch-size",
            "2",
            "--after",
            &resume,
        ]),
    )
    .await;
    assert_eq!(outcome, Outcome::Success);
    assert_eq!((rest.scanned, rest.filled, rest.complete), (3, 1, true));
    assert_eq!(rest.next_after, None);
    assert_eq!(
        stored(&pool, &ids).await?,
        [Some(true), Some(false), None, Some(false)]
    );

    // Nothing is left to fill, so a rerun writes nothing.
    let (rerun, _) = backfill(&pool, &cli(&["--execute", "--yes"])).await;
    assert_eq!((rerun.pending, rerun.filled), (0, 0));
    Ok(())
}
