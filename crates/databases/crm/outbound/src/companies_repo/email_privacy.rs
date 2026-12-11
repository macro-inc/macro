use super::CompaniesRepositoryImpl;
use chrono::{DateTime, Utc};
use crm_core::{
    email_policy_api::EmailPolicyActor,
    email_privacy::{
        EmailBlockScope, EmailContributionConsent, EmailContributionMailbox, EmailPrivacyChange,
        EmailPrivacyRepository, EmailPrivacySettings, ExcludedEmailThread, ExcludedEmailThreads,
        mailbox_domains::{self, ConnectedMailboxDomain},
    },
    email_rules::EmailPolicyAuditAction,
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
        // Start at this team's membership index and probe only each member's
        // primary connection. Keep lifecycle locks until the caller commits,
        // before any domain/entity locks, so a checked mailbox cannot change
        // between validation and the exclusion write.
        sqlx::query_file_as!(
            ConnectedMailboxDomain,
            "src/companies_repo/email_privacy/lock_mailbox_domains.sql",
            team,
            user,
            personal
        )
        .fetch_all(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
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
    ) -> Result<EmailContributionConsent, CrmError> {
        let mailbox = sqlx::query!(
            r#"SELECT l.id, l.email_address, COALESCE(c.enabled OR c.selected_enabled, FALSE) AS "enabled!"
               FROM email_links l LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id AND c.user_id = $2
               WHERE l.macro_id = $2 AND l.is_primary AND l.deleting_at IS NULL
                 AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
               ORDER BY COALESCE(c.enabled OR c.selected_enabled, FALSE) DESC, l.updated_at DESC, l.id DESC
               LIMIT 1"#,
            team,
            user
        )
        .fetch_optional(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(EmailContributionConsent {
            enabled: mailbox.as_ref().is_some_and(|m| m.enabled),
            mailbox_link_id: mailbox.as_ref().map(|m| m.id),
            mailbox_email: mailbox.map(|m| m.email_address),
        })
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
    /// Team-to-Private visibility changes, and future private creation)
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

    /// Whether the mailbox may contribute this address at all: a live primary
    /// mailbox, current membership, consent (in a queued worker's exact
    /// generation) and an unblocked domain. It reads no message history.
    async fn admitted(
        conn: &mut PgConnection,
        team: Uuid,
        link: Uuid,
        email: &str,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
    ) -> Result<bool, CrmError> {
        use crm_core::email_policy_work::EmailHistoryAuthority;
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
            version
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
        ) = (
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
        )
        else {
            return Ok(None);
        };

        #[cfg(test)]
        if let Some(gate) = &self.after_eligible_scan {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }

        // In READ COMMITTED this recheck sees lifecycle changes committed
        // during the scan. Writers retain their privacy/contact advisory locks
        // across both phases, then keep these row locks through the CRM writes.
        if !Self::lock_population_authority(conn, team, link, email, authority).await? {
            return Ok(None);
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
    ) -> Result<bool, CrmError> {
        // Preserve mailbox/member -> consent -> domain/entity lock order.
        // Lifecycle writers own the mailbox before revoking consent and do
        // not acquire the team privacy lock.
        let live = sqlx::query_scalar!(
            "SELECT l.id FROM email_links l JOIN team_user tu ON tu.user_id = l.macro_id AND tu.team_id = $1 WHERE l.id = $2 AND l.is_primary AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth FOR SHARE OF l FOR KEY SHARE OF tu",
            team, link
        ).fetch_optional(&mut *conn).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if live.is_none() {
            return Ok(false);
        }
        // Consent can change while waiting for the mailbox guard; use a new
        // statement snapshot, including the queued worker's exact generation.
        let consented = if let Some(authority) = authority {
            use crm_core::email_policy_work::EmailHistoryAuthority;
            let (incarnation, version) = match authority {
                EmailHistoryAuthority::Legacy => (None, None),
                EmailHistoryAuthority::Policy(g) => {
                    (Some(g.consent_incarnation), Some(g.policy_version))
                }
            };
            // Fold the retained grant into the existing consent probe. Mailbox
            // and membership were locked first; consent stays locked through
            // this transaction without an extra per-contact database round trip.
            sqlx::query_scalar!(
                r#"SELECT c.link_id FROM crm_email_consent c
                   JOIN email_links l ON l.id=c.link_id AND l.macro_id=c.user_id AND l.is_primary AND l.deleting_at IS NULL
                   JOIN team_user tu ON tu.team_id=c.team_id AND tu.user_id=c.user_id
                   WHERE c.team_id=$1 AND c.link_id=$2 AND c.consent_incarnation IS NOT DISTINCT FROM $4
                     AND (($4::uuid IS NULL AND c.mode='all' AND c.enabled)
                          OR (c.policy_version=$5 AND (c.enabled OR c.selected_enabled)))
                     AND NOT crm_email_domain_blocked($1,c.user_id,split_part($3,'@',2))
                   FOR SHARE OF c"#,
                team,link,email,incarnation,version
            ).fetch_optional(&mut *conn).await.map_err(|e| CrmError::StorageLayerError(e.into()))?.is_some()
        } else {
            sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM crm_email_consent c
                JOIN email_links l ON l.id = c.link_id AND l.macro_id = c.user_id AND l.is_primary AND l.deleting_at IS NULL
                JOIN team_user tu ON tu.team_id = c.team_id AND tu.user_id = c.user_id
                WHERE c.team_id = $1 AND c.link_id = $2 AND (c.enabled OR c.selected_enabled)
                  AND NOT crm_email_domain_blocked($1, c.user_id, split_part($3, '@', 2))
            ) AS "consented!""#,
            team,
            link,
            email
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        };
        Ok(consented)
    }
}

impl EmailPrivacyRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(skip_all, fields(team_id = %team), err)]
    async fn email_consent(
        &self,
        team: Uuid,
        user: &str,
    ) -> Result<EmailContributionConsent, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let consent = Self::read_email_consent(&mut tx, team, user).await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(consent)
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
               JOIN email_links l ON l.id = c.link_id AND l.macro_id = c.user_id AND l.is_primary AND l.deleting_at IS NULL
               JOIN team_user tu ON tu.team_id = c.team_id AND tu.user_id = c.user_id
               WHERE c.team_id = $1 AND c.member_user_id = $2 AND c.user_id = $2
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
        let consent = Self::read_email_consent(&mut tx, team, user).await?;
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
        })
    }

    #[tracing::instrument(skip_all, fields(team_id = %team, thread_id = tracing::field::Empty), err)]
    async fn change_email_privacy(
        &self,
        team: Uuid,
        user: &str,
        actor: &EmailPolicyActor,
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
        let backfill_user;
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
                    backfill_user = false;
                } else {
                    let removed = sqlx::query!(
                        "DELETE FROM crm_email_thread_exclusions WHERE team_id = $1 AND user_id = $2 AND thread_id = $3 AND link_id = $4",
                        team, user, thread_id, link
                    ).execute(&mut *tx).await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    backfill_user = removed.rows_affected() > 0;
                }
            }
            EmailPrivacyChange::SetConsent {
                enabled: false,
                link_id,
            } => {
                // Withdrawal is independent of the current connection state.
                // Resolve the target link unlocked first, then lock team_user
                // FOR KEY SHARE and email_links FOR KEY SHARE before
                // crm_email_consent FOR NO KEY UPDATE so inserting into
                // crm_email_policy_audit (FKs -> team_user and email_links)
                // preserves canonical team_user -> email_links -> consent order
                // and cannot 40P01-deadlock with team departure or PgMailboxSync::remove.
                let target_link = match link_id {
                    Some(link_id) => Some(link_id),
                    None => sqlx::query_scalar!(
                        r#"SELECT link_id FROM crm_email_consent
                           WHERE team_id = $1 AND member_user_id = $2 AND user_id = $2
                           ORDER BY (enabled OR selected_enabled) DESC, updated_at DESC, link_id DESC
                           LIMIT 1"#,
                        team,
                        user
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                };
                if let Some(target_link) = target_link {
                    sqlx::query_scalar!(
                        "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id = $2 FOR KEY SHARE",
                        team,
                        user
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    sqlx::query!(
                        "SELECT id FROM email_links WHERE id = $1 FOR KEY SHARE",
                        target_link
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    let before = sqlx::query_scalar!(
                        r#"SELECT policy_version FROM crm_email_consent
                           WHERE team_id = $1 AND link_id = $2 AND user_id = $3
                           FOR NO KEY UPDATE"#,
                        team,
                        target_link,
                        user
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    let stopped = sqlx::query!(
                        r#"UPDATE crm_email_consent SET enabled = FALSE, updated_at = now()
                           WHERE team_id = $1 AND link_id = $2 AND user_id = $3
                           RETURNING link_id, consent_incarnation, policy_version, mode, active_rule_revision"#,
                        team,
                        target_link,
                        user
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    // The history entry the policy API's withdrawal writes. The
                    // version moves only when sharing was on, so stopping again
                    // records nothing.
                    if let (Some(before), Some(stopped)) = (before, stopped)
                        && stopped.policy_version != before
                    {
                        let action = serde_json::to_value(EmailPolicyAuditAction::Withdrawn)
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        let actor_kind = serde_json::to_value(actor.kind)
                            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                        sqlx::query!(
                            r#"INSERT INTO crm_email_policy_audit
                               (team_id, user_id, event_id, link_id, consent_incarnation, policy_version,
                                action, actor_kind, agent_id, agent_session_id, previous_revision, next_revision, details)
                               VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb #>> '{}', $8::jsonb #>> '{}', $9, $10, $11, $11, $12)"#,
                            team, user, Uuid::now_v7(), stopped.link_id, stopped.consent_incarnation,
                            stopped.policy_version, action, actor_kind, actor.agent_id, actor.session_id,
                            stopped.active_rule_revision,
                            serde_json::json!({ "mode": stopped.mode, "enabled": false, "consent_wording_version": 1 }),
                        ).execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    }
                }
                // Do not wait for an outbox publisher holding its row lock
                // through a network request. It and its consumer recheck consent.
                backfill_user = false;
            }
            EmailPrivacyChange::SetConsent { enabled, link_id } => {
                let link_id = link_id.ok_or_else(|| {
                    CrmError::InvalidRequest("select the primary mailbox to contribute".into())
                })?;
                if !Self::team_exists(&mut tx, &team).await? {
                    return Err(CrmError::CrmDisabledForTeam);
                }
                // Preserve canonical team_user -> email_links -> crm_email_consent
                // lock order in separate statements.
                let member_locked = sqlx::query_scalar!(
                    "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id = $2 FOR KEY SHARE",
                    team,
                    user
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if member_locked.is_none() {
                    return Err(CrmError::InvalidRequest(
                        "review your connected primary mailbox before contributing to CRM".into(),
                    ));
                }
                let current = sqlx::query_scalar!(
                    r#"SELECT id FROM email_links
                       WHERE id = $1 AND macro_id = $2 AND is_primary AND deleting_at IS NULL
                         AND disconnect_requested_at IS NULL AND NOT needs_reauth
                       FOR SHARE"#,
                    link_id,
                    user
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if current.is_none() {
                    return Err(CrmError::InvalidRequest(
                        "review your connected primary mailbox before contributing to CRM".into(),
                    ));
                }
                // Reclaim a re-homed link whose previous owner's consent was revoked
                // by email_links_revoke_crm_consent, and clear any superseded disabled
                // primary slot rows of `user` so the new mailbox starts with a fresh row.
                Self::clear_superseded_link_state(&mut tx, team, link_id, user).await?;
                Self::clear_superseded_member_primary_state(&mut tx, team, link_id, user).await?;
                let rows_affected = sqlx::query!(
                    r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled)
                       SELECT $1, $2, 'member', l.id, $3
                       FROM email_links l
                       WHERE l.macro_id = $2 AND l.is_primary AND l.deleting_at IS NULL AND l.id = $4
                       ON CONFLICT (team_id, link_id) DO UPDATE SET
                         enabled = EXCLUDED.enabled, updated_at = now()
                       WHERE crm_email_consent.user_id = EXCLUDED.user_id
                         AND crm_email_consent.owner_kind = EXCLUDED.owner_kind"#,
                    team,
                    user,
                    enabled,
                    link_id
                )
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
                .rows_affected();
                if enabled && rows_affected == 0 {
                    return Err(CrmError::InvalidRequest(
                        "connect your email before contributing to CRM".into(),
                    ));
                }
                backfill_user = enabled;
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
                backfill_user = false;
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
        if backfill_user || backfill_team {
            Self::schedule_contribution_history(&mut tx, team, (!backfill_team).then_some(user))
                .await?;
        }
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))
    }
}
