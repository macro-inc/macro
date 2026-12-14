use super::*;
use email_api_client_core::models::{MailboxMessage, MailboxState};
use email_core::mailbox::drafts::models::DraftCheckpoint;
use email_core::models::label::LabelsGained;
use email_labels_core::statements::LabelStatements;
use email_labels_outbound::PgLabelState;

/// Whether the stored categories are the ones Outlook gave, in any order.
fn same_categories(stored: &[String], read: &[String]) -> bool {
    let stored: std::collections::BTreeSet<&str> = stored.iter().map(String::as_str).collect();
    let read: std::collections::BTreeSet<&str> = read.iter().map(String::as_str).collect();
    stored == read
}

impl PgMailboxSync {
    async fn ingest_snapshot(
        &self,
        lease: &MessageLease,
        snapshot: MailboxMessage,
        blocked: Option<BlockedSenderDestination>,
    ) -> Result<(), MailboxError> {
        let MailboxMessage {
            draft_correlation,
            content,
            state,
            folder_id,
            tags,
            version,
            draft_content,
            ..
        } = snapshot;
        let mut message = content.message;
        if message.link_id != lease.mailbox.link_id
            || message.provider_id.as_deref() != Some(lease.provider_id.as_str())
        {
            return Err(MailboxError::Stale);
        }
        let thread_provider_id = message
            .provider_thread_id
            .as_ref()
            .ok_or(MailboxError::Persistence)?;
        let addresses = email_types::parse::service_to_db::addresses_from_message(&message);
        let recipients =
            email_contacts_outbound::upsert_message::parse_and_upsert_message_contacts(
                &self.db,
                lease.mailbox.link_id,
                addresses,
            )
            .await
            .map_err(db_error)?;
        let mut tx = self.begin().await.map_err(db_error)?;
        let active = sqlx::query!(r#"
            SELECT id FROM email_links WHERE id = $1 AND sync_generation = $2 AND grant_generation = $3
                AND is_sync_active FOR UPDATE
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.mailbox.grant_generation)
            .fetch_optional(&mut *tx).await.map_err(db_error)?;
        if active.is_none() {
            return Err(MailboxError::Stale);
        }
        let work = sqlx::query!(r#"
            SELECT revision FROM email_message_reconciliation
            WHERE link_id = $1 AND generation = $2 AND provider_id = $3 AND lease_id = $4 AND lease_until > now()
            FOR UPDATE
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id)
            .fetch_optional(&mut *tx).await.map_err(db_error)?;
        if work.is_none() {
            return Err(MailboxError::Stale);
        }
        if let Some(correlation) = draft_correlation {
            // A notification can arrive before the creation response. Bind only a
            // server-minted draft that has a durable creation attempt in this mailbox.
            sqlx::query!(r#"
                UPDATE email_messages m SET provider_id = $3,provider_thread_id = $4
                FROM email_mailbox_drafts d WHERE m.id = $1 AND m.link_id = $2 AND m.provider_id IS NULL
                    AND d.message_id = m.id AND d.generation = $5 AND d.state = 'running'
                    AND d.checkpoint->>'stage' = 'creating'
            "#,correlation,lease.mailbox.link_id,lease.provider_id.as_str(),thread_provider_id,lease.mailbox.sync_generation)
                .execute(&mut *tx).await.map_err(db_error)?;
        }
        let existing = sqlx::query!(
            r#"
            SELECT id,thread_id,is_sent,is_draft,provider_version,provider_folder_id,mailbox_state,
                COALESCE((mailbox_state->>'provider_missing')::boolean,false) AS "provider_missing!",
                ARRAY(
                    SELECT l.provider_label_id FROM email_message_labels ml
                    JOIN email_labels l ON l.id = ml.label_id WHERE ml.message_id = email_messages.id
                ) AS "categories!"
            FROM email_messages
            WHERE link_id = $1 AND provider_id = $2 FOR UPDATE
        "#,
            lease.mailbox.link_id,
            lease.provider_id.as_str()
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        let deleting = sqlx::query_scalar!("SELECT resource_key FROM email_mailbox_settings_work WHERE link_id=$1 AND kind='delete_label' AND completed_revision<revision",lease.mailbox.link_id)
            .fetch_all(&mut *tx).await.map_err(db_error)?;
        let tags: Vec<String> = tags
            .into_iter()
            .filter(|tag| !deleting.contains(tag))
            .collect();
        if let Some(existing) = &existing
            && version.is_some()
            && version == existing.provider_version
            && !existing.provider_missing
            && existing.provider_folder_id.as_deref() == folder_id.as_ref().map(ProviderId::as_str)
            && existing
                .mailbox_state
                .clone()
                .and_then(|stored| serde_json::from_value::<MailboxState>(stored).ok())
                .is_some_and(|stored| stored == state)
            && same_categories(&existing.categories, &tags)
        {
            // The persisted version is the durable projection watermark, even
            // after its outbox row has been delivered and removed. Folder ancestry
            // can change derived trash state without changing the message ETag.
            // Outlook keeps the ETag when only the read state changes, so the
            // stored organization must match the read's as well.
            return tx.commit().await.map_err(db_error);
        }
        let organization_only = existing.as_ref().is_some_and(|existing| {
            version.is_some() && version == existing.provider_version && !existing.provider_missing
        });
        if let Some(existing) = &existing {
            message.is_sent |= existing.is_sent;
        }
        let shadow = if let Some(existing) = &existing {
            sqlx::query!(
                r#"
                SELECT revision > synced_revision AS "dirty!", delete_requested, base_version
                FROM email_mailbox_drafts WHERE message_id = $1 FOR UPDATE
            "#,
                existing.id
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
        } else {
            None
        };
        if let Some(existing) = &existing {
            sqlx::query!("DELETE FROM email_draft_organization_versions WHERE message_id=$1 AND ($2=versions[cardinality(versions)] OR NOT ($2=ANY(versions)))",existing.id,version)
                .execute(&mut *tx).await.map_err(db_error)?;
            let mut remote =
                serde_json::to_value(&message).map_err(|_| MailboxError::Persistence)?;
            email_types::parse::nul_characters::remove_from_json(
                &mut remote,
                "email_mailbox_drafts.remote_snapshot",
            );
            sqlx::query!(
                "UPDATE email_mailbox_drafts SET remote_snapshot = $2 WHERE message_id = $1",
                existing.id,
                remote
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            if message.is_draft
                && shadow
                    .as_ref()
                    .is_some_and(|s| !s.dirty && !s.delete_requested)
            {
                let base_content = draft_content
                    .map(serde_json::to_value)
                    .transpose()
                    .map_err(|_| MailboxError::Persistence)?;
                // The content of the version adopted, edited or not.
                sqlx::query!("UPDATE email_mailbox_drafts SET base_version = $2,base_content = $3,error_code = NULL WHERE message_id = $1 AND state = 'synced'",existing.id,version,base_content).execute(&mut *tx).await.map_err(db_error)?;
            }
        }
        // A sent snapshot is authoritative even after a timeout, cancellation or
        // a send from Outlook. The same transaction fences any active worker and
        // shares its event key with the delivery coordinator.
        let confirmed_send = if message.is_sent && !message.is_draft {
            if let Some(existing) = &existing {
                let row = sqlx::query!(r#"
                    UPDATE email_mailbox_drafts SET state = 'sent',error_code = NULL,
                        lease_id = NULL,lease_until = NULL,delete_requested = false,updated_at = now()
                    WHERE message_id = $1 AND state <> 'sent' RETURNING checkpoint
                "#,existing.id).fetch_optional(&mut *tx).await.map_err(db_error)?;
                if row.is_some() {
                    sqlx::query!("UPDATE email_scheduled_messages SET sent = true,processing = false,updated_at = now() WHERE message_id = $1 AND link_id = $2",existing.id,lease.mailbox.link_id).execute(&mut *tx).await.map_err(db_error)?;
                }
                row
            } else {
                None
            }
        } else {
            None
        };
        let sent_actor = confirmed_send
            .as_ref()
            .and_then(|row| row.checkpoint.as_ref())
            .map(|value| serde_json::from_value::<DraftCheckpoint>(value.clone()))
            .transpose()
            .map_err(|_| MailboxError::Persistence)?
            .and_then(|checkpoint| checkpoint.submission_started.then_some(checkpoint.actor_id));
        // Messages are grouped by mailbox + conversation ID without requiring a
        // provider-native thread fetch or manufacturing a complete conversation.
        let candidate_thread_id = macro_uuid::generate_uuid_v7();
        let thread_id = if let Some(existing) = &existing {
            // A previously linked draft/message keeps its stable Macro thread,
            // including thread sharing and local composer references.
            existing.thread_id
        } else {
            sqlx::query_scalar!(
                r#"
            INSERT INTO email_threads (id,link_id,provider_id) VALUES ($1,$2,$3)
            ON CONFLICT (link_id,provider_id) WHERE provider_id IS NOT NULL
                DO UPDATE SET provider_id = EXCLUDED.provider_id RETURNING id
        "#,
                candidate_thread_id,
                lease.mailbox.link_id,
                thread_provider_id
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?
        };
        let mut label_ids = Vec::with_capacity(tags.len());
        let mut catalog_grew = false;
        for tag in &tags {
            let label = sqlx::query!(r#"
                INSERT INTO email_labels (id,link_id,provider_label_id,name,type) VALUES ($1,$2,$3::text,$3::text,'User')
                ON CONFLICT (link_id,provider_label_id) DO UPDATE SET name = EXCLUDED.name RETURNING id,(xmax = 0) AS "inserted!"
            "#,macro_uuid::generate_uuid_v7(),lease.mailbox.link_id,tag).fetch_one(&mut *tx).await.map_err(db_error)?;
            catalog_grew |= label.inserted;
            label_ids.push(label.id);
        }
        // Before the message write below, which clears the message's own labels.
        // The inbox row held above makes reads of one thread take turns.
        let absent = if lease.is_import {
            Vec::new()
        } else {
            PgLabelState(&mut tx)
                .absent_from_thread(lease.mailbox.link_id, thread_id, &tags)
                .await
                .map_err(db_error)?
        };
        if !message.is_draft
            || !shadow
                .as_ref()
                .is_some_and(|s| s.dirty || s.delete_requested)
        {
            // A remote edit invalidates the editor document built from an older
            // version. Unsynced editor state remains in the separate local shadow.
            if let Some(existing) = &existing
                && existing.is_draft
                && existing.provider_version != version
                && shadow.as_ref().is_none_or(|s| s.base_version != version)
            {
                sqlx::query!(
                    "UPDATE email_messages SET body_macro = NULL WHERE id = $1",
                    existing.id
                )
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            }
            email_db_client::messages::insert::insert_message_with_tx(
                &mut tx,
                thread_id,
                &mut message,
                lease.mailbox.link_id,
                recipients,
                false,
                None,
            )
            .await
            .map_err(wrapped_db_error)?;
        }
        let mut state_json = serde_json::to_value(&state).map_err(|_| MailboxError::Persistence)?;
        if !message.is_sent && shadow.as_ref().is_some_and(|s| s.delete_requested) {
            state_json["provider_missing"] = serde_json::json!(true);
        }
        let message_id = sqlx::query_scalar!(r#"
            UPDATE email_messages SET provider_folder_id = $3,provider_version = $4,mailbox_state = $5,
                remote_draft_revision = CASE WHEN body_macro IS NULL THEN $4 ELSE remote_draft_revision END,
                is_read = COALESCE((SELECT (desired #>> '{}')::boolean FROM email_pending_mailbox_state p WHERE p.message_id = email_messages.id AND p.attribute = 'is_read'),is_read),
                is_starred = COALESCE((SELECT (desired #>> '{}')::boolean FROM email_pending_mailbox_state p WHERE p.message_id = email_messages.id AND p.attribute = 'is_flagged'),is_starred)
            WHERE link_id = $1 AND provider_id = $2 RETURNING id
        "#,lease.mailbox.link_id,lease.provider_id.as_str(),folder_id.as_ref().map(ProviderId::as_str),version,state_json)
            .fetch_one(&mut *tx).await.map_err(db_error)?;
        // A remote snapshot replaces category membership, including an empty set.
        // Outlook category names are assignment identities, separate from folders.
        sqlx::query!(
            "DELETE FROM email_message_labels WHERE message_id = $1",
            message_id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        for label_id in label_ids {
            sqlx::query!("INSERT INTO email_message_labels (message_id,label_id) VALUES ($1,$2) ON CONFLICT DO NOTHING",message_id,label_id)
                .execute(&mut *tx).await.map_err(db_error)?;
        }
        let gained = PgLabelState(&mut tx)
            .carried_by_messages(&[message_id], &absent)
            .await
            .map_err(db_error)?;
        let labels_gained = LabelsGained::from_provider(
            gained.into_iter().map(|label| label.label_id).collect(),
            message_id,
        );
        email_db_client::threads::update::recompute_thread_metadata(
            &mut tx,
            thread_id,
            lease.mailbox.link_id,
        )
        .await
        .map_err(db_error)?;
        email_db_client::threads::update::sync_thread_attachment_flags(&mut tx, thread_id)
            .await
            .map_err(wrapped_db_error)?;
        email_db_client::messages::replying_to_id::update_thread_messages_replying_to(
            &mut tx,
            thread_id,
            lease.mailbox.link_id,
        )
        .await
        .map_err(wrapped_db_error)?;
        let mut payload = serde_json::json!({
            "kind":"message", "message_id":message_id,"thread_id":thread_id,
            "provider_id":lease.provider_id.as_str(),"is_import":lease.is_import,
            "is_new":existing.is_none(),"is_new_thread":thread_id == candidate_thread_id,"was_draft":confirmed_send.is_some() || (shadow.is_none() && existing.as_ref().is_some_and(|m|m.is_draft)),
            "is_draft":message.is_draft,"is_sent":message.is_sent,
            "version":version,"actor":sent_actor,
            "calendar_parts":content.calendar_parts,
            "labels_gained":labels_gained,"traceparent":email_core::trace_context::current(),
        });
        // Calendar part file names come from the sender.
        email_types::parse::nul_characters::remove_from_json(
            &mut payload,
            "email_projection_outbox.payload",
        );
        let dedupe = if confirmed_send.is_some() {
            Some(format!("send/{}/{}", lease.mailbox.link_id, message_id))
        } else if organization_only {
            // The version's own event may already be projecting what it read.
            None
        } else {
            version.map(|version| {
                format!(
                    "{}/{}/{}/{}",
                    lease.mailbox.link_id,
                    lease.mailbox.sync_generation,
                    lease.provider_id.as_str(),
                    version
                )
            })
        };
        sqlx::query!(r#"
            INSERT INTO email_projection_outbox (id,link_id,generation,payload,dedupe_key) VALUES ($1,$2,$3,$4,$5)
            ON CONFLICT (dedupe_key) DO NOTHING
        "#,macro_uuid::generate_uuid_v7(),lease.mailbox.link_id,lease.mailbox.sync_generation,payload,dedupe)
            .execute(&mut *tx).await.map_err(db_error)?;
        // A new Outlook category reaches us on its message before the catalog
        // sync lists it, and that sync then finds it already stored.
        if catalog_grew {
            settings::label_catalog_changed(&mut tx, lease.mailbox).await?;
        }
        if let Some(destination) = blocked {
            use email_core::models::mailbox_action::{MailboxAction, PendingMailboxState};
            let (action, pending) = match destination {
                BlockedSenderDestination::Junk => (
                    MailboxAction::Junk(true),
                    PendingMailboxState {
                        in_inbox: Some(false),
                        in_junk: Some(true),
                        in_trash: Some(false),
                        ..Default::default()
                    },
                ),
                BlockedSenderDestination::Trash => (
                    MailboxAction::Trashed(true),
                    PendingMailboxState {
                        in_inbox: Some(false),
                        in_junk: Some(false),
                        in_trash: Some(true),
                        ..Default::default()
                    },
                ),
            };
            let action = serde_json::to_value(action).map_err(|_| MailboxError::Persistence)?;
            let pending = serde_json::to_value(pending).map_err(|_| MailboxError::Persistence)?;
            let command=sqlx::query_scalar!(
                r#"
                INSERT INTO email_mailbox_commands (id, link_id, generation, actor_id, intent, status)
                SELECT
                    $1,
                    l.id,
                    l.sync_generation,
                    l.macro_id,
                    $4,
                    'pending'
                FROM
                    email_links l
                WHERE
                    l.id = $2
                    AND l.sync_generation = $3
                    AND NOT EXISTS (
                        SELECT
                            1
                        FROM
                            email_mailbox_commands c
                            JOIN email_mailbox_command_targets t ON t.command_id = c.id
                        WHERE
                            c.link_id = l.id
                            AND c.generation = l.sync_generation
                            AND t.message_id = $5
                            AND c.intent = $4
                            AND c.status IN ('pending', 'running', 'confirming'))
                RETURNING
                    id
                "#,
                macro_uuid::generate_uuid_v7(),
                lease.mailbox.link_id,
                lease.mailbox.sync_generation,
                action,
                message_id,
            ).fetch_optional(&mut *tx).await.map_err(db_error)?;
            if let Some(command) = command {
                crate::email_pg_repo::mailbox_action::insert_pending_target(
                    &mut tx,
                    command,
                    message_id,
                    Some(lease.provider_id.as_str()),
                    &pending,
                )
                .await
                .map_err(db_error)?;
                email_db_client::threads::update::recompute_thread_metadata(
                    &mut tx,
                    thread_id,
                    lease.mailbox.link_id,
                )
                .await
                .map_err(db_error)?;
            }
        }
        tx.commit().await.map_err(db_error)
    }
}

impl MailboxIngest for PgMailboxSync {
    async fn sender_blocked(
        &self,
        mailbox: MailboxKey,
        sender: &str,
    ) -> Result<bool, MailboxError> {
        sqlx::query_scalar!(
            r#"
            SELECT
                EXISTS (
                    SELECT
                        1
                    FROM
                        email_links l
                        JOIN email_mailbox_settings_work w ON w.link_id = l.id
                    WHERE
                        l.id = $1
                        AND l.provider = 'IMAP'
                        AND l.is_sync_active
                        AND l.sync_generation = $2
                        AND l.grant_generation = $3
                        AND w.kind = 'sender_block'
                        AND lower(w.resource_key) = lower($4)
                        AND w.desired) AS "blocked!"
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            mailbox.grant_generation,
            sender,
        )
        .fetch_one(&self.db)
        .await
        .map_err(db_error)
    }
    async fn ingest(
        &self,
        lease: &MessageLease,
        snapshot: MailboxMessage,
    ) -> Result<(), MailboxError> {
        self.ingest_snapshot(lease, snapshot, None).await
    }
    async fn ingest_blocked(
        &self,
        lease: &MessageLease,
        snapshot: MailboxMessage,
        destination: BlockedSenderDestination,
    ) -> Result<(), MailboxError> {
        self.ingest_snapshot(lease, snapshot, Some(destination))
            .await
    }
    async fn stored(&self, lease: &MessageLease) -> Result<bool, MailboxError> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM email_messages WHERE link_id = $1 AND provider_id = $2) AS "stored!""#,
            lease.mailbox.link_id,
            lease.provider_id.as_str()
        )
        .fetch_one(&self.db)
        .await
        .map_err(db_error)
    }

    async fn absent(&self, lease: &MessageLease) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let Some(mailbox_address) = sqlx::query_scalar!("SELECT email_address FROM email_links WHERE id = $1 AND sync_generation = $2 AND grant_generation = $3 AND is_sync_active FOR UPDATE",lease.mailbox.link_id,lease.mailbox.sync_generation,lease.mailbox.grant_generation)
            .fetch_optional(&mut *tx).await.map_err(db_error)? else {
            return Err(MailboxError::Stale);
        };
        let Some(work) = sqlx::query!(r#"
            SELECT revision FROM email_message_reconciliation
            WHERE link_id = $1 AND generation = $2 AND provider_id = $3 AND lease_id = $4 AND lease_until > now() FOR UPDATE
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id)
            .fetch_optional(&mut *tx).await.map_err(db_error)? else {
            return Err(MailboxError::Stale);
        };
        // A change queued during the lease outdates this read's 404: leave the
        // message as it is, and `complete_message` keeps the newer revision due
        // for a read of its own.
        if work.revision != lease.revision {
            return Ok(());
        }
        // The correspondents of mail that leaves the mailbox now, read before the
        // mark below: sent mail's recipients and received mail's sender, as a
        // Gmail deletion records them. Drafts never reach the CRM, and mail
        // already marked missing left earlier.
        let correspondents = sqlx::query_scalar!(
            r#"
            SELECT c.email_address AS "email!"
            FROM email_messages m
            JOIN email_message_recipients r ON r.message_id = m.id
            JOIN email_contacts c ON c.id = r.contact_id
            WHERE m.link_id = $1 AND m.provider_id = $2 AND m.is_sent AND NOT m.is_draft
                AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean,false)
            UNION ALL
            SELECT c.email_address
            FROM email_messages m
            JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.link_id = $1 AND m.provider_id = $2 AND NOT m.is_sent AND NOT m.is_draft
                AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean,false)
        "#,
            lease.mailbox.link_id,
            lease.provider_id.as_str()
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let rows = sqlx::query!(r#"
            UPDATE email_messages SET mailbox_state = COALESCE(mailbox_state,'{}'::jsonb) || '{"provider_missing":true}'::jsonb
            WHERE link_id = $1 AND provider_id = $2 AND (NOT is_draft OR body_macro IS NULL) RETURNING id,thread_id
        "#,lease.mailbox.link_id,lease.provider_id.as_str()).fetch_all(&mut *tx).await.map_err(db_error)?;
        for row in rows {
            email_db_client::threads::update::recompute_thread_metadata(
                &mut tx,
                row.thread_id,
                lease.mailbox.link_id,
            )
            .await
            .map_err(db_error)?;
            let payload =
                serde_json::json!({"kind":"absent","message_id":row.id,"thread_id":row.thread_id});
            sqlx::query!("INSERT INTO email_projection_outbox (id,link_id,generation,payload) VALUES ($1,$2,$3,$4)",macro_uuid::generate_uuid_v7(),lease.mailbox.link_id,lease.mailbox.sync_generation,payload)
                .execute(&mut *tx).await.map_err(db_error)?;
        }
        // Give the nightly CRM cleanup a candidate for each correspondent, as a
        // Gmail deletion does; it removes a contact only once no mail with them
        // is left. Written last: the candidate row lock lasts until commit, and
        // every deletion of mail with the same contact waits on it.
        let emails = email_core::crm_cleanup::candidate_emails(&mailbox_address, correspondents);
        crate::crm_cleanup_pg::candidates::insert_candidates(
            &mut *tx,
            lease.mailbox.link_id,
            &emails,
        )
        .await
        .map_err(wrapped_db_error)?;
        // Keep bodies, local draft revisions and attachments for reconciliation;
        // absence in a folder or a single 404 is never a hard-delete instruction.
        tx.commit().await.map_err(db_error)
    }
}
