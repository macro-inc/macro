use super::{client_id_mapping, message, thread};
use crate::domain::draft_reply::{
    AHEAD_DRAFTS_PER_DAY, ClaimedWrite, DraftReplyTrigger, MacroDraftInsert, MacroDraftOrigin,
    WRITE_CLAIM_SECONDS, WriteClaim,
};
use crate::domain::models::{
    EmailErr, ResolvedDraftInput, SettledDraftIds, ThreadRow, UpsertedContacts,
};
use chrono::{TimeDelta, Utc};
use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn operation_facts(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<
    std::collections::HashMap<
        Uuid,
        crate::domain::models::mailbox_operation::MessageOperationFacts,
    >,
    sqlx::Error,
> {
    use crate::domain::models::mailbox_operation::{MessageOperationFacts, SendRejection};
    let rows = sqlx::query!(
        r#"
        SELECT
            d.message_id,
            d.state,
            d.revision,
            m.provider_version,
            d.error_code,
            d.checkpoint->>'stage' AS stage,
            d.checkpoint->>'send_rejection_reason' AS send_rejection_reason,
            CASE
                WHEN d.checkpoint->'revision' = to_jsonb(d.revision)
                THEN d.checkpoint->'send_refusal'
            END AS send_refusal
        FROM
            email_mailbox_drafts d
        JOIN
            email_messages m ON m.id = d.message_id
        WHERE
            d.message_id = ANY($1)
        "#,
        ids,
    )
    .fetch_all(pool)
    .await?;
    let mut result = rows
        .into_iter()
        .map(|row| {
            // A newer checkpoint vocabulary must not hide the rest of an old draft.
            let reason = row.send_rejection_reason.and_then(|value| {
                serde_json::from_value(serde_json::Value::String(value))
                    .inspect_err(|_| {
                        tracing::warn!(
                            message_id = %row.message_id,
                            "Ignoring an unknown stored send rejection reason"
                        );
                    })
                    .ok()
            });
            let refusal = row.send_refusal.and_then(|value| {
                serde_json::from_value(value)
                    .inspect_err(|_| {
                        tracing::warn!(
                            message_id = %row.message_id,
                            "Ignoring an unknown stored submission refusal"
                        );
                    })
                    .ok()
            });
            Ok((
                row.message_id,
                MessageOperationFacts {
                    state: operation_enum(row.state)?,
                    stage: row.stage.map(operation_enum).transpose()?,
                    revision: row.revision,
                    remote_version: row.provider_version,
                    issue: row.error_code.map(operation_enum).transpose()?,
                    send_rejection: SendRejection::from_parts(reason, refusal),
                },
            ))
        })
        .collect::<Result<std::collections::HashMap<_, _>, sqlx::Error>>()?;
    let moves=sqlx::query!("SELECT id,destination_id,state,revision,issue FROM email_draft_transfers WHERE destination_id=ANY($1) AND state IN ('cleanup','conflict')",ids).fetch_all(pool).await?;
    for row in moves {
        result.insert(
            row.destination_id,
            MessageOperationFacts {
                state: if row.state == "cleanup" {
                    crate::domain::models::mailbox_operation::StoredOperationState::Pending
                } else {
                    crate::domain::models::mailbox_operation::StoredOperationState::Conflict
                },
                stage: None,
                revision: row.revision,
                remote_version: Some(format!("transfer:{}", row.id)),
                issue: Some(operation_enum(
                    row.issue.unwrap_or_else(|| "move_pending".into()),
                )?),
                send_rejection: None,
            },
        );
    }
    Ok(result)
}

fn operation_enum<T: serde::de::DeserializeOwned>(value: String) -> Result<T, sqlx::Error> {
    serde_json::from_value(serde_json::Value::String(value))
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

/// Insert a draft message within a transaction.
/// Includes: thread insert (if new), message upsert, scheduled message, recipients,
/// thread metadata update, and user history.
/// Returns the IDs the save settled on, or `None` (rolling everything back)
/// when the upsert's owner guard rejected the write — the message ID exists
/// under another inbox or is no longer an unsent draft.
#[tracing::instrument(skip(pool, input, contacts, new_thread), err)]
pub(crate) async fn insert_message(
    pool: &PgPool,
    input: &ResolvedDraftInput,
    contacts: &UpsertedContacts,
    link_id: Uuid,
    new_thread: Option<ThreadRow>,
    is_draft: bool,
) -> Result<Option<SettledDraftIds>, EmailErr> {
    let mut tx = super::begin(pool).await.map_err(anyhow::Error::from)?;

    let settled =
        insert_message_in_transaction(&mut tx, input, contacts, link_id, new_thread, is_draft)
            .await?;
    if settled.is_some() {
        tx.commit().await.map_err(anyhow::Error::from)?;
    }
    Ok(settled)
}

/// Hold the replied-to message's lock for the rest of the transaction: the
/// lock Macro's reply writes claim a message under and save their draft under.
async fn lock_replied_message(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    replying_to_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('email_macro_reply_draft:' || $1::uuid::text, 0))",
        replying_to_id,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Claim a replied-to message for one of Macro's reply writes, as
/// `DraftReplyStore::claim_write` describes. A draft written ahead of time
/// takes the person's cap lock first, then the message's lock: always in that
/// order. The save takes the message's lock, then (ahead of time) its
/// thread's, and never the person's.
#[tracing::instrument(name = "email.draft_reply.claim", skip(pool, user_id), err)]
pub(crate) async fn claim_macro_reply_write(
    pool: &PgPool,
    user_id: &str,
    claim: WriteClaim,
) -> Result<ClaimedWrite, sqlx::Error> {
    let mut tx = super::begin(pool).await?;
    if claim.trigger == DraftReplyTrigger::Ahead {
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('email_draft_reply_cap:' || $1::text, 0))",
            user_id,
        )
        .execute(&mut *tx)
        .await?;
    }
    lock_replied_message(&mut tx, claim.replying_to_id).await?;
    if let Some(draft) =
        message::get_draft_replying_to(&mut *tx, claim.link_id, claim.replying_to_id).await?
    {
        return Ok(ClaimedWrite::Existing(Some(draft.db_id)));
    }
    // A reply of Macro's on its way out still answers the message; one that
    // was discarded doesn't.
    let sending = sqlx::query_scalar!(
        r#"
        SELECT o.draft_id
        FROM email_draft_reply_origins o
        JOIN email_messages m ON m.id = o.draft_id
        WHERE o.replying_to_id = $1
          AND (m.is_sent OR NOT (
              COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
              OR EXISTS (
                  SELECT 1 FROM email_mailbox_drafts d
                  WHERE d.message_id = m.id AND d.delete_requested
              )
          ))
        "#,
        claim.replying_to_id,
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(draft_id) = sending {
        return Ok(ClaimedWrite::Existing(Some(draft_id)));
    }
    let running = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM email_draft_reply_writes
            WHERE replying_to_id = $1 AND finished_at IS NULL AND started_at > $2
        ) AS "running!"
        "#,
        claim.replying_to_id,
        claim.now - TimeDelta::seconds(WRITE_CLAIM_SECONDS),
    )
    .fetch_one(&mut *tx)
    .await?;
    if running {
        return Ok(ClaimedWrite::Existing(None));
    }
    if claim.trigger == DraftReplyTrigger::Ahead {
        let written = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM email_draft_reply_writes
            WHERE user_id = $1 AND trigger = 'ahead' AND started_at > $2
            "#,
            user_id,
            claim.now - TimeDelta::days(1),
        )
        .fetch_one(&mut *tx)
        .await?;
        if written >= i64::from(AHEAD_DRAFTS_PER_DAY) {
            return Ok(ClaimedWrite::DailyCap);
        }
    }
    // Nothing reads a write past a day.
    sqlx::query!(
        "DELETE FROM email_draft_reply_writes WHERE user_id = $1 AND started_at < $2",
        user_id,
        claim.now - TimeDelta::days(2),
    )
    .execute(&mut *tx)
    .await?;
    let write_id = Uuid::now_v7();
    let trigger: &str = claim.trigger.into();
    sqlx::query!(
        r#"
        INSERT INTO email_draft_reply_writes (id, user_id, replying_to_id, trigger, started_at)
        VALUES ($1, $2, $3, $4, $5)
        "#,
        write_id,
        user_id,
        claim.replying_to_id,
        trigger,
        claim.now,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ClaimedWrite::Claimed(write_id))
}

/// End one of Macro's reply writes; the row stays for the daily cap.
pub(crate) async fn finish_macro_reply_write(
    pool: &PgPool,
    write_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE email_draft_reply_writes SET finished_at = NOW() WHERE id = $1",
        write_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Insert a reply draft Macro wrote, with its origin row, unless the message
/// already has an unsent reply draft in the inbox, or, for a draft written
/// ahead of time, the thread has any unsent draft. Runs under the replied-to
/// message's lock, and the draft lookups run again under it, so a person's
/// save that committed first is kept.
#[tracing::instrument(skip(pool, input, contacts, new_thread, origin), err)]
pub(crate) async fn insert_macro_reply_draft(
    pool: &PgPool,
    input: &ResolvedDraftInput,
    contacts: &UpsertedContacts,
    link_id: Uuid,
    new_thread: Option<ThreadRow>,
    origin: &MacroDraftOrigin,
) -> Result<MacroDraftInsert, EmailErr> {
    let mut tx = super::begin(pool).await.map_err(anyhow::Error::from)?;
    lock_replied_message(&mut tx, origin.replying_to_id)
        .await
        .map_err(anyhow::Error::from)?;
    if let Some(existing) = message::get_draft_replying_to(&mut *tx, link_id, origin.replying_to_id)
        .await
        .map_err(anyhow::Error::from)?
    {
        return Ok(MacroDraftInsert::Existing(existing.db_id));
    }
    if origin.trigger == DraftReplyTrigger::Ahead {
        // Two drafts written ahead of time for different messages of one
        // thread check the thread one after the other: the message's lock,
        // then the thread's, always in that order.
        sqlx::query!(
            r#"
            SELECT pg_advisory_xact_lock(hashtextextended('email_macro_reply_thread:' || thread_id::text, 0))
            FROM email_messages WHERE id = $1
            "#,
            origin.replying_to_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(anyhow::Error::from)?;
        let thread_has_draft = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM email_messages d
                WHERE d.thread_id = (SELECT thread_id FROM email_messages WHERE id = $1)
                  AND d.is_draft
                  AND NOT d.is_sent
                  AND NOT COALESCE((d.mailbox_state->>'provider_missing')::boolean, false)
                  AND NOT EXISTS (
                      SELECT 1 FROM email_mailbox_drafts md
                      WHERE md.message_id = d.id AND md.delete_requested
                  )
            ) AS "has_draft!"
            "#,
            origin.replying_to_id,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(anyhow::Error::from)?;
        if thread_has_draft {
            return Ok(MacroDraftInsert::ThreadHasDraft);
        }
    }
    // A draft of Macro's to this message that was discarded (a provider
    // tombstone, or a delete on its way) frees the message for this one.
    sqlx::query!(
        r#"
        DELETE FROM email_draft_reply_origins o
        USING email_messages m
        WHERE o.replying_to_id = $1
          AND m.id = o.draft_id
          AND NOT m.is_sent
          AND (
              COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
              OR EXISTS (
                  SELECT 1 FROM email_mailbox_drafts d
                  WHERE d.message_id = m.id AND d.delete_requested
              )
          )
        "#,
        origin.replying_to_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(anyhow::Error::from)?;

    let Some(settled) =
        insert_message_in_transaction(&mut tx, input, contacts, link_id, new_thread, true).await?
    else {
        return Ok(MacroDraftInsert::Rejected);
    };
    let trigger: &str = origin.trigger.into();
    let recorded = sqlx::query_scalar!(
        r#"
        INSERT INTO email_draft_reply_origins
            (draft_id, replying_to_id, link_id, user_id, trigger, model)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (replying_to_id) DO NOTHING
        RETURNING draft_id
        "#,
        settled.message_db_id,
        origin.replying_to_id,
        link_id,
        origin.user_id,
        trigger,
        origin.model,
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(anyhow::Error::from)?;
    if recorded.is_none() {
        // Macro already wrote a reply to this message that is no longer an
        // unsent draft (sending it is still on its way): write no second one.
        let earlier = sqlx::query_scalar!(
            "SELECT draft_id FROM email_draft_reply_origins WHERE replying_to_id = $1",
            origin.replying_to_id,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(anyhow::Error::from)?;
        return Ok(MacroDraftInsert::Existing(earlier));
    }
    tx.commit().await.map_err(anyhow::Error::from)?;
    Ok(MacroDraftInsert::Inserted(settled))
}

pub(super) async fn insert_message_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &ResolvedDraftInput,
    contacts: &UpsertedContacts,
    link_id: Uuid,
    new_thread: Option<ThreadRow>,
    is_draft: bool,
) -> Result<Option<SettledDraftIds>, EmailErr> {
    // Match the mailbox workers' link -> message lock order, and revalidate the
    // actor at the transaction that accepts an Outlook write.
    let mailbox = sqlx::query!(
        r#"
        SELECT
            macro_id,
            ($2::text = macro_id
                OR EXISTS (
                    SELECT
                        1
                    FROM
                        macro_user_links u
                    WHERE
                        u.link_id = email_links.id
                        AND u.primary_macro_id = $2)) AS authorized
        FROM
            email_links
        WHERE
            id = $1
            AND provider IN ('OUTLOOK', 'IMAP')
            FOR SHARE
        "#,
        link_id,
        input.actor_id,
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(anyhow::Error::from)?;
    if mailbox
        .as_ref()
        .is_some_and(|mailbox| mailbox.authorized != Some(true))
    {
        return Err(EmailErr::Unauthorized);
    }

    let mut settled = SettledDraftIds {
        message_db_id: input.db_id,
        thread_db_id: input.thread_db_id,
    };
    let mut new_thread = new_thread;

    // The caller resolved this handle on its own connection, where a
    // concurrent first save's binding is invisible until it commits — so two
    // first saves of one draft would each mint a message and a thread, and the
    // losing binding upsert would orphan a full row set. Serialize on the
    // handle and re-read the binding under the lock: the loser adopts the row
    // the winner settled on and updates it instead.
    if let Some(client_id) = input.draft_client_id {
        client_id_mapping::lock_draft_client_id(&mut *tx, client_id, link_id)
            .await
            .map_err(anyhow::Error::from)?;
        if let Some(bound) = client_id_mapping::bound_draft_row(&mut *tx, client_id, link_id)
            .await
            .map_err(anyhow::Error::from)?
            && bound.message_db_id != settled.message_db_id
        {
            settled = bound;
            // Our thread would have no messages left to hold.
            new_thread = None;
        }
    }

    let SettledDraftIds {
        message_db_id,
        thread_db_id,
    } = settled;

    // Serialize with schedule/cancel/claim before checking editability. The
    // domain's earlier read cannot protect a save waiting on this transaction.
    let existing = sqlx::query!(
        "SELECT link_id, draft_generation, is_sent, is_draft, (EXISTS (SELECT 1 FROM email_mailbox_drafts d WHERE d.message_id = email_messages.id AND d.delete_requested) OR EXISTS(SELECT 1 FROM email_draft_transfers t WHERE t.source_id=email_messages.id AND t.state<>'preparing')) AS \"deleted!\" FROM email_messages WHERE id = $1 FOR UPDATE",
        message_db_id,
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(anyhow::Error::from)?;
    let was_missing = existing.is_none();
    if was_missing {
        let retired = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM email_send_attempts WHERE (link_id=$1 OR $1=ANY(draft_link_ids))
               AND ($2=ANY(draft_handles) OR $3=ANY(draft_handles))) AS "retired!""#,
            link_id, message_db_id, input.draft_client_id,
        ).fetch_one(&mut **tx).await.map_err(anyhow::Error::from)?;
        if retired {
            return Err(EmailErr::DraftGenerationConflict(message_db_id));
        }
    }
    if let Some(existing) = existing {
        if existing.link_id != link_id || existing.is_sent || existing.deleted {
            return Ok(None);
        }
        if existing.draft_generation != input.draft_generation {
            return Err(EmailErr::DraftGenerationConflict(message_db_id));
        }
        if !existing.is_draft {
            return Err(EmailErr::MessageDeliveryConflict(message_db_id));
        }
        if !is_draft {
            // Older Gmail trash paths removed delivery without retiring its
            // attempt. A fresh, generation-matched Send may replace that safely
            // revoked authority. Outlook failure rows can still own provider
            // work without a schedule, so leave those to explicit cancellation.
            sqlx::query!(
                r#"UPDATE email_send_attempts a SET cancelled=true
                   WHERE a.message_id=$1 AND a.link_id=$2
                     AND NOT a.cancelled AND NOT a.sent AND NOT a.delivery_unconfirmed
                     AND EXISTS(SELECT 1 FROM email_links WHERE id=$2 AND provider='GMAIL')
                     AND NOT EXISTS(SELECT 1 FROM email_scheduled_messages WHERE message_id=$1 AND link_id=$2)"#,
                message_db_id, link_id,
            ).execute(&mut **tx).await.map_err(anyhow::Error::from)?;
        }
        let scheduled = sqlx::query_scalar!(
            "SELECT (EXISTS(SELECT 1 FROM email_scheduled_messages WHERE message_id = $1 AND link_id = $2) OR EXISTS(SELECT 1 FROM email_send_attempts WHERE message_id = $1 AND link_id = $2 AND NOT cancelled AND NOT sent)) AS \"exists!\"",
            message_db_id, link_id,
        ).fetch_one(&mut **tx).await.map_err(anyhow::Error::from)?;
        if scheduled {
            return Err(EmailErr::MessageDeliveryConflict(message_db_id));
        }
    }

    if let Some(thread) = new_thread {
        thread::insert_thread(&mut *tx, &thread, link_id)
            .await
            .map_err(anyhow::Error::from)?;
    }

    let updated = upsert_draft(
        &mut *tx,
        input,
        message_db_id,
        thread_db_id,
        contacts.from_contact_id,
        link_id,
        is_draft,
    )
    .await
    .map_err(anyhow::Error::from)?;
    if !updated {
        return Ok(None);
    }

    // A first save can miss an uncommitted insert in the initial SELECT, then
    // wait on its unique-key conflict. ON CONFLICT's subquery keeps that older
    // statement snapshot, so recheck after the upsert owns the message lock.
    // A concurrent insert+schedule must roll back this entire stale write.
    if was_missing {
        let deleted = sqlx::query_scalar!("SELECT EXISTS(SELECT 1 FROM email_mailbox_drafts WHERE message_id = $1 AND delete_requested) AS \"deleted!\"",message_db_id).fetch_one(&mut **tx).await.map_err(anyhow::Error::from)?;
        if deleted {
            return Err(EmailErr::MessageNotFound(message_db_id));
        }
        let scheduled = sqlx::query_scalar!(
            "SELECT (EXISTS(SELECT 1 FROM email_scheduled_messages WHERE message_id = $1 AND link_id = $2) OR EXISTS(SELECT 1 FROM email_send_attempts WHERE message_id = $1 AND link_id = $2 AND NOT cancelled AND NOT sent)) AS \"exists!\"",
            message_db_id, link_id,
        ).fetch_one(&mut **tx).await.map_err(anyhow::Error::from)?;
        if scheduled {
            return Err(EmailErr::MessageDeliveryConflict(message_db_id));
        }
    }

    // Only immediate Send persists its internal undo-window delivery here.
    // Ordinary draft writes never touch scheduling, even for legacy clients.
    if !is_draft && input.send_time.is_some() {
        require_completed_uploads(&mut *tx, message_db_id).await?;
        message::process_scheduled_message(
            &mut *tx,
            link_id,
            message_db_id,
            input.send_time,
            input.actor_id.as_deref(),
        )
        .await
        .map_err(anyhow::Error::from)?;
    }

    message::upsert_recipients(&mut *tx, message_db_id, contacts)
        .await
        .map_err(anyhow::Error::from)?;

    if let Some(mailbox) = mailbox {
        snapshot_outlook_draft(
            &mut *tx,
            message_db_id,
            link_id,
            input.actor_id.as_deref().unwrap_or(&mailbox.macro_id),
        )
        .await
        .map_err(anyhow::Error::from)?;
    }

    thread::update_thread_metadata(&mut *tx, thread_db_id, link_id)
        .await
        .map_err(anyhow::Error::from)?;

    thread::upsert_user_history(&mut *tx, link_id, thread_db_id)
        .await
        .map_err(anyhow::Error::from)?;

    // Persist handles with the actual settled identity, including a concurrent
    // first-save winner and a draft recreated after sender migration.
    if let Some(client_id) = input.draft_client_id {
        client_id_mapping::bind_draft_client_id(&mut *tx, client_id, link_id, message_db_id)
            .await
            .map_err(anyhow::Error::from)?;
    }
    if let Some(client_id) = input.thread_client_id {
        client_id_mapping::bind_thread_client_id(&mut *tx, client_id, link_id, thread_db_id)
            .await
            .map_err(anyhow::Error::from)?;
    }

    Ok(Some(settled))
}

/// Upsert a draft message row.
///
/// The conflict clause is owner-guarded: an existing row is only updated when
/// it is an unsent draft in the sending inbox. The IDs reaching this upsert
/// come from validated reads, but reads race — the guard, not the read, is
/// what keeps a raced save from rewriting another inbox's row or a sent
/// message. Returns `false` when the guard rejected the write.
pub(crate) async fn upsert_draft(
    tx: &mut sqlx::PgConnection,
    input: &ResolvedDraftInput,
    message_db_id: Uuid,
    thread_db_id: Uuid,
    from_contact_id: Option<Uuid>,
    link_id: Uuid,
    is_draft: bool,
) -> Result<bool, sqlx::Error> {
    let now = Utc::now();
    let detected_language = email_db_client::parse::service_to_db::detected_language(
        input.headers_json.as_ref(),
        input.body_text.as_deref(),
        input.body_html.as_deref(),
        input.body_macro.as_deref(),
    );

    let result = sqlx::query!(
        r#"
        INSERT INTO email_messages (
            id, provider_id, link_id, thread_id, provider_thread_id,
            replying_to_id, subject, from_contact_id, sent_at,
            has_attachments, is_read, is_starred, is_sent, is_draft,
            body_text, body_html_sanitized, body_macro, headers_jsonb, detected_language,
            created_at, updated_at, draft_generation, from_name
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23)
        ON CONFLICT (id) DO UPDATE SET
            provider_id = COALESCE(email_messages.provider_id, EXCLUDED.provider_id),
            thread_id = EXCLUDED.thread_id,
            provider_thread_id = COALESCE(email_messages.provider_thread_id, EXCLUDED.provider_thread_id),
            replying_to_id = EXCLUDED.replying_to_id,
            subject = EXCLUDED.subject,
            from_contact_id = EXCLUDED.from_contact_id,
            from_name = EXCLUDED.from_name,
            sent_at = EXCLUDED.sent_at,
            is_read = EXCLUDED.is_read,
            is_starred = EXCLUDED.is_starred,
            is_sent = EXCLUDED.is_sent,
            is_draft = EXCLUDED.is_draft,
            body_text = EXCLUDED.body_text,
            body_html_sanitized = EXCLUDED.body_html_sanitized,
            body_macro = EXCLUDED.body_macro,
            headers_jsonb = EXCLUDED.headers_jsonb,
            detected_language = EXCLUDED.detected_language,
            updated_at = NOW()
        WHERE email_messages.link_id = EXCLUDED.link_id
          AND email_messages.draft_generation = $22
          AND email_messages.is_draft AND NOT email_messages.is_sent
          AND NOT EXISTS (SELECT 1 FROM email_mailbox_drafts d WHERE d.message_id = EXCLUDED.id AND d.delete_requested)
          AND NOT EXISTS (SELECT 1 FROM email_scheduled_messages WHERE message_id = EXCLUDED.id AND link_id = EXCLUDED.link_id)
          AND NOT EXISTS (SELECT 1 FROM email_send_attempts WHERE message_id = EXCLUDED.id AND link_id = EXCLUDED.link_id AND NOT cancelled AND NOT sent)
        "#,
        message_db_id,
        input.provider_id,
        link_id,
        thread_db_id,
        input.provider_thread_id,
        input.replying_to_id,
        input.subject,
        from_contact_id,
        now,
        false, // has_attachments
        true,  // is_read
        false, // is_starred
        false, // is_sent
        is_draft,
        input.body_text,
        input.body_html,
        input.body_macro,
        input.headers_json,
        detected_language,
        now,
        now,
        input.draft_generation,
        input.from_name,
    )
    .execute(&mut *tx)
    .await?;

    Ok(result.rows_affected() == 1)
}

/// Snapshot the committed payload in the same transaction as its edit or schedule.
/// The caller holds the mailbox and message locks and supplies the verified actor.
pub(super) async fn snapshot_outlook_draft(
    tx: &mut sqlx::PgConnection,
    message_id: Uuid,
    link_id: Uuid,
    actor: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_drafts (message_id, link_id, generation, actor_id, desired_content, base_version, provider_id)
        SELECT
            m.id,
            m.link_id,
            l.sync_generation,
            $3,
            jsonb_build_object(
                'db_id', m.id,
                'provider_id', m.provider_id,
                'replying_to_id', m.replying_to_id,
                'provider_thread_id', m.provider_thread_id,
                'thread_db_id', m.thread_id,
                'subject', COALESCE(m.subject, ''),
                'body_text', m.body_text,
                'body_html', m.body_html_sanitized,
                'body_macro', m.body_macro,
                'headers_json', m.headers_jsonb,
                'actor_id', $3::text,
                'send_time', (
                    SELECT
                        send_time
                    FROM email_scheduled_messages
                    WHERE
                        message_id = m.id),
                'to', COALESCE(recipients.to_addresses, '[]'::jsonb),
                'cc', COALESCE(recipients.cc_addresses, '[]'::jsonb),
                'bcc', COALESCE(recipients.bcc_addresses, '[]'::jsonb),
                '_attachments', jsonb_build_object(
                    'uploads', COALESCE((
                        SELECT
                            jsonb_agg(to_jsonb (a)
                        ORDER BY a.id)
                        FROM email_attachments_drafts a
                        WHERE
                            a.draft_id = m.id
                            AND NOT a.upload_pending), '[]'::jsonb),
                    'forwarded', COALESCE((
                        SELECT
                            jsonb_agg(
                                jsonb_build_object(
                                    'id', a.id,
                                    'filename', a.filename,
                                    'mime_type', a.mime_type,
                                    'content_id', a.content_id,
                                    'provider_attachment_id', a.provider_attachment_id,
                                    'provider_id', source.provider_id,
                                    'link_id', source.link_id,
                                    'thread_id', source.thread_id,
                                    'grant_generation', sl.grant_generation
                                )
                                ORDER BY a.id
                            )
                        FROM email_attachments_fwd f
                        JOIN email_attachments a ON a.id = f.attachment_id
                        JOIN email_messages source ON source.id = a.message_id
                        JOIN email_links sl ON sl.id = source.link_id
                        WHERE
                            f.message_id = m.id), '[]'::jsonb),
                    'removals', COALESCE((
                        SELECT
                            jsonb_agg(
                                CASE WHEN r.provider_id IS NOT NULL THEN
                                    jsonb_build_object(
                                        'kind', 'provider_id',
                                        'value', r.provider_id
                                    )
                                ELSE
                                    jsonb_build_object(
                                        'kind', 'content_id',
                                        'value', r.content_id
                                    )
                                END ORDER BY r.id
                            )
                        FROM email_draft_attachment_removals r
                        WHERE
                            r.message_id = m.id), '[]'::jsonb)
                )
            ),
            COALESCE((
                SELECT
                    versions[cardinality(versions)]
                FROM email_draft_organization_versions v
                WHERE
                    v.message_id = m.id
                    AND m.provider_version = ANY (v.versions)), m.provider_version),
            m.provider_id
        FROM
            email_messages m
            JOIN email_links l ON l.id = m.link_id
            CROSS JOIN LATERAL (
                SELECT
                    jsonb_agg(
                        jsonb_build_object(
                            'email', c.email_address,
                            'name', COALESCE(r.name, c.name)
                        )
                        ORDER BY r.contact_id
                    ) FILTER (WHERE r.recipient_type = 'TO') AS to_addresses,
                    jsonb_agg(
                        jsonb_build_object(
                            'email', c.email_address,
                            'name', COALESCE(r.name, c.name)
                        )
                        ORDER BY r.contact_id
                    ) FILTER (WHERE r.recipient_type = 'CC') AS cc_addresses,
                    jsonb_agg(
                        jsonb_build_object(
                            'email', c.email_address,
                            'name', COALESCE(r.name, c.name)
                        )
                        ORDER BY r.contact_id
                    ) FILTER (WHERE r.recipient_type = 'BCC') AS bcc_addresses
                FROM
                    email_message_recipients r
                    JOIN email_contacts c ON c.id = r.contact_id
                WHERE
                    r.message_id = m.id) recipients
        WHERE
            m.id = $1
            AND m.link_id = $2
            AND l.provider IN ('OUTLOOK', 'IMAP')
        ON CONFLICT (message_id)
            DO UPDATE SET
                revision = email_mailbox_drafts.revision + 1,
                desired_content = EXCLUDED.desired_content,
                actor_id = EXCLUDED.actor_id,
                checkpoint = CASE WHEN email_mailbox_drafts.state = 'synced'
                    OR (email_mailbox_drafts.state = 'failed'
                        AND email_mailbox_drafts.error_code = 'invalid_content') THEN
                    NULL
                ELSE
                    email_mailbox_drafts.checkpoint
                END,
                error_code = CASE WHEN email_mailbox_drafts.state = 'failed'
                    AND email_mailbox_drafts.error_code = 'invalid_content' THEN
                    NULL
                ELSE
                    email_mailbox_drafts.error_code
                END,
                state = CASE WHEN email_mailbox_drafts.state IN ('synced', 'failed', 'cancelled') THEN
                    'pending'
                ELSE
                    email_mailbox_drafts.state
                END,
                available_at = now(),
                updated_at = now()
        "#,
        message_id,
        link_id,
        actor,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM email_draft_organization_versions WHERE message_id=$1",
        message_id
    )
    .execute(tx)
    .await?;
    Ok(())
}

pub(super) async fn require_completed_uploads(
    tx: &mut sqlx::PgConnection,
    message_id: Uuid,
) -> Result<(), EmailErr> {
    let blocked=sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM email_draft_transfers WHERE (destination_id=$1 AND state NOT IN ('ready','retained','preparing')) OR (source_id=$1 AND state<>'preparing')) AS "blocked!""#,message_id).fetch_one(&mut *tx).await.map_err(anyhow::Error::from)?;
    if blocked {
        return Err(EmailErr::InvalidDraft(
            "Resolve the original draft before sending this copy".into(),
        ));
    }
    let pending=sqlx::query_scalar!("SELECT EXISTS(SELECT 1 FROM email_attachments_drafts WHERE draft_id=$1 AND upload_pending) AS \"pending!\"",message_id)
        .fetch_one(tx).await.map_err(anyhow::Error::from)?;
    if pending {
        return Err(EmailErr::InvalidDraft(
            "Finish or remove unfinished attachment uploads before sending".into(),
        ));
    }
    Ok(())
}
