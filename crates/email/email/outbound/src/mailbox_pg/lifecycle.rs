use super::*;
use email_core::{
    mailbox::{lifecycle::*, projection::ProjectionEvent},
    models::UserProvider,
};
use email_types::service::pubsub::DeletionReason;
use std::time::Duration;

#[cfg(test)]
mod test;
use sqlx::{PgConnection, Postgres, Transaction};

const REMOVAL_SCAN_LIMIT: i64 = 1_000;

/// The `kind` of every [`InboxLifecycleEffect`] this binary can run. A newer
/// binary can queue kinds this one does not know: it never leases them, and a
/// mailbox delete waits until they are gone.
const UNDERSTOOD_EFFECT_KINDS: [&str; 8] = [
    "gmail_history",
    "gmail_history_batch",
    "cleanup_microsoft_watches",
    "revoke_microsoft_grant",
    "disconnect_imap",
    "delete_mailbox",
    "gmail_backfill",
    "access_removed",
];

/// A lock timeout is the inbox being busy, which the caller can retry.
fn failed(error: sqlx::Error) -> InboxLifecycleError {
    if super::database_failure(&error).is_lock_timeout() {
        InboxLifecycleError::Contended
    } else {
        InboxLifecycleError::Unavailable
    }
}

async fn snapshot(
    conn: &mut PgConnection,
    link: Uuid,
) -> Result<InboxLifecycleSnapshot, InboxLifecycleError> {
    let row=sqlx::query!(r#"SELECT l.id,l.macro_id,l.provider::text AS "provider!",l.sync_generation,l.grant_id,l.grant_generation,l.fusionauth_user_id,
        l.disconnect_requested_at,EXISTS(SELECT 1 FROM promoted_shared_mailboxes p WHERE p.macro_id = l.macro_id) AS "promoted!"
        FROM email_links l WHERE l.id = $1 FOR UPDATE OF l"#,link).fetch_optional(&mut *conn).await.map_err(failed)?.ok_or(InboxLifecycleError::NotFound)?;
    let delegates=sqlx::query_scalar!("SELECT primary_macro_id FROM macro_user_links WHERE link_id = $1 AND child_macro_id = $2 ORDER BY primary_macro_id",link,row.macro_id)
        .fetch_all(&mut *conn).await.map_err(failed)?;
    let custodians=sqlx::query!("SELECT actor_id,fusionauth_user_id,grant_id,grant_generation,granted_scopes FROM email_mailbox_custodians WHERE link_id = $1 ORDER BY verified_at DESC,actor_id",link)
        .fetch_all(&mut *conn).await.map_err(failed)?.into_iter().map(|row|MailboxCustodian {actor_id:row.actor_id,credential_owner:row.fusionauth_user_id,grant_id:row.grant_id,grant_generation:row.grant_generation,scopes:row.granted_scopes}).collect();
    Ok(InboxLifecycleSnapshot {
        link_id: link,
        owner: row.macro_id,
        provider: match row.provider.as_str() {
            "GMAIL" => UserProvider::Gmail,
            "OUTLOOK" => UserProvider::Outlook,
            "IMAP" => UserProvider::Imap,
            _ => return Err(InboxLifecycleError::Unavailable),
        },
        promoted: row.promoted,
        delegates,
        sync_generation: row.sync_generation,
        grant_id: row.grant_id,
        grant_generation: row.grant_generation,
        credential_owner: row.fusionauth_user_id,
        disconnecting: row.disconnect_requested_at.is_some(),
        custodians,
    })
}

async fn enqueue(
    tx: &mut Transaction<'_, Postgres>,
    link: Uuid,
    effect: InboxLifecycleEffect,
) -> Result<(), InboxLifecycleError> {
    let payload = serde_json::to_value(effect).map_err(|_| InboxLifecycleError::Unavailable)?;
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) VALUES ($1,$2,$3)",
        macro_uuid::generate_uuid_v7(),
        link,
        payload
    )
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    Ok(())
}

impl InboxLifecycleRepository for PgMailboxSync {
    async fn snapshot(&self, link: Uuid) -> Result<InboxLifecycleSnapshot, InboxLifecycleError> {
        let mut tx = self.begin().await.map_err(failed)?;
        let current = snapshot(&mut tx, link).await?;
        tx.commit().await.map_err(failed)?;
        Ok(current)
    }
    async fn remove(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
        decision: &InboxRemoval,
        reason: DeletionReason,
    ) -> Result<(), InboxLifecycleError> {
        let mut tx = self.begin().await.map_err(failed)?;
        let current = snapshot(&mut tx, expected.link_id).await?;
        if &current != expected {
            return Err(InboxLifecycleError::Changed);
        }
        if current.disconnecting {
            return Ok(());
        }
        let link = current.link_id;
        sqlx::query!("DELETE FROM macro_user_links WHERE link_id = $1 AND primary_macro_id = $2 AND child_macro_id = $3",link,actor.macro_id.as_ref(),current.owner)
            .execute(&mut *tx).await.map_err(failed)?;
        // If detaching this delegate left any team with zero live delegates on
        // an enrolled promoted shared inbox, revoke that team's shared consent
        // immediately so reconnecting later cannot silently reactivate it.
        // Deliberately do not delete from crm_email_backfill_outbox,
        // crm_email_policy_work, or update crm_email_policy_previews here:
        // holding email_links FOR UPDATE while locking those tables would
        // invert privacy/schedule lock order and could block on an in-flight
        // SQS outbox publish. Outbox, history, and preview workers recheck
        // consent + live delegates and discard/invalidate disabled slots.
        let orphaned = sqlx::query!(
            r#"UPDATE crm_email_consent c
               SET enabled = FALSE, selected_enabled = FALSE, updated_at = now()
               WHERE c.link_id = $1
                 AND c.owner_kind = 'shared'
                 AND (c.enabled OR c.selected_enabled)
                 AND NOT EXISTS (
                     SELECT 1
                     FROM (
                         SELECT primary_macro_id
                         FROM macro_user_links
                         WHERE link_id = c.link_id AND child_macro_id = c.user_id
                         OFFSET 0
                     ) mul
                     JOIN LATERAL (
                         SELECT 1
                         FROM team_user tu
                         WHERE tu.user_id = mul.primary_macro_id
                           AND tu.team_id = c.team_id
                         OFFSET 0
                     ) tu ON TRUE
                 )
               RETURNING c.team_id, c.user_id, c.link_id, c.consent_incarnation,
                         c.policy_version, c.mode, c.active_rule_revision"#,
            link
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(failed)?;
        for row in orphaned {
            let details = serde_json::json!({
                "mode": row.mode,
                "enabled": false,
                "reason": "last_delegate_detached"
            });
            sqlx::query!(
                r#"INSERT INTO crm_email_policy_audit
                       (team_id, user_id, owner_kind, actor_user_id, event_id, link_id,
                        consent_incarnation, policy_version, action, actor_kind,
                        previous_revision, next_revision, details)
                   VALUES ($1, $2, 'shared', $3, $4, $5, $6, $7, 'withdrawn', 'system', $8, $8, $9)"#,
                row.team_id,
                row.user_id,
                actor.macro_id.as_ref(),
                macro_uuid::generate_uuid_v7(),
                row.link_id,
                row.consent_incarnation,
                row.policy_version,
                row.active_rule_revision,
                details
            )
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        }
        // Emit the leaving viewer's refresh outside the link-scoped projection
        // queue, which deliberately stops processing after mailbox removal.
        enqueue(
            &mut tx,
            link,
            InboxLifecycleEffect::AccessRemoved {
                viewer: actor.macro_id.to_string(),
            },
        )
        .await?;
        let mut revoke = current
            .custodians
            .iter()
            .filter(|candidate| {
                matches!(decision, InboxRemoval::Disconnect)
                    || candidate.actor_id == actor.macro_id.as_ref()
            })
            .cloned()
            .collect::<Vec<_>>();
        if (matches!(decision, InboxRemoval::Disconnect)
            || matches!(
                decision,
                InboxRemoval::Detach {
                    replace_custodian: true,
                    ..
                }
            ))
            && let Some(grant_id) = current.grant_id
        {
            revoke.push(MailboxCustodian {
                actor_id: actor.macro_id.to_string(),
                credential_owner: current.credential_owner.clone(),
                grant_id,
                grant_generation: current.grant_generation,
                scopes: vec![],
            });
        }
        match decision {
            InboxRemoval::Disconnect => {
                sqlx::query!("UPDATE email_links SET is_sync_active = false,disconnect_requested_at = now(),sync_generation = sync_generation + 1,updated_at = now() WHERE id = $1",link)
                    .execute(&mut *tx).await.map_err(failed)?;
                drop_superseded_work(&mut tx, link, current.sync_generation + 1).await?;
                if current.provider == UserProvider::Outlook && current.grant_id.is_some() {
                    let watches = sqlx::query!(
                        "SELECT id,provider_id FROM email_provider_subscriptions WHERE link_id=$1",
                        link
                    )
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(failed)?;
                    if !watches.is_empty() {
                        enqueue(
                            &mut tx,
                            link,
                            InboxLifecycleEffect::CleanupMicrosoftWatches {
                                grant_generation: current.grant_generation,
                                sync_generation: current.sync_generation + 1,
                                attempt_ids: watches.iter().map(|w| w.id).collect(),
                                provider_ids: watches
                                    .into_iter()
                                    .filter_map(|w| w.provider_id)
                                    .collect(),
                            },
                        )
                        .await?;
                    }
                }
                if current.provider == UserProvider::Imap {
                    enqueue(
                        &mut tx,
                        link,
                        InboxLifecycleEffect::DisconnectImap {
                            sync_generation: current.sync_generation,
                            grant_generation: current.grant_generation,
                        },
                    )
                    .await?;
                }
                // Frozen Gmail work cannot publish stale changes after disconnect.
                sqlx::query!("DELETE FROM email_mailbox_lifecycle_outbox WHERE link_id=$1 AND payload->>'kind' IN ('gmail_history','gmail_history_batch','gmail_backfill')",link)
                    .execute(&mut *tx).await.map_err(failed)?;
                sqlx::query!(
                    "DELETE FROM email_mailbox_custodians WHERE link_id = $1",
                    link
                )
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
                enqueue(
                    &mut tx,
                    link,
                    InboxLifecycleEffect::DeleteMailbox { reason },
                )
                .await?;
                for viewer in &current.delegates {
                    if viewer != actor.macro_id.as_ref() {
                        enqueue(
                            &mut tx,
                            link,
                            InboxLifecycleEffect::AccessRemoved {
                                viewer: viewer.clone(),
                            },
                        )
                        .await?;
                    }
                }
            }
            InboxRemoval::Detach {
                replace_custodian,
                replacement,
            } => {
                sqlx::query!(
                    "DELETE FROM email_mailbox_custodians WHERE link_id = $1 AND actor_id = $2",
                    link,
                    actor.macro_id.as_ref()
                )
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
                if *replace_custodian {
                    let generation = replacement
                        .as_ref()
                        .map_or(current.grant_generation + 1, |candidate| {
                            candidate.grant_generation
                        });
                    let owner = replacement
                        .as_ref()
                        .map_or(current.credential_owner.as_str(), |candidate| {
                            candidate.credential_owner.as_str()
                        });
                    let grant = replacement.as_ref().map(|candidate| candidate.grant_id);
                    let scopes = replacement
                        .as_ref()
                        .map_or(&[][..], |candidate| candidate.scopes.as_slice());
                    let row=sqlx::query!(r#"UPDATE email_links SET grant_id = $2,grant_generation = $3,fusionauth_user_id = $4,
                        sync_generation = sync_generation + 1,needs_reauth = $5,last_sync_error_at = CASE WHEN $5 THEN now() ELSE NULL END,updated_at = now()
                        WHERE id = $1 RETURNING sync_generation"#,link,grant,generation,owner,replacement.is_none()).fetch_one(&mut *tx).await.map_err(failed)?;
                    sqlx::query!(r#"INSERT INTO email_link_microsoft_scopes(link_id,grant_generation,granted_scopes) VALUES ($1,$2,$3)
                        ON CONFLICT(link_id) DO UPDATE SET grant_generation = EXCLUDED.grant_generation,granted_scopes = EXCLUDED.granted_scopes,updated_at = now()"#,link,generation,scopes).execute(&mut *tx).await.map_err(failed)?;
                    rebind_work(&mut tx, link, current.sync_generation, row.sync_generation)
                        .await?;
                    let event = if replacement.is_none() {
                        ProjectionEvent::ReauthorizationRequired
                    } else {
                        ProjectionEvent::LinkChanged
                    };
                    let payload = serde_json::to_value(event)
                        .map_err(|_| InboxLifecycleError::Unavailable)?;
                    sqlx::query!("INSERT INTO email_projection_outbox(id,link_id,generation,payload) VALUES ($1,$2,$3,$4)",macro_uuid::generate_uuid_v7(),link,row.sync_generation,payload)
                        .execute(&mut *tx).await.map_err(failed)?;
                }
            }
        }
        revoke.sort_by_key(|grant| (grant.grant_id, grant.grant_generation));
        revoke.dedup_by_key(|grant| (grant.grant_id, grant.grant_generation));
        for grant in revoke {
            enqueue(
                &mut tx,
                link,
                InboxLifecycleEffect::RevokeMicrosoftGrant {
                    grant_id: grant.grant_id,
                    generation: grant.grant_generation,
                    owner: grant.credential_owner,
                },
            )
            .await?;
        }
        tx.commit().await.map_err(failed)
    }

    async fn resync(
        &self,
        _actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
    ) -> Result<InboxResync, InboxLifecycleError> {
        let mut tx = self.begin().await.map_err(failed)?;
        let current = snapshot(&mut tx, expected.link_id).await?;
        if &current != expected {
            return Err(InboxLifecycleError::Changed);
        }
        let link = current.link_id;
        let provider_retry_at = sqlx::query_scalar!(
            r#"
            SELECT
                max(s.provider_retry_at)
            FROM
                email_sync_streams s
            LEFT JOIN LATERAL (
                SELECT
                    f.role
                FROM
                    email_mailbox_folders f
                WHERE
                    f.link_id = s.link_id
                    AND f.provider_id = s.scope_id
                    AND f.deleted_at IS NULL
                LIMIT 1
            ) f ON true
            WHERE
                s.link_id = $1
                AND s.generation = $2
                AND s.provider = 'IMAP'
                AND s.provider_retry_at > now()
                AND (s.kind = 'folder_catalog' OR f.role = 'inbox')
            "#,
            link,
            current.sync_generation,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        let result = match current.provider {
            UserProvider::Gmail => {
                let existing=sqlx::query_scalar!("SELECT id FROM email_backfill_jobs WHERE link_id = $1 AND status IN ('Init','InProgress') LIMIT 1",link).fetch_optional(&mut *tx).await.map_err(failed)?;
                if let Some(id) = existing {
                    InboxResync {
                        run_id: id,
                        already_in_progress: true,
                        provider_retry_at,
                    }
                } else {
                    let id = macro_uuid::generate_uuid_v7();
                    let inserted=sqlx::query_scalar!(r#"INSERT INTO email_backfill_jobs(id,link_id,fusionauth_user_id,status,is_recovery) VALUES ($1,$2,$3,'Init',false)
                        ON CONFLICT(link_id) WHERE status IN ('Init','InProgress') DO NOTHING RETURNING id"#,id,link,current.credential_owner).fetch_optional(&mut *tx).await.map_err(failed)?;
                    if inserted.is_some() {
                        enqueue(
                            &mut tx,
                            link,
                            InboxLifecycleEffect::GmailBackfill { job_id: id },
                        )
                        .await?;
                        InboxResync {
                            run_id: id,
                            already_in_progress: false,
                            provider_retry_at,
                        }
                    } else {
                        let id=sqlx::query_scalar!("SELECT id FROM email_backfill_jobs WHERE link_id = $1 AND status IN ('Init','InProgress') LIMIT 1",link).fetch_one(&mut *tx).await.map_err(failed)?;
                        InboxResync {
                            run_id: id,
                            already_in_progress: true,
                            provider_retry_at,
                        }
                    }
                }
            }
            UserProvider::Outlook | UserProvider::Imap => {
                let stream=sqlx::query!("SELECT id,initial_complete FROM email_sync_streams WHERE link_id = $1 AND generation = $2 AND kind = 'folder_catalog' LIMIT 1",link,current.sync_generation).fetch_optional(&mut *tx).await.map_err(failed)?;
                let in_progress=sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id = $1 AND generation = $2 AND kind IN ('folder_catalog','mail_folder') AND NOT initial_complete)
                    OR EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id = $1 AND generation = $2 AND is_import AND available_at <> 'infinity') AS "running!""#,link,current.sync_generation).fetch_one(&mut *tx).await.map_err(failed)?;
                let run_id = stream
                    .as_ref()
                    .map_or_else(macro_uuid::generate_uuid_v7, |stream| stream.id);
                if !in_progress || stream.is_none() {
                    sqlx::query!(
                        r#"
                        INSERT INTO email_sync_streams (
                            id, link_id, generation, kind, scope_id, provider_retry_at, next_run_at
                        )
                        VALUES ($1, $2, $3, 'folder_catalog', 'mail', $4, GREATEST(now(), $4))
                        ON CONFLICT DO NOTHING
                        "#,
                        run_id,
                        link,
                        current.sync_generation,
                        provider_retry_at,
                    )
                    .execute(&mut *tx)
                    .await
                    .map_err(failed)?;
                    sqlx::query!(
                        r#"
                        UPDATE
                            email_sync_streams
                        SET
                            position = NULL,
                            initial_complete = false,
                            attachments_rechecked = false,
                            scan_id = gen_random_uuid(),
                            next_run_at = GREATEST(now(), provider_retry_at),
                            fence = fence + 1,
                            lease_id = NULL,
                            lease_until = NULL,
                            import_started_at = now(),
                            import_completed_at = NULL
                        WHERE
                            link_id = $1 AND generation = $2 AND kind IN ('folder_catalog','mail_folder','contacts_catalog','contacts_profile','contacts')
                        "#,
                        link,
                        current.sync_generation,
                    ).execute(&mut *tx).await.map_err(failed)?;
                    // Each folder's new import round opens a live pass of its own.
                    sqlx::query!("DELETE FROM email_sync_streams WHERE link_id = $1 AND generation = $2 AND kind = 'mail_folder_live'",link,current.sync_generation)
                        .execute(&mut *tx).await.map_err(failed)?;
                    sqlx::query!(r#"INSERT INTO email_message_reconciliation(link_id,generation,provider_id,is_import)
                        SELECT link_id,$2,provider_id,true FROM email_messages WHERE link_id = $1 AND provider_id IS NOT NULL
                        ON CONFLICT(link_id,generation,provider_id) DO UPDATE SET revision = email_message_reconciliation.revision + 1,available_at = now()"#,link,current.sync_generation).execute(&mut *tx).await.map_err(failed)?;
                }
                InboxResync {
                    run_id,
                    already_in_progress: in_progress && stream.is_some(),
                    provider_retry_at,
                }
            }
        };
        tx.commit().await.map_err(failed)?;
        if current.provider.uses_mailbox_framework() && !result.already_in_progress {
            email_core::mailbox::progress::log_import_started(link, current.sync_generation);
        }
        Ok(result)
    }

    async fn bindings_for_deleted_user(
        &self,
        owner: &str,
    ) -> Result<Vec<DeletedUserBinding>, InboxLifecycleError> {
        // `email_links.fusionauth_user_id` names whoever holds the credentials
        // in use, which another participant's connection can make someone other
        // than the inbox's owner. Holding them is the custodian relationship;
        // the owner relationship needs the inbox's account to be the deleted
        // user's own, or already gone with them.
        // Both branches read only providers this binary decodes: one binding
        // of a newer provider would fail its snapshot and stop the cleanup of
        // the user's other inboxes.
        let rows=sqlx::query!(r#"SELECT c.link_id AS "link_id!",c.actor_id AS "actor_id!",true AS "is_custodian!" FROM email_mailbox_custodians c
                JOIN email_links custodied ON custodied.id = c.link_id AND custodied.provider IN ('GMAIL','OUTLOOK','IMAP')
                WHERE c.fusionauth_user_id = $1
            UNION SELECT l.id AS link_id,l.macro_id AS actor_id,false AS is_custodian FROM email_links l WHERE l.fusionauth_user_id = $1 AND l.provider IN ('GMAIL','OUTLOOK','IMAP')
                AND NOT EXISTS(SELECT 1 FROM promoted_shared_mailboxes p WHERE p.macro_id = l.macro_id)
                AND NOT EXISTS(SELECT 1 FROM "User" u WHERE u.id = l.macro_id AND u.macro_user_id::text <> lower($1))"#,owner).fetch_all(&self.db).await.map_err(failed)?;
        rows.into_iter()
            .map(|row| {
                Ok(DeletedUserBinding {
                    actor: InboxActor {
                        macro_id: macro_user_id::user_id::MacroUserIdStr::try_from(row.actor_id)
                            .map_err(|_| InboxLifecycleError::Unavailable)?,
                        credential_owner: owner.into(),
                    },
                    link_id: row.link_id,
                    kind: if row.is_custodian {
                        DeletedUserBindingKind::Custodian
                    } else {
                        DeletedUserBindingKind::Owner
                    },
                })
            })
            .collect()
    }
    async fn ready_for_delete(&self, link: Uuid) -> Result<bool, InboxLifecycleError> {
        let mut tx = self.begin_claim_tx().await.map_err(failed)?;
        let ready = sqlx::query_file_scalar!(
            "src/mailbox_pg/lifecycle/ready_for_delete.sql",
            link,
            &UNDERSTOOD_EFFECT_KINDS as &[&str],
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        Ok(ready)
    }
    async fn claim_effect(
        &self,
        lease_id: Uuid,
    ) -> Result<Option<InboxLifecycleLease>, MailboxError> {
        let mut tx = self.begin_claim().await?;
        let row = sqlx::query_file!(
            "src/mailbox_pg/lifecycle/claim_effect.sql",
            lease_id,
            &UNDERSTOOD_EFFECT_KINDS as &[&str],
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(InboxLifecycleLease {
            id: row.id,
            lease_id,
            link_id: row.link_id,
            effect: serde_json::from_value(row.payload).map_err(|_| MailboxError::Persistence)?,
            attempts: row.attempts,
            queued_for: Duration::try_from_secs_f64(row.queued_for_secs).unwrap_or_default(),
        }))
    }
    async fn finish_effect(
        &self,
        lease: &InboxLifecycleLease,
        outcome: EffectOutcome,
    ) -> Result<(), MailboxError> {
        match outcome {
            EffectOutcome::Done => {
                let deleted = sqlx::query!("DELETE FROM email_mailbox_lifecycle_outbox WHERE id = $1 AND lease_id = $2 AND lease_until > now()",lease.id,lease.lease_id).execute(&self.db).await.map_err(db_error)?;
                if deleted.rows_affected() == 0 {
                    return Err(MailboxError::Stale);
                }
            }
            EffectOutcome::Retry => {
                sqlx::query!("UPDATE email_mailbox_lifecycle_outbox SET lease_id = NULL,lease_until = NULL,available_at = now() + make_interval(secs => LEAST(600,attempts * 30)) WHERE id = $1 AND lease_id = $2",lease.id,lease.lease_id).execute(&self.db).await.map_err(db_error)?;
            }
            // A link that is already gone has nothing left to resend for.
            EffectOutcome::Resend { after } => {
                sqlx::query!(r#"WITH gone AS (DELETE FROM email_mailbox_lifecycle_outbox o WHERE o.id = $1 AND o.lease_id = $2
                        AND NOT EXISTS(SELECT 1 FROM email_links l WHERE l.id = o.link_id) RETURNING o.id)
                    UPDATE email_mailbox_lifecycle_outbox o SET lease_id = NULL,lease_until = NULL,available_at = now() + make_interval(secs => $3)
                    WHERE o.id = $1 AND o.lease_id = $2 AND NOT EXISTS(SELECT 1 FROM gone)"#,lease.id,lease.lease_id,after.as_secs_f64())
                    .execute(&self.db).await.map_err(db_error)?;
            }
        }
        Ok(())
    }
    async fn resume_stalled_removals(
        &self,
        stalled_for: Duration,
        limit: u32,
        after: Option<RemovalCursor>,
    ) -> Result<RemovalSweep, MailboxError> {
        let mut tx = self.begin_claim().await?;
        let sweeping = sqlx::query_scalar!(r#"SELECT pg_try_advisory_xact_lock(hashtextextended('email_mailbox_lifecycle_resume_stalled_removals',0)) AS "locked!""#)
            .fetch_one(&mut *tx).await.map_err(db_error)?;
        if !sweeping {
            return Ok(RemovalSweep {
                next: after,
                ..RemovalSweep::default()
            });
        }
        // Bound the scan before checking queued work: retained deletes can
        // otherwise make an empty sweep read every disconnected inbox.
        let page = sqlx::query!(
            r#"
            SELECT id, disconnect_requested_at AS "requested_at!"
            FROM email_links
            WHERE disconnect_requested_at IS NOT NULL AND NOT is_sync_active
                AND disconnect_requested_at < now() - make_interval(secs => $1)
                AND (disconnect_requested_at, id) > (
                    COALESCE($2::timestamptz, '-infinity'),
                    COALESCE($3::uuid, '00000000-0000-0000-0000-000000000000'))
            ORDER BY disconnect_requested_at, id
            LIMIT $4
            "#,
            stalled_for.as_secs_f64(),
            after.map(|cursor| cursor.requested_at),
            after.map(|cursor| cursor.link_id),
            REMOVAL_SCAN_LIMIT,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let page_ids: Vec<_> = page.iter().map(|row| row.id).collect();
        // Recheck the page under key-share locks. A final purge waits for
        // these inserts and then removes them after deleting its link row.
        // Materialize the requested IDs and eligibility before ordering, or
        // a custom plan can walk every removal through the cursor index.
        // The final lock lookup rechecks the snapshot without reopening that scan.
        let stalled = sqlx::query!(
            r#"
            WITH page_rows AS MATERIALIZED (
             SELECT id, macro_id, disconnect_requested_at, is_sync_active
             FROM email_links WHERE id=ANY($1)
            ), eligible AS MATERIALIZED (
             SELECT p.id, p.macro_id, p.disconnect_requested_at, p.is_sync_active FROM page_rows p
             WHERE p.disconnect_requested_at IS NOT NULL AND NOT p.is_sync_active
             AND p.disconnect_requested_at < now()-make_interval(secs=>$2)
             AND NOT EXISTS(
              SELECT 1 FROM email_mailbox_lifecycle_outbox o WHERE o.link_id=p.id
              AND (o.payload->>'kind' IN ('cleanup_microsoft_watches','revoke_microsoft_grant','disconnect_imap','delete_mailbox')
                OR o.payload->>'kind' IS NULL OR NOT o.payload->>'kind'=ANY($3::text[]))
             )
            )
            SELECT l.id,l.disconnect_requested_at AS "requested_at!",
             NOT EXISTS(SELECT 1 FROM "User" u WHERE u.id=l.macro_id) AS "owner_gone!"
            FROM eligible e JOIN email_links l ON l.id=e.id
            WHERE (l.is_sync_active,l.disconnect_requested_at,l.macro_id)
             IS NOT DISTINCT FROM (e.is_sync_active,e.disconnect_requested_at,e.macro_id)
            ORDER BY e.disconnect_requested_at,e.id LIMIT $4
            FOR KEY SHARE OF l SKIP LOCKED
            "#,
            &page_ids,
            stalled_for.as_secs_f64(),
            &UNDERSTOOD_EFFECT_KINDS as &[&str],
            i64::from(limit),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let mut ids = Vec::with_capacity(stalled.len());
        let mut links = Vec::with_capacity(stalled.len());
        let mut payloads = Vec::with_capacity(stalled.len());
        for row in &stalled {
            // The original reason was not retained; infer only the cause
            // reported by the disconnect event and link history.
            let reason = if row.owner_gone {
                DeletionReason::UserDeleted
            } else {
                DeletionReason::ManuallyDisabled
            };
            ids.push(macro_uuid::generate_uuid_v7());
            links.push(row.id);
            payloads.push(
                serde_json::to_value(InboxLifecycleEffect::DeleteMailbox { reason })
                    .map_err(|_| MailboxError::Persistence)?,
            );
        }
        if !ids.is_empty() {
            sqlx::query!(
                r#"
                INSERT INTO email_mailbox_lifecycle_outbox(id, link_id, payload)
                SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::jsonb[])
                ON CONFLICT (id) DO NOTHING
                "#,
                &ids,
                &links,
                &payloads,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        // A full recovery batch continues after its last queued inbox, so
        // eligible inboxes later in this page are not skipped. Otherwise move
        // past the whole inspected page, including blocked inboxes, and wrap
        // when its end is reached. Publish the cursor only after commit.
        let next = if stalled.len() == usize::try_from(limit).unwrap_or(usize::MAX) {
            stalled.last().map(|row| RemovalCursor {
                requested_at: row.requested_at,
                link_id: row.id,
            })
        } else if page.len() == usize::try_from(REMOVAL_SCAN_LIMIT).unwrap_or(usize::MAX) {
            page.last().map(|row| RemovalCursor {
                requested_at: row.requested_at,
                link_id: row.id,
            })
        } else {
            None
        };
        tx.commit().await.map_err(db_error)?;
        Ok(RemovalSweep {
            resumed: links,
            next,
        })
    }
}

/// Rebind durable work without throwing away checkpoints or replaying an
/// uncertain draft submission. Expired workers fail both their lease and epoch.
async fn rebind_work(
    tx: &mut Transaction<'_, Postgres>,
    link: Uuid,
    old: i64,
    new: i64,
) -> Result<(), InboxLifecycleError> {
    sqlx::query!("UPDATE email_mailbox_watch_work SET next_run_at=now(),revision=revision+1,failures=0 WHERE link_id=$1",link)
        .execute(&mut **tx).await.map_err(failed)?;
    // The import run continues in the new generation, so it keeps its stamps.
    sqlx::query!(r#"INSERT INTO email_sync_streams(id,link_id,generation,kind,scope_id,position,initial_complete,scan_id,import_started_at,import_completed_at,reader_revision,round_started_at)
        SELECT gen_random_uuid(),link_id,$3,kind,scope_id,position,initial_complete,scan_id,import_started_at,import_completed_at,reader_revision,round_started_at FROM email_sync_streams WHERE link_id = $1 AND generation = $2
        ON CONFLICT DO NOTHING"#,link,old,new).execute(&mut **tx).await.map_err(failed)?;
    sqlx::query!(r#"INSERT INTO email_message_reconciliation(link_id,generation,provider_id,is_import)
        SELECT link_id,$3,provider_id,is_import FROM email_message_reconciliation WHERE link_id = $1 AND generation = $2 ON CONFLICT DO NOTHING"#,link,old,new).execute(&mut **tx).await.map_err(failed)?;
    drop_superseded_work(tx, link, new).await?;
    sqlx::query!(r#"UPDATE email_mailbox_drafts SET generation = $3,lease_id = NULL,lease_until = NULL,
        state = CASE WHEN state = 'running' THEN 'pending' ELSE state END,available_at = now(),updated_at = now() WHERE link_id = $1 AND generation = $2"#,link,old,new).execute(&mut **tx).await.map_err(failed)?;
    sqlx::query!(
        r#"UPDATE email_mailbox_commands SET generation = $3,lease_id = NULL,lease_until = NULL,
        status = 'pending',available_at = now(),updated_at = now()
        WHERE link_id = $1 AND generation = $2 AND status IN ('pending','running','confirming')"#,
        link,
        old,
        new
    )
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    Ok(())
}

/// Claims only take work of the link's current `sync_generation`, which never
/// goes back, so older work is dead. Left in place it stays due forever, at the
/// front of the claim indexes, and every claim reads past all of it.
async fn drop_superseded_work(
    tx: &mut Transaction<'_, Postgres>,
    link: Uuid,
    current: i64,
) -> Result<(), InboxLifecycleError> {
    sqlx::query!(
        "DELETE FROM email_sync_streams WHERE link_id = $1 AND generation < $2",
        link,
        current
    )
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    sqlx::query!(
        "DELETE FROM email_message_reconciliation WHERE link_id = $1 AND generation < $2",
        link,
        current
    )
    .execute(&mut **tx)
    .await
    .map_err(failed)?;
    Ok(())
}
