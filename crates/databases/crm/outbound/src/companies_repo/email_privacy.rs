use super::CompaniesRepositoryImpl;
use chrono::{DateTime, Utc};
use crm_core::{
    email_policy_api::EmailPolicyActor,
    email_privacy::{
        EmailBlockScope, EmailConsentOwnerKind, EmailContributionConsent, EmailContributionMailbox,
        EmailMailboxTarget, EmailPrivacyChange, EmailPrivacyMailbox, EmailPrivacyRepository,
        EmailPrivacySettings, EmailPrivacyWriteOptions, ExcludedEmailThread, ExcludedEmailThreads,
        SharedInboxPrivacy,
        mailbox_domains::{self, ConnectedMailboxDomain},
    },
    email_rules::{EmailContributionMode, EmailPolicyAuditAction},
    generic_email_domains::is_personal_email_domain,
    model::CrmError,
};
use opentelemetry::trace::TraceContextExt as _;
use sqlx::PgConnection;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use uuid::Uuid;

pub(super) struct EligibleInteractions {
    pub(super) first_at: DateTime<Utc>,
    pub(super) last_at: DateTime<Utc>,
    pub(super) is_sent: bool,
}

struct MailboxGuardTimeouts {
    statement: String,
    lock: String,
}

impl CompaniesRepositoryImpl {
    async fn bound_mailbox_guard(
        conn: &mut PgConnection,
    ) -> Result<MailboxGuardTimeouts, CrmError> {
        let previous = sqlx::query_as!(
            MailboxGuardTimeouts,
            r#"SELECT current_setting('statement_timeout') AS "statement!",
                      current_setting('lock_timeout') AS "lock!""#
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(previous)
    }

    async fn restore_mailbox_guard_timeouts(
        conn: &mut PgConnection,
        previous: MailboxGuardTimeouts,
    ) -> Result<(), CrmError> {
        // Legacy cascades retain the caller's limits; only the new lookup is bounded.
        sqlx::query!(
            "SELECT set_config('statement_timeout', $1, true) AS statement_timeout, set_config('lock_timeout', $2, true) AS lock_timeout",
            previous.statement,
            previous.lock
        )
        .fetch_one(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    pub(super) async fn guard_team_domain_exclusion(
        conn: &mut PgConnection,
        team: Uuid,
        domain: &str,
    ) -> Result<(), CrmError> {
        let previous = Self::bound_mailbox_guard(conn).await?;
        let mailboxes = Self::lock_mailbox_domains(conn, team, None, EmailBlockScope::Team).await?;
        mailbox_domains::validate(domain, EmailBlockScope::Team, &mailboxes)?;
        Self::restore_mailbox_guard_timeouts(conn, previous).await
    }

    pub(super) async fn guard_company_domain_exclusion(
        conn: &mut PgConnection,
        team: Uuid,
        company: Uuid,
    ) -> Result<(), CrmError> {
        let previous = Self::bound_mailbox_guard(conn).await?;
        let mailboxes = Self::lock_mailbox_domains(conn, team, None, EmailBlockScope::Team).await?;
        // Keep stale statistics from turning a company lookup into a team scan.
        let domains = sqlx::query_scalar!(
            "SELECT domain FROM (SELECT domain, team_id FROM crm_domains WHERE company_id = $2 OFFSET 0) company_domains WHERE team_id = $1",
            team,
            company
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        for domain in domains {
            mailbox_domains::validate(&domain, EmailBlockScope::Team, &mailboxes)?;
        }
        Self::restore_mailbox_guard_timeouts(conn, previous).await
    }

    /// The same guard for domains about to be written as a team exclusion,
    /// before any of their rows exist.
    pub(super) async fn guard_team_domain_exclusions(
        conn: &mut PgConnection,
        team: Uuid,
        domains: &[String],
    ) -> Result<(), CrmError> {
        let previous = Self::bound_mailbox_guard(conn).await?;
        let mailboxes = Self::lock_mailbox_domains(conn, team, None, EmailBlockScope::Team).await?;
        for domain in domains {
            mailbox_domains::validate(domain, EmailBlockScope::Team, &mailboxes)?;
        }
        Self::restore_mailbox_guard_timeouts(conn, previous).await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, scope = ?scope), err)]
    pub(super) async fn lock_mailbox_domains(
        conn: &mut PgConnection,
        team: Uuid,
        user: Option<&str>,
        scope: EmailBlockScope,
    ) -> Result<Vec<ConnectedMailboxDomain>, CrmError> {
        let personal = scope == EmailBlockScope::Personal;
        // Start at this team's membership index and lock member primaries and
        // actively-sharing secondaries in member -> email_links -> consent order.
        let mut mailboxes = sqlx::query_file_as!(
            ConnectedMailboxDomain,
            "src/companies_repo/email_privacy/lock_mailbox_domains.sql",
            team,
            user,
            personal
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if !personal {
            // Also lock actively-sharing promoted shared inboxes in
            // email_links/promoted_shared_mailboxes -> crm_email_consent order.
            let shared = sqlx::query_as!(
                ConnectedMailboxDomain,
                r#"WITH shared_candidates AS MATERIALIZED (
                       SELECT c.link_id, c.user_id
                       FROM crm_email_consent c
                       WHERE c.team_id = $1 AND c.owner_kind = 'shared'
                         AND (c.enabled OR c.selected_enabled)
                       ORDER BY c.link_id
                   )
                   SELECT mailbox.domain AS "domain!", FALSE AS "is_caller!"
                   FROM shared_candidates sc
                   JOIN LATERAL (
                       SELECT l.id, l.macro_id, lower(split_part(l.email_address, '@', 2)) AS domain
                       FROM email_links l
                       JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                       WHERE l.id = sc.link_id AND l.macro_id = sc.user_id
                         AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
                         AND NOT l.needs_reauth
                       OFFSET 0 FOR SHARE OF l FOR KEY SHARE OF p
                   ) mailbox ON TRUE
                   JOIN LATERAL (
                       SELECT c.link_id
                       FROM crm_email_consent c
                       WHERE c.team_id = $1 AND c.link_id = mailbox.id
                         AND c.user_id = mailbox.macro_id AND c.owner_kind = 'shared'
                         AND (c.enabled OR c.selected_enabled)
                       OFFSET 0 FOR SHARE
                   ) shared_consent ON TRUE
                   WHERE EXISTS (
                       SELECT 1
                       FROM (
                           SELECT primary_macro_id
                           FROM macro_user_links
                           WHERE link_id = mailbox.id AND child_macro_id = mailbox.macro_id
                           OFFSET 0
                       ) mul
                       JOIN LATERAL (
                           SELECT 1
                           FROM team_user tu
                           WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $1
                           OFFSET 0
                       ) tu ON TRUE
                   )"#,
                team
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            mailboxes.extend(shared);
        }
        Ok(mailboxes)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    pub(in crate::companies_repo) async fn read_mailbox_domains(
        conn: &mut PgConnection,
        team: Uuid,
        user: &str,
    ) -> Result<Vec<ConnectedMailboxDomain>, CrmError> {
        // Settings warnings must not wait for mailbox lifecycle or sync writes.
        sqlx::query_file_as!(
            ConnectedMailboxDomain,
            "src/companies_repo/email_privacy/mailbox_domains.sql",
            team,
            user
        )
        .fetch_all(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    async fn read_email_consent(
        conn: &mut PgConnection,
        team: Uuid,
        user: &str,
        link_id: Option<Uuid>,
        caller_is_admin: bool,
    ) -> Result<EmailContributionConsent, CrmError> {
        let mailbox = if let Some(target_link) = link_id {
            sqlx::query!(
                r#"SELECT l.id, l.email_address,
                          CASE
                              WHEN l.macro_id = $2 THEN
                                  COALESCE(
                                      c.owner_kind = 'member'
                                      AND (c.enabled OR c.selected_enabled),
                                      FALSE
                                  )
                              ELSE
                                  COALESCE(
                                      c.owner_kind = 'shared'
                                      AND (c.enabled OR c.selected_enabled)
                                      AND EXISTS (
                                          SELECT 1
                                          FROM (
                                              SELECT primary_macro_id
                                              FROM macro_user_links
                                              WHERE link_id = l.id AND child_macro_id = l.macro_id
                                              OFFSET 0
                                          ) mul
                                          JOIN LATERAL (
                                              SELECT 1
                                              FROM team_user tu
                                              WHERE tu.user_id = mul.primary_macro_id
                                                AND tu.team_id = $1
                                              OFFSET 0
                                          ) tu ON TRUE
                                      ),
                                      FALSE
                                  )
                          END AS "enabled!"
                   FROM email_links l
                   LEFT JOIN crm_email_consent c
                     ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = l.macro_id
                   WHERE l.id = $3 AND l.deleting_at IS NULL
                     AND l.disconnect_requested_at IS NULL AND NOT needs_reauth
                     AND (
                         l.macro_id = $2
                         OR (
                             EXISTS (
                                 SELECT 1 FROM promoted_shared_mailboxes p
                                 WHERE p.macro_id = l.macro_id
                             )
                             AND (
                                 EXISTS (
                                     SELECT 1 FROM macro_user_links mul
                                     WHERE mul.link_id = l.id
                                       AND mul.child_macro_id = l.macro_id
                                       AND mul.primary_macro_id = $2
                                 )
                                 OR (
                                     $4::boolean
                                     AND c.owner_kind = 'shared'
                                     AND (c.enabled OR c.selected_enabled)
                                     AND EXISTS (
                                         SELECT 1
                                         FROM (
                                             SELECT primary_macro_id
                                             FROM macro_user_links
                                             WHERE link_id = l.id AND child_macro_id = l.macro_id
                                             OFFSET 0
                                         ) mul
                                         JOIN LATERAL (
                                             SELECT 1
                                             FROM team_user tu
                                             WHERE tu.user_id = mul.primary_macro_id
                                               AND tu.team_id = $1
                                             OFFSET 0
                                         ) tu ON TRUE
                                     )
                                 )
                             )
                         )
                     )
                   LIMIT 1"#,
                team,
                user,
                target_link,
                caller_is_admin
            )
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .map(|m| (m.id, m.email_address, m.enabled))
        } else {
            sqlx::query!(
                r#"SELECT l.id, l.email_address,
                          COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "enabled!"
                   FROM email_links l
                   LEFT JOIN crm_email_consent c
                     ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = $2 AND c.owner_kind = 'member'
                   WHERE l.macro_id = $2 AND l.is_primary AND l.deleting_at IS NULL
                     AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                   ORDER BY COALESCE(c.enabled OR c.selected_enabled, FALSE) DESC, l.updated_at DESC, l.id DESC
                   LIMIT 1"#,
                team,
                user
            )
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .map(|m| (m.id, m.email_address, m.enabled))
        };
        let shared_link_ids = sqlx::query_scalar!(
            r#"SELECT link_id AS "link_id!" FROM (
                   SELECT c.link_id
                   FROM crm_email_consent c
                   JOIN email_links l
                     ON l.id = c.link_id AND l.macro_id = c.user_id
                    AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                   WHERE c.team_id = $1 AND c.owner_kind = 'member'
                     AND c.member_user_id = $2 AND c.user_id = $2
                     AND (c.enabled OR c.selected_enabled)
                   UNION
                   SELECT c.link_id
                   FROM macro_user_links mul
                   JOIN promoted_shared_mailboxes p ON p.macro_id = mul.child_macro_id
                   JOIN email_links l
                     ON l.id = mul.link_id AND l.macro_id = mul.child_macro_id
                    AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                   JOIN crm_email_consent c
                     ON c.team_id = $1 AND c.link_id = l.id
                    AND c.user_id = l.macro_id AND c.owner_kind = 'shared'
                    AND (c.enabled OR c.selected_enabled)
                   WHERE mul.primary_macro_id = $2
               ) shared
               ORDER BY link_id"#,
            team,
            user
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(EmailContributionConsent {
            enabled: mailbox.as_ref().is_some_and(|m| m.2),
            mailbox_link_id: mailbox.as_ref().map(|m| m.0),
            mailbox_email: mailbox.map(|m| m.1),
            shared_link_ids,
        })
    }

    /// Revoke any enrolled promoted shared inbox whose last team delegate just
    /// detached from `link`, recording the system withdrawal audit inside the
    /// caller's existing detach transaction so delegate removal and consent
    /// withdrawal stay atomic and owned by the CRM crate.
    ///
    /// Deliberately does not lock `crm_email_backfill_outbox`,
    /// `crm_email_policy_work`, or `crm_email_policy_previews`: callers hold
    /// `email_links FOR UPDATE` here, and outbox/history/preview workers recheck
    /// consent and live delegates. Also leaves `crm_email_teardown_queue`
    /// untouched (detach alone keeps records available for admin removal, while
    /// an earlier team departure keeps its queued teardown token).
    pub async fn revoke_orphaned_shared_consent_for_detached_link(
        conn: &mut PgConnection,
        link: Uuid,
        actor_macro_id: &str,
    ) -> Result<(), sqlx::Error> {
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
        .fetch_all(&mut *conn)
        .await?;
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
                actor_macro_id,
                Uuid::now_v7(),
                row.link_id,
                row.consent_incarnation,
                row.policy_version,
                row.active_rule_revision,
                details
            )
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    }

    // Persist only W3C context, never request data, across the outbox hop.
    pub(super) fn current_traceparent() -> Option<String> {
        let context = tracing::Span::current().context();
        if !context.span().span_context().is_valid() {
            return None;
        }
        let mut carrier = std::collections::HashMap::new();
        opentelemetry::global::get_text_map_propagator(|propagator| {
            propagator.inject_context(&context, &mut carrier);
        });
        carrier.remove("traceparent")
    }

    /// Writers take a shared lock; privacy changes take the exclusive lock.
    pub(super) async fn lock_email_privacy(
        conn: &mut PgConnection,
        team: Uuid,
        exclusive: bool,
    ) -> Result<(), CrmError> {
        let key = format!("crm-email:{team}");
        if exclusive {
            sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
                .execute(conn)
                .await
        } else {
            sqlx::query!(
                "SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))",
                key
            )
            .execute(conn)
            .await
        }
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Manual and CSV record creations take a shared lock; operations that
    /// introduce private records or mutate a private record's domain/address
    /// reservations take the exclusive lock before domain and row locks.
    ///
    /// Every writer that introduces private records onto a team (Trash restore,
    /// Team-to-Private visibility changes, and creating a record as Just me)
    /// MUST acquire exclusive [`Self::lock_email_privacy`] (`crm-email:{team}`)
    /// first and then exclusive [`Self::lock_private_records`]
    /// (`crm-private-records:{team}`): callers that hold `crm-email:{team}`
    /// across both `team_has_private_records` and transaction commit (such as
    /// `contact_update` and locked population writes) rely on that lock to keep
    /// a `false` probe valid through commit, while unlocked preflight reads
    /// revalidate under `crm-email:{team}` before writing. Team Trash restores,
    /// mailbox teardowns, merges, and email-policy edits never take
    /// `crm-private-records:{team}` when no private records are involved, so
    /// creations never queue behind `crm-email:{team}` holders when private
    /// records are off.
    pub(crate) async fn lock_private_records(
        conn: &mut PgConnection,
        team: Uuid,
        exclusive: bool,
    ) -> Result<(), CrmError> {
        let key = format!("crm-private-records:{team}");
        if exclusive {
            sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
                .execute(conn)
                .await
        } else {
            sqlx::query!(
                "SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))",
                key
            )
            .execute(conn)
            .await
        }
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Partial-index presence probe (`crm_companies_private_team_record_idx`
    /// and `crm_contacts_private_team_record_idx`) checking whether `team`
    /// holds any private company or contact.
    pub(crate) async fn team_has_private_records(
        conn: &mut PgConnection,
        team: Uuid,
    ) -> Result<bool, CrmError> {
        sqlx::query_scalar!(
            r#"SELECT crm_email_team_has_private_records($1) AS "has!""#,
            team,
        )
        .fetch_one(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Whether the mailbox may contribute this address at all: a live consented
    /// mailbox (member primary/secondary or promoted shared inbox with a live team
    /// delegate), consent (in a queued worker's exact generation), an unblocked
    /// domain, not one of the owner's own addresses or internal domains, and for
    /// a selected mailbox an address its rules select. It reads no message history.
    async fn admitted(
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        email: &str,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
    ) -> Result<bool, CrmError> {
        use crm_core::email_policy_work::EmailHistoryAuthority;
        let email = email.to_ascii_lowercase();
        let check_own_domain = email
            .split_once('@')
            .is_some_and(|(_, domain)| !is_personal_email_domain(domain));
        let (incarnation, version) = match authority {
            Some(EmailHistoryAuthority::Policy(generation)) => (
                Some(generation.consent_incarnation),
                Some(generation.policy_version),
            ),
            None | Some(EmailHistoryAuthority::Legacy) => (None, None),
        };
        sqlx::query_file_scalar!(
            "src/companies_repo/email_privacy/admission.sql",
            team,
            link,
            email,
            authority.is_some(),
            incarnation,
            version,
            check_own_domain
        )
        .fetch_one(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(
        name = "crm.email_eligibility",
        skip_all,
        fields(team_id = %team, link_id = %link),
        err
    )]
    pub(super) async fn eligible_interactions_with_authority(
        &self,
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        email: &str,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
    ) -> Result<Option<EligibleInteractions>, CrmError> {
        // All callers own a transaction. Bound the address history scan on
        // both admission and the write-time recheck, including worker pools
        // that have no default statement timeout.
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        // Reject stale work cheaply, without a mailbox row lock. Sync commits
        // need that row while this potentially long address-history scan runs.
        if !Self::admitted(conn, team, link, email, authority).await? {
            return Ok(None);
        }
        let row = sqlx::query_file!(
            "src/companies_repo/email_privacy/interactions.sql",
            team,
            link,
            email
        )
        .fetch_one(&mut *conn)
        .instrument(tracing::info_span!("crm.email_interaction_scan"))
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let (
            mut first_at,
            mut last_at,
            mut is_sent,
            mut first_message,
            mut first_thread,
            mut first_contact,
            mut last_message,
            mut last_thread,
            mut last_contact,
            mut last_is_sent,
        ) = match (
            row.first_at,
            row.last_at,
            row.is_sent,
            row.first_message_id,
            row.first_thread_id,
            row.first_contact_id,
            row.last_message_id,
            row.last_thread_id,
            row.last_contact_id,
            row.last_is_sent,
        ) {
            (
                Some(first_at),
                Some(last_at),
                Some(is_sent),
                Some(first_message),
                Some(first_thread),
                Some(first_contact),
                Some(last_message),
                Some(last_thread),
                Some(last_contact),
                Some(last_is_sent),
            ) => (
                first_at,
                last_at,
                is_sent,
                first_message,
                first_thread,
                first_contact,
                last_message,
                last_thread,
                last_contact,
                last_is_sent,
            ),
            _ => return Ok(None),
        };

        #[cfg(test)]
        if let Some(gate) = &self.after_eligible_scan {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }

        // In READ COMMITTED this recheck sees lifecycle changes committed
        // during the scan. Writers retain their privacy/contact advisory locks
        // across both phases, then keep these row locks through the CRM writes.
        let downgraded_shared_admin = match Self::lock_population_authority(
            conn,
            team,
            link,
            email,
            authority,
            row.requires_shared_admin_delegate,
        )
        .await?
        {
            AuthorityLock::Denied => return Ok(None),
            AuthorityLock::Granted {
                downgraded_shared_admin,
            } => downgraded_shared_admin,
        };
        if downgraded_shared_admin {
            // The unlocked scan observed an admin shared-inbox delegate while the
            // active selected-mode policy referenced hidden contacts/companies,
            // and only non-admin delegate(s) remain under the held mailbox locks.
            // Re-evaluate interactions once under the member-role visibility floor.
            let rescanned = sqlx::query_file!(
                "src/companies_repo/email_privacy/interactions.sql",
                team,
                link,
                email
            )
            .fetch_one(&mut *conn)
            .instrument(tracing::info_span!("crm.email_interaction_rescan"))
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            let (
                Some(r_first_at),
                Some(r_last_at),
                Some(r_is_sent),
                Some(r_first_message),
                Some(r_first_thread),
                Some(r_first_contact),
                Some(r_last_message),
                Some(r_last_thread),
                Some(r_last_contact),
                Some(r_last_is_sent),
            ) = (
                rescanned.first_at,
                rescanned.last_at,
                rescanned.is_sent,
                rescanned.first_message_id,
                rescanned.first_thread_id,
                rescanned.first_contact_id,
                rescanned.last_message_id,
                rescanned.last_thread_id,
                rescanned.last_contact_id,
                rescanned.last_is_sent,
            )
            else {
                return Ok(None);
            };
            first_at = r_first_at;
            last_at = r_last_at;
            is_sent = r_is_sent;
            first_message = r_first_message;
            first_thread = r_first_thread;
            first_contact = r_first_contact;
            last_message = r_last_message;
            last_thread = r_last_thread;
            last_contact = r_last_contact;
            last_is_sent = r_last_is_sent;
        }
        // A provider deletion may have committed during the unlocked scan.
        // Validate only its two scalar witnesses by primary key. A changed
        // witness defers the job, so its next scan also runs without this lock.
        let witnesses_valid = sqlx::query_file_scalar!(
            "src/companies_repo/email_privacy/witnesses.sql",
            link,
            email,
            first_message,
            first_thread,
            first_at,
            is_sent,
            first_contact,
            last_message,
            last_thread,
            last_at,
            last_is_sent,
            last_contact
        )
        .fetch_one(&mut *conn)
        .instrument(tracing::info_span!("crm.email_history_witnesses"))
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if !witnesses_valid {
            return Err(CrmError::Contended);
        }
        Ok(Some(EligibleInteractions {
            first_at,
            last_at,
            is_sent,
        }))
    }

    #[tracing::instrument(
        name = "crm.email_authority_recheck",
        skip_all,
        fields(team_id = %team, link_id = %link),
        err
    )]
    async fn lock_population_authority(
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        email: &str,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
        prefer_shared_admin_delegate: bool,
    ) -> Result<AuthorityLock, CrmError> {
        let email = email.to_ascii_lowercase();
        let check_own_domain = email
            .split_once('@')
            .is_some_and(|(_, domain)| !is_personal_email_domain(domain));
        // Preserve global team_user -> email_links -> crm_email_consent lock
        // order so population cannot deadlock with team_user deletion or
        // mailbox detach, while holding a live member/delegate team_user lock
        // and mailbox lock through the CRM write.
        let Some(owner_macro_id) = sqlx::query_scalar!(
            "SELECT macro_id FROM email_links WHERE id = $1 AND deleting_at IS NULL AND disconnect_requested_at IS NULL AND NOT needs_reauth",
            link
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        else {
            return Ok(AuthorityLock::Denied);
        };
        let member_locked = sqlx::query_scalar!(
            "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id = $2 FOR SHARE",
            team,
            owner_macro_id
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .is_some();
        let (owner_kind, downgraded_shared_admin) = if member_locked {
            let live = sqlx::query_scalar!(
                r#"SELECT id FROM email_links
                   WHERE id = $1 AND macro_id = $2
                     AND deleting_at IS NULL AND disconnect_requested_at IS NULL AND NOT needs_reauth
                   FOR SHARE"#,
                link,
                owner_macro_id
            )
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .is_some();
            if !live {
                return Ok(AuthorityLock::Denied);
            }
            ("member", false)
        } else {
            let mut locked_shared = false;
            let mut locked_is_admin = false;
            for _attempt in 0..4 {
                sqlx::query!("SAVEPOINT crm_pop_delegate")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                let Some(delegate_row) = sqlx::query!(
                    r#"SELECT tu.user_id,
                              (tu.team_role IN ('owner', 'admin')) AS "is_admin!"
                       FROM promoted_shared_mailboxes p
                       JOIN macro_user_links mul
                         ON mul.link_id = $3 AND mul.child_macro_id = p.macro_id
                       JOIN team_user tu
                         ON tu.team_id = $1 AND tu.user_id = mul.primary_macro_id
                       WHERE p.macro_id = $2
                       ORDER BY
                         CASE WHEN $4::boolean AND tu.team_role IN ('owner', 'admin') THEN 0 ELSE 1 END,
                         tu.user_id
                       LIMIT 1
                       FOR SHARE OF tu
                       FOR KEY SHARE OF p"#,
                    team,
                    owner_macro_id,
                    link,
                    prefer_shared_admin_delegate,
                )
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
                else {
                    sqlx::query!("RELEASE SAVEPOINT crm_pop_delegate")
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    return Ok(AuthorityLock::Denied);
                };
                let link_live = sqlx::query_scalar!(
                    r#"SELECT id
                       FROM email_links
                       WHERE id = $1 AND macro_id = $2
                         AND deleting_at IS NULL AND disconnect_requested_at IS NULL AND NOT needs_reauth
                       FOR SHARE"#,
                    link,
                    owner_macro_id,
                )
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
                .is_some();
                if !link_live {
                    sqlx::query!("RELEASE SAVEPOINT crm_pop_delegate")
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    return Ok(AuthorityLock::Denied);
                }
                // Check delegation in a fresh statement snapshot after email_links
                // FOR SHARE is granted so a detach that committed during the lock
                // wait triggers a retry onto a live delegate's team_user lock.
                let delegate_attached = sqlx::query_scalar!(
                    r#"SELECT EXISTS (
                           SELECT 1 FROM macro_user_links mul
                           WHERE mul.link_id = $1 AND mul.child_macro_id = $2
                             AND mul.primary_macro_id = $3
                       ) AS "delegate_attached!""#,
                    link,
                    owner_macro_id,
                    delegate_row.user_id,
                )
                .fetch_one(&mut *conn)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if delegate_attached {
                    sqlx::query!("RELEASE SAVEPOINT crm_pop_delegate")
                        .execute(&mut *conn)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    locked_shared = true;
                    locked_is_admin = delegate_row.is_admin;
                    break;
                }
                sqlx::query!("ROLLBACK TO SAVEPOINT crm_pop_delegate")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                sqlx::query!("RELEASE SAVEPOINT crm_pop_delegate")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            }
            if !locked_shared {
                return Err(CrmError::Contended);
            }
            ("shared", prefer_shared_admin_delegate && !locked_is_admin)
        };
        // Consent can change while waiting for the mailbox guard; use a new
        // statement snapshot, including the queued worker's exact generation.
        let (check_authority, incarnation, version) = match authority {
            Some(crm_core::email_policy_work::EmailHistoryAuthority::Legacy) => (true, None, None),
            Some(crm_core::email_policy_work::EmailHistoryAuthority::Policy(g)) => {
                (true, Some(g.consent_incarnation), Some(g.policy_version))
            }
            None => (false, None, None),
        };
        // Fold the retained grant and own-address/own-domain guard into the
        // locked consent probe without an extra per-contact database round trip.
        let consented = sqlx::query_scalar!(
            r#"SELECT c.link_id FROM crm_email_consent c
               WHERE c.team_id = $1 AND c.link_id = $2
                 AND c.user_id = $3 AND c.owner_kind = $4
                 AND (c.enabled OR c.selected_enabled)
                 AND (NOT $6::boolean OR (
                     c.consent_incarnation IS NOT DISTINCT FROM $7
                     AND (($7::uuid IS NULL AND c.mode = 'all' AND c.enabled)
                          OR c.policy_version = $8)
                 ))
                 AND NOT crm_email_domain_blocked($1, c.user_id, split_part($5, '@', 2))
                 AND NOT EXISTS (
                     SELECT 1 FROM email_links own
                     WHERE own.macro_id = $3
                       AND own.deleting_at IS NULL
                       AND own.disconnect_requested_at IS NULL
                       AND (own.is_primary OR NOT own.needs_reauth)
                       AND (
                           lower(own.email_address) = $5
                           OR (
                               $9::boolean
                               AND lower(split_part(own.email_address, '@', 2)) = split_part($5, '@', 2)
                               AND (
                                   own.id = $2
                                   OR own.is_primary
                                   OR EXISTS (
                                       SELECT 1 FROM crm_email_consent c_own
                                       WHERE c_own.team_id = $1 AND c_own.link_id = own.id
                                         AND (c_own.enabled OR c_own.selected_enabled)
                                   )
                               )
                           )
                       )
                 )
               FOR SHARE OF c"#,
            team,
            link,
            owner_macro_id,
            owner_kind,
            email,
            check_authority,
            incarnation,
            version,
            check_own_domain
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .is_some();
        if consented {
            Ok(AuthorityLock::Granted {
                downgraded_shared_admin,
            })
        } else {
            Ok(AuthorityLock::Denied)
        }
    }
}

enum AuthorityLock {
    Denied,
    Granted { downgraded_shared_admin: bool },
}

impl EmailPrivacyRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(skip_all, fields(team_id = %team, link_id = ?link_id), err)]
    async fn email_consent(
        &self,
        team: Uuid,
        user: &str,
        link_id: Option<Uuid>,
    ) -> Result<EmailContributionConsent, CrmError> {
        self.email_consent_for_caller(team, user, link_id, false)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, link_id = ?link_id), err)]
    async fn email_consent_for_caller(
        &self,
        team: Uuid,
        user: &str,
        link_id: Option<Uuid>,
        caller_is_admin: bool,
    ) -> Result<EmailContributionConsent, CrmError> {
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
        let consent =
            Self::read_email_consent(&mut tx, team, user, link_id, caller_is_admin).await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(consent)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, link_id = ?link_id), err)]
    async fn resolve_email_mailbox(
        &self,
        team: Uuid,
        caller: &str,
        link_id: Option<Uuid>,
    ) -> Result<Option<EmailMailboxTarget>, CrmError> {
        let Some(target_link) = link_id else {
            let row = sqlx::query!(
                r#"WITH default_link AS (
                       SELECT id FROM (
                           SELECT l.id,
                                  CASE WHEN COALESCE(c.enabled OR c.selected_enabled, FALSE) THEN 0 ELSE 2 END AS prio,
                                  l.updated_at AS ts
                           FROM email_links l
                           LEFT JOIN crm_email_consent c
                             ON c.team_id = $1 AND c.link_id = l.id
                            AND c.user_id = $2 AND c.owner_kind = 'member'
                           WHERE l.macro_id = $2 AND l.is_primary
                             AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
                           UNION ALL
                           SELECT c.link_id AS id,
                                  CASE WHEN (c.enabled OR c.selected_enabled) THEN 1 ELSE 3 END AS prio,
                                  c.updated_at AS ts
                           FROM crm_email_consent c
                           JOIN email_links l ON l.id = c.link_id AND l.is_primary
                           WHERE c.team_id = $1
                             AND c.member_user_id = $2 AND c.user_id = $2
                             AND c.owner_kind = 'member'
                       ) cand
                       ORDER BY prio ASC, ts DESC, id DESC
                       LIMIT 1
                   )
                   SELECT l.id AS link_id, l.macro_id AS owner_id, l.email_address, l.is_primary,
                          (l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) AS "connected!",
                          COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "actively_sharing!",
                          (c.link_id IS NOT NULL) AS "has_consent_row!"
                   FROM default_link
                   JOIN email_links l ON l.id = default_link.id AND l.macro_id = $2
                   LEFT JOIN crm_email_consent c
                     ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = l.macro_id AND c.owner_kind = 'member'
                   LIMIT 1"#,
                team,
                caller
            )
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(row.map(|r| EmailMailboxTarget {
                link_id: r.link_id,
                owner_id: r.owner_id,
                owner_kind: EmailConsentOwnerKind::Member,
                email_address: r.email_address,
                is_primary: r.is_primary,
                connected: r.connected,
                caller_connected: true,
                actively_sharing: r.actively_sharing,
                has_consent_row: r.has_consent_row,
            }));
        };
        let row = sqlx::query!(
            r#"SELECT l.id AS link_id, l.macro_id AS owner_id, l.email_address,
                      CASE WHEN p.macro_id IS NOT NULL THEN 'shared' ELSE 'member' END AS "owner_kind!",
                      (p.macro_id IS NULL AND l.is_primary) AS "is_primary!",
                      (l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) AS "connected!",
                      CASE
                          WHEN p.macro_id IS NULL THEN (l.macro_id = $2)
                          ELSE EXISTS (
                              SELECT 1 FROM macro_user_links mul
                              WHERE mul.link_id = l.id AND mul.child_macro_id = l.macro_id AND mul.primary_macro_id = $2
                          )
                      END AS "caller_connected!",
                      COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "actively_sharing!",
                      (c.link_id IS NOT NULL) AS "has_consent_row!"
               FROM email_links l
               LEFT JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = l.macro_id
                AND c.owner_kind = CASE WHEN p.macro_id IS NOT NULL THEN 'shared' ELSE 'member' END
               WHERE l.id = $3
                 AND (
                     (p.macro_id IS NULL AND l.macro_id = $2)
                     OR (
                         p.macro_id IS NOT NULL
                         AND (
                             c.link_id IS NOT NULL
                             OR EXISTS (
                                 SELECT 1 FROM macro_user_links mul
                                 WHERE mul.link_id = l.id AND mul.child_macro_id = l.macro_id AND mul.primary_macro_id = $2
                             )
                         )
                     )
                 )"#,
            team,
            caller,
            target_link
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        row.map(|r| {
            Ok(EmailMailboxTarget {
                link_id: r.link_id,
                owner_id: r.owner_id,
                owner_kind: EmailConsentOwnerKind::from_db_str(&r.owner_kind)?,
                email_address: r.email_address,
                is_primary: r.is_primary,
                connected: r.connected,
                caller_connected: r.caller_connected,
                actively_sharing: r.actively_sharing,
                has_consent_row: r.has_consent_row,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, thread_id = ?thread_id), err)]
    async fn excluded_email_threads(
        &self,
        team: Uuid,
        user: &str,
        after: Option<Uuid>,
        thread_id: Option<uuid::Uuid>,
    ) -> Result<ExcludedEmailThreads, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        // An exact lookup drives the header without scanning the member's pages.
        let mut threads = if let Some(thread_id) = thread_id {
            sqlx::query_as!(
                ExcludedEmailThread,
                r#"SELECT e.thread_id, e.link_id, message.subject
                   FROM crm_email_thread_exclusions e
                   JOIN email_links l ON l.id = e.link_id AND l.macro_id = $2
                   LEFT JOIN LATERAL (
                       SELECT subject FROM email_messages WHERE thread_id = e.thread_id
                       ORDER BY internal_date_ts DESC LIMIT 1
                   ) message ON TRUE
                   WHERE e.team_id = $1 AND e.user_id = $2 AND e.thread_id = $3"#,
                team,
                user,
                thread_id
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
        } else {
            // Page the member's indexed exceptions before loading thread metadata.
            sqlx::query_as!(
                ExcludedEmailThread,
                r#"SELECT e.thread_id, e.link_id, message.subject
               FROM (
                   SELECT thread_id, link_id FROM crm_email_thread_exclusions
                   WHERE team_id = $1 AND user_id = $2
                     AND thread_id > COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid)
                   ORDER BY thread_id LIMIT 51
               ) e
               JOIN email_links l ON l.id = e.link_id AND l.macro_id = $2
               LEFT JOIN LATERAL (
                   SELECT subject FROM email_messages WHERE thread_id = e.thread_id
                   ORDER BY internal_date_ts DESC LIMIT 1
               ) message ON TRUE
               ORDER BY e.thread_id"#,
                team,
                user,
                after
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
        };
        let next_cursor = if threads.len() > 50 {
            threads.truncate(50);
            threads.last().map(|thread| thread.thread_id)
        } else {
            None
        };
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(ExcludedEmailThreads {
            threads,
            next_cursor,
        })
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn contribution_mailbox(
        &self,
        team: Uuid,
        user: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        sqlx::query_as!(
            EmailContributionMailbox,
            r#"SELECT l.id AS link_id, l.email_address FROM crm_email_consent c
               JOIN email_links l
                 ON l.id = c.link_id AND l.macro_id = c.user_id
                AND l.is_primary AND l.deleting_at IS NULL
               JOIN team_user tu ON tu.team_id = c.team_id AND tu.user_id = c.user_id
               WHERE c.team_id = $1 AND c.owner_kind = 'member'
                 AND c.member_user_id = $2 AND c.user_id = $2
                 AND (c.enabled OR c.selected_enabled)
               ORDER BY (l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) DESC, l.updated_at DESC, l.id DESC
               LIMIT 1"#,
            team,
            user
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn may_contribute_contact(
        &self,
        team: Uuid,
        link: Uuid,
        email: &str,
    ) -> Result<bool, CrmError> {
        // Admission only. The population transaction scans the address
        // history once, after skipping a job that would change nothing: one
        // job is queued per message, so most of a busy contact's jobs are
        // duplicates that need no history at all.
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::admitted(&mut conn, team, link, &email.to_ascii_lowercase(), None).await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn email_privacy(
        &self,
        team: Uuid,
        user: &str,
    ) -> Result<EmailPrivacySettings, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let consent = Self::read_email_consent(&mut tx, team, user, None, false).await?;
        let own_mailbox_rows = sqlx::query!(
            r#"SELECT l.id AS link_id, l.email_address, l.is_primary,
                      COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "enabled!",
                      COALESCE(c.mode, 'all') AS "mode!"
               FROM email_links l
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = l.macro_id AND c.owner_kind = 'member'
               WHERE l.macro_id = $2 AND l.deleting_at IS NULL
                 AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
               ORDER BY l.is_primary DESC, lower(l.email_address), l.id"#,
            team,
            user
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let mut own_mailboxes = Vec::with_capacity(own_mailbox_rows.len());
        for row in own_mailbox_rows {
            let mode: EmailContributionMode =
                serde_json::from_value(serde_json::Value::String(row.mode))
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            own_mailboxes.push(EmailPrivacyMailbox {
                link_id: row.link_id,
                email_address: row.email_address,
                is_primary: row.is_primary,
                enabled: row.enabled,
                mode,
                can_enable: row.is_primary,
            });
        }
        let shared_rows = sqlx::query!(
            r#"WITH visible_shared AS (
                   SELECT c.link_id
                   FROM (
                       SELECT link_id, user_id
                       FROM crm_email_consent
                       WHERE team_id = $1 AND owner_kind = 'shared'
                         AND (enabled OR selected_enabled)
                       OFFSET 0
                   ) c
                   CROSS JOIN LATERAL (
                       SELECT l.id, l.macro_id
                       FROM email_links l
                       JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                       WHERE l.id = c.link_id AND l.macro_id = c.user_id
                         AND l.deleting_at IS NULL
                       OFFSET 0
                   ) l
                   WHERE EXISTS (
                       SELECT 1
                       FROM (
                           SELECT primary_macro_id
                           FROM macro_user_links
                           WHERE link_id = l.id AND child_macro_id = l.macro_id
                           OFFSET 0
                       ) mul
                       JOIN LATERAL (
                           SELECT 1
                           FROM team_user tu
                           WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $1
                           OFFSET 0
                       ) tu ON TRUE
                   )
                   UNION
                   SELECT mul.link_id
                   FROM (
                       SELECT link_id, child_macro_id
                       FROM macro_user_links
                       WHERE primary_macro_id = $2
                       OFFSET 0
                   ) mul
                   JOIN promoted_shared_mailboxes p ON p.macro_id = mul.child_macro_id
                   JOIN email_links l
                     ON l.id = mul.link_id AND l.macro_id = mul.child_macro_id
                    AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
               )
               SELECT l.id AS link_id, l.email_address,
                      COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "enabled!",
                      COALESCE(c.mode, 'all') AS "mode!",
                      EXISTS (
                          SELECT 1 FROM macro_user_links mul
                          WHERE mul.link_id = l.id AND mul.child_macro_id = l.macro_id
                            AND mul.primary_macro_id = $2
                      ) AS "is_connected!"
               FROM visible_shared vs
               CROSS JOIN LATERAL (
                   SELECT id, email_address, macro_id
                   FROM email_links
                   WHERE id = vs.link_id
                   OFFSET 0
               ) l
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id
                AND c.user_id = l.macro_id AND c.owner_kind = 'shared'
               ORDER BY lower(l.email_address), l.id"#,
            team,
            user
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let mut shared_inboxes = Vec::with_capacity(shared_rows.len());
        for row in shared_rows {
            let mode: EmailContributionMode =
                serde_json::from_value(serde_json::Value::String(row.mode))
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            shared_inboxes.push(SharedInboxPrivacy {
                link_id: row.link_id,
                email_address: row.email_address,
                enabled: row.enabled,
                mode,
                is_connected: row.is_connected,
                can_manage: false,
                can_stop: false,
            });
        }
        // The company team predicate lets the partial disabled-company index
        // drive this reload, including after an individual thread toggle.
        // The materialized CTE keeps it in charge: unfenced, fresh statistics
        // read every team's sync-off companies through the all-teams index,
        // and joining domains by team let stale statistics loop over the
        // team's whole domain list for each of them.
        let team_domains = sqlx::query_scalar!(
            r#"WITH sync_off AS MATERIALIZED (
                   SELECT id FROM crm_companies
                   WHERE team_id = $1 AND NOT email_sync
                     AND (visibility = 'team' OR user_id = $2)
               )
               SELECT b.domain AS "domain!" FROM crm_blocked_domains b
               WHERE b.team_id = $1
                 AND (
                     b.archive_company_id IS NULL
                     OR EXISTS (
                         SELECT 1
                         FROM (
                             SELECT id, team_id, visibility, user_id
                             FROM crm_companies
                             WHERE id = b.archive_company_id
                             OFFSET 0
                         ) c
                         WHERE c.team_id = $1
                           AND (c.visibility = 'team' OR c.user_id = $2)
                     )
                 )
               UNION SELECT lower(d.domain) FROM sync_off JOIN crm_domains d ON d.company_id = sync_off.id
               ORDER BY 1"#,
            team,
            user,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        // Legacy archives retain their exclusions until restored. New
        // archives preserve email and do not own list entries.
        // Keep `NOT email_sync` and
        // `d.team_id` out: either lets the planner read past the team's
        // archived companies.
        let archived_team_domains = sqlx::query!(
            r#"SELECT lower(d.domain) AS "domain!", c.id AS company_id FROM crm_companies c
               JOIN crm_domains d ON d.company_id = c.id
               WHERE c.team_id = $1 AND c.hidden AND NOT c.archive_preserves_email
                 AND (c.visibility = 'team' OR c.user_id = $2)"#,
            team,
            user,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .into_iter()
        .map(|row| (row.domain, row.company_id))
        .collect();
        let personal_domains = sqlx::query_scalar!(
            "SELECT domain FROM crm_personal_email_blocklist WHERE team_id = $1 AND user_id = $2 ORDER BY domain", team, user
        ).fetch_all(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let mailboxes = Self::read_mailbox_domains(&mut tx, team, user).await?;
        let team_domain_warnings =
            mailbox_domains::warnings(&team_domains, EmailBlockScope::Team, &mailboxes);
        let personal_domain_warnings =
            mailbox_domains::warnings(&personal_domains, EmailBlockScope::Personal, &mailboxes);
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(EmailPrivacySettings {
            enabled: consent.enabled,
            mailbox_link_id: consent.mailbox_link_id,
            mailbox_email: consent.mailbox_email,
            team_domains,
            personal_domains,
            team_domain_warnings,
            personal_domain_warnings,
            archived_team_domains,
            can_remove_team_domains: false,
            multi_inbox_available: false,
            mailboxes: own_mailboxes,
            shared_inboxes,
        })
    }

    async fn change_email_privacy(
        &self,
        team: Uuid,
        user: &str,
        actor: &EmailPolicyActor,
        change: EmailPrivacyChange,
    ) -> Result<(), CrmError> {
        self.change_email_privacy_with_options(
            team,
            user,
            actor,
            EmailPrivacyWriteOptions::default(),
            change,
        )
        .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, thread_id = tracing::field::Empty), err)]
    async fn change_email_privacy_with_options(
        &self,
        team: Uuid,
        user: &str,
        actor: &EmailPolicyActor,
        options: EmailPrivacyWriteOptions,
        change: EmailPrivacyChange,
    ) -> Result<(), CrmError> {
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
        let mut backfill_team = false;
        let mut backfill_user = false;
        let mut backfill_link: Option<Uuid> = None;
        match change {
            EmailPrivacyChange::SetThreadExclusion {
                thread_id,
                excluded,
            } => {
                tracing::Span::current().record("thread_id", tracing::field::display(thread_id));
                // Even clearing an exception requires ownership. Lock the live
                // mailbox and membership before the thread, matching lifecycle
                // writers; no caller can supply another contributor's identity.
                let link = sqlx::query_scalar!(
                    r#"SELECT l.id FROM email_links l
                       JOIN team_user member ON member.user_id = l.macro_id AND member.team_id = $1
                       WHERE l.macro_id = $2 AND l.deleting_at IS NULL
                         AND l.id = (SELECT link_id FROM email_threads WHERE id = $3)
                       FOR SHARE OF l FOR KEY SHARE OF member"#,
                    team,
                    user,
                    thread_id
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
                .ok_or_else(|| {
                    CrmError::InvalidRequest("select a thread in your own mailbox".into())
                })?;
                let owned = sqlx::query_scalar!(
                    "SELECT id FROM email_threads WHERE id = $1 AND link_id = $2 FOR KEY SHARE",
                    thread_id,
                    link
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if owned.is_none() {
                    return Err(CrmError::InvalidRequest(
                        "select a thread in your own mailbox".into(),
                    ));
                }
                if excluded {
                    sqlx::query!(
                        "INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
                        team, user, link, thread_id
                    ).execute(&mut *tx).await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                } else {
                    let removed = sqlx::query!(
                        "DELETE FROM crm_email_thread_exclusions WHERE team_id = $1 AND user_id = $2 AND thread_id = $3 AND link_id = $4",
                        team, user, thread_id, link
                    ).execute(&mut *tx).await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    if removed.rows_affected() > 0 {
                        // The exception also hid the conversation's copies in
                        // the owner's other mailboxes.
                        backfill_user = true;
                    }
                }
            }
            EmailPrivacyChange::SetConsent {
                enabled: false,
                link_id,
            } => {
                // Withdrawal is independent of the current connection state.
                // Resolve the target link unlocked first, then lock caller's
                // team_user row FOR SHARE and email_links FOR KEY SHARE before
                // crm_email_consent FOR NO KEY UPDATE so inserting into
                // crm_email_policy_audit (FKs -> team_user and email_links)
                // preserves canonical team_user -> email_links -> consent order
                // and blocks concurrent admin role demotion or 40P01 deadlocks.
                let caller_role = sqlx::query_scalar!(
                    r#"SELECT team_role IN ('admin', 'owner') AS "admin!"
                       FROM team_user WHERE team_id = $1 AND user_id = $2 FOR SHARE"#,
                    team,
                    user
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                let resolved_link = match link_id {
                    Some(target_link) => Some(target_link),
                    None => {
                        let active_primaries = sqlx::query_scalar!(
                            r#"SELECT count(*) AS "count!"
                               FROM crm_email_consent c
                               JOIN email_links l ON l.id = c.link_id AND l.is_primary
                               WHERE c.team_id = $1
                                 AND c.member_user_id = $2
                                 AND c.user_id = $2
                                 AND c.owner_kind = 'member'
                                 AND (c.enabled OR c.selected_enabled)"#,
                            team,
                            user
                        )
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        if active_primaries > 1 {
                            return Err(CrmError::InvalidRequest(
                                "specify link_id when multiple primary mailboxes are sharing"
                                    .into(),
                            ));
                        }
                        sqlx::query_scalar!(
                            r#"SELECT c.link_id
                               FROM crm_email_consent c
                               JOIN email_links l ON l.id = c.link_id AND l.is_primary
                               WHERE c.team_id = $1
                                 AND c.member_user_id = $2
                                 AND c.user_id = $2
                                 AND c.owner_kind = 'member'
                               ORDER BY (c.enabled OR c.selected_enabled) DESC,
                                        (l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) DESC,
                                        l.updated_at DESC,
                                        c.link_id DESC
                               LIMIT 1"#,
                            team,
                            user
                        )
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?
                    }
                };
                if let Some(target_link) = resolved_link {
                    sqlx::query!(
                        "SELECT id FROM email_links WHERE id = $1 FOR KEY SHARE",
                        target_link
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                }
                let target_row = if let Some(target_link) = resolved_link {
                    sqlx::query!(
                        r#"SELECT link_id, user_id, owner_kind, policy_version
                           FROM crm_email_consent
                           WHERE team_id = $1 AND link_id = $2
                           FOR NO KEY UPDATE"#,
                        team,
                        target_link
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?
                    .map(|r| (r.link_id, r.user_id, r.owner_kind, r.policy_version))
                } else {
                    None
                };
                if let Some((target_link, owner_id, owner_kind, before)) = target_row {
                    if owner_kind == "shared" {
                        if !options.caller_is_admin || caller_role != Some(true) {
                            return Err(CrmError::SettingsAdminRequired);
                        }
                    } else if owner_id != user {
                        return Err(CrmError::AccessDenied);
                    }
                    let stopped = sqlx::query!(
                        r#"UPDATE crm_email_consent SET enabled = FALSE, updated_at = now()
                           WHERE team_id = $1 AND link_id = $2
                             AND (enabled OR selected_enabled)
                           RETURNING link_id, user_id, owner_kind, consent_incarnation,
                                     policy_version, mode, active_rule_revision"#,
                        team,
                        target_link
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    // The history entry the policy API's withdrawal writes. The
                    // version moves only when sharing was on, so stopping again
                    // records nothing.
                    if let Some(stopped) = stopped
                        && stopped.policy_version != before
                    {
                        let action = serde_json::to_value(EmailPolicyAuditAction::Withdrawn)
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        let actor_kind = serde_json::to_value(actor.kind)
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        sqlx::query!(
                            r#"INSERT INTO crm_email_policy_audit
                               (team_id, user_id, owner_kind, actor_user_id, event_id, link_id,
                                consent_incarnation, policy_version, action, actor_kind,
                                agent_id, agent_session_id, previous_revision, next_revision, details)
                               VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                                       $9::jsonb #>> '{}', $10::jsonb #>> '{}',
                                       $11, $12, $13, $13, $14)"#,
                            team,
                            stopped.user_id,
                            stopped.owner_kind,
                            user,
                            Uuid::now_v7(),
                            stopped.link_id,
                            stopped.consent_incarnation,
                            stopped.policy_version,
                            action,
                            actor_kind,
                            actor.agent_id,
                            actor.session_id,
                            stopped.active_rule_revision,
                            serde_json::json!({ "mode": stopped.mode, "enabled": false, "consent_wording_version": 1 }),
                        )
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    }
                }
                // Do not wait for an outbox publisher holding its row lock
                // through a network request. It and its consumer recheck consent.
            }
            EmailPrivacyChange::SetConsent {
                enabled: true,
                link_id,
            } => {
                let link_id = link_id.ok_or_else(|| {
                    CrmError::InvalidRequest("select a connected mailbox to contribute".into())
                })?;
                if !Self::team_exists(&mut tx, &team).await? {
                    return Err(CrmError::CrmDisabledForTeam);
                }
                // Preserve global team_user -> email_links -> crm_email_consent
                // lock order and hold FOR SHARE on team_user so a concurrent
                // role demotion or departure cannot race with admission.
                let caller_is_admin = sqlx::query_scalar!(
                    r#"SELECT team_role IN ('admin', 'owner') AS "admin!"
                       FROM team_user WHERE team_id = $1 AND user_id = $2 FOR SHARE"#,
                    team,
                    user
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                // Serialize admission with mailbox lifecycle changes. Those
                // writers hold the mailbox row before revoking consent; do not
                // acquire this lock after touching the consent row.
                let Some(link_row) = sqlx::query!(
                    r#"SELECT id, macro_id, is_primary
                       FROM email_links
                       WHERE id = $1 AND deleting_at IS NULL
                         AND disconnect_requested_at IS NULL AND NOT needs_reauth
                       FOR SHARE"#,
                    link_id
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
                else {
                    return Err(CrmError::InvalidRequest(
                        "review your connected mailbox before contributing to CRM".into(),
                    ));
                };
                if link_row.macro_id == user {
                    if !link_row.is_primary && !options.allow_multi_inbox {
                        return Err(CrmError::MultiInboxUnavailable);
                    }
                    if caller_is_admin.is_none() {
                        return Err(CrmError::InvalidRequest(
                            "review your connected mailbox before contributing to CRM".into(),
                        ));
                    }
                    if link_row.is_primary {
                        let has_other_active_member_link = if options.allow_multi_inbox {
                            sqlx::query_scalar!(
                                r#"SELECT EXISTS (
                                       SELECT 1 FROM crm_email_consent
                                       WHERE team_id = $1
                                         AND member_user_id = $2
                                         AND user_id = $2
                                         AND link_id <> $3
                                         AND (enabled OR selected_enabled)
                                   ) AS "exists!""#,
                                team,
                                user,
                                link_id
                            )
                            .fetch_one(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?
                        } else {
                            false
                        };
                        if has_other_active_member_link {
                            // When a member already has another active mailbox in multi-inbox
                            // mode (e.g. dual-provider GMAIL + OUTLOOK primaries, or an opted-in
                            // secondary), initialize per-link policy identity so backfill runs
                            // through PopulateCrmPolicyPayload rather than single-link legacy
                            // PopulateCrmForUser.
                            Self::initialize_policy_identity(
                                &mut tx,
                                team,
                                user,
                                EmailConsentOwnerKind::Member,
                                link_id,
                            )
                            .await?;
                            sqlx::query!(
                                r#"UPDATE crm_email_consent SET enabled = TRUE, updated_at = now()
                                   WHERE team_id = $1 AND link_id = $2 AND user_id = $3 AND owner_kind = 'member'"#,
                                team,
                                link_id,
                                user
                            )
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        } else {
                            Self::clear_superseded_link_state(
                                &mut tx,
                                team,
                                link_id,
                                user,
                                EmailConsentOwnerKind::Member,
                            )
                            .await?;
                            if !options.allow_multi_inbox {
                                Self::clear_superseded_member_primary_state(
                                    &mut tx, team, link_id, user,
                                )
                                .await?;
                            }
                            let rows_affected = sqlx::query!(
                                r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled)
                                   VALUES ($1, $2, 'member', $3, TRUE)
                                   ON CONFLICT (team_id, link_id) DO UPDATE SET
                                     enabled = TRUE, updated_at = now()
                                   WHERE crm_email_consent.user_id = EXCLUDED.user_id
                                     AND crm_email_consent.owner_kind = EXCLUDED.owner_kind"#,
                                team,
                                user,
                                link_id
                            )
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?
                            .rows_affected();
                            if rows_affected == 0 {
                                return Err(CrmError::InvalidRequest(
                                    "connect your email before contributing to CRM".into(),
                                ));
                            }
                        }
                    } else {
                        // Secondary mailboxes always initialize modern consent identity so
                        // history schedules via the per-link policy work queue rather than
                        // the legacy per-user primary backfill payload.
                        Self::initialize_policy_identity(
                            &mut tx,
                            team,
                            user,
                            EmailConsentOwnerKind::Member,
                            link_id,
                        )
                        .await?;
                        sqlx::query!(
                            r#"UPDATE crm_email_consent SET enabled = TRUE, updated_at = now()
                               WHERE team_id = $1 AND link_id = $2 AND user_id = $3 AND owner_kind = 'member'"#,
                            team,
                            link_id,
                            user
                        )
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    }
                } else {
                    let promoted = sqlx::query_scalar!(
                        "SELECT macro_id FROM promoted_shared_mailboxes WHERE macro_id = $1 FOR KEY SHARE",
                        link_row.macro_id
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    if promoted.is_none() {
                        return Err(CrmError::InvalidRequest(
                            "review your connected mailbox before contributing to CRM".into(),
                        ));
                    }
                    if !options.caller_is_admin || caller_is_admin != Some(true) {
                        return Err(CrmError::SettingsAdminRequired);
                    }
                    let delegate = sqlx::query_scalar!(
                        r#"SELECT link_id FROM macro_user_links
                           WHERE link_id = $1 AND child_macro_id = $2 AND primary_macro_id = $3
                           FOR SHARE"#,
                        link_id,
                        link_row.macro_id,
                        user
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    if delegate.is_none() {
                        return Err(CrmError::SharedInboxAccessRequired);
                    }
                    if !options.allow_multi_inbox {
                        return Err(CrmError::MultiInboxUnavailable);
                    }
                    Self::initialize_policy_identity(
                        &mut tx,
                        team,
                        &link_row.macro_id,
                        EmailConsentOwnerKind::Shared,
                        link_id,
                    )
                    .await?;
                    sqlx::query!(
                        r#"UPDATE crm_email_consent
                           SET enabled = TRUE, updated_at = now()
                           WHERE team_id = $1 AND link_id = $2 AND user_id = $3 AND owner_kind = 'shared'"#,
                        team,
                        link_id,
                        link_row.macro_id
                    )
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                }
                sqlx::query!(
                    "DELETE FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
                    team,
                    link_id,
                )
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                backfill_link = Some(link_id);
            }
            EmailPrivacyChange::AddDomain { scope, domain } => {
                let mailboxes =
                    Self::lock_mailbox_domains(&mut tx, team, Some(user), scope).await?;
                mailbox_domains::validate(&domain, scope, &mailboxes)?;
                match scope {
                    EmailBlockScope::Team => {
                        sqlx::query!("INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, $2) ON CONFLICT (team_id, domain) DO UPDATE SET archive_company_id = NULL, removal_id = NULL", team, domain)
                            .execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    }
                    EmailBlockScope::Personal => {
                        sqlx::query!("INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING", team, user, domain)
                            .execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    }
                }
            }
            EmailPrivacyChange::RemoveDomain { scope, domain } => {
                match scope {
                    EmailBlockScope::Team => {
                        let hidden = sqlx::query_scalar!(
                            r#"SELECT EXISTS (
                               SELECT 1 FROM (
                                   SELECT team_id, hidden, archive_preserves_email, visibility, user_id FROM crm_companies
                                   WHERE id = (SELECT company_id FROM crm_domains
                                               WHERE team_id = $1 AND lower(domain) = $2)
                                   OFFSET 0
                               ) c WHERE c.team_id = $1 AND c.hidden AND NOT c.archive_preserves_email
                                 AND (c.visibility = 'team' OR c.user_id = $3)
                           ) AS "hidden!""#, team, domain, user
                        ).fetch_one(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        if hidden {
                            return Err(CrmError::CompanyHidden);
                        }
                        // Preserve other domains of a legacy company exclusion
                        // while allowing this exact entry to be removed.
                        sqlx::query!(
                            r#"INSERT INTO crm_blocked_domains (team_id, domain)
                               SELECT $1, lower(d.domain) FROM crm_domains d JOIN crm_companies c ON c.id = d.company_id
                               WHERE c.team_id = $1 AND NOT c.email_sync AND c.visibility = 'team' AND lower(d.domain) <> $2
                                 AND EXISTS (SELECT 1 FROM crm_domains target WHERE target.company_id = c.id AND lower(target.domain) = $2)
                               ON CONFLICT DO NOTHING"#, team, domain
                        ).execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        let updated = sqlx::query!(
                            r#"UPDATE crm_companies c SET email_sync = TRUE
                               WHERE c.id = (SELECT target.id FROM (
                                   SELECT id, team_id, hidden, archive_preserves_email, visibility, user_id FROM crm_companies
                                   WHERE id = (SELECT company_id FROM crm_domains
                                               WHERE team_id = $1 AND lower(domain) = $2)
                                   OFFSET 0
                               ) target WHERE target.team_id = $1
                                 AND (target.visibility = 'team' OR target.user_id = $3)
                                 AND (NOT target.hidden OR target.archive_preserves_email))"#, team, domain, user
                        ).execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        let deleted = sqlx::query!(
                            r#"DELETE FROM crm_blocked_domains b
                               WHERE b.team_id = $1 AND b.domain = $2
                                 AND (
                                     b.archive_company_id IS NULL
                                     OR EXISTS (
                                         SELECT 1
                                         FROM (
                                             SELECT id, team_id, visibility, user_id
                                             FROM crm_companies
                                             WHERE id = b.archive_company_id
                                             OFFSET 0
                                         ) c
                                         WHERE c.team_id = $1
                                           AND (c.visibility = 'team' OR c.user_id = $3)
                                     )
                                 )"#,
                            team,
                            domain,
                            user,
                        )
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        backfill_team = updated.rows_affected() > 0 || deleted.rows_affected() > 0;
                        backfill_user = backfill_team;
                    }
                    EmailBlockScope::Personal => {
                        sqlx::query!("DELETE FROM crm_personal_email_blocklist WHERE team_id = $1 AND user_id = $2 AND domain = $3", team, user, domain)
                            .execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        backfill_user = true;
                    }
                }
            }
        }
        Self::invalidate_email_previews(&mut tx, team).await?;
        if backfill_team {
            Self::schedule_contribution_history(&mut tx, team, None, None).await?;
        } else if let Some(link) = backfill_link {
            Self::schedule_contribution_history(&mut tx, team, None, Some(link)).await?;
        } else if backfill_user {
            Self::schedule_contribution_history(&mut tx, team, Some(user), None).await?;
        }
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))
    }
}
