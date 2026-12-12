use super::*;
use anyhow::Result;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

async fn remove_message_labels(pool: &Pool<Postgres>, message_id: Uuid) -> Result<()> {
    sqlx::query!(
        r#"
        DELETE FROM email_message_labels
        WHERE message_id = $1
        "#,
        message_id
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn attachment_is_claimed(pool: &Pool<Postgres>, attachment_id: Uuid) -> Result<bool> {
    let claimed_at = sqlx::query_scalar!(
        r#"
        SELECT upload_claimed_at
        FROM email_attachments
        WHERE id = $1
        "#,
        attachment_id
    )
    .fetch_one(pool)
    .await?;

    Ok(claimed_at.is_some())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
// should return attachments for thread with sent message
async fn thread_attachments_for_backfill_condition_1(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000101")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    // Only the application/pdf attachment should be included - others have wrong file type or
    // null filename
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].filename, Some("sent_doc.pdf".to_string()));
    assert_eq!(res[0].mime_type, "application/pdf");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
// should return attachments for thread with important labeled message
async fn thread_attachments_for_backfill_condition_2(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000102")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert_eq!(res.len(), 1);
    assert_eq!(res[0].filename, Some("important_doc.pdf".to_string()));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
async fn thread_attachments_for_backfill_requires_important_label(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    remove_message_labels(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-0000002a0201")?,
    )
    .await?;

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000102")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert!(res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
// should return attachments for thread with same domain contact message
async fn thread_attachments_for_backfill_condition_3(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000103")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert_eq!(res.len(), 1);
    assert_eq!(res[0].filename, Some("same_domain_doc.pdf".to_string()));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
async fn thread_attachments_for_backfill_rejects_domain_suffix(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000106")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert!(res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
async fn thread_attachments_for_backfill_matches_domain_case_insensitively(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000107")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].filename,
        Some("mixed_case_domain_doc.pdf".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
// should return empty when no messages match any condition
async fn thread_attachments_for_backfill_no_matching_messages(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000104")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert!(res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
// should return attachments for thread with whitelisted domain message
async fn thread_attachments_for_backfill_condition_4(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE

    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000105")?;
    let res = thread_document_atts_for_backfill(&pool, thread_id).await?;

    assert_eq!(res.len(), 1);
    assert_eq!(res[0].filename, Some("docusign_doc.pdf".to_string()));
    assert_eq!(res[0].mime_type, "application/pdf");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_job_attachments_for_backfill")
    )
)]
async fn job_attachments_for_backfill_includes_previously_contacted_participants(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;
    let res = fetch_job_attachments_for_backfill(&pool, link_id).await?;

    let filenames: Vec<&str> = res
        .iter()
        .map(|attachment| attachment.filename.as_deref().unwrap())
        .collect();
    assert_eq!(
        filenames,
        vec![
            "also_included_doc.docx",
            "mixed_thread_doc.pdf",
            "valid_document.pdf"
        ]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_job_attachments_for_backfill")
    )
)]
async fn job_attachments_for_backfill_excludes_ineligible_and_filtered_attachments(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;
    let res = fetch_job_attachments_for_backfill(&pool, link_id).await?;
    let filenames: Vec<&str> = res
        .iter()
        .filter_map(|attachment| attachment.filename.as_deref())
        .collect();

    assert!(!filenames.contains(&"excluded_document.pdf"));
    assert!(!filenames.contains(&"self_only.pdf"));
    assert!(!filenames.contains(&"filtered_image.jpg"));
    assert_eq!(res.len(), 3);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_job_attachments_for_backfill")
    )
)]
async fn job_attachments_for_backfill_allows_missing_self_contact(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000002a")?;
    let res = fetch_job_attachments_for_backfill(&pool, link_id).await?;

    assert_eq!(res.len(), 1);
    assert_eq!(res[0].filename.as_deref(), Some("missing_self_contact.pdf"));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_job_attachments_for_backfill")
    )
)]
async fn job_attachments_for_backfill_does_not_leak_other_links(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;
    let res = fetch_job_attachments_for_backfill(&pool, link_id).await?;

    assert!(
        res.iter()
            .all(|attachment| attachment.filename.as_deref() != Some("other_link_document.pdf"))
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_1_user_sent_message(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test condition 1: user sent the message
    let message_provider_id = "target-msg-101";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 1 attachment (sent_message_doc.pdf)
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("sent_message_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");
    assert_eq!(res[0].metadata.email_provider_id, "target-msg-101");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_2_important_label(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test condition 2: message has IMPORTANT label
    let message_provider_id = "target-msg-201";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 1 attachment (important_doc.pdf)
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("important_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");
    assert_eq!(res[0].metadata.email_provider_id, "target-msg-201");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_require_important_label(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    remove_message_labels(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-0000000e0201")?,
    )
    .await?;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "target-msg-201",
    )
    .await?;

    assert!(res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_3_same_domain(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test condition 3: message from same domain as user
    let message_provider_id = "target-msg-301";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 1 attachment (same_domain_doc.pdf)
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("same_domain_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");
    assert_eq!(res[0].metadata.email_provider_id, "target-msg-301");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_rejects_domain_suffix(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "target-msg-901",
    )
    .await?;

    assert!(res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_matches_domain_case_insensitively(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "target-msg-1001",
    )
    .await?;

    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("mixed_case_domain_doc.pdf".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_4_whitelisted_domain(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test condition 4: message from whitelisted domain
    let message_provider_id = "target-msg-801";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 1 attachment (whitelisted_domain_doc.pdf)
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("whitelisted_domain_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");
    assert_eq!(res[0].metadata.email_provider_id, "target-msg-801");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_5_contacted_participant_claims(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_provider_id = "target-msg-401";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("previously_contacted_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");
    assert_eq!(res[0].metadata.email_provider_id, "target-msg-401");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_5_repeated_invocation_does_not_reclaim(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;
    let first_res = new_email_document_atts(&pool, link_id, "target-msg-401").await?;
    let second_res = new_email_document_atts(&pool, link_id, "target-msg-401").await?;

    assert_eq!(first_res.len(), 1);
    assert!(second_res.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn condition_five_timeout_rolls_back_the_claim_and_pool_settings(
    pool: Pool<Postgres>,
) -> Result<()> {
    let worker = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(pool.connect_options().as_ref().clone().options([
            ("plan_cache_mode", "force_generic_plan"),
            ("statement_timeout", "15s"),
        ]))
        .await?;
    // Wait after the qualifying row was updated. The server's real statement
    // timeout must undo that update and restore the worker's session settings.
    sqlx::raw_sql(
        "CREATE FUNCTION wait_after_claim() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF current_setting('plan_cache_mode') <> 'force_generic_plan'
                 OR current_setting('statement_timeout') <> '10s' THEN
                 RAISE EXCEPTION 'unexpected claim settings';
             END IF;
             PERFORM pg_advisory_xact_lock(9418, 1);
             RETURN NULL;
         END $$;
         CREATE TRIGGER wait_after_claim AFTER UPDATE OF upload_claimed_at ON email_attachments
         FOR EACH ROW EXECUTE FUNCTION wait_after_claim()",
    )
    .execute(&pool)
    .await?;
    let mut blocker = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(9418, 1) AS lock")
        .execute(&mut *blocker)
        .await?;

    let link = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;
    let attachment = Uuid::parse_str("00000000-0000-0000-0000-0000004a0401")?;
    let error = new_email_document_atts(&worker, link, "target-msg-401")
        .await
        .unwrap_err();
    let sqlstate = error
        .downcast_ref::<sqlx::Error>()
        .and_then(|error| error.as_database_error()?.code());
    assert_eq!(sqlstate.as_deref(), Some("57014"), "{error}");
    assert!(!attachment_is_claimed(&pool, attachment).await?);
    blocker.rollback().await?;

    assert_eq!(
        new_email_document_atts(&worker, link, "target-msg-401")
            .await?
            .len(),
        1
    );
    let settings = sqlx::query!(
        "SELECT current_setting('plan_cache_mode') AS \"plan!\", current_setting('statement_timeout') AS \"timeout!\""
    )
    .fetch_one(&worker)
    .await?;
    assert_eq!(settings.plan, "force_generic_plan");
    assert_eq!(settings.timeout, "15s");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_5_never_contacted_participant_does_not_claim(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "target-msg-601",
    )
    .await?;

    assert!(res.is_empty());
    assert!(
        !attachment_is_claimed(
            &pool,
            Uuid::parse_str("00000000-0000-0000-0000-0000006a0601")?
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_5_self_is_only_contacted_participant(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "target-msg-1101",
    )
    .await?;

    assert!(res.is_empty());
    assert!(
        !attachment_is_claimed(
            &pool,
            Uuid::parse_str("00000000-0000-0000-0000-000000aa1101")?
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_condition_5_missing_self_contact_allows_contacted_participant(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000002a")?,
        "target-msg-1301",
    )
    .await?;

    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename.as_deref(),
        Some("missing_self_contact.pdf")
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_excludes_already_uploaded(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test document_email exclusion
    let message_provider_id = "target-msg-701";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 0 attachments (attachment already exists in document_email)
    assert_eq!(res.len(), 0);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_filters_mime_types(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test that filtered mime types are excluded
    let message_provider_id = "target-msg-101";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should only return PDF, not image or zip
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("sent_message_doc.pdf".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "application/pdf");

    // Verify no filtered mime types are present
    for attachment in &res {
        assert!(!attachment.metadata.mime_type.starts_with("image/"));
        assert!(!attachment.metadata.mime_type.contains("zip"));
        assert_ne!(attachment.metadata.mime_type, "application/ics");
        assert_ne!(
            attachment.metadata.mime_type,
            "application/x-sharing-metadata-xml"
        );
    }

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_thread_exists_logic(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let target_message_id = Uuid::parse_str("00000000-0000-0000-0000-0000000e0202")?;
    sqlx::query!(
        r#"
        INSERT INTO email_messages (
            id, provider_id, thread_id, link_id, from_contact_id, internal_date_ts
        )
        VALUES (
            $1,
            'other-msg-202',
            '00000000-0000-0000-0000-000000000102',
            '00000000-0000-0000-0000-00000000001a',
            '00000000-0000-0000-0000-0000000c0002',
            NOW()
        )
        "#,
        target_message_id
    )
    .execute(&pool)
    .await?;

    sqlx::query!(
        r#"
        UPDATE email_attachments
        SET message_id = $1
        WHERE message_id = '00000000-0000-0000-0000-0000000e0201'
        "#,
        target_message_id
    )
    .execute(&pool)
    .await?;

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?,
        "other-msg-202",
    )
    .await?;

    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("important_doc.pdf".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn insertable_attachments_returns_first_query_when_available(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // Test that when first query (conditions 1-3) returns results,
    // the second query (condition 4) is not executed

    // Use a message that meets condition 1 (is_sent = true)
    let message_provider_id = "target-msg-101";
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return result from first query
    assert_eq!(res.len(), 1);
    assert_eq!(
        res[0].metadata.filename,
        Some("sent_message_doc.pdf".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_media_for_backfill")
    )
)]
async fn thread_media_for_backfill_includes_non_inline_images_and_videos(
    pool: Pool<Postgres>,
) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000201")?;
    let res = thread_media_atts_for_backfill(&pool, thread_id).await?;

    // Should return 2 attachments: photo.jpg and video.mp4
    // Should NOT include document.pdf (filtered out)
    assert_eq!(res.len(), 2);

    let filenames: Vec<&str> = res
        .iter()
        .map(|a| a.filename.as_ref().map(|s| s.as_str()).unwrap())
        .collect();
    assert!(filenames.contains(&"photo.jpg"));
    assert!(filenames.contains(&"video.mp4"));
    assert!(!filenames.contains(&"document.pdf"));

    // Verify mime types
    for attachment in &res {
        assert!(
            attachment.mime_type.starts_with("image/")
                || attachment.mime_type.starts_with("video/")
        );
    }

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_media_for_backfill")
    )
)]
async fn thread_media_for_backfill_filters_inline_images(pool: Pool<Postgres>) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000202")?;
    let res = thread_media_atts_for_backfill(&pool, thread_id).await?;

    // Should return 1 attachments (inline image is not filtered out)
    assert_eq!(res.len(), 1);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_media_for_backfill")
    )
)]
async fn thread_media_for_backfill_handles_multiple_media_types(
    pool: Pool<Postgres>,
) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000203")?;
    let res = thread_media_atts_for_backfill(&pool, thread_id).await?;

    // Should return 3 attachments: PNG, GIF, MOV
    assert_eq!(res.len(), 3);

    let filenames: Vec<&str> = res
        .iter()
        .map(|a| a.filename.as_ref().map(|s| s.as_str()).unwrap())
        .collect();
    assert!(filenames.contains(&"screenshot.png"));
    assert!(filenames.contains(&"animation.gif"));
    assert!(filenames.contains(&"clip.mov"));

    // Verify mime types are correct
    let mime_types: Vec<&str> = res.iter().map(|a| a.mime_type.as_str()).collect();
    assert!(mime_types.contains(&"image/png"));
    assert!(mime_types.contains(&"image/gif"));
    assert!(mime_types.contains(&"video/quicktime"));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_media_for_backfill")
    )
)]
async fn thread_media_for_backfill_returns_empty_for_thread_without_media(
    pool: Pool<Postgres>,
) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000204")?;
    let res = thread_media_atts_for_backfill(&pool, thread_id).await?;

    // Should return 0 attachments
    assert_eq!(res.len(), 0);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("fetch_new_email_media"))
)]
async fn new_email_media_includes_non_inline_attachments(pool: Pool<Postgres>) -> Result<()> {
    let message_provider_id = "new-media-msg-301";
    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000003a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 2 attachments: new_photo.jpg and new_video.mp4
    assert_eq!(res.len(), 2);

    let filenames: Vec<&str> = res
        .iter()
        .map(|a| a.metadata.filename.as_ref().map(|s| s.as_str()).unwrap())
        .collect();
    assert!(filenames.contains(&"new_photo.jpg"));
    assert!(filenames.contains(&"new_video.mp4"));

    // Verify mime types
    let mime_types: Vec<&str> = res.iter().map(|a| a.metadata.mime_type.as_str()).collect();
    assert!(mime_types.contains(&"image/jpeg"));
    assert!(mime_types.contains(&"video/mp4"));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("fetch_new_email_media"))
)]
async fn new_email_media_excludes_already_uploaded_to_sfs(pool: Pool<Postgres>) -> Result<()> {
    let message_provider_id = "new-media-msg-302";
    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000003a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 0 attachments (attachment already exists in email_attachments_sfs)
    assert_eq!(res.len(), 0);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("fetch_new_email_media"))
)]
async fn new_email_media_filters_inline_images(pool: Pool<Postgres>) -> Result<()> {
    let message_provider_id = "new-media-msg-303";
    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000003a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 2 attachment: attachment_image.png
    // Should include inline_image.png (has content_id)
    assert_eq!(res.len(), 2);
    assert_eq!(
        res[0].metadata.filename,
        Some("inline_image.png".to_string())
    );
    assert_eq!(res[0].metadata.mime_type, "image/png");
    assert_eq!(
        res[1].metadata.filename,
        Some("attachment_image.png".to_string())
    );
    assert_eq!(res[1].metadata.mime_type, "image/png");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("fetch_new_email_media"))
)]
async fn new_email_media_returns_empty_for_nonexistent_message(pool: Pool<Postgres>) -> Result<()> {
    let message_provider_id = "nonexistent-msg-id";
    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000003a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 0 attachments
    assert_eq!(res.len(), 0);

    Ok(())
}

// ============================================================================
// Upload claim tests - verify attachments are atomically claimed
// ============================================================================

fn claim_test_link_id() -> Uuid {
    Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_finds_eligible_unclaimed_attachment(
    pool: Pool<Postgres>,
) -> Result<()> {
    assert!(
        message_has_unclaimed_document_attachment(
            &pool,
            claim_test_link_id(),
            "claim-test-doc-msg"
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_excludes_preclaimed_attachment(
    pool: Pool<Postgres>,
) -> Result<()> {
    assert!(
        !message_has_unclaimed_document_attachment(
            &pool,
            claim_test_link_id(),
            "claim-test-preclaimed-msg"
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_insertable_attachments_for_new_email")
    )
)]
async fn document_candidate_probe_excludes_existing_document_email(
    pool: Pool<Postgres>,
) -> Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;

    assert!(!message_has_unclaimed_document_attachment(&pool, link_id, "target-msg-701").await?);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_excludes_unsupported_mime_types(
    pool: Pool<Postgres>,
) -> Result<()> {
    assert!(
        !message_has_unclaimed_document_attachment(
            &pool,
            claim_test_link_id(),
            "claim-test-media-msg"
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_excludes_missing_filenames(pool: Pool<Postgres>) -> Result<()> {
    sqlx::query!(
        r#"
        UPDATE email_attachments
        SET filename = NULL
        WHERE message_id = '00000000-0000-0000-0000-0000000ec101'
        "#
    )
    .execute(&pool)
    .await?;

    assert!(
        !message_has_unclaimed_document_attachment(
            &pool,
            claim_test_link_id(),
            "claim-test-doc-msg"
        )
        .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_excludes_unknown_message(pool: Pool<Postgres>) -> Result<()> {
    assert!(
        !message_has_unclaimed_document_attachment(&pool, claim_test_link_id(), "unknown-message")
            .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn document_candidate_probe_excludes_mismatched_link(pool: Pool<Postgres>) -> Result<()> {
    let other_link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001a")?;

    assert!(
        !message_has_unclaimed_document_attachment(&pool, other_link_id, "claim-test-doc-msg")
            .await?
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn new_email_document_atts_claims_attachments(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_provider_id = "claim-test-doc-msg";

    // First call should return attachments and claim them
    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap(),
        message_provider_id,
    )
    .await?;
    assert_eq!(res.len(), 2);

    // Each comes back with the claim it set, so a write guarded on it applies.
    for claimed in &res {
        let row: (Option<chrono::DateTime<chrono::Utc>>,) =
            sqlx::query_as(r#"SELECT upload_claimed_at FROM email_attachments WHERE id = $1"#)
                .bind(claimed.metadata.attachment_db_id)
                .fetch_one(&pool)
                .await?;
        assert_eq!(row.0, Some(claimed.claimed_at));
    }

    // Second call should return empty (attachments already claimed)
    let res2 = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap(),
        message_provider_id,
    )
    .await?;
    assert_eq!(
        res2.len(),
        0,
        "Second call should return empty since attachments are already claimed"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn new_email_media_atts_claims_attachments(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_provider_id = "claim-test-media-msg";

    // First call should return attachments and claim them
    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap(),
        message_provider_id,
    )
    .await?;
    assert_eq!(res.len(), 2);

    // Each comes back with the claim it set, so a write guarded on it applies.
    for claimed in &res {
        let row: (Option<chrono::DateTime<chrono::Utc>>,) =
            sqlx::query_as(r#"SELECT upload_claimed_at FROM email_attachments WHERE id = $1"#)
                .bind(claimed.metadata.attachment_db_id)
                .fetch_one(&pool)
                .await?;
        assert_eq!(row.0, Some(claimed.claimed_at));
    }

    // Second call should return empty (attachments already claimed)
    let res2 = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap(),
        message_provider_id,
    )
    .await?;
    assert_eq!(
        res2.len(),
        0,
        "Second call should return empty since attachments are already claimed"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn new_email_document_atts_excludes_preclaimed_attachments(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // This message has an attachment that was pre-claimed (upload_claimed_at already set)
    let message_provider_id = "claim-test-preclaimed-msg";

    let res = new_email_document_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-00000000001a").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 0 attachments since the attachment is already claimed
    assert_eq!(
        res.len(),
        0,
        "Pre-claimed attachments should not be returned"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn new_email_media_atts_excludes_preclaimed_attachments(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    // This message has an attachment that was pre-claimed (upload_claimed_at already set)
    let message_provider_id = "claim-test-preclaimed-media-msg";

    let res = new_email_media_atts(
        &pool,
        Uuid::parse_str("00000000-0000-0000-0000-000000000c01").unwrap(),
        message_provider_id,
    )
    .await?;

    // Should return 0 attachments since the attachment is already claimed
    assert_eq!(
        res.len(),
        0,
        "Pre-claimed attachments should not be returned"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("fetch_thread_attachments_for_backfill")
    )
)]
async fn cloud_reference_documents_are_never_claimed_as_files(pool: Pool<Postgres>) -> Result<()> {
    let thread = Uuid::parse_str("00000000-0000-0000-0000-000000000101")?;
    let eligible = thread_document_atts_for_backfill(&pool, thread).await?;
    assert_eq!(eligible.len(), 1);
    let attachment = &eligible[0];
    sqlx::query!("UPDATE email_attachments SET reference_url='https://outlook.office.com/mail/message' WHERE id=$1",attachment.attachment_db_id).execute(&pool).await?;
    assert!(
        thread_document_atts_for_backfill(&pool, thread)
            .await?
            .is_empty()
    );
    let link = sqlx::query_scalar!("SELECT link_id FROM email_threads WHERE id=$1", thread)
        .fetch_one(&pool)
        .await?;
    assert!(
        new_email_document_atts(&pool, link, &attachment.email_provider_id)
            .await?
            .is_empty()
    );
    assert!(!attachment_is_claimed(&pool, attachment.attachment_db_id).await?);
    Ok(())
}

/// A claimed attachment that the query doesn't return is never uploaded, and
/// its claim keeps the message's projection waiting forever.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn senderless_message_returns_every_attachment_it_claims(pool: Pool<Postgres>) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000c01")?;
    let document_id = Uuid::parse_str("00000000-0000-0000-0000-00000c5a0501")?;
    let media_id = Uuid::parse_str("00000000-0000-0000-0000-00000c5a0502")?;

    let documents = new_email_document_atts(&pool, link_id, "claim-test-senderless-msg").await?;
    let media = new_email_media_atts(&pool, link_id, "claim-test-senderless-msg").await?;

    assert!(attachment_is_claimed(&pool, document_id).await?);
    assert!(attachment_is_claimed(&pool, media_id).await?);
    assert_eq!(
        documents
            .iter()
            .map(|a| (a.metadata.attachment_db_id, a.metadata.sender_email.clone()))
            .collect::<Vec<_>>(),
        [(document_id, None)]
    );
    assert_eq!(
        media
            .iter()
            .map(|a| (a.metadata.attachment_db_id, a.metadata.sender_email.clone()))
            .collect::<Vec<_>>(),
        [(media_id, None)]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn pending_upload_claim_names_the_claim_until_its_file_is_stored(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_id = Uuid::parse_str("00000000-0000-0000-0000-0000000ec401")?;
    let attachment_id = Uuid::parse_str("00000000-0000-0000-0000-00000c4a0401")?;
    sqlx::query!(
        "UPDATE email_attachments SET upload_claimed_at = now() - interval '5 minutes' WHERE id = $1",
        attachment_id
    )
    .execute(&pool)
    .await?;

    let claim = oldest_pending_upload_claim(&pool, message_id)
        .await?
        .expect("the claim has stored nothing yet");
    assert_eq!(claim.attachment_id, attachment_id);
    assert!(
        (300..360).contains(&claim.claim_age_seconds),
        "claim age {}",
        claim.claim_age_seconds
    );

    sqlx::query!(
        "INSERT INTO email_attachments_sfs (id, attachment_id, sfs_id) VALUES ($1, $2, $3)",
        Uuid::from_u128(1),
        attachment_id,
        Uuid::from_u128(2)
    )
    .execute(&pool)
    .await?;

    assert_eq!(oldest_pending_upload_claim(&pool, message_id).await?, None);

    Ok(())
}

const DRAFTER_LINK: &str = "00000000-0000-0000-0000-000000000d01";
const DRAFTER_THREAD: &str = "00000000-0000-0000-0000-00000000d101";
const DRAFT_ATTACHMENT: &str = "00000000-0000-0000-0000-00000d5a0103";

/// A draft is replaced or deleted when it is saved again, sent or discarded,
/// which leaves a document imported from its attachment without its link.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("draft_document_attachments"))
)]
async fn new_mail_import_skips_draft_attachments(pool: Pool<Postgres>) -> Result<()> {
    let link_id = Uuid::parse_str(DRAFTER_LINK)?;

    let documents = new_email_document_atts(&pool, link_id, "draft-test-draft-msg").await?;

    assert!(documents.is_empty());
    assert!(!attachment_is_claimed(&pool, Uuid::parse_str(DRAFT_ATTACHMENT)?).await?);

    let received = new_email_document_atts(&pool, link_id, "draft-test-received-msg").await?;
    assert_eq!(
        received
            .iter()
            .map(|a| a.metadata.filename.as_deref())
            .collect::<Vec<_>>(),
        [Some("received_doc.pdf")]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("draft_document_attachments"))
)]
async fn thread_backfill_skips_draft_attachments(pool: Pool<Postgres>) -> Result<()> {
    let documents =
        thread_document_atts_for_backfill(&pool, Uuid::parse_str(DRAFTER_THREAD)?).await?;

    assert_eq!(
        documents
            .iter()
            .map(|a| a.filename.as_deref())
            .collect::<Vec<_>>(),
        [Some("received_doc.pdf")]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("draft_document_attachments"))
)]
async fn mailbox_backfill_skips_draft_attachments(pool: Pool<Postgres>) -> Result<()> {
    let documents =
        fetch_job_attachments_for_backfill(&pool, Uuid::parse_str(DRAFTER_LINK)?).await?;

    assert_eq!(
        documents
            .iter()
            .map(|a| a.filename.as_deref())
            .collect::<Vec<_>>(),
        [Some("received_doc.pdf")]
    );

    Ok(())
}

const CLAIM_TEST_LINK: &str = "00000000-0000-0000-0000-000000000c01";
const CLAIMABLE_DOC: &str = "00000000-0000-0000-0000-00000c1a0101";
const CLAIMABLE_DOC_2: &str = "00000000-0000-0000-0000-00000c1a0102";

async fn mark_import_deleted(pool: &Pool<Postgres>, attachment_id: Uuid) -> Result<()> {
    sqlx::query!(
        "UPDATE email_attachments SET import_deleted_at = now() WHERE id = $1",
        attachment_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// A person deleted the document imported from the attachment: no automatic
/// import takes the attachment again, even with its claim released.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn an_attachment_whose_import_was_deleted_is_never_claimed_again(
    pool: Pool<Postgres>,
) -> Result<()> {
    let deleted = Uuid::parse_str(CLAIMABLE_DOC)?;
    mark_import_deleted(&pool, deleted).await?;

    let claimed = new_email_document_atts(
        &pool,
        Uuid::parse_str(CLAIM_TEST_LINK)?,
        "claim-test-doc-msg",
    )
    .await?;

    assert_eq!(
        claimed
            .iter()
            .map(|c| c.metadata.attachment_db_id)
            .collect::<Vec<_>>(),
        [Uuid::parse_str(CLAIMABLE_DOC_2)?]
    );
    assert!(!attachment_is_claimed(&pool, deleted).await?);

    let thread = Uuid::parse_str("00000000-0000-0000-0000-00000000c101")?;
    let backfill = thread_document_atts_for_backfill(&pool, thread).await?;
    assert_eq!(
        backfill
            .iter()
            .map(|a| a.attachment_db_id)
            .collect::<Vec<_>>(),
        [Uuid::parse_str(CLAIMABLE_DOC_2)?]
    );

    Ok(())
}

/// A deleted import keeps the claim of its finished import and has no file,
/// which must not read as an upload still in progress.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("upload_claim_tests"))
)]
async fn a_deleted_import_is_not_a_pending_upload(pool: Pool<Postgres>) -> Result<()> {
    let message_id = Uuid::parse_str("00000000-0000-0000-0000-0000000ec101")?;
    sqlx::query!(
        "UPDATE email_attachments SET upload_claimed_at = now() - interval '1 hour'
         WHERE message_id = $1",
        message_id
    )
    .execute(&pool)
    .await?;
    for attachment in [CLAIMABLE_DOC, CLAIMABLE_DOC_2] {
        mark_import_deleted(&pool, Uuid::parse_str(attachment)?).await?;
    }

    assert_eq!(oldest_pending_upload_claim(&pool, message_id).await?, None);

    Ok(())
}
