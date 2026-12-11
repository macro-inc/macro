//! Owner observation and first-write initialization. No inspection writes.
use super::*;
use crm_core::{email_policy_api::*, email_privacy::EmailConsentOwnerKind, email_rules::*};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;

pub(super) async fn observe(
    conn: &mut PgConnection,
    team: Uuid,
    scope: &EmailMailboxScope,
) -> Result<EmailPolicyObservation, CrmError> {
    match scope.owner_kind {
        EmailConsentOwnerKind::Member => {
            observe_member(conn, team, &scope.owner_id, scope.link_id).await
        }
        EmailConsentOwnerKind::Shared => {
            let link_id = scope.link_id.ok_or(CrmError::AccessDenied)?;
            observe_shared(conn, team, &scope.owner_id, link_id).await
        }
    }
}

async fn observe_member(
    conn: &mut PgConnection,
    team: Uuid,
    user: &str,
    target_link: Option<Uuid>,
) -> Result<EmailPolicyObservation, CrmError> {
    let row = sqlx::query!(
        r#"WITH member AS MATERIALIZED (
               SELECT team_role::text AS role,crm_access FROM team_user WHERE team_id=$1 AND user_id=$2
           ), default_link AS MATERIALIZED (
               -- When link_id is omitted, resolve strictly to a primary mailbox
               -- (active connected primary -> active primary needing reauth ->
               -- live connected unshared primary -> disabled existing primary)
               -- so callers keep targeting an active primary grant even during
               -- temporary needs_reauth and never implicitly target a secondary.
               SELECT id FROM (
                   SELECT l.id,
                          CASE WHEN COALESCE(c.enabled OR c.selected_enabled, FALSE) THEN 0 ELSE 2 END AS prio,
                          l.updated_at AS ts
                   FROM email_links l
                   LEFT JOIN crm_email_consent c
                     ON c.team_id = $1 AND c.link_id = l.id
                    AND c.user_id = $2 AND c.owner_kind = 'member'
                   WHERE $3::uuid IS NULL AND l.macro_id = $2 AND l.is_primary
                     AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                   UNION ALL
                   SELECT c.link_id AS id,
                          CASE WHEN (c.enabled OR c.selected_enabled) THEN 1 ELSE 3 END AS prio,
                          c.updated_at AS ts
                   FROM crm_email_consent c
                   JOIN email_links l ON l.id = c.link_id AND l.is_primary
                   WHERE $3::uuid IS NULL AND c.team_id = $1
                     AND c.member_user_id = $2 AND c.user_id = $2
                     AND c.owner_kind = 'member'
               ) cand
               ORDER BY prio ASC, ts DESC, id DESC
               LIMIT 1
           ), resolved_link AS MATERIALIZED (
               SELECT COALESCE($3::uuid, (SELECT id FROM default_link)) AS id
           ), consent AS MATERIALIZED (
               SELECT link_id,enabled,selected_enabled,mode,active_rule_revision,policy_version,
                      consent_incarnation,xmin::text AS identity
               FROM crm_email_consent
               WHERE team_id=$1 AND link_id=(SELECT id FROM resolved_link)
                 AND user_id=$2 AND owner_kind='member'
           ), mailbox AS MATERIALIZED (
               SELECT id,email_address,macro_id,is_primary,deleting_at,disconnect_requested_at,
                      needs_reauth,grant_id,grant_generation,fusionauth_user_id,provider::text AS provider
               FROM email_links
               WHERE id=(SELECT id FROM resolved_link) AND macro_id=$2
           )
           SELECT member.role,member.crm_access,consent.identity AS consent_identity,
                  consent.consent_incarnation,consent.policy_version,
                  consent.enabled,consent.selected_enabled,consent.mode,consent.active_rule_revision,
                  mailbox.id AS link_id,mailbox.email_address,mailbox.macro_id,mailbox.is_primary,
                  mailbox.deleting_at,mailbox.disconnect_requested_at,mailbox.needs_reauth,
                  mailbox.grant_id,mailbox.grant_generation,mailbox.fusionauth_user_id,mailbox.provider,
                  revision.definition
           FROM member LEFT JOIN consent ON TRUE LEFT JOIN mailbox ON TRUE
           LEFT JOIN LATERAL (
               SELECT definition,link_id FROM crm_email_rule_revisions
               WHERE consent.active_rule_revision IS NOT NULL
                   AND (team_id,user_id,revision) BETWEEN
                       ($1,$2,consent.active_rule_revision)
                       AND ($1,$2,consent.active_rule_revision)
               ORDER BY team_id,user_id,revision LIMIT 1 OFFSET 0
           ) revision ON revision.link_id=mailbox.id"#,
        team,
        user,
        target_link
    )
    .fetch_optional(conn)
    .await
    .map_err(|e| CrmError::StorageLayerError(e.into()))?
    .ok_or(CrmError::AccessDenied)?;
    let mode: EmailContributionMode = serde_json::from_value(serde_json::Value::String(
        row.mode.clone().unwrap_or_else(|| "all".into()),
    ))
    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
    let enabled = row.enabled.unwrap_or(false) || row.selected_enabled.unwrap_or(false);
    // Only authority fields participate. Sync activity, billing-plan updates,
    // history cursors and timestamps must not invalidate a pending command.
    let authority = serde_json::json!({
        "team":team,"user":user,"role":row.role,"crm_access":row.crm_access,
        "link":row.link_id,"owner":row.macro_id,"email":row.email_address,
        "primary":row.is_primary,"deleting":row.deleting_at,
        "disconnect":row.disconnect_requested_at,"needs_reauth":row.needs_reauth,
        "grant":row.grant_id,"grant_generation":row.grant_generation,
        "credential_owner":row.fusionauth_user_id,"provider":row.provider,
    });
    let authority_fingerprint = format!("{:x}", Sha256::digest(authority.to_string().as_bytes()));
    // Only legacy consent lacks a durable incarnation. Its row identity fences
    // deletion/recreation; consent is not written by mailbox sync or plan edits.
    let legacy_identity = row
        .consent_incarnation
        .is_none()
        .then_some(row.consent_identity);
    let observed = serde_json::json!({
        "authority":authority_fingerprint,"legacy_consent":legacy_identity,
        "version":row.policy_version,"incarnation":row.consent_incarnation,
        "mode":row.mode,"revision":row.active_rule_revision,
        "enabled":row.enabled,"selected_enabled":row.selected_enabled,
    });
    let fingerprint = format!("{:x}", Sha256::digest(observed.to_string().as_bytes()));
    let token = row.link_id.map(|_| {
        if let Some(consent_incarnation) = row.consent_incarnation {
            EmailPolicyToken::Policy {
                consent_incarnation,
                policy_version: row.policy_version.unwrap_or(0),
                authority_fingerprint: authority_fingerprint.clone(),
            }
        } else {
            EmailPolicyToken::Legacy {
                fingerprint: fingerprint.clone(),
            }
        }
    });
    Ok(EmailPolicyObservation {
        link_id: row.link_id,
        owner_kind: EmailConsentOwnerKind::Member,
        mailbox_email: row.email_address,
        mode,
        enabled,
        token,
        revision: row.active_rule_revision,
        policy_version: row.policy_version.unwrap_or(0),
        fingerprint,
        authority_fingerprint,
        rules: row
            .definition
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| CrmError::StorageLayerError(e.into()))?,
    })
}

async fn observe_shared(
    conn: &mut PgConnection,
    team: Uuid,
    shared_macro_id: &str,
    link_id: Uuid,
) -> Result<EmailPolicyObservation, CrmError> {
    let row = sqlx::query!(
        r#"WITH shared AS MATERIALIZED (
               SELECT macro_id FROM promoted_shared_mailboxes WHERE macro_id = $2
           ), consent AS MATERIALIZED (
               SELECT link_id,enabled,selected_enabled,mode,active_rule_revision,policy_version,
                      consent_incarnation,xmin::text AS identity
               FROM crm_email_consent
               WHERE team_id=$1 AND link_id=$3 AND user_id=$2 AND owner_kind='shared'
           ), mailbox AS MATERIALIZED (
               SELECT id,email_address,macro_id,is_primary,deleting_at,disconnect_requested_at,
                      needs_reauth,grant_id,grant_generation,fusionauth_user_id,provider::text AS provider
               FROM email_links
               WHERE id=$3 AND macro_id=$2
           )
           SELECT consent.identity AS consent_identity,
                  consent.consent_incarnation,consent.policy_version,
                  consent.enabled,consent.selected_enabled,consent.mode,consent.active_rule_revision,
                  mailbox.id AS link_id,mailbox.email_address,mailbox.macro_id,mailbox.is_primary,
                  mailbox.deleting_at,mailbox.disconnect_requested_at,mailbox.needs_reauth,
                  mailbox.grant_id,mailbox.grant_generation,mailbox.fusionauth_user_id,mailbox.provider,
                  EXISTS (
                      SELECT 1
                      FROM (
                          SELECT primary_macro_id
                          FROM macro_user_links
                          WHERE link_id=$3 AND child_macro_id=$2
                          OFFSET 0
                      ) mul
                      JOIN LATERAL (
                          SELECT 1
                          FROM team_user tu
                          WHERE tu.user_id=mul.primary_macro_id AND tu.team_id=$1
                          OFFSET 0
                      ) tu ON TRUE
                  ) AS "has_team_delegate!",
                  revision.definition
           FROM shared
           LEFT JOIN consent ON TRUE
           LEFT JOIN mailbox ON TRUE
           LEFT JOIN LATERAL (
               SELECT definition,link_id FROM crm_email_rule_revisions
               WHERE consent.active_rule_revision IS NOT NULL
                   AND (team_id,user_id,revision) BETWEEN
                       ($1,$2,consent.active_rule_revision)
                       AND ($1,$2,consent.active_rule_revision)
               ORDER BY team_id,user_id,revision LIMIT 1 OFFSET 0
           ) revision ON revision.link_id=mailbox.id"#,
        team,
        shared_macro_id,
        link_id
    )
    .fetch_optional(conn)
    .await
    .map_err(|e| CrmError::StorageLayerError(e.into()))?
    .ok_or(CrmError::AccessDenied)?;
    let mode: EmailContributionMode = serde_json::from_value(serde_json::Value::String(
        row.mode.clone().unwrap_or_else(|| "all".into()),
    ))
    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
    let enabled = row.enabled.unwrap_or(false) || row.selected_enabled.unwrap_or(false);
    let authority = serde_json::json!({
        "team":team,"user":shared_macro_id,"owner_kind":"shared","role":"admin",
        "has_team_delegate":row.has_team_delegate,
        "link":row.link_id,"owner":row.macro_id,"email":row.email_address,
        "primary":row.is_primary,"deleting":row.deleting_at,
        "disconnect":row.disconnect_requested_at,"needs_reauth":row.needs_reauth,
        "grant":row.grant_id,"grant_generation":row.grant_generation,
        "credential_owner":row.fusionauth_user_id,"provider":row.provider,
    });
    let authority_fingerprint = format!("{:x}", Sha256::digest(authority.to_string().as_bytes()));
    let legacy_identity = row
        .consent_incarnation
        .is_none()
        .then_some(row.consent_identity);
    let observed = serde_json::json!({
        "authority":authority_fingerprint,"legacy_consent":legacy_identity,
        "version":row.policy_version,"incarnation":row.consent_incarnation,
        "mode":row.mode,"revision":row.active_rule_revision,
        "enabled":row.enabled,"selected_enabled":row.selected_enabled,
    });
    let fingerprint = format!("{:x}", Sha256::digest(observed.to_string().as_bytes()));
    let token = row.link_id.map(|_| {
        if let Some(consent_incarnation) = row.consent_incarnation {
            EmailPolicyToken::Policy {
                consent_incarnation,
                policy_version: row.policy_version.unwrap_or(0),
                authority_fingerprint: authority_fingerprint.clone(),
            }
        } else {
            EmailPolicyToken::Legacy {
                fingerprint: fingerprint.clone(),
            }
        }
    });
    Ok(EmailPolicyObservation {
        link_id: row.link_id,
        owner_kind: EmailConsentOwnerKind::Shared,
        mailbox_email: row.email_address,
        mode,
        enabled,
        token,
        revision: row.active_rule_revision,
        policy_version: row.policy_version.unwrap_or(0),
        fingerprint,
        authority_fingerprint,
        rules: row
            .definition
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| CrmError::StorageLayerError(e.into()))?,
    })
}

impl CompaniesRepositoryImpl {
    /// Clears revoked per-link state left behind by a previous owner after a
    /// mailbox was re-homed or promoted (`email_links.macro_id` changed,
    /// triggering `email_links_revoke_crm_consent`). Call only after holding
    /// `FOR SHARE` on `email_links` proving `(user, owner_kind)` currently owns
    /// `link`. Because `crm_guard_email_consent_incarnation` keeps `(team_id,
    /// user_id)` immutable, the current owner claims the link with a fresh row.
    pub(in crate::companies_repo) async fn clear_superseded_link_state(
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        user: &str,
        owner_kind: EmailConsentOwnerKind,
    ) -> Result<(), CrmError> {
        let kind = owner_kind.as_db_str();
        sqlx::query!(
            "DELETE FROM crm_email_policy_previews WHERE team_id = $1 AND link_id = $2 AND (user_id <> $3 OR owner_kind <> $4)",
            team,
            link,
            user,
            kind
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $2 AND (user_id <> $3 OR owner_kind <> $4)",
            team,
            link,
            user,
            kind
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_policy_work WHERE team_id = $1 AND link_id = $2 AND (user_id <> $3 OR owner_kind <> $4)",
            team,
            link,
            user,
            kind
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_consent WHERE team_id = $1 AND link_id = $2 AND (user_id <> $3 OR owner_kind <> $4) AND NOT enabled AND NOT selected_enabled",
            team,
            link,
            user,
            kind
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Clears superseded single-primary slot state left behind by a member's
    /// previous disconnected or withdrawn mailbox before activating or
    /// initializing `link`, keeping each mailbox's consent incarnation and
    /// audit history bound to its own link.
    pub(in crate::companies_repo) async fn clear_superseded_member_primary_state(
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        user: &str,
    ) -> Result<(), CrmError> {
        let active_other = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM crm_email_consent
                   WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2
                     AND link_id <> $3 AND (enabled OR selected_enabled)
               ) AS "exists!""#,
            team,
            user,
            link
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if active_other {
            return Err(CrmError::InvalidRequest(
                "stop sharing your current primary mailbox before enabling another connection"
                    .into(),
            ));
        }
        sqlx::query!(
            "DELETE FROM crm_email_policy_previews WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2 AND link_id <> $3",
            team,
            user,
            link
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2 AND mailbox_link_id <> $3",
            team,
            user,
            link
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_policy_work WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2 AND link_id <> $3",
            team,
            user,
            link
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "DELETE FROM crm_email_consent WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2 AND link_id <> $3 AND NOT enabled AND NOT selected_enabled",
            team,
            user,
            link
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    pub(in crate::companies_repo) async fn initialize_policy_identity(
        conn: &mut PgConnection,
        team: Uuid,
        user: &str,
        owner_kind: EmailConsentOwnerKind,
        link: Uuid,
    ) -> Result<(), CrmError> {
        Self::clear_superseded_link_state(&mut *conn, team, link, user, owner_kind).await?;
        let kind = owner_kind.as_db_str();
        sqlx::query!(
            r#"INSERT INTO crm_email_consent(team_id,user_id,owner_kind,link_id,consent_incarnation)
               VALUES($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING"#,
            team,
            user,
            kind,
            link,
            Uuid::now_v7()
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!(
            "UPDATE crm_email_consent SET consent_incarnation=$5 WHERE team_id=$1 AND link_id=$4 AND user_id=$2 AND owner_kind=$3 AND consent_incarnation IS NULL",
            team,
            user,
            kind,
            link,
            Uuid::now_v7()
        )
        .execute(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }
}

impl EmailPolicyAuthoringRepository for CompaniesRepositoryImpl {
    type Authoring = PgEmailPolicyTransaction;

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn inspect_email_policy_scoped(
        &self,
        team: Uuid,
        scope: &EmailMailboxScope,
    ) -> Result<EmailPolicyObservation, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET TRANSACTION READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let observed = observe(&mut tx, team, scope).await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(observed)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn open_email_policy_authoring_scoped(
        &self,
        team: Uuid,
        scope: &EmailMailboxScope,
        token: &EmailPolicyToken,
        initialize_legacy: bool,
    ) -> Result<Option<Self::Authoring>, CrmError> {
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
        let observed = observe(&mut tx, team, scope).await?;
        let Some(link) = observed.link_id else {
            return Ok(None);
        };
        // Keep canonical team_user -> email_links -> crm_email_consent order in
        // separate statements so planner join order cannot invert locks. SHARE
        // also stabilizes the role used when authorizing live CRM references.
        let locked = match scope.owner_kind {
            EmailConsentOwnerKind::Member => {
                let member_locked = sqlx::query_scalar!(
                    "SELECT user_id FROM team_user WHERE team_id=$1 AND user_id=$2 FOR SHARE",
                    team,
                    scope.owner_id
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if member_locked.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar!(
                    "SELECT id FROM email_links WHERE id=$1 AND macro_id=$2 FOR SHARE",
                    link,
                    scope.owner_id
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
            }
            EmailConsentOwnerKind::Shared => {
                let actor_locked = sqlx::query_scalar!(
                    r#"SELECT user_id FROM team_user
                       WHERE team_id = $1 AND user_id = $2 AND team_role IN ('admin', 'owner')
                       FOR SHARE"#,
                    team,
                    scope.actor_user_id
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if actor_locked.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar!(
                    r#"SELECT l.id FROM email_links l
                       JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                       WHERE l.id = $2 AND l.macro_id = $1
                       FOR SHARE OF l, p"#,
                    scope.owner_id,
                    link
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
            }
        };
        if locked.is_none() {
            return Ok(None);
        }
        let current = observe(&mut tx, team, scope).await?;
        if current.link_id != Some(link) {
            return Ok(None);
        }
        let initialized_legacy = match (&current.token, token) {
            (Some(EmailPolicyToken::Legacy { .. }), EmailPolicyToken::Legacy { .. })
                if initialize_legacy && current.token.as_ref() == Some(token) =>
            {
                true
            }
            (
                Some(EmailPolicyToken::Policy {
                    consent_incarnation: current,
                    ..
                }),
                EmailPolicyToken::Policy {
                    consent_incarnation: expected,
                    ..
                },
            ) if current == expected => false,
            // Only a matching recorded command may replay a legacy request in
            // this current incarnation. The service refuses every new command.
            (Some(EmailPolicyToken::Policy { .. }), EmailPolicyToken::Legacy { .. }) => false,
            _ => return Ok(None),
        };
        if initialized_legacy {
            Self::initialize_policy_identity(
                &mut tx,
                team,
                &scope.owner_id,
                scope.owner_kind,
                link,
            )
            .await?;
        }
        let row = sqlx::query!(
            r#"SELECT link_id,owner_kind,consent_incarnation,policy_version,mode,enabled,selected_enabled,active_rule_revision
               FROM crm_email_consent WHERE team_id=$1 AND link_id=$3 AND user_id=$2 AND owner_kind=$4 FOR UPDATE"#,
            team,
            scope.owner_id,
            link,
            scope.owner_kind.as_db_str()
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let Some(consent_incarnation) = row.consent_incarnation else {
            return Ok(None);
        };
        let owner_kind = EmailConsentOwnerKind::from_db_str(&row.owner_kind)?;
        Ok(Some(PgEmailPolicyTransaction {
            tx,
            team,
            user: scope.owner_id.clone(),
            owner_kind,
            actor_user_id: Some(scope.actor_user_id.clone()),
            allow_multi_inbox: scope.allow_multi_inbox,
            initialized_legacy,
            original_policy_version: row.policy_version,
            authority_fingerprint: Some(current.authority_fingerprint),
            state: EmailPolicyState {
                link_id: row.link_id,
                owner_kind,
                generation: EmailPolicyGeneration {
                    consent_incarnation,
                    policy_version: row.policy_version,
                },
                mode: serde_json::from_value(serde_json::Value::String(row.mode))
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                enabled: row.enabled,
                selected_enabled: row.selected_enabled,
                active_rule_revision: row.active_rule_revision,
            },
        }))
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn email_rule_targets_scoped(
        &self,
        team: Uuid,
        scope: &EmailMailboxScope,
        link: Uuid,
        rules: &[EmailInclusionRule],
    ) -> Result<EmailRuleTargetFacts, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let facts = super::targets::read_targets(
            &mut tx,
            team,
            &scope.owner_id,
            scope.owner_kind,
            &scope.actor_user_id,
            link,
            rules,
            false,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(facts)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn admit_email_rule_resources(
        &self,
        team: Uuid,
        user: &str,
        link: Uuid,
        rules: &[EmailInclusionRule],
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        admit_resources(&mut tx, team, user, link, rules).await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    #[tracing::instrument(skip_all,fields(team_id=%team,revision),err)]
    async fn email_rule_revision_scoped(
        &self,
        team: Uuid,
        scope: &EmailMailboxScope,
        revision: i64,
    ) -> Result<Option<EmailPolicyRevision>, CrmError> {
        let row = sqlx::query!(
            r#"SELECT revision,link_id,definition,created_at FROM crm_email_rule_revisions
               WHERE team_id=$1 AND user_id=$2 AND owner_kind=$5 AND revision=$3
                 AND ($4::uuid IS NULL OR link_id=$4)
                 AND (
                     ($5 = 'member' AND EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2))
                     OR ($5 = 'shared' AND EXISTS(
                         SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$6 AND team_role IN ('admin','owner')
                     ))
                 )"#,
            team,
            scope.owner_id,
            revision,
            scope.link_id,
            scope.owner_kind.as_db_str(),
            scope.actor_user_id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        row.map(|row| {
            Ok(EmailPolicyRevision {
                revision: row.revision,
                link_id: row.link_id,
                created_at: row.created_at,
                rules: serde_json::from_value(row.definition)
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn email_policy_audit_scoped(
        &self,
        team: Uuid,
        scope: &EmailMailboxScope,
        before: Option<Uuid>,
    ) -> Result<Vec<EmailPolicyAudit>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET TRANSACTION READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = if let Some(link_id) = scope.link_id {
            sqlx::query!(
                r#"SELECT event_id,link_id,consent_incarnation,policy_version,action,actor_kind,
                          actor_user_id,agent_id,agent_session_id,
                          previous_revision,next_revision,details,created_at
                   FROM crm_email_policy_audit
                   WHERE team_id=$1 AND link_id=$4 AND user_id=$2 AND owner_kind=$5
                     AND event_id < COALESCE($3,'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
                     AND (
                         ($5 = 'member' AND EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2))
                         OR ($5 = 'shared' AND EXISTS(
                             SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$6 AND team_role IN ('admin','owner')
                         ))
                     )
                   ORDER BY event_id DESC LIMIT 50"#,
                team,
                scope.owner_id,
                before,
                link_id,
                scope.owner_kind.as_db_str(),
                scope.actor_user_id
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|row| {
                Ok(EmailPolicyAudit {
                    entry: NewEmailPolicyAudit {
                        event_id: row.event_id,
                        action: serde_json::from_value(serde_json::Value::String(row.action))
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                        actor_kind: serde_json::from_value(serde_json::Value::String(
                            row.actor_kind,
                        ))
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                        agent_id: row.agent_id,
                        agent_session_id: row.agent_session_id,
                        previous_revision: row.previous_revision,
                        next_revision: row.next_revision,
                        details: row.details,
                    },
                    link_id: row.link_id,
                    consent_incarnation: row.consent_incarnation,
                    policy_version: row.policy_version,
                    actor_user_id: row.actor_user_id,
                    created_at: row.created_at,
                })
            })
            .collect::<Result<Vec<_>, CrmError>>()?
        } else {
            sqlx::query!(
                r#"SELECT event_id,link_id,consent_incarnation,policy_version,action,actor_kind,
                          actor_user_id,agent_id,agent_session_id,
                          previous_revision,next_revision,details,created_at
                   FROM crm_email_policy_audit
                   WHERE team_id=$1 AND user_id=$2 AND owner_kind='member'
                     AND event_id < COALESCE($3,'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
                     AND EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2)
                   ORDER BY event_id DESC LIMIT 50"#,
                team,
                scope.owner_id,
                before
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|row| {
                Ok(EmailPolicyAudit {
                    entry: NewEmailPolicyAudit {
                        event_id: row.event_id,
                        action: serde_json::from_value(serde_json::Value::String(row.action))
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                        actor_kind: serde_json::from_value(serde_json::Value::String(
                            row.actor_kind,
                        ))
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                        agent_id: row.agent_id,
                        agent_session_id: row.agent_session_id,
                        previous_revision: row.previous_revision,
                        next_revision: row.next_revision,
                        details: row.details,
                    },
                    link_id: row.link_id,
                    consent_incarnation: row.consent_incarnation,
                    policy_version: row.policy_version,
                    actor_user_id: row.actor_user_id,
                    created_at: row.created_at,
                })
            })
            .collect::<Result<Vec<_>, CrmError>>()?
        };
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(rows)
    }
}

/// Both validation and mutation execute the owning domain's same checker. This
/// helper owns no transaction: the caller chooses read-only snapshot or locked
/// mutation, and a failed mutation rolls back every first-write side effect.
pub(super) async fn admit_resources(
    connection: &mut PgConnection,
    team: Uuid,
    user: &str,
    link: Uuid,
    rules: &[EmailInclusionRule],
) -> Result<(), CrmError> {
    use crm_core::email_rule_discovery::{
        EmailRuleDiscoveryRequest, EmailRuleDiscoveryService, ProposedEmailRules,
    };
    crate::email_rule_discovery::PgEmailRuleDiscovery
        .discover(
            connection,
            EmailRuleDiscoveryRequest {
                team_id: team,
                links: None,
                proposed: Some(ProposedEmailRules {
                    user_id: user.to_owned(),
                    link_id: link,
                    rules: rules.to_vec(),
                }),
            },
            std::time::Instant::now() + std::time::Duration::from_secs(10),
        )
        .await?;
    Ok(())
}
