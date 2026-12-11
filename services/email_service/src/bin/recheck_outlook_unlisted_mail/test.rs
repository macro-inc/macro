use clap::Parser as _;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

use super::recheck;
use crate::inbound::Cli;

/// An Outlook link whose discovery recorded `deletions-id` as Recoverable
/// Items and whose catalog lists only Inbox, with one message in Inbox, two
/// in Deletions and one in a folder the catalog never listed. An incomplete
/// catalog leaves the link undiscovered.
async fn outlook_link(pool: &PgPool, catalog_complete: bool) -> anyhow::Result<Uuid> {
    let link = Uuid::now_v7();
    let address = format!("outlook-{link}@example.com");
    sqlx::query!(
        r#"
        INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider,grant_generation)
        VALUES ($1,'macro|' || $2,'outlook-owner',$2,'OUTLOOK',1)
        "#,
        link,
        address
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,recoverable_folder_ids)
        VALUES ($1,$2,1,'folder_catalog','mail',$3,ARRAY['deletions-id'])
        "#,
        Uuid::now_v7(),
        link,
        catalog_complete
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_mailbox_folders (link_id,provider_id,display_name,role,catalog_generation) VALUES ($1,'inbox-id','Inbox','inbox',1)",
        link
    )
    .execute(pool)
    .await?;
    let thread = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id,link_id) VALUES ($1,$2)",
        thread,
        link
    )
    .execute(pool)
    .await?;
    for folder in ["inbox-id", "deletions-id", "deletions-id", "unknown-id"] {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO email_messages (id,thread_id,link_id,provider_id,provider_folder_id) VALUES ($1,$2,$3,$4,$5)",
            id,
            thread,
            link,
            id.to_string(),
            folder
        )
        .execute(pool)
        .await?;
    }
    Ok(link)
}

async fn queued(pool: &PgPool) -> anyhow::Result<Option<i64>> {
    Ok(
        sqlx::query_scalar!("SELECT count(*) FROM email_message_reconciliation")
            .fetch_one(pool)
            .await?,
    )
}

fn cli(args: &[&str]) -> Cli {
    Cli::try_parse_from(
        ["recheck_outlook_unlisted_mail", "--env", "local"]
            .iter()
            .chain(args),
    )
    .expect("valid arguments")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dry_run_counts_every_outlook_link_on_a_read_only_session(
    pool: PgPool,
) -> anyhow::Result<()> {
    outlook_link(&pool, true).await?;
    outlook_link(&pool, false).await?;
    let read_only = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(
            (*pool.connect_options())
                .clone()
                .options([("default_transaction_read_only", "on")]),
        )
        .await?;

    let report = recheck(read_only, &cli(&["--all-links"])).await?;

    assert_eq!(report.failed, Vec::<Uuid>::new());
    assert_eq!(
        report.outcomes.into_iter().collect::<Vec<_>>(),
        [("planned", 1), ("undiscovered", 1)]
    );
    assert_eq!(
        (
            report.counts.recoverable,
            report.counts.other,
            report.counts.queued
        ),
        (2, 1, 0)
    );
    assert_eq!(queued(&pool).await?, Some(0));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_leaves_links_it_cannot_recheck_alone(pool: PgPool) -> anyhow::Result<()> {
    let undiscovered = outlook_link(&pool, false).await?;
    let unknown = Uuid::now_v7();

    let report = recheck(
        pool.clone(),
        &cli(&[
            "--link-id",
            &format!("{undiscovered},{unknown}"),
            "--execute",
            "--yes",
        ]),
    )
    .await?;

    assert_eq!(
        report.outcomes.into_iter().collect::<Vec<_>>(),
        [("not_outlook", 1), ("undiscovered", 1)]
    );
    assert_eq!(queued(&pool).await?, Some(0));
    Ok(())
}
