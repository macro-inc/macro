use crate::attachments::provider::{
    LinkedAttachmentDocument, fetch_db_attachments_in_bulk, get_document_by_att_id,
    get_document_id_by_att_id_and_link, upload::fetch_job_attachments_for_backfill,
};
use anyhow::Result;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::types::Uuid;
use sqlx::{Pool, Postgres};

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_returns_attachments_grouped_by_message_id(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-00000000a501")?;
    let message_id_2 = Uuid::parse_str("00000000-0000-0000-0000-00000000a502")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[message_id_1, message_id_2]).await?;

    assert_eq!(result.len(), 2);

    // Message 1 should have 3 attachments
    let msg_1_attachments = result.get(&message_id_1).unwrap();
    assert_eq!(msg_1_attachments.len(), 3);

    // Message 2 should have 1 attachment
    let msg_2_attachments = result.get(&message_id_2).unwrap();
    assert_eq!(msg_2_attachments.len(), 1);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_orders_by_message_id_and_filename_nulls_last(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-00000000a501")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[message_id_1]).await?;

    let msg_1_attachments = result.get(&message_id_1).unwrap();
    assert_eq!(msg_1_attachments.len(), 3);

    // Should be ordered by filename ASC
    assert_eq!(
        msg_1_attachments[0].filename,
        Some("alpha_document.pdf".to_string())
    );
    assert_eq!(
        msg_1_attachments[1].filename,
        Some("bravo_image.jpg".to_string())
    );
    assert_eq!(
        msg_1_attachments[2].filename,
        Some("zulu_spreadsheet.xlsx".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_nulls_last_ordering(pool: Pool<Postgres>) -> Result<()> {
    let message_id_4 = Uuid::parse_str("00000000-0000-0000-0000-00000000a504")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[message_id_4]).await?;

    let msg_4_attachments = result.get(&message_id_4).unwrap();
    assert_eq!(msg_4_attachments.len(), 2);

    // Named file should be first, NULL filename should be last
    assert_eq!(
        msg_4_attachments[0].filename,
        Some("alpha_first.pdf".to_string())
    );
    assert_eq!(msg_4_attachments[1].filename, None);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_includes_sfs_mappings(pool: Pool<Postgres>) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-00000000a501")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[message_id_1]).await?;

    let msg_1_attachments = result.get(&message_id_1).unwrap();

    // alpha_document.pdf has SFS mapping
    let alpha_att = msg_1_attachments
        .iter()
        .find(|a| a.filename == Some("alpha_document.pdf".to_string()))
        .unwrap();
    assert_eq!(
        alpha_att.sfs_id,
        Some(Uuid::parse_str("00000000-0000-0000-0000-000000f1a001")?)
    );

    // bravo_image.jpg does NOT have SFS mapping
    let bravo_att = msg_1_attachments
        .iter()
        .find(|a| a.filename == Some("bravo_image.jpg".to_string()))
        .unwrap();
    assert_eq!(bravo_att.sfs_id, None);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_returns_correct_fields(pool: Pool<Postgres>) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-00000000a501")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[message_id_1]).await?;

    let msg_1_attachments = result.get(&message_id_1).unwrap();
    let alpha_att = msg_1_attachments
        .iter()
        .find(|a| a.filename == Some("alpha_document.pdf".to_string()))
        .unwrap();

    assert_eq!(
        alpha_att.id,
        Uuid::parse_str("00000000-0000-0000-0000-0000001aa001")?
    );
    assert_eq!(alpha_att.message_id, message_id_1);
    assert_eq!(
        alpha_att.provider_attachment_id,
        Some("provider-att-a001".to_string())
    );
    assert_eq!(alpha_att.mime_type, Some("application/pdf".to_string()));
    assert_eq!(alpha_att.size_bytes, Some(102400));
    assert_eq!(alpha_att.content_id, None);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_excludes_messages_without_attachments(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_with_attachments = Uuid::parse_str("00000000-0000-0000-0000-00000000a501")?;
    let message_id_without_attachments = Uuid::parse_str("00000000-0000-0000-0000-00000000a503")?;

    let result = fetch_db_attachments_in_bulk(
        &pool,
        &[message_id_with_attachments, message_id_without_attachments],
    )
    .await?;

    // Only message with attachments should be in the map
    assert_eq!(result.len(), 1);
    assert!(result.contains_key(&message_id_with_attachments));
    assert!(!result.contains_key(&message_id_without_attachments));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_returns_empty_for_empty_input(
    pool: Pool<Postgres>,
) -> Result<()> {
    let result = fetch_db_attachments_in_bulk(&pool, &[]).await?;

    assert!(result.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_db_attachments_in_bulk"))
)]
async fn fetch_db_attachments_in_bulk_returns_empty_for_nonexistent_messages(
    pool: Pool<Postgres>,
) -> Result<()> {
    let nonexistent_message_id = Uuid::parse_str("00000000-0000-0000-0000-00000000ffff")?;

    let result = fetch_db_attachments_in_bulk(&pool, &[nonexistent_message_id]).await?;

    assert!(result.is_empty());

    Ok(())
}

async fn fetch_calendar_flag(pool: &Pool<Postgres>, thread_id: Uuid) -> Result<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT has_calendar_attachment FROM email_threads WHERE id = $1",
        thread_id
    )
    .fetch_one(pool)
    .await?)
}

fn service_attachment(
    filename: &str,
    mime_type: &str,
    provider_id: &str,
) -> email_types::service::attachment::Attachment {
    email_types::service::attachment::Attachment {
        db_id: Uuid::new_v4(),
        provider_id: Some(provider_id.to_string()),
        data_url: None,
        reference_url: None,
        filename: Some(filename.to_string()),
        mime_type: Some(mime_type.to_string()),
        size_bytes: Some(1024),
        sfs_id: None,
        content_id: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("sync_thread_calendar_flag"))
)]
async fn insert_attachments_sets_then_clears_calendar_flag(pool: Pool<Postgres>) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-00000000b203")?;
    let message_id = Uuid::parse_str("00000000-0000-0000-0000-00000000b504")?;
    assert!(!fetch_calendar_flag(&pool, thread_id).await?);

    // Sync an .ics onto the message: the thread flag turns on.
    let mut tx = pool.begin().await?;
    let mut attachments = vec![service_attachment(
        "invite.ics",
        "text/calendar",
        "prov-ics-1",
    )];
    crate::attachments::provider::insert_attachments(&mut tx, message_id, &mut attachments).await?;
    tx.commit().await?;
    assert!(fetch_calendar_flag(&pool, thread_id).await?);

    // Re-sync with only a PDF: the .ics is orphan-deleted and the flag clears.
    let mut tx = pool.begin().await?;
    let mut attachments = vec![service_attachment(
        "notes.pdf",
        "application/pdf",
        "prov-pdf-1",
    )];
    crate::attachments::provider::insert_attachments(&mut tx, message_id, &mut attachments).await?;
    tx.commit().await?;
    assert!(!fetch_calendar_flag(&pool, thread_id).await?);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("sync_thread_calendar_flag"))
)]
async fn insert_attachments_maintains_attachment_kind_flags(pool: Pool<Postgres>) -> Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-00000000b203")?;
    let message_id = Uuid::parse_str("00000000-0000-0000-0000-00000000b504")?;
    let kind_flags = || async {
        let row = sqlx::query!(
            "SELECT has_pdf_attachment, has_image_attachment FROM email_threads WHERE id = $1",
            thread_id
        )
        .fetch_one(&pool)
        .await?;
        Ok::<_, sqlx::Error>((row.has_pdf_attachment, row.has_image_attachment))
    };

    let mut tx = pool.begin().await?;
    let mut attachments = vec![service_attachment(
        "notes.pdf",
        "application/pdf",
        "prov-pdf-1",
    )];
    crate::attachments::provider::insert_attachments(&mut tx, message_id, &mut attachments).await?;
    tx.commit().await?;
    assert_eq!(kind_flags().await?, (true, false));

    // Re-sync with only an image: the PDF is orphan-deleted.
    let mut tx = pool.begin().await?;
    let mut attachments = vec![service_attachment("photo.jpg", "image/jpeg", "prov-jpg-1")];
    crate::attachments::provider::insert_attachments(&mut tx, message_id, &mut attachments).await?;
    tx.commit().await?;
    assert_eq!(kind_flags().await?, (false, true));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("get_document_by_att_id"))
)]
async fn get_document_by_att_id_reports_documents_awaiting_their_upload(
    pool: Pool<Postgres>,
) -> Result<()> {
    let attachment =
        |last: &str| Uuid::parse_str(&format!("00000000-0000-0000-0000-00000000{last}"));
    let linked = |document_id: &str, awaiting_upload| {
        Some(LinkedAttachmentDocument {
            document_id: document_id.to_string(),
            awaiting_upload,
        })
    };

    // A PDF that never finished uploading is the only state to repair.
    assert_eq!(
        get_document_by_att_id(&pool, attachment("a001")?).await?,
        linked("doc-pending", true)
    );
    assert_eq!(
        get_document_by_att_id(&pool, attachment("a002")?).await?,
        linked("doc-uploaded", false)
    );
    // A DOCX is not uploaded until its conversion finishes.
    assert_eq!(
        get_document_by_att_id(&pool, attachment("a003")?).await?,
        linked("doc-docx", false)
    );
    assert_eq!(
        get_document_by_att_id(&pool, attachment("a004")?).await?,
        None
    );
    assert_eq!(
        get_document_by_att_id(&pool, attachment("a005")?).await?,
        None
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("get_document_by_att_id"))
)]
async fn backfill_retries_pending_document_uploads(pool: Pool<Postgres>) -> Result<()> {
    let link = Uuid::from_u128(0xb001);
    let queued = fetch_job_attachments_for_backfill(&pool, link).await?;

    for (id, skip) in [
        (0xa001, false), // pending PDF
        (0xa002, true),  // uploaded
        (0xa003, true),  // converting DOCX
        (0xa006, true),  // spreadsheet
        (0xa007, true),  // ready with stale upload flag
        (0xa008, true),  // failed
    ] {
        let attachment = Uuid::from_u128(id);
        let existing = get_document_id_by_att_id_and_link(&pool, link, attachment).await?;
        assert_eq!(existing.is_some(), skip, "worker for {attachment}");
        assert_eq!(
            queued.iter().any(|a| a.attachment_db_id == attachment),
            !skip,
            "queue for {attachment}"
        );
    }

    Ok(())
}
