use super::mutation_claims::{MutationAcquirer, MutationStep, MutationWindow};
use super::quarantine::{QuarantineReason, QuarantinedWork, record_quarantine};
use super::*;
use email_api_client_core::models::MailboxOrganization;
use email_core::mailbox::commands::*;
use email_core::models::label::LabelsGained;
use email_core::models::mailbox_action::{MailboxAction, PendingMailboxState};
use email_labels_core::statements::LabelStatements;
use email_labels_outbound::PgLabelState;

impl PgMailboxSync {
    async fn lock_command(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        lease: &CommandLease,
    ) -> Result<(), MailboxError> {
        let active = sqlx::query!(r#"
            SELECT id FROM email_links WHERE id = $1 AND sync_generation = $2 AND grant_generation = $3
                AND is_sync_active FOR UPDATE
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.mailbox.grant_generation).fetch_optional(&mut **tx).await.map_err(db_error)?;
        if active.is_none() {
            return Err(MailboxError::Stale);
        }
        let command = sqlx::query!(
            r#"
            SELECT id FROM email_mailbox_commands WHERE id = $1 AND link_id = $2 AND generation = $3
                AND lease_id = $4 AND lease_until > now() AND status = 'running' FOR UPDATE
        "#,
            lease.id,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            lease.lease_id
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?;
        if command.is_none() {
            return Err(MailboxError::Stale);
        }
        Ok(())
    }

    async fn update_command_projection(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        mailbox: MailboxKey,
        message_id: Uuid,
        labels_gained: Option<LabelsGained>,
    ) -> Result<(), MailboxError> {
        if let Some(thread) = Self::restore_message_flags(tx, mailbox.link_id, message_id).await? {
            Self::publish_command_projection(tx, mailbox, thread, labels_gained).await?;
        }
        Ok(())
    }

    async fn restore_message_flags(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        link_id: Uuid,
        message_id: Uuid,
    ) -> Result<Option<Uuid>, MailboxError> {
        sqlx::query_scalar!(r#"
            UPDATE email_messages m SET
                is_read = COALESCE((SELECT (desired #>> '{}')::boolean FROM email_pending_mailbox_state WHERE message_id = m.id AND attribute = 'is_read'),(m.mailbox_state->>'is_read')::boolean,m.is_read),
                is_starred = COALESCE((SELECT (desired #>> '{}')::boolean FROM email_pending_mailbox_state WHERE message_id = m.id AND attribute = 'is_flagged'),(m.mailbox_state->>'is_flagged')::boolean,m.is_starred)
            WHERE m.id = $1 AND m.link_id = $2 RETURNING m.thread_id
        "#,message_id,link_id).fetch_optional(&mut **tx).await.map_err(db_error)
    }

    pub(super) async fn publish_command_projection(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        mailbox: MailboxKey,
        thread: Uuid,
        labels_gained: Option<LabelsGained>,
    ) -> Result<(), MailboxError> {
        email_db_client::threads::update::recompute_thread_metadata(tx, thread, mailbox.link_id)
            .await
            .map_err(db_error)?;
        let payload = serde_json::json!({"kind":"organization","thread_id":thread,
            "labels_gained":labels_gained,"traceparent":email_core::trace_context::current()});
        sqlx::query!(
            "INSERT INTO email_projection_outbox (id,link_id,generation,payload) VALUES ($1,$2,$3,$4)",
            macro_uuid::generate_uuid_v7(), mailbox.link_id, mailbox.sync_generation, payload
        ).execute(&mut **tx).await.map_err(db_error)?;
        Ok(())
    }

    /// Drain one bounded page outside the provider-global claim transaction.
    /// A failed cleanup saves its next retry time, even when projection fails.
    pub(super) async fn cleanup_command_quarantine(&self) -> Result<(), MailboxError> {
        use sqlx::Acquire;
        use std::time::Duration;

        const PAGE_SIZE: i64 = 32;
        let mut tx = self.begin().await.map_err(db_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '100ms'")
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        let Some(row) = sqlx::query!(
            r#"
            SELECT q.work_id,q.link_id,l.sync_generation,l.grant_generation
            FROM email_mailbox_work_quarantine q
            JOIN email_links l ON l.id=q.link_id
            WHERE q.work='commands' AND q.cleanup_at<=now()
            ORDER BY q.cleanup_at,q.work_id
            LIMIT 1 FOR UPDATE OF q SKIP LOCKED
            "#
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        else {
            return Ok(());
        };
        let mailbox = MailboxKey {
            link_id: row.link_id,
            sync_generation: row.sync_generation,
            grant_generation: row.grant_generation,
        };
        let mut cleanup = tx.begin().await.map_err(db_error)?;
        let page = tokio::time::timeout(Duration::from_millis(300), async {
            let removed = sqlx::query_scalar!(
                r#"
                WITH batch AS MATERIALIZED (
                    SELECT message_id,attribute FROM email_pending_mailbox_state
                    WHERE command_id=$1 LIMIT $2
                )
                DELETE FROM email_pending_mailbox_state p USING batch b
                WHERE p.command_id=$1 AND p.message_id=b.message_id AND p.attribute=b.attribute
                RETURNING p.message_id
                "#,
                row.work_id,
                PAGE_SIZE,
            )
            .fetch_all(&mut *cleanup)
            .await
            .map_err(db_error)?;
            let page_full = removed.len() == PAGE_SIZE as usize;
            let mut threads = std::collections::BTreeSet::new();
            for message in removed
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>()
            {
                if let Some(thread) =
                    Self::restore_message_flags(&mut cleanup, mailbox.link_id, message).await?
                {
                    threads.insert(thread);
                }
            }
            for thread in threads {
                Self::publish_command_projection(&mut cleanup, mailbox, thread, None).await?;
            }
            Ok::<_, MailboxError>(page_full)
        })
        .await;
        let (more, failed) = match page {
            Ok(Ok(more)) => {
                cleanup.commit().await.map_err(db_error)?;
                (more, false)
            }
            error => {
                cleanup.rollback().await.map_err(db_error)?;
                tracing::warn!(work_id = %row.work_id, ?error, "Quarantined mailbox command cleanup deferred");
                (true, true)
            }
        };
        sqlx::query!(
            r#"
            UPDATE email_mailbox_work_quarantine
            SET cleanup_at=CASE WHEN $2 THEN now()+interval '30 seconds'
                WHEN $3 THEN now() END
            WHERE work='commands' AND work_id=$1
            "#,
            row.work_id,
            failed,
            more,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }
}

struct CommandClaim {
    lease_id: Uuid,
    provider: email_core::models::UserProvider,
}

/// Targets of one command whose predecessors a claim checks at a time. Every
/// modern command fits one page; a wide legacy command takes several claims.
const PREDECESSOR_PAGE: i64 = 1000;

impl MutationAcquirer for CommandClaim {
    type Lease = CommandLease;
    const WORK: &'static str = "commands";
    const QUEUE: QuarantinedWork = QuarantinedWork::Commands;

    fn link_id(lease: &CommandLease) -> Uuid {
        lease.mailbox.link_id
    }

    async fn window(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<MutationWindow, MailboxError> {
        let row = sqlx::query_file!(
            "src/mailbox_pg/commands/claim/window.sql",
            self.provider.as_str()
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(db_error)?;
        Ok(MutationWindow {
            ids: row.ids,
            maintained: row.maintained,
        })
    }

    async fn acquire(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        remaining: i64,
        first: bool,
    ) -> Result<Option<MutationStep<CommandLease>>, MailboxError> {
        let max_targets =
            i64::try_from(email_core::models::mailbox_action::MAX_MAILBOX_COMMAND_TARGETS)
                .map_err(|_| MailboxError::Persistence)?;
        let row = sqlx::query_file!(
            "src/mailbox_pg/commands/claim/acquire.sql",
            self.lease_id,
            self.provider.as_str(),
            id,
            remaining,
            first,
            max_targets,
            PREDECESSOR_PAGE
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?;
        let Some(row) = row else { return Ok(None) };
        let lease = if row.leased {
            Some(CommandLease {
                id: row.id,
                lease_id: self.lease_id,
                mailbox: MailboxKey {
                    link_id: row.link_id,
                    sync_generation: row.generation,
                    grant_generation: row.grant_generation,
                },
                action: serde_json::from_value(row.intent)
                    .map_err(|_| MailboxError::database(DatabaseFailure::Decode))?,
                attempts: row.attempts,
            })
        } else {
            None
        };
        Ok(Some(MutationStep {
            probes: row.target_count,
            budget_exhausted: row.budget_exhausted,
            blocked: row.blocked,
            legacy_wide: row.legacy_wide,
            exclusion_overflow: false,
            exclusion_leases_at_least: 0,
            lease,
        }))
    }

    async fn quarantine(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        reason: QuarantineReason,
    ) -> Result<(), MailboxError> {
        let link_id = sqlx::query_scalar!(
            r#"UPDATE email_mailbox_commands c
            SET status='failed', lease_id=NULL, lease_until=NULL, updated_at=now()
            WHERE c.id=$1 RETURNING c.link_id"#,
            id
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(db_error)?;
        record_quarantine(tx, QuarantinedWork::Commands, id, link_id, reason).await
    }

    async fn defer(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        retry_seconds: i64,
    ) -> Result<Uuid, MailboxError> {
        sqlx::query_scalar!(
            r#"
            UPDATE email_mailbox_commands
            SET blocked_until = now() + make_interval(secs => $2::bigint)
            WHERE id = $1
            RETURNING link_id
            "#,
            id,
            retry_seconds,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(db_error)
    }
}

impl MailboxCommandRepository for PgMailboxSync {
    async fn claim_command(&self, lease_id: Uuid) -> Result<SyncClaim<CommandLease>, MailboxError> {
        self.claim_mutation(CommandClaim {
            lease_id,
            provider: self.provider,
        })
        .await
    }

    async fn renew_command(&self, lease: &CommandLease) -> Result<(), MailboxError> {
        let count = sqlx::query!(r#"
            UPDATE email_mailbox_commands c SET lease_until = now() + interval '3 minutes'
            FROM email_links l WHERE c.id = $1 AND c.lease_id = $2 AND c.lease_until > now() AND c.status = 'running'
                AND l.id = c.link_id AND l.is_sync_active AND l.sync_generation = c.generation AND l.grant_generation = $3
        "#,lease.id,lease.lease_id,lease.mailbox.grant_generation).execute(&self.db).await.map_err(db_error)?.rows_affected();
        if count != 1 {
            return Err(MailboxError::Stale);
        }
        Ok(())
    }

    async fn command_context(&self, lease: &CommandLease) -> Result<CommandContext, MailboxError> {
        let row = sqlx::query!(r#"
            SELECT (l.macro_id = c.actor_id OR EXISTS (SELECT 1 FROM macro_user_links u WHERE u.link_id = l.id AND u.primary_macro_id = c.actor_id)) AS "authorized!",
                EXISTS (SELECT 1 FROM email_mailbox_command_targets t WHERE t.command_id = c.id AND t.status IN ('failed','conflict')) AS "has_errors!"
            FROM email_mailbox_commands c JOIN email_links l ON l.id = c.link_id
            WHERE c.id = $1 AND c.lease_id = $2 AND c.lease_until > now() AND c.status = 'running'
                AND l.is_sync_active AND l.sync_generation = c.generation AND l.grant_generation = $3
        "#,lease.id,lease.lease_id,lease.mailbox.grant_generation).fetch_optional(&self.db).await.map_err(db_error)?.ok_or(MailboxError::Stale)?;
        let target = sqlx::query!(r#"SELECT t.message_id,COALESCE(t.provider_id,m.provider_id) AS provider_id,t.pending,
            COALESCE((d.state IN ('pending','running') AND d.synced_revision=0) OR (m.provider_id IS NULL AND d.state<>'deleted'),false) AS "awaiting_draft!",
            (COALESCE(d.delete_requested,false) OR COALESCE(d.state='deleted',false) OR COALESCE((m.mailbox_state->>'provider_missing')::bool,false)
                OR EXISTS(SELECT 1 FROM email_draft_transfers transfer WHERE transfer.source_id=m.id AND transfer.state<>'preparing')) AS "retired!"
            FROM email_mailbox_command_targets t JOIN email_messages m ON m.id=t.message_id AND m.link_id=$2
            LEFT JOIN email_mailbox_drafts d ON d.message_id=m.id
            WHERE t.command_id=$1 AND t.status='pending' ORDER BY t.message_id LIMIT 1"#,lease.id,lease.mailbox.link_id).fetch_optional(&self.db).await.map_err(db_error)?;
        Ok(CommandContext {
            authorized: row.authorized,
            has_errors: row.has_errors,
            folders: self.folders(lease.mailbox).await?,
            target: target
                .map(|t| {
                    Ok::<_, MailboxError>(CommandTarget {
                        message_id: t.message_id,
                        awaiting_draft: t.awaiting_draft,
                        retired: t.retired,
                        provider_id: t.provider_id.map(ProviderId::new).transpose()?,
                        pending: serde_json::from_value::<PendingMailboxState>(t.pending)
                            .map_err(|_| MailboxError::Persistence)?,
                    })
                })
                .transpose()?,
        })
    }

    async fn defer_for_draft(&self, lease: &CommandLease) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let changed = sqlx::query!("UPDATE email_mailbox_commands SET attempts=0,lease_id=NULL,lease_until=NULL,available_at=now()+interval '5 seconds' WHERE id=$1 AND lease_id=$2 AND lease_until>now() AND status='running'",lease.id,lease.lease_id)
            .execute(&mut *tx).await.map_err(db_error)?.rows_affected();
        if changed != 1 {
            return Err(MailboxError::Stale);
        }
        self.commit_mutation_and_wake(
            tx,
            lease.mailbox,
            super::mutation_claims::MutationWake::ReleasedCommand(lease.id),
        )
        .await
    }

    async fn record_write_version(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        previous: &str,
        current: &str,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_command(&mut tx, lease).await?;
        sqlx::query!(r#"INSERT INTO email_draft_organization_versions(message_id,versions)
            SELECT m.id,ARRAY[$3::text,$4::text] FROM email_messages m WHERE m.id=$1 AND m.link_id=$2 AND m.is_draft
                AND (m.provider_version=$3 OR EXISTS(SELECT 1 FROM email_draft_organization_versions v
                    WHERE v.message_id=m.id AND v.versions[cardinality(v.versions)]=$3))
                AND NOT EXISTS(SELECT 1 FROM email_mailbox_drafts d WHERE d.message_id=m.id)
            ON CONFLICT(message_id) DO UPDATE SET versions=array_append(email_draft_organization_versions.versions,$4)
                WHERE email_draft_organization_versions.versions[cardinality(email_draft_organization_versions.versions)]=$3"#,
            target.message_id,lease.mailbox.link_id,previous,current).execute(&mut *tx).await.map_err(db_error)?;
        // New local edits may be queued while this organization call is in
        // flight. They inherit the same unchanged provider content baseline.
        sqlx::query!(r#"UPDATE email_mailbox_drafts SET base_version=$4,
            base_content=CASE WHEN base_content->>'version'=$3 THEN jsonb_set(base_content,'{version}',to_jsonb($4::text)) ELSE base_content END,
            checkpoint=CASE WHEN checkpoint->'draft'->>'version'=$3 THEN jsonb_set(checkpoint,'{draft,version}',to_jsonb($4::text)) ELSE checkpoint END
            WHERE message_id=$1 AND link_id=$2 AND base_version=$3 AND NOT delete_requested
                AND (lease_until IS NULL OR lease_until<now())"#,target.message_id,lease.mailbox.link_id,previous,current).execute(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn confirm_target(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        snapshot: Option<&MailboxOrganization>,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_command(&mut tx, lease).await?;
        let stored=sqlx::query!(r#"SELECT m.thread_id,(COALESCE((m.mailbox_state->>'provider_missing')::bool,false)
            OR EXISTS(SELECT 1 FROM email_mailbox_drafts d WHERE d.message_id=m.id AND (d.delete_requested OR d.state='deleted'))
            OR EXISTS(SELECT 1 FROM email_draft_transfers t WHERE t.source_id=m.id AND t.state<>'preparing')) AS "retired!"
            FROM email_messages m WHERE m.id=$1 AND m.link_id=$2 FOR UPDATE"#,target.message_id,lease.mailbox.link_id)
            .fetch_optional(&mut *tx).await.map_err(db_error)?;
        let thread_id = stored
            .as_ref()
            .filter(|message| !message.retired)
            .map(|message| message.thread_id);
        let Some(thread_id) = thread_id else {
            sqlx::query!(
                "DELETE FROM email_pending_mailbox_state WHERE command_id=$1 AND message_id=$2",
                lease.id,
                target.message_id
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            sqlx::query!("UPDATE email_mailbox_command_targets SET status='failed' WHERE command_id=$1 AND message_id=$2",lease.id,target.message_id).execute(&mut *tx).await.map_err(db_error)?;
            Self::update_command_projection(&mut tx, lease.mailbox, target.message_id, None)
                .await?;
            return tx.commit().await.map_err(db_error);
        };
        // While this command's own category still overlays the message, so only
        // categories someone set in Outlook in the meantime count as gained.
        let tags: &[String] = snapshot.map_or(&[], |snapshot| &snapshot.tags);
        let mut label_ids = Vec::with_capacity(tags.len());
        for tag in tags {
            let label = sqlx::query_scalar!(r#"
                INSERT INTO email_labels (id,link_id,provider_label_id,name,type) VALUES ($1,$2,$3::text,$3::text,'User')
                ON CONFLICT (link_id,provider_label_id) DO UPDATE SET name = EXCLUDED.name RETURNING id
            "#,macro_uuid::generate_uuid_v7(),lease.mailbox.link_id,tag).fetch_one(&mut *tx).await.map_err(db_error)?;
            label_ids.push(label);
        }
        let absent = PgLabelState(&mut tx)
            .absent_from_thread(lease.mailbox.link_id, thread_id, tags)
            .await
            .map_err(db_error)?;
        let state = match snapshot {
            Some(snapshot) => serde_json::to_value(&snapshot.state),
            None => serde_json::to_value(&target.pending),
        }
        .map_err(|_| MailboxError::Persistence)?;
        sqlx::query!(
            r#"
            UPDATE email_messages SET mailbox_state = (COALESCE(mailbox_state,'{}'::jsonb) - 'provider_missing') || $3
            WHERE id = $1 AND link_id = $2
        "#,
            target.message_id,
            lease.mailbox.link_id,
            state
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        // Only this command's intent is removed; newer accepted input survives.
        sqlx::query!(
            "DELETE FROM email_pending_mailbox_state WHERE message_id = $1 AND command_id = $2",
            target.message_id,
            lease.id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        if snapshot.is_some() {
            sqlx::query!(
                "DELETE FROM email_message_labels WHERE message_id = $1",
                target.message_id
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            for label in label_ids {
                sqlx::query!("INSERT INTO email_message_labels (message_id,label_id) VALUES ($1,$2) ON CONFLICT DO NOTHING",target.message_id,label).execute(&mut *tx).await.map_err(db_error)?;
            }
        } else if let MailboxAction::Category { name, present } = &lease.action {
            if *present {
                sqlx::query!(r#"INSERT INTO email_message_labels (message_id,label_id)
                    SELECT $1,id FROM email_labels WHERE link_id = $2 AND provider_label_id = $3 ON CONFLICT DO NOTHING
                "#,target.message_id,lease.mailbox.link_id,name).execute(&mut *tx).await.map_err(db_error)?;
            } else {
                sqlx::query!("DELETE FROM email_message_labels ml USING email_labels l WHERE ml.message_id = $1 AND ml.label_id = l.id AND l.link_id = $2 AND l.provider_label_id = $3",target.message_id,lease.mailbox.link_id,name).execute(&mut *tx).await.map_err(db_error)?;
            }
        }
        if let Some(id) = &target.provider_id {
            sqlx::query!(r#"
                INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import) VALUES ($1,$2,$3,false)
                ON CONFLICT (link_id,generation,provider_id) DO UPDATE SET revision = email_message_reconciliation.revision + 1,available_at = now(),is_import = false
            "#,lease.mailbox.link_id,lease.mailbox.sync_generation,id.as_str()).execute(&mut *tx).await.map_err(db_error)?;
        }
        sqlx::query!("UPDATE email_mailbox_command_targets SET status = 'succeeded' WHERE command_id = $1 AND message_id = $2",lease.id,target.message_id).execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query!(
            "UPDATE email_mailbox_commands SET attempts = 0 WHERE id = $1",
            lease.id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let gained = PgLabelState(&mut tx)
            .carried_by_messages(&[target.message_id], &absent)
            .await
            .map_err(db_error)?;
        let labels_gained = LabelsGained::from_provider(
            gained.into_iter().map(|label| label.label_id).collect(),
            target.message_id,
        );
        Self::update_command_projection(&mut tx, lease.mailbox, target.message_id, labels_gained)
            .await?;
        tx.commit().await.map_err(db_error)
    }

    async fn fail_target(
        &self,
        lease: &CommandLease,
        target: &CommandTarget,
        conflict: bool,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_command(&mut tx, lease).await?;
        sqlx::query!(
            "DELETE FROM email_pending_mailbox_state WHERE command_id = $1 AND message_id = $2",
            lease.id,
            target.message_id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query!("UPDATE email_mailbox_command_targets SET status = $3 WHERE command_id = $1 AND message_id = $2",lease.id,target.message_id,if conflict {"conflict"} else {"failed"}).execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query!(
            "UPDATE email_mailbox_commands SET attempts = 0 WHERE id = $1",
            lease.id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        Self::update_command_projection(&mut tx, lease.mailbox, target.message_id, None).await?;
        tx.commit().await.map_err(db_error)
    }

    async fn release_command(
        &self,
        lease: &CommandLease,
        seconds: u32,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let changed = sqlx::query!(r#"
            UPDATE email_mailbox_commands SET lease_id = NULL,lease_until = NULL,
                available_at = now() + make_interval(secs => $3::double precision),updated_at = now()
            WHERE id = $1 AND lease_id = $2 AND lease_until > now() AND status = 'running'
        "#,lease.id,lease.lease_id,f64::from(seconds)).execute(&mut *tx).await.map_err(db_error)?.rows_affected();
        if changed != 1 {
            return Err(MailboxError::Stale);
        }
        self.commit_mutation_and_wake(
            tx,
            lease.mailbox,
            super::mutation_claims::MutationWake::ReleasedCommand(lease.id),
        )
        .await
    }

    async fn finish_command(
        &self,
        lease: &CommandLease,
        completion: CommandCompletion,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_command(&mut tx, lease).await?;
        let messages = sqlx::query_scalar!(
            "DELETE FROM email_pending_mailbox_state WHERE command_id = $1 RETURNING message_id",
            lease.id
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        for message in messages {
            Self::update_command_projection(&mut tx, lease.mailbox, message, None).await?;
        }
        let status = match completion {
            CommandCompletion::Succeeded => "succeeded",
            CommandCompletion::Failed => "failed",
            CommandCompletion::Cancelled => "cancelled",
        };
        sqlx::query!("UPDATE email_mailbox_commands SET status = $2,lease_id = NULL,lease_until = NULL,updated_at = now() WHERE id = $1",lease.id,status).execute(&mut *tx).await.map_err(db_error)?;
        self.commit_mutation_and_wake(
            tx,
            lease.mailbox,
            super::mutation_claims::MutationWake::Command(lease.id),
        )
        .await
    }
}

#[cfg(test)]
mod test;
