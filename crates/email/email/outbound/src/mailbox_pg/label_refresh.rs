//! Durable, revision-checked pages for provider label publication and reindexing.
use super::*;
use email_core::mailbox::label_rename::{LabelRefreshLease, LabelRenameInbox};
use email_types::service::label::Label;
use macro_user_id::user_id::MacroUserIdStr;

impl PgMailboxSync {
    pub async fn begin_label_refresh(
        &self,
        actor: &MacroUserIdStr<'_>,
        inbox: &LabelRenameInbox,
        label: &Label,
    ) -> Result<LabelRefreshLease, MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let key = inbox.mailbox.key;
        if settings::authorized(&mut tx, actor, key.link_id).await?.key != key {
            return Err(MailboxError::Stale);
        }
        let label_id = label.id.ok_or(MailboxError::Persistence)?;
        let lease_id = macro_uuid::generate_uuid_v7();
        let traceparent = email_core::trace_context::current();
        let revision = sqlx::query_scalar!(r#"
            INSERT INTO email_label_refresh_work
                (label_id,link_id,provider_label_id,owner_id,traceparent,sync_generation,grant_generation,lease_id,lease_until,next_run_at)
            SELECT id,link_id,provider_label_id,$4,$8,$5,$6,$7,now()+interval '3 minutes',now()+interval '3 minutes'
            FROM email_labels WHERE id=$1 AND link_id=$2 AND provider_label_id=$3 AND type='User'
            AND EXISTS(SELECT 1 FROM email_links WHERE id=$2 AND macro_id=$4)
            ON CONFLICT(label_id) DO UPDATE SET
                owner_id=EXCLUDED.owner_id,traceparent=EXCLUDED.traceparent,sync_generation=EXCLUDED.sync_generation,grant_generation=EXCLUDED.grant_generation,
                revision=email_label_refresh_work.revision+1,attempts=0,refresh_catalog=true,
                after_message_id='00000000-0000-0000-0000-000000000000',
                lease_id=EXCLUDED.lease_id,lease_until=EXCLUDED.lease_until,next_run_at=EXCLUDED.next_run_at
            RETURNING revision
        "#, label_id,key.link_id,label.provider_label_id,inbox.owner.as_ref(),key.sync_generation,key.grant_generation,lease_id,traceparent)
            .fetch_optional(&mut *tx).await.map_err(db_error)?.ok_or(MailboxError::Stale)?;
        tx.commit().await.map_err(db_error)?;
        Ok(LabelRefreshLease {
            label_id,
            provider_id: label.provider_label_id.clone(),
            mailbox: inbox.mailbox,
            owner: inbox.owner.clone(),
            traceparent,
            revision,
            lease_id,
            refresh_catalog: true,
            after: Uuid::nil(),
        })
    }

    pub async fn claim_label_refresh(&self) -> Result<Option<LabelRefreshLease>, MailboxError> {
        let mut tx = self.begin_claim().await?;
        let lease_id = macro_uuid::generate_uuid_v7();
        let row = sqlx::query!(r#"
            WITH candidate AS (
                SELECT label_id FROM email_label_refresh_work WHERE next_run_at<=now()
                ORDER BY next_run_at,label_id LIMIT 1 FOR UPDATE SKIP LOCKED
            )
            UPDATE email_label_refresh_work w SET lease_id=$1,lease_until=now()+interval '3 minutes',next_run_at=now()+interval '3 minutes'
            FROM candidate c WHERE w.label_id=c.label_id
            RETURNING w.label_id,w.link_id,w.provider_label_id,w.owner_id,w.traceparent,w.sync_generation,w.grant_generation,
                w.revision,w.refresh_catalog,w.after_message_id
        "#,lease_id).fetch_optional(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        row.map(|r| {
            Ok(LabelRefreshLease {
                label_id: r.label_id,
                provider_id: r.provider_label_id,
                traceparent: r.traceparent,
                owner: MacroUserIdStr::try_from(r.owner_id)
                    .map_err(|_| MailboxError::Persistence)?,
                mailbox: email_core::mailbox::settings::SettingsMailbox {
                    key: MailboxKey {
                        link_id: r.link_id,
                        sync_generation: r.sync_generation,
                        grant_generation: r.grant_generation,
                    },
                    provider: email_types::service::link::UserProvider::Gmail,
                },
                revision: r.revision,
                lease_id,
                refresh_catalog: r.refresh_catalog,
                after: r.after_message_id,
            })
        })
        .transpose()
    }

    /// A refused publication rolls back before it returns, so the inbox row it
    /// locked is free for the next claim.
    pub async fn publish_label_refresh(
        &self,
        lease: &LabelRefreshLease,
        name: &str,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        match publish_label_refresh_in(&mut tx, lease, name).await {
            Ok(()) => tx.commit().await.map_err(db_error),
            Err(error) => {
                tx.rollback()
                    .await
                    .inspect_err(|rollback| {
                        tracing::warn!(error = ?rollback, "label refresh publication rollback failed");
                    })
                    .ok();
                Err(error)
            }
        }
    }

    /// Retries after 30 seconds, doubling with each failure in a row up to an
    /// hour, so a label the provider keeps refusing costs a call an hour.
    pub async fn defer_label_refresh(&self, lease: &LabelRefreshLease) -> Result<(), MailboxError> {
        sqlx::query!(r#"UPDATE email_label_refresh_work SET lease_id=NULL,lease_until=NULL,attempts=attempts+1,
            next_run_at=now()+least(interval '30 seconds'*power(2,least(attempts,7)),interval '1 hour')
            WHERE label_id=$1 AND revision=$2 AND lease_id=$3"#,lease.label_id,lease.revision,lease.lease_id)
            .execute(&self.db).await.map_err(db_error)?;
        Ok(())
    }

    pub async fn advance_label_refresh(
        &self,
        lease: &LabelRefreshLease,
        after: Option<Uuid>,
    ) -> Result<(), MailboxError> {
        if let Some(after) = after {
            sqlx::query!(r#"UPDATE email_label_refresh_work SET after_message_id=$4,attempts=0,lease_id=NULL,lease_until=NULL,next_run_at=now()
                WHERE label_id=$1 AND revision=$2 AND lease_id=$3"#,lease.label_id,lease.revision,lease.lease_id,after)
                .execute(&self.db).await.map_err(db_error)?;
        } else {
            sqlx::query!("DELETE FROM email_label_refresh_work WHERE label_id=$1 AND revision=$2 AND lease_id=$3",
                lease.label_id,lease.revision,lease.lease_id).execute(&self.db).await.map_err(db_error)?;
        }
        Ok(())
    }
}

async fn publish_label_refresh_in(
    tx: &mut sqlx::PgConnection,
    lease: &LabelRefreshLease,
    name: &str,
) -> Result<(), MailboxError> {
    if settings::authorized(tx, &lease.owner, lease.mailbox.key.link_id)
        .await?
        .key
        != lease.mailbox.key
    {
        return Err(MailboxError::Stale);
    }
    settings::write_label_name(
        tx,
        lease.mailbox.key.link_id,
        lease.label_id,
        &lease.provider_id,
        name,
    )
    .await?;
    let valid = sqlx::query_scalar!(
        r#"SELECT label_id FROM email_label_refresh_work w
        WHERE label_id=$1 AND revision=$2 AND lease_id=$3 AND lease_until>now()
        AND EXISTS(SELECT 1 FROM email_links l WHERE l.id=w.link_id AND l.macro_id=w.owner_id)
        FOR UPDATE"#,
        lease.label_id,
        lease.revision,
        lease.lease_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_error)?;
    if valid.is_none() {
        return Err(MailboxError::Stale);
    }
    settings::changed(tx, lease.mailbox.key).await?;
    settings::label_catalog_changed(tx, lease.mailbox.key).await?;
    sqlx::query!(r#"UPDATE email_label_refresh_work SET refresh_catalog=false,attempts=0,
        after_message_id='00000000-0000-0000-0000-000000000000',lease_id=NULL,lease_until=NULL,next_run_at=now()
        WHERE label_id=$1"#,lease.label_id).execute(&mut *tx).await.map_err(db_error)?;
    Ok(())
}
