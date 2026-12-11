//! Teammates' sharing rules that name a merged company, rewritten in the
//! merge's transaction. Superseded revisions are history and stay as they are.

use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::*;
use crate::record_merge::MergeChange;
use crm_core::{
    email_rules::{EmailPolicyActorKind, EmailPolicyAuditAction, EmailRuleSet},
    record_merge::MergeError,
};

fn db(error: sqlx::Error) -> MergeError {
    MergeError::Crm(CrmError::StorageLayerError(error.into()))
}

/// An active mailbox rule set, as a merge finds it.
#[derive(Debug, Clone)]
pub(crate) struct MemberRules {
    pub(crate) user_id: String,
    pub(crate) link_id: Uuid,
    pub(crate) owner_kind: crm_core::email_privacy::EmailConsentOwnerKind,
    pub(crate) revision: i64,
    pub(crate) rules: EmailRuleSet,
}

impl CompaniesRepositoryImpl {
    /// Before a company merge locks its records, lock the members owning, then
    /// the consents holding, the active rules that name one of `sources` or a
    /// person filed under one of `companies`. A departure locks its membership
    /// and its shared inboxes' consents before releasing the member's private
    /// records, and a person they keep private can be filed under a company
    /// the merge locks.
    pub(crate) async fn lock_rules_naming_company_merge(
        conn: &mut PgConnection,
        team: Uuid,
        sources: &[Uuid],
        companies: &[Uuid],
    ) -> Result<(), MergeError> {
        // Both start from the rules' references (`crm_email_rule_companies_source`,
        // `crm_email_rule_contacts_source`), then probe revisions and consent by PK.
        sqlx::query!(
            r#"WITH named AS MATERIALIZED (
                   SELECT rc.team_id, rc.user_id, rc.revision
                   FROM crm_email_rule_companies rc
                   WHERE rc.company_id = ANY($2) AND rc.team_id = $1
                   UNION
                   SELECT rp.team_id, rp.user_id, rp.revision
                   FROM crm_email_rule_contacts rp
                   WHERE rp.contact_id = ANY(ARRAY(
                       SELECT ct.id
                       FROM (SELECT id, team_id FROM crm_contacts WHERE company_id = ANY($3) OFFSET 0) ct
                       WHERE ct.team_id = $1
                   ))
                     AND rp.team_id = $1
               )
               SELECT tu.user_id FROM team_user tu
               WHERE tu.team_id = $1 AND tu.user_id IN (
                   SELECT c.user_id
                   FROM named n
                   JOIN crm_email_rule_revisions r
                     ON r.team_id = n.team_id AND r.user_id = n.user_id AND r.revision = n.revision
                   JOIN crm_email_consent c
                     ON c.team_id = r.team_id AND c.link_id = r.link_id
                    AND c.user_id = r.user_id AND c.active_rule_revision = r.revision
               )
               ORDER BY tu.user_id
               FOR KEY SHARE OF tu"#,
            team,
            sources,
            companies,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"WITH named AS MATERIALIZED (
                   SELECT rc.team_id, rc.user_id, rc.revision
                   FROM crm_email_rule_companies rc
                   WHERE rc.company_id = ANY($2) AND rc.team_id = $1
                   UNION
                   SELECT rp.team_id, rp.user_id, rp.revision
                   FROM crm_email_rule_contacts rp
                   WHERE rp.contact_id = ANY(ARRAY(
                       SELECT ct.id
                       FROM (SELECT id, team_id FROM crm_contacts WHERE company_id = ANY($3) OFFSET 0) ct
                       WHERE ct.team_id = $1
                   ))
                     AND rp.team_id = $1
               )
               SELECT c.link_id
               FROM named n
               JOIN crm_email_rule_revisions r
                 ON r.team_id = n.team_id AND r.user_id = n.user_id AND r.revision = n.revision
               JOIN crm_email_consent c
                 ON c.team_id = r.team_id AND c.link_id = r.link_id
                AND c.user_id = r.user_id AND c.active_rule_revision = r.revision
               ORDER BY c.link_id
               FOR UPDATE OF c"#,
            team,
            sources,
            companies,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Mailboxes whose active rules name one of `companies`, in PK order. With
    /// `lock`, their consent rows are locked until commit.
    pub(crate) async fn rules_naming_companies(
        conn: &mut PgConnection,
        team: Uuid,
        companies: &[Uuid],
        lock: bool,
    ) -> Result<Vec<MemberRules>, MergeError> {
        // A member's leave locks their team_user row, then cascades into
        // their consent; the rewrite's revision and audit rows reference that
        // row. Lock it before the consent, as every consent writer does.
        if lock {
            sqlx::query!(
                r#"SELECT tu.user_id FROM team_user tu
                   WHERE tu.team_id = $1 AND tu.user_id IN (
                       SELECT c.user_id
                       FROM crm_email_rule_companies rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       JOIN crm_email_consent c
                         ON c.team_id = r.team_id AND c.link_id = r.link_id
                        AND c.user_id = r.user_id AND c.active_rule_revision = r.revision
                       WHERE rc.company_id = ANY($2) AND rc.team_id = $1
                   )
                   ORDER BY tu.user_id
                   FOR KEY SHARE OF tu"#,
                team,
                companies,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        }
        // Starts from the companies' references (`crm_email_rule_companies_source`),
        // probes `crm_email_rule_revisions` by PK for `link_id`, then probes
        // `crm_email_consent` by PK `(team_id, link_id)`.
        let rows: Vec<(String, Uuid, String, i64, serde_json::Value)> = if lock {
            sqlx::query!(
                r#"WITH matching AS MATERIALIZED (
                       SELECT DISTINCT r.team_id, r.link_id, r.user_id, r.revision, r.definition
                       FROM crm_email_rule_companies rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       WHERE rc.company_id = ANY($2) AND rc.team_id = $1
                   )
                   SELECT c.user_id, c.link_id, c.owner_kind,
                          c.active_rule_revision AS "revision!", m.definition
                   FROM matching m
                   JOIN crm_email_consent c
                     ON c.team_id = m.team_id AND c.link_id = m.link_id
                    AND c.user_id = m.user_id AND c.active_rule_revision = m.revision
                   ORDER BY c.link_id
                   FOR UPDATE OF c"#,
                team,
                companies,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
            .into_iter()
            .map(|row| {
                (
                    row.user_id,
                    row.link_id,
                    row.owner_kind,
                    row.revision,
                    row.definition,
                )
            })
            .collect()
        } else {
            sqlx::query!(
                r#"WITH matching AS MATERIALIZED (
                       SELECT DISTINCT r.team_id, r.link_id, r.user_id, r.revision, r.definition
                       FROM crm_email_rule_companies rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       WHERE rc.company_id = ANY($2) AND rc.team_id = $1
                   )
                   SELECT c.user_id, c.link_id, c.owner_kind,
                          c.active_rule_revision AS "revision!", m.definition
                   FROM matching m
                   JOIN crm_email_consent c
                     ON c.team_id = m.team_id AND c.link_id = m.link_id
                    AND c.user_id = m.user_id AND c.active_rule_revision = m.revision
                   ORDER BY c.link_id"#,
                team,
                companies,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
            .into_iter()
            .map(|row| {
                (
                    row.user_id,
                    row.link_id,
                    row.owner_kind,
                    row.revision,
                    row.definition,
                )
            })
            .collect()
        };
        rows.into_iter()
            .map(|(user_id, link_id, owner_kind, revision, definition)| {
                Ok(MemberRules {
                    user_id,
                    link_id,
                    owner_kind: crm_core::email_privacy::EmailConsentOwnerKind::from_db_str(
                        &owner_kind,
                    )?,
                    revision,
                    rules: serde_json::from_value(definition)
                        .map_err(|error| CrmError::StorageLayerError(error.into()))?,
                })
            })
            .collect()
    }

    /// Mailboxes whose active rules name one of `contacts`, in PK order. With
    /// `lock`, their consent rows are locked until commit.
    pub(crate) async fn rules_naming_contacts(
        conn: &mut PgConnection,
        team: Uuid,
        contacts: &[Uuid],
        lock: bool,
    ) -> Result<Vec<MemberRules>, MergeError> {
        // A member's leave locks their team_user row, then cascades into
        // their consent; the rewrite's revision and audit rows reference that
        // row. Lock it before the consent, as every consent writer does.
        if lock {
            sqlx::query!(
                r#"SELECT tu.user_id FROM team_user tu
                   WHERE tu.team_id = $1 AND tu.user_id IN (
                       SELECT c.user_id
                       FROM crm_email_rule_contacts rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       JOIN crm_email_consent c
                         ON c.team_id = r.team_id AND c.link_id = r.link_id
                        AND c.user_id = r.user_id AND c.active_rule_revision = r.revision
                       WHERE rc.contact_id = ANY($2) AND rc.team_id = $1
                   )
                   ORDER BY tu.user_id
                   FOR KEY SHARE OF tu"#,
                team,
                contacts,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        }
        // Starts from the contacts' references (`crm_email_rule_contacts_source`),
        // probes `crm_email_rule_revisions` by PK for `link_id`, then probes
        // `crm_email_consent` by PK `(team_id, link_id)`.
        let rows: Vec<(String, Uuid, String, i64, serde_json::Value)> = if lock {
            sqlx::query!(
                r#"WITH matching AS MATERIALIZED (
                       SELECT DISTINCT r.team_id, r.link_id, r.user_id, r.revision, r.definition
                       FROM crm_email_rule_contacts rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       WHERE rc.contact_id = ANY($2) AND rc.team_id = $1
                   )
                   SELECT c.user_id, c.link_id, c.owner_kind,
                          c.active_rule_revision AS "revision!", m.definition
                   FROM matching m
                   JOIN crm_email_consent c
                     ON c.team_id = m.team_id AND c.link_id = m.link_id
                    AND c.user_id = m.user_id AND c.active_rule_revision = m.revision
                   ORDER BY c.link_id
                   FOR UPDATE OF c"#,
                team,
                contacts,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
            .into_iter()
            .map(|row| {
                (
                    row.user_id,
                    row.link_id,
                    row.owner_kind,
                    row.revision,
                    row.definition,
                )
            })
            .collect()
        } else {
            sqlx::query!(
                r#"WITH matching AS MATERIALIZED (
                       SELECT DISTINCT r.team_id, r.link_id, r.user_id, r.revision, r.definition
                       FROM crm_email_rule_contacts rc
                       JOIN crm_email_rule_revisions r
                         ON r.team_id = rc.team_id AND r.user_id = rc.user_id AND r.revision = rc.revision
                       WHERE rc.contact_id = ANY($2) AND rc.team_id = $1
                   )
                   SELECT c.user_id, c.link_id, c.owner_kind,
                          c.active_rule_revision AS "revision!", m.definition
                   FROM matching m
                   JOIN crm_email_consent c
                     ON c.team_id = m.team_id AND c.link_id = m.link_id
                    AND c.user_id = m.user_id AND c.active_rule_revision = m.revision
                   ORDER BY c.link_id"#,
                team,
                contacts,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
            .into_iter()
            .map(|row| {
                (
                    row.user_id,
                    row.link_id,
                    row.owner_kind,
                    row.revision,
                    row.definition,
                )
            })
            .collect()
        };
        rows.into_iter()
            .map(|(user_id, link_id, owner_kind, revision, definition)| {
                Ok(MemberRules {
                    user_id,
                    link_id,
                    owner_kind: crm_core::email_privacy::EmailConsentOwnerKind::from_db_str(
                        &owner_kind,
                    )?,
                    revision,
                    rules: serde_json::from_value(definition)
                        .map_err(|error| CrmError::StorageLayerError(error.into()))?,
                })
            })
            .collect()
    }

    /// Activate each mailbox's rewritten rules as its next revision and
    /// record the merge in its sharing history. Its sharing stays on or
    /// off as it was. The consent rows must be locked by
    /// [`Self::rules_naming_companies`] in the same transaction.
    #[tracing::instrument(name = "crm.merge.rewrite_rules", skip_all, fields(team_id = %team, %merge_id, members = rewrites.len()), err)]
    pub(crate) async fn rewrite_merged_rules(
        conn: &mut PgConnection,
        team: Uuid,
        merge_id: Uuid,
        rewrites: &[(MemberRules, EmailRuleSet)],
        details: &serde_json::Value,
    ) -> Result<Vec<MergeChange>, MergeError> {
        let mut changes = Vec::with_capacity(rewrites.len());
        for (member, rules) in rewrites {
            let revision = Self::insert_rule_revision(
                &mut *conn,
                team,
                &member.user_id,
                member.owner_kind,
                member.link_id,
                rules,
            )
            .await?;
            let consent = sqlx::query!(
                r#"UPDATE crm_email_consent SET active_rule_revision = $4, updated_at = NOW()
                   WHERE team_id = $1 AND link_id = $2 AND user_id = $3 AND active_rule_revision = $5
                   RETURNING link_id, consent_incarnation, policy_version"#,
                team,
                member.link_id,
                member.user_id,
                revision,
                member.revision,
            )
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            let action = serde_json::to_value(EmailPolicyAuditAction::RecordsMerged)
                .map_err(|error| CrmError::StorageLayerError(error.into()))?;
            let actor = serde_json::to_value(EmailPolicyActorKind::System)
                .map_err(|error| CrmError::StorageLayerError(error.into()))?;
            sqlx::query!(
                r#"INSERT INTO crm_email_policy_audit
                   (team_id, user_id, owner_kind, event_id, link_id, consent_incarnation, policy_version,
                    action, actor_kind, previous_revision, next_revision, details)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8::jsonb #>> '{}', $9::jsonb #>> '{}', $10, $11, $12)"#,
                team,
                member.user_id,
                member.owner_kind.as_db_str(),
                Uuid::now_v7(),
                consent.link_id,
                consent.consent_incarnation,
                consent.policy_version,
                action,
                actor,
                member.revision,
                revision,
                details,
            )
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            changes.push(MergeChange::new(
                "crm",
                "crm_email_consent",
                json!({ "team_id": team, "link_id": member.link_id, "user_id": member.user_id }),
                json!({ "active_rule_revision": member.revision }),
            ));
        }
        if !rewrites.is_empty() {
            Self::invalidate_email_previews(&mut *conn, team).await?;
        }
        Ok(changes)
    }
}
