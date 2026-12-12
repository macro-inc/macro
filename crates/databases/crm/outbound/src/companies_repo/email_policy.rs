//! Owner-bound policy transactions, history work and count-preview storage.

mod authoring;
mod correspondents;
mod envelopes;
mod history;
#[cfg(feature = "merge")]
pub(crate) mod merge_rules;
mod mutations;
mod population;
mod preview;
mod source_changes;
mod sources;
mod targets;

use super::CompaniesRepositoryImpl;
use crm_core::{email_policy::*, email_privacy::EmailConsentOwnerKind, model::CrmError};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// A locked consent and its metadata, committed as one unit by the use case.
pub struct PgEmailPolicyTransaction {
    tx: Transaction<'static, Postgres>,
    team: Uuid,
    user: String,
    owner_kind: EmailConsentOwnerKind,
    actor_user_id: Option<String>,
    allow_multi_inbox: bool,
    state: EmailPolicyState,
    initialized_legacy: bool,
    original_policy_version: i64,
    authority_fingerprint: Option<String>,
}

/// A source event stays locked while a bounded page is handled.
pub struct PgEmailPolicySourceTransaction {
    tx: Transaction<'static, Postgres>,
    event: EmailPolicySourceEvent,
}

impl EmailPolicyRepository for CompaniesRepositoryImpl {
    type Transaction = PgEmailPolicyTransaction;
    type SourceTransaction = PgEmailPolicySourceTransaction;

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn open_email_policy(
        &self,
        team: Uuid,
        user: &str,
        open: OpenEmailPolicy,
    ) -> Result<Option<Self::Transaction>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::lock_email_privacy(&mut tx, team, true).await?;

        // Read the link without locking consent first: mailbox lifecycle writers
        // hold the mailbox before consent. Recheck consent after taking that lock.
        let existing = match open {
            OpenEmailPolicy::Existing {
                link_id,
                consent_incarnation,
            } => sqlx::query!(
                r#"SELECT link_id, owner_kind FROM crm_email_consent
                   WHERE team_id = $1 AND link_id = $2 AND user_id = $3 AND consent_incarnation = $4"#,
                team,
                link_id,
                user,
                consent_incarnation
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .map(|r| (r.link_id, r.owner_kind)),
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link),
            } => sqlx::query!(
                r#"SELECT link_id, owner_kind FROM crm_email_consent
                   WHERE team_id = $1 AND link_id = $2 AND user_id = $3"#,
                team,
                link,
                user
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .map(|r| (r.link_id, r.owner_kind)),
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            } => sqlx::query!(
                r#"SELECT c.link_id, c.owner_kind
                   FROM crm_email_consent c
                   JOIN email_links l ON l.id = c.link_id AND l.is_primary
                   WHERE c.team_id = $1 AND c.member_user_id = $2 AND c.user_id = $2
                   ORDER BY (c.enabled OR c.selected_enabled) DESC, c.updated_at DESC, c.link_id DESC
                   LIMIT 1"#,
                team,
                user
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .map(|r| (r.link_id, r.owner_kind)),
        };
        let (link, owner_kind_str) = match (existing.as_ref(), open) {
            (Some((link, kind)), _) => (*link, kind.as_str()),
            (
                None,
                OpenEmailPolicy::Initialize {
                    primary_link_id: Some(link),
                },
            ) => (link, "member"),
            _ => return Ok(None),
        };
        let owner_kind = EmailConsentOwnerKind::from_db_str(owner_kind_str)?;
        let absent = existing.is_none();
        let locked = match owner_kind {
            EmailConsentOwnerKind::Member => {
                let member_locked = sqlx::query_scalar!(
                    "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id = $2 FOR KEY SHARE",
                    team,
                    user
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if member_locked.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar!(
                    r#"SELECT l.id FROM email_links l
                       WHERE l.id = $2 AND l.macro_id = $1
                         AND (NOT $3 OR (l.deleting_at IS NULL
                              AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth))
                       FOR SHARE"#,
                    user,
                    link,
                    absent
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
            }
            EmailConsentOwnerKind::Shared => {
                let mut locked_link = None;
                for _attempt in 0..4 {
                    sqlx::query!("SAVEPOINT crm_policy_delegate")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    let Some(delegate_user_id) = sqlx::query_scalar!(
                        r#"SELECT tu.user_id
                           FROM promoted_shared_mailboxes p
                           JOIN macro_user_links mul
                             ON mul.link_id = $3 AND mul.child_macro_id = p.macro_id
                           JOIN team_user tu
                             ON tu.team_id = $1 AND tu.user_id = mul.primary_macro_id
                           WHERE p.macro_id = $2
                           ORDER BY tu.user_id
                           LIMIT 1
                           FOR KEY SHARE OF tu, p"#,
                        team,
                        user,
                        link
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?
                    else {
                        sqlx::query!("RELEASE SAVEPOINT crm_policy_delegate")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        break;
                    };
                    let Some(found_link) = sqlx::query_scalar!(
                        r#"SELECT l.id FROM email_links l
                           WHERE l.id = $2 AND l.macro_id = $1
                             AND (NOT $3 OR (l.deleting_at IS NULL
                                  AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth))
                           FOR SHARE"#,
                        user,
                        link,
                        absent
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?
                    else {
                        sqlx::query!("RELEASE SAVEPOINT crm_policy_delegate")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        break;
                    };
                    let delegate_attached = sqlx::query_scalar!(
                        r#"SELECT EXISTS (
                               SELECT 1 FROM macro_user_links mul
                               WHERE mul.link_id = $1 AND mul.child_macro_id = $2
                                 AND mul.primary_macro_id = $3
                           ) AS "attached!""#,
                        link,
                        user,
                        delegate_user_id
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    if delegate_attached {
                        sqlx::query!("RELEASE SAVEPOINT crm_policy_delegate")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        locked_link = Some(found_link);
                        break;
                    }
                    sqlx::query!("ROLLBACK TO SAVEPOINT crm_policy_delegate")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    sqlx::query!("RELEASE SAVEPOINT crm_policy_delegate")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                }
                locked_link
            }
        };
        if locked.is_none() {
            return Ok(None);
        }

        if let OpenEmailPolicy::Initialize { .. } = open {
            Self::initialize_policy_identity(&mut tx, team, user, owner_kind, link).await?;
        }

        let Some(row) = sqlx::query!(
            r#"SELECT link_id, owner_kind, consent_incarnation, policy_version, mode, enabled,
                      selected_enabled, active_rule_revision
               FROM crm_email_consent WHERE team_id = $1 AND link_id = $3 AND user_id = $2 FOR UPDATE"#,
            team, user, link
        ).fetch_optional(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))? else {
            return Ok(None);
        };
        let Some(consent_incarnation) = row.consent_incarnation else {
            return Ok(None);
        };
        if let OpenEmailPolicy::Existing {
            consent_incarnation: expected,
            ..
        } = open
            && expected != consent_incarnation
        {
            return Ok(None);
        }
        let owner_kind = EmailConsentOwnerKind::from_db_str(&row.owner_kind)?;
        let mode = serde_json::from_value(serde_json::Value::String(row.mode))
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(Some(PgEmailPolicyTransaction {
            tx,
            team,
            user: user.to_owned(),
            owner_kind,
            actor_user_id: None,
            allow_multi_inbox: true,
            initialized_legacy: false,
            original_policy_version: row.policy_version,
            authority_fingerprint: None,
            state: EmailPolicyState {
                link_id: row.link_id,
                owner_kind,
                generation: EmailPolicyGeneration {
                    consent_incarnation,
                    policy_version: row.policy_version,
                },
                mode,
                enabled: row.enabled,
                selected_enabled: row.selected_enabled,
                active_rule_revision: row.active_rule_revision,
            },
        }))
    }

    async fn next_email_policy_source_event(
        &self,
    ) -> Result<Option<Self::SourceTransaction>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let Some(row) = sqlx::query!(
            r#"SELECT event_id, team_id, source_kind, source_id, after_user_id, after_revision,
                      after_link_id, traceparent
               FROM crm_email_policy_source_events ORDER BY event_id
               FOR UPDATE SKIP LOCKED LIMIT 1"#
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        else {
            return Ok(None);
        };
        let source_kind = serde_json::from_value(serde_json::Value::String(row.source_kind))
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(Some(PgEmailPolicySourceTransaction {
            tx,
            event: EmailPolicySourceEvent {
                event_id: row.event_id,
                team_id: row.team_id,
                source_kind,
                source_id: row.source_id,
                after: row
                    .after_user_id
                    .zip(row.after_revision)
                    .map(|(user_id, revision)| EmailPolicySourceReference {
                        user_id,
                        revision,
                        link_id: row.after_link_id,
                    }),
                traceparent: row.traceparent,
            },
        }))
    }
}
