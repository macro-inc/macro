//! Implementation of [`CompaniesRepository`] backed by MacroDB.

mod sql_types;

use self::sql_types::CrmPermissionRole;

#[cfg(test)]
pub(crate) mod test;

mod association;
mod company_contacts;
mod company_domains;
mod company_listing;
mod contact_filing;
mod contact_listing;
#[cfg(feature = "merge")]
pub(crate) mod contact_merge;
mod contact_phones;
pub(crate) mod contact_update;
mod email_policy;
mod email_privacy;
mod import_requests;
mod mailbox_removal;
#[cfg(feature = "merge")]
pub(crate) mod merge;
#[cfg(feature = "merge")]
pub(crate) use email_policy::merge_rules::MemberRules;
mod previews;
mod visibility_change;

use chrono::{DateTime, Utc};
use company_contacts::VisibleCompany;
use company_listing::{CompanySoupRow, fold_company_soup_rows};
use contact_filing::{ManualContactCompany, MissingCompany};
use crm_core::{
    auth::CrmTeamReceipt,
    companies_repo::{
        CompaniesRepository, CompanyHiddenPeople, CrmCompanyListSort, CrmCompanySoupCursor,
    },
    import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest},
    model::{
        CrmAddressStatus, CrmBlockedDomain, CrmCompany, CrmCompanyContactsPage,
        CrmCompanyContactsQuery, CrmCompanyForSoup, CrmCompanySummary, CrmCompanyWithContacts,
        CrmContact, CrmContactDetail, CrmDomain, CrmDomainStatus, CrmError, CrmScopePrecheck,
        CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome, DomainMetadata,
        SharedAddressContact, TeamStage,
    },
    stages::{DefaultStageStore, TeamSettingsStore},
};
use entity_access_core::models::MemberTeamRole;
use sqlx::PgPool;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Turns a lock wait past `lock_timeout` (`55P03`) or a deadlock victim
/// (`40P01`) into [`CrmError::Contended`], so background jobs retry and
/// HTTP/CSV callers get a retryable contention response instead of a 500.
fn lock_timeout_as_contended(error: CrmError) -> CrmError {
    match &error {
        CrmError::StorageLayerError(source)
            if source
                .downcast_ref::<sqlx::Error>()
                .and_then(sqlx::Error::as_database_error)
                .and_then(|e| e.code())
                .is_some_and(|code| matches!(code.as_ref(), "55P03" | "40P01")) =>
        {
            CrmError::Contended
        }
        _ => error,
    }
}

/// The contact `depopulate_contact` acts on, with the flags that decide
/// how far its teardown cascades.
struct DepopulateTarget {
    contact_id: Uuid,
    company_id: Option<Uuid>,
}

/// Coordinates CRM writes at a known point in tests.
#[cfg(any(test, feature = "test-utils"))]
#[derive(Default)]
pub struct ContactWriteGate {
    /// The write reached its pause point.
    pub entered: tokio::sync::Notify,
    /// Let the write proceed.
    pub resume: tokio::sync::Notify,
}

/// PostgreSQL-backed [`CompaniesRepository`].
#[derive(Clone)]
pub struct CompaniesRepositoryImpl {
    /// The underlying sqlx::PgPool connected to macrodb.
    pool: PgPool,
    /// Where the activity edges are read: `pool` unless
    /// [`Self::with_activity_edges_replica`] names a replica.
    activity_edges_pool: PgPool,
    #[cfg(test)]
    after_depopulate_source: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(any(test, feature = "test-utils"))]
    before_teardown_locks_people: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    after_personal_company: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    after_eligible_scan: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    before_member_lock: Option<std::sync::Arc<tokio::sync::Notify>>,
    #[cfg(test)]
    after_contact_update_first_read: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    before_restore_private_lock: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    before_plan_restore: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    after_restore_owner_lock: Option<std::sync::Arc<ContactWriteGate>>,
    #[cfg(test)]
    before_replay_contact_pin: Option<std::sync::Arc<ContactWriteGate>>,
}

#[derive(Clone, Copy)]
enum DepopulateFence<'a> {
    Unconditional,
    OrphanedToken(i64),
    DepartedMember(&'a str),
}

impl CompaniesRepositoryImpl {
    /// Creates a new instance of CompaniesRepositoryImpl
    pub fn new(pool: PgPool) -> Self {
        Self {
            activity_edges_pool: pool.clone(),
            pool,
            #[cfg(test)]
            after_depopulate_source: None,
            #[cfg(any(test, feature = "test-utils"))]
            before_teardown_locks_people: None,
            #[cfg(test)]
            after_personal_company: None,
            #[cfg(test)]
            after_eligible_scan: None,
            #[cfg(test)]
            before_member_lock: None,
            #[cfg(test)]
            after_contact_update_first_read: None,
            #[cfg(test)]
            before_restore_private_lock: None,
            #[cfg(test)]
            before_plan_restore: None,
            #[cfg(test)]
            after_restore_owner_lock: None,
            #[cfg(test)]
            before_replay_contact_pin: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_before_member_lock(
        mut self,
        notify: std::sync::Arc<tokio::sync::Notify>,
    ) -> Self {
        self.before_member_lock = Some(notify);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_after_contact_update_first_read(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.after_contact_update_first_read = Some(gate);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_before_restore_private_lock(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.before_restore_private_lock = Some(gate);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_before_plan_restore(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.before_plan_restore = Some(gate);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_after_restore_owner_lock(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.after_restore_owner_lock = Some(gate);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_before_replay_contact_pin(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.before_replay_contact_pin = Some(gate);
        self
    }

    /// Pause teardown before it locks its contacts, for a concurrent test action.
    #[cfg(feature = "test-utils")]
    pub fn with_before_teardown_locks_people(
        mut self,
        gate: std::sync::Arc<ContactWriteGate>,
    ) -> Self {
        self.before_teardown_locks_people = Some(gate);
        self
    }

    /// Read the activity edges (`activity_property_edges`, the Sales views'
    /// per-record probes) from `replica`, after checking the viewer's current
    /// permitted teams on the primary. Record data follows the replica's lag:
    /// a record hidden a moment ago can still match, and a record just added
    /// may not yet. Removed memberships and CRM access revocation take effect
    /// on the next request. Every item still passes its own source's access
    /// check. Every other read and write stays on the primary.
    pub fn with_activity_edges_replica(mut self, replica: readonly_pool::ReadOnlyPool) -> Self {
        self.activity_edges_pool = replica.0;
        self
    }

    async fn depopulate_link_in_team_inner(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        fence: DepopulateFence<'_>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if matches!(
            fence,
            DepopulateFence::OrphanedToken(_) | DepopulateFence::DepartedMember(_)
        ) {
            // Fence against concurrent re-enrollment (which holds email_links FOR SHARE
            // before deleting crm_email_teardown_queue) without holding any row lock on
            // crm_email_consent across crm_companies FOR UPDATE. Unconditional link-delete
            // teardown leaves email_links unlocked so mid-teardown policy activation
            // (which acquires email_links FOR SHARE under lock_timeout = '5s') is not blocked.
            sqlx::query!(
                "SELECT id FROM email_links WHERE id = $1 FOR NO KEY UPDATE",
                link_id,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }

        let departed_user = match fence {
            DepopulateFence::DepartedMember(user_id) => Some(user_id),
            DepopulateFence::Unconditional | DepopulateFence::OrphanedToken(_) => None,
        };
        let fence_state = sqlx::query!(
            r#"SELECT
                   (SELECT q.token FROM crm_email_teardown_queue q
                    WHERE q.team_id = $1 AND q.link_id = $2) AS "queued_token?",
                   EXISTS (
                       SELECT 1 FROM crm_email_consent c
                       WHERE c.team_id = $1
                         AND c.link_id = $2
                         AND (c.enabled OR c.selected_enabled)
                   ) AS "has_active_consent!",
                   CASE
                       WHEN $3::text IS NULL THEN FALSE
                       ELSE EXISTS (
                           SELECT 1 FROM team_user tu
                           WHERE tu.team_id = $1 AND tu.user_id = $3
                       )
                   END AS "user_in_team!""#,
            team_id,
            link_id,
            departed_user,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let token_to_clear = match fence {
            DepopulateFence::OrphanedToken(token) => {
                if fence_state.has_active_consent || fence_state.queued_token != Some(token) {
                    return Ok(());
                }
                Some(token)
            }
            DepopulateFence::DepartedMember(_) => {
                if fence_state.has_active_consent
                    || (fence_state.queued_token.is_none() && fence_state.user_in_team)
                {
                    return Ok(());
                }
                fence_state.queued_token
            }
            DepopulateFence::Unconditional => {
                if !fence_state.has_active_consent {
                    fence_state.queued_token
                } else {
                    None
                }
            }
        };

        // Match explicit edits' company-before-contact order. Lock before the
        // check so a company cannot be deleted from a stale snapshot after a
        // contact has just been linked to it.
        sqlx::query!(
            "SELECT id FROM crm_companies WHERE team_id = $1 ORDER BY id FOR UPDATE",
            team_id,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // 1. What only this link added and nobody worked on, by the rule a
        //    removal uses. Archived companies stay with their people, as
        //    companies with email sync off always have.
        let found = Self::qualify_in(&mut tx, *team_id, *link_id, false, None)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let contacts_referenced = Self::has_contact_rule_references(&mut tx, *team_id).await?;
        #[cfg(any(test, feature = "test-utils"))]
        if let Some(gate) = &self.before_teardown_locks_people {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }

        // 2. Lock those people and read the set again, so a person renamed
        //    since stays; a rule activated before the lock is reconciled below.
        let found = Self::lock_qualified_people(&mut tx, *team_id, *link_id, found).await?;
        let span = tracing::Span::current();
        span.record("companies", found.companies.len());
        span.record("contacts", found.contacts.len());

        // 3. Delete those people (their sources cascade), then those
        //    companies (crm_domains cascades).
        let mut unreferenced_deleted = false;
        if contacts_referenced {
            Self::delete_referenced_contacts(&mut tx, *team_id, &found.contacts).await?;
        } else {
            unreferenced_deleted |= sqlx::query!(
                "DELETE FROM crm_contacts WHERE id = ANY($1)",
                &found.contacts,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .rows_affected()
                > 0;
        }
        if Self::has_company_rule_references(&mut tx, *team_id).await? {
            Self::delete_referenced_companies(&mut tx, *team_id, &found.companies).await?;
        } else {
            unreferenced_deleted |= sqlx::query!(
                "DELETE FROM crm_companies WHERE id = ANY($1)",
                &found.companies,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .rows_affected()
                > 0;
        }

        // 4. Everyone else the link found stays, without its source.
        sqlx::query!(
            "DELETE FROM crm_contact_sources WHERE team_id = $1 AND link_id = $2",
            team_id,
            link_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if unreferenced_deleted {
            Self::reconcile_new_teardown_references(&mut tx, *team_id).await?;
        }

        if let Some(token) = token_to_clear {
            sqlx::query!(
                "DELETE FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2 AND token = $3",
                team_id,
                link_id,
                token,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(())
    }

    /// The transaction behind `populate_contact`, after its no-op precheck.
    async fn populate_company_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        normalized_domain: &str,
        normalized_email: &str,
        name: Option<&str>,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
    ) -> Result<(), CrmError> {
        let normalized_domain = normalized_domain.to_owned();
        let normalized_email = normalized_email.to_owned();
        let mut tx = self.begin_population().await?;

        // Privacy changes wait for this shared lock, so consent, exclusions
        // and company sync settings hold still from the scan to the commit.
        // The contact lock keeps this mailbox's teardown of the address out
        // of the same window. Both are taken before the domain lock.
        Self::lock_email_privacy(&mut tx, *team_id, false).await?;
        Self::lock_contact_source(&mut tx, team_id, link_id, &normalized_email).await?;
        if !Self::team_exists(&mut tx, team_id).await?
            || Self::domain_blocked(&mut tx, team_id, &normalized_domain).await?
        {
            return Ok(());
        }
        // Recompute from currently eligible messages, rather than trusting a
        // queued job's participants, dates, direction, or former consent.
        // The mailbox scan is the slow step, so it runs before the domain
        // lock: populations of other addresses on the domain don't wait on it.
        let Some(interaction) = self
            .eligible_interactions_with_authority(
                &mut tx,
                *team_id,
                *link_id,
                &normalized_email,
                authority,
            )
            .await?
        else {
            return Ok(());
        };

        // Serialize on (team, lower(domain)): the unique constraint on
        // crm_domains catches the race only after an orphan crm_companies
        // row was already inserted by the loser.
        Self::lock_team_domain(&mut tx, team_id, &normalized_domain).await?;
        let first_at = interaction.first_at;
        let last_at = interaction.last_at;
        let is_sent = interaction.is_sent;

        // Only currently eligible mailbox history may update CRM records.
        let existing = Self::find_company_by_domain(&mut tx, team_id, &normalized_domain).await?;

        // The company upsert matches a primary address under that company.
        // Look up address holders so we can preserve a manual unfiled contact
        // or a contact that holds the address as a further one.
        let holders = sqlx::query!(
            r#"SELECT ct.id, ct.company_id, ct.manually_created,
                      (LOWER(BTRIM(ct.email)) = ce.email) IS TRUE AS "is_primary!"
               FROM crm_contact_emails ce
               JOIN crm_contacts ct ON ct.id = ce.contact_id
               WHERE ce.email = $2 AND ct.team_id = $1
               ORDER BY ct.id
               LIMIT 20"#,
            team_id,
            normalized_email,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let domain_company = existing.map(|(id, _)| id);
        let filed_under_domain = domain_company.is_some_and(|company_id| {
            holders
                .iter()
                .any(|holder| holder.is_primary && holder.company_id == Some(company_id))
        });
        let mut further_holders = holders.iter().filter(|holder| !holder.is_primary);
        if !filed_under_domain
            && let (Some(holder), None) = (further_holders.next(), further_holders.next())
        {
            let refreshed = self
                .refresh_existing_contact(
                    &mut tx,
                    team_id,
                    holder.id,
                    holder.company_id,
                    &normalized_email,
                    name,
                    &interaction,
                )
                .await?;
            if refreshed {
                Self::record_contact_source(&mut tx, holder.id, link_id).await?;
            }
            if let Some(company_id) = domain_company.filter(|_| refreshed)
                && holder.company_id == Some(company_id)
            {
                Self::merge_company_interactions(&mut tx, &company_id, first_at, last_at, is_sent)
                    .await?;
            }
            return tx
                .commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()));
        }

        // Track the company's current hidden state alongside its id so
        // new contacts inherit it on INSERT.
        let (company_id, company_hidden) = match existing {
            Some((id, hidden)) => {
                Self::merge_company_interactions(&mut tx, &id, first_at, last_at, is_sent).await?;
                (id, hidden)
            }
            None if !is_sent => {
                // Received-direction never creates a company row.
                tx.commit()
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                return Ok(());
            }
            None => {
                // Seed interaction columns from the eligible stored messages.
                // No custom_name: backfill companies resolve their
                // display name from `crm_domain_directory`.
                let (id, created) = Self::insert_company(
                    &mut tx,
                    uuid::Uuid::now_v7(),
                    team_id,
                    Some(&normalized_domain),
                    None,
                    false,
                    first_at,
                    last_at,
                    None,
                )
                .await?;

                if created {
                    // Fresh company — defaults to hidden = FALSE.
                    (id, false)
                } else {
                    // Lost the defensive domain race: merge our range
                    // into the winner and read its current hidden
                    // defensively (it's freshly inserted, so no hide
                    // cascade can have run — but cheap to check).
                    Self::merge_company_interactions(&mut tx, &id, first_at, last_at, is_sent)
                        .await?;
                    let winner_hidden = sqlx::query_scalar!(
                        r#"SELECT hidden FROM crm_companies WHERE id = $1"#,
                        id,
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    (id, winner_hidden)
                }
            }
        };

        // Company population has already run. Keep a sole manual holder's
        // identity and company choice when its primary address matches.
        if let [holder] = holders.as_slice()
            && holder.manually_created
            && holder.company_id.is_none()
            && holder.is_primary
        {
            if self
                .refresh_existing_contact(
                    &mut tx,
                    team_id,
                    holder.id,
                    None,
                    &normalized_email,
                    name,
                    &interaction,
                )
                .await?
            {
                Self::record_contact_source(&mut tx, holder.id, link_id).await?;
            }
            return tx
                .commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()));
        }

        // First non-NULL name wins (COALESCE preserves existing).
        // `last_interaction` always GREATEST; `first_interaction`
        // LEAST-merges only on is_sent=true (mirrors company rule).
        // New contacts inherit the company's current `hidden` so a
        // populate-vs-hide race can't sneak a visible contact under a
        // hidden company. On CONFLICT we leave `hidden` alone —
        // preserves any individual `set_contact_hidden` state and any
        // company-cascade state from a prior hide.
        let contact_id = sqlx::query_scalar!(
            r#"
            INSERT INTO crm_contacts (company_id, email, name, first_interaction, last_interaction, hidden, team_id)
            VALUES ($1, $2, $3, $4, $5, $7, $8)
            ON CONFLICT (company_id, email) DO UPDATE
                SET name = COALESCE(crm_contacts.name, EXCLUDED.name),
                    updated_at = now(),
                    first_interaction = CASE
                        WHEN $6 THEN LEAST(crm_contacts.first_interaction, EXCLUDED.first_interaction)
                        ELSE crm_contacts.first_interaction
                    END,
                    last_interaction = GREATEST(crm_contacts.last_interaction, EXCLUDED.last_interaction)
            RETURNING id
            "#,
            company_id,
            normalized_email,
            name,
            first_at,
            last_at,
            is_sent,
            company_hidden,
            team_id,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Self::record_contact_source(&mut tx, contact_id, link_id).await?;

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(())
    }

    /// Refresh the contact that already holds `normalized_email` from one
    /// mailbox's eligible history. Returns whether it was refreshed, and so
    /// whether the mailbox is now one of its sources: a contact under a company with
    /// email sync disabled keeps its identity and takes no email-derived data.
    #[expect(
        clippy::too_many_arguments,
        reason = "one population's identifiers and interaction range"
    )]
    async fn refresh_existing_contact(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        contact_id: uuid::Uuid,
        company_id: Option<uuid::Uuid>,
        normalized_email: &str,
        name: Option<&str>,
        interaction: &email_privacy::EligibleInteractions,
    ) -> Result<bool, CrmError> {
        if let Some(company_id) = company_id {
            // Match hide, edit and teardown lock order. Sync does not
            // change company settings, the relation or archive state.
            let parent = sqlx::query!(
                "SELECT email_sync FROM crm_companies WHERE id = $1 AND team_id = $2 FOR UPDATE",
                company_id,
                team_id
            )
            .fetch_optional(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            if !parent.is_some_and(|parent| parent.email_sync) {
                // Manual association/identity survives; a disabled parent
                // cannot admit email-derived metadata or new sources.
                return Ok(false);
            }
        }
        #[cfg(test)]
        if let Some(gate) = &self.after_personal_company {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }

        // Keep the address check on this contact's composite key in generic plans.
        let refreshed = sqlx::query_scalar!(
            r#"UPDATE crm_contacts SET name = COALESCE(name, $3),
                first_interaction = CASE WHEN $6 THEN LEAST(first_interaction, $4) ELSE first_interaction END,
                last_interaction = GREATEST(last_interaction, $5)
               WHERE id = $1 AND team_id = $2
                 AND EXISTS (
                     SELECT 1 FROM crm_contact_emails ce
                     WHERE ce.contact_id = crm_contacts.id AND ce.email = $7
                     OFFSET 0
                 )
               RETURNING id"#,
            contact_id,
            team_id,
            name,
            interaction.first_at,
            interaction.last_at,
            interaction.is_sent,
            normalized_email,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(refreshed.is_some())
    }

    /// Record that `link_id` contributed to a contact.
    async fn record_contact_source(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        contact_id: uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            r#"
            INSERT INTO crm_contact_sources (contact_id, link_id)
            VALUES ($1, $2)
            ON CONFLICT (contact_id, link_id) DO NOTHING
            "#,
            contact_id,
            link_id,
        )
        .execute(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// The transaction behind `populate_unfiled_contact`.
    async fn populate_personal_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        normalized_domain: &str,
        normalized_email: &str,
        name: Option<&str>,
        authority: Option<crm_core::email_policy_work::EmailHistoryAuthority>,
    ) -> Result<(), CrmError> {
        let mut tx = self.begin_population().await?;

        // Match company-backed ingestion: privacy, contact, the mailbox scan,
        // then domain and parent. Every personal address of a team shares one
        // provider domain lock, so the scan must not run under it.
        Self::lock_email_privacy(&mut tx, *team_id, false).await?;
        Self::lock_contact_source(&mut tx, team_id, link_id, normalized_email).await?;
        if !Self::team_exists(&mut tx, team_id).await? {
            return Ok(());
        }

        // Refuse before the scan: personal emails stay out by default, and
        // the shared privacy lock held above keeps this setting and the team's
        // blocked domains from changing until commit.
        let admitted = sqlx::query_scalar!(
            r#"
                SELECT COALESCE(
                    (SELECT NOT exclude_personal_emails
                     FROM team_crm_settings WHERE team_id = $1),
                    FALSE
                ) AND NOT EXISTS (
                    SELECT 1 FROM crm_blocked_domains WHERE team_id = $1 AND domain = $2
                ) AS "admitted!"
                "#,
            team_id,
            normalized_domain,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if !admitted {
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(());
        }

        let Some(interaction) = self
            .eligible_interactions_with_authority(
                &mut tx,
                *team_id,
                *link_id,
                normalized_email,
                authority,
            )
            .await?
        else {
            return Ok(());
        };

        Self::lock_team_domain(&mut tx, team_id, normalized_domain).await?;
        let first_at = interaction.first_at;
        let last_at = interaction.last_at;
        let is_sent = interaction.is_sent;

        // A personal email identifies a contact independently of its manually
        // selected company, whichever of the contact's addresses it is. Count
        // archived matches too; ambiguity never creates another identity or
        // assigns a source to an arbitrary contact.
        let matches = sqlx::query!(
            r#"SELECT ct.id, ct.company_id
               FROM crm_contact_emails ce
               JOIN crm_contacts ct ON ct.id = ce.contact_id
               WHERE ce.email = $2 AND ct.team_id = $1
               LIMIT 2"#,
            team_id,
            normalized_email,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let contact_id = match matches.as_slice() {
            [existing] => self
                .refresh_existing_contact(
                    &mut tx,
                    team_id,
                    existing.id,
                    existing.company_id,
                    normalized_email,
                    name,
                    &interaction,
                )
                .await?
                .then_some(existing.id),
            [] if is_sent => Some(sqlx::query_scalar!(
                r#"INSERT INTO crm_contacts (team_id, company_id, email, name, first_interaction, last_interaction)
                   VALUES ($1, NULL, $2, $3, $4, $5) RETURNING id"#,
                team_id, normalized_email, name, first_at, last_at,
            ).fetch_one(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?),
            [] => None,
            _ => {
                tracing::debug!("Skipping ambiguous personal contact sync");
                None
            }
        };
        tracing::Span::current().record("filed", contact_id.is_some());

        if let Some(contact_id) = contact_id {
            Self::record_contact_source(&mut tx, contact_id, link_id).await?;
        }

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Take per-`(team_id, lower(domain))` advisory locks for every
    /// domain on the company, sorted — same scheme `populate_contact` /
    /// `depopulate_contact` use, sorted order prevents deadlock.
    async fn lock_company_domains(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        let domains = sqlx::query_scalar!(
            r#"
            SELECT LOWER(domain) AS "domain!"
            FROM crm_domains
            WHERE company_id = $1 AND team_id = $2
            ORDER BY LOWER(domain) ASC
            "#,
            company_id,
            team_id,
        )
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        for domain in domains {
            Self::lock_team_domain(tx, team_id, &domain).await?;
        }

        Ok(())
    }

    /// Take the per-`(team, lower(domain))` advisory lock that
    /// serializes populate / depopulate / manual create for one domain.
    /// `normalized_domain` must already be lowercased.
    async fn lock_team_domain(
        conn: &mut sqlx::PgConnection,
        team_id: &uuid::Uuid,
        normalized_domain: &str,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            r#"SELECT pg_advisory_xact_lock(hashtextextended($1, 0))"#,
            format!("{team_id}:{normalized_domain}"),
        )
        .execute(conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Opens a contact population transaction. A population waiting more than
    /// five seconds for a lock gives up and is retried, instead of holding a
    /// pool connection behind every other population of the same domain.
    async fn begin_population(
        &self,
    ) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(tx)
    }

    /// Take the per-`(team, link, lower(email))` advisory lock that serializes
    /// one mailbox's population of a contact with that contact's teardown.
    /// Population holds it across the mailbox scan, so a `depopulate_contact`
    /// for the same mailbox and address can't commit between the scan and the
    /// writes that use it. Always taken before [`Self::lock_team_domain`].
    async fn lock_contact_source(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        normalized_email: &str,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            r#"SELECT pg_advisory_xact_lock(hashtextextended($1, 0))"#,
            format!("crm-contact:{team_id}:{link_id}:{normalized_email}"),
        )
        .execute(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Takes the domain lock, then finds the contact `depopulate_contact`
    /// tears down. Locking before the lookup keeps a concurrent in-flight
    /// populate from committing past it. `None` = nothing to tear down.
    async fn lock_depopulate_target(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        normalized_domain: &str,
        normalized_email: &str,
    ) -> Result<Option<DepopulateTarget>, CrmError> {
        Self::lock_team_domain(tx, team_id, normalized_domain).await?;
        Self::find_depopulate_target(tx, team_id, normalized_domain, normalized_email).await
    }

    async fn find_depopulate_target(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        normalized_domain: &str,
        normalized_email: &str,
    ) -> Result<Option<DepopulateTarget>, CrmError> {
        sqlx::query_as!(
            DepopulateTarget,
            r#"
            SELECT
                ct.id AS contact_id,
                co.id AS "company_id?"
            FROM crm_contact_emails ce
            JOIN crm_contacts ct ON ct.id = ce.contact_id
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            WHERE ce.email = $2
              AND ct.team_id = $1
              AND (
                  -- Company-less contacts are the personal-email ones
                  -- email sync files on their own.
                  $4 OR ct.company_id IS NULL
                  OR EXISTS (
                      SELECT 1 FROM crm_domains d
                      WHERE d.company_id = ct.company_id AND LOWER(d.domain) = $3
                  )
                  -- A further address is one somebody attached to this
                  -- contact, whatever company its domain belongs to.
                  OR LOWER(BTRIM(ct.email)) IS DISTINCT FROM ce.email
                  -- The team's only holder of the address, whatever domains
                  -- its company holds now: a domain removed from the company
                  -- leaves its contacts there, and teardown must reach them.
                  OR NOT EXISTS (
                      SELECT 1 FROM crm_contact_emails other_email
                      JOIN crm_contacts other ON other.id = other_email.contact_id
                      WHERE other_email.email = $2 AND other.team_id = $1
                        AND other.id <> ct.id
                  )
              )
              AND (NOT $4 OR (SELECT COUNT(*) FROM crm_contact_emails other_email
                   JOIN crm_contacts other ON other.id = other_email.contact_id
                   WHERE other_email.email = $2 AND other.team_id = $1) = 1)
            -- The contact sync files this address under comes before one that
            -- holds it as a further address.
            ORDER BY LOWER(BTRIM(ct.email)) IS DISTINCT FROM ce.email, ct.company_id IS NULL, ct.id
            LIMIT 1
            "#,
            team_id,
            normalized_email,
            normalized_domain,
            crm_core::generic_email_domains::is_personal_email_domain(normalized_domain),
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// One contact of a team with every address it holds. `include_hidden =
    /// false` treats a hidden contact, or one under a hidden company, as
    /// absent.
    async fn read_contact(
        executor: impl sqlx::PgExecutor<'_>,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        check_privacy: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        sqlx::query_as!(
            CrmContact,
            r#"
            SELECT
                ct.id,
                ct.company_id,
                ct.email,
                ct.name,
                ct.linkedin_url,
                ct.role,
                ct.hidden,
                ct.first_interaction,
                ct.last_interaction,
                ct.created_at,
                ct.updated_at,
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                    ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(ce.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY ce.created_at, ce.email
                ) AS "company_domain_emails!"
            FROM (
                SELECT id, team_id, company_id, email, name, linkedin_url, role,
                       hidden, visibility, user_id,
                       first_interaction, last_interaction, created_at, updated_at
                FROM crm_contacts
                WHERE id = $1
                OFFSET 0
            ) ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            WHERE ct.team_id = $2
              AND ($3 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (
                  NOT $4
                  OR (
                      (ct.visibility = 'team' OR ct.user_id = $5)
                      AND (ct.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $5)))
                  )
              )
            "#,
            contact_id,
            team_id,
            include_hidden,
            check_privacy,
            actor,
        )
        .fetch_optional(executor)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// The addresses a contact holds besides `normalized_email`.
    async fn other_addresses(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        contact_id: uuid::Uuid,
        normalized_email: &str,
    ) -> Result<Vec<String>, CrmError> {
        sqlx::query_scalar!(
            "SELECT email FROM crm_contact_emails WHERE contact_id = $1 AND email <> $2",
            contact_id,
            normalized_email,
        )
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Whether a mailbox has a message, sent to or received from, any of
    /// `addresses`. The same test the email service runs for the address it
    /// asks to tear down.
    async fn mailbox_has_mail_with(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        link_id: &uuid::Uuid,
        addresses: &[String],
    ) -> Result<bool, CrmError> {
        if addresses.is_empty() {
            return Ok(false);
        }

        sqlx::query_file_scalar!(
            "src/companies_repo/other_address_mail.sql",
            link_id,
            addresses,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Apply a 15 s transaction-local statement timeout only when the caller
    /// has not set one, preserving any explicit caller timeout.
    pub(super) async fn set_default_statement_timeout(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            "SELECT set_config('statement_timeout', CASE WHEN current_setting('statement_timeout') = '0' THEN '15s' ELSE current_setting('statement_timeout') END, true)"
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Hold the existing team alive through manual or consented email writes.
    /// A create that finds it gone refuses with [`team_gone`].
    /// Record availability is independent of mailbox contribution consent.
    async fn team_exists(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
    ) -> Result<bool, CrmError> {
        let team = sqlx::query_scalar!(
            r#"SELECT id FROM team WHERE id = $1 FOR KEY SHARE"#,
            team_id,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(team.is_some())
    }

    /// Whether `(team, normalized_domain)` is on the team's blocklist.
    async fn domain_blocked(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        normalized_domain: &str,
    ) -> Result<bool, CrmError> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM crm_blocked_domains WHERE team_id = $1 AND domain = $2
            ) AS "blocked!"
            "#,
            team_id,
            normalized_domain,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Change an email exclusion without archiving or restoring records.
    /// Serialize against ingestion before taking domain or entity locks.
    async fn set_domain_blocked(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        blocked: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        if blocked {
            Self::guard_team_domain_exclusion(&mut tx, *team_id, domain).await?;
        }
        Self::lock_team_domain(&mut tx, team_id, domain).await?;

        if blocked {
            sqlx::query!(
                r#"
                INSERT INTO crm_blocked_domains (team_id, domain)
                VALUES ($1, $2)
                ON CONFLICT (team_id, domain) DO UPDATE SET archive_company_id = NULL, removal_id = NULL
                "#,
                team_id,
                domain,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        } else {
            let removed = sqlx::query!(
                r#"
                DELETE FROM crm_blocked_domains b
                WHERE b.team_id = $1
                  AND b.domain = $2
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
                  )
                "#,
                team_id,
                domain,
                actor,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            // An absent or other-member-private archive exclusion changes nothing and needs no backfill.
            if removed.rows_affected() == 0 {
                return tx
                    .commit()
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()));
            }
        }

        if !blocked {
            Self::schedule_contribution_history(&mut tx, *team_id, None, None).await?;
        }

        Self::invalidate_email_previews(&mut tx, *team_id).await?;

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Look up the company owning `(team, lower(domain))`. Returns
    /// `(id, hidden)`; `hidden` is read so new contacts can inherit it.
    ///
    /// `d.team_id` is filtered as well as `c.team_id`: the two are invariably
    /// equal (`crm_domains.team_id` is NOT NULL and every insert writes the
    /// owning company's team, which is never updated), but only the predicate
    /// on `crm_domains` lets the planner probe
    /// `crm_domains_team_id_lower_domain_unique (team_id, LOWER(domain))`.
    /// Without it the leading index column is unconstrained, so the lookup
    /// degrades to a full scan of `crm_domains` joined against every company
    /// in the team — while holding this team+domain's advisory lock.
    async fn find_company_by_domain(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        normalized_domain: &str,
    ) -> Result<Option<(uuid::Uuid, bool)>, CrmError> {
        let row = sqlx::query!(
            r#"
            SELECT c.id, c.hidden
            FROM crm_companies c
            JOIN crm_domains d ON d.company_id = c.id
            WHERE c.team_id = $1
              AND d.team_id = $1
              AND LOWER(d.domain) = $2
            LIMIT 1
            "#,
            team_id,
            normalized_domain,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(row.map(|r| (r.id, r.hidden)))
    }

    /// Whether `populate_contact` would leave every row as it is: a
    /// received message from a domain with no company, or a contact whose
    /// company, contact and source rows already cover this interaction,
    /// whichever of the contact's addresses the message used.
    /// A mailbox backfill enqueues a populate per message, so most repeat a
    /// contact the CRM already has; checking before the `(team, domain)`
    /// lock keeps them from queueing behind one another on a busy domain.
    /// `FOR KEY SHARE` waits for a depopulate deleting the source, so a
    /// skip can't leave a teardown standing that the locked path would
    /// have undone.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors populate_contact's arguments"
    )]
    async fn populate_changes_nothing(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        normalized_domain: &str,
        normalized_email: &str,
        name: Option<&str>,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> Result<bool, CrmError> {
        sqlx::query_scalar!(
            r#"
            SELECT
                (NOT $8 AND NOT EXISTS (
                    SELECT 1
                    FROM crm_companies c
                    JOIN crm_domains d ON d.company_id = c.id
                    WHERE c.team_id = $1
                      AND d.team_id = $1
                      AND LOWER(d.domain) = $3
                ) AND NOT EXISTS (
                    -- A contact elsewhere in the team that took this
                    -- address as a further one is refreshed by it.
                    SELECT 1
                    FROM crm_contact_emails ce
                    JOIN crm_contacts ct ON ct.id = ce.contact_id
                    WHERE ce.email = $4
                      AND ct.team_id = $1
                      AND LOWER(BTRIM(ct.email)) IS DISTINCT FROM ce.email
                ))
                OR EXISTS (
                    SELECT 1
                    FROM crm_contact_emails ce
                    JOIN crm_contacts ct ON ct.id = ce.contact_id
                    JOIN crm_companies c ON c.id = ct.company_id
                    JOIN crm_domains d ON d.company_id = c.id
                    JOIN crm_contact_sources s ON s.contact_id = ct.id
                    WHERE c.team_id = $1
                      AND d.team_id = $1
                      AND LOWER(d.domain) = $3
                      AND ce.email = $4
                      AND s.link_id = $2
                      AND (ct.name IS NOT NULL OR $5::text IS NULL)
                      AND c.last_interaction >= $7
                      AND ct.last_interaction >= $7
                      AND (NOT $8 OR (c.first_interaction <= $6 AND ct.first_interaction <= $6))
                    FOR KEY SHARE OF s
                ) AS "changes_nothing!"
            "#,
            team_id,
            link_id,
            normalized_domain,
            normalized_email,
            name,
            first_at,
            last_at,
            is_sent,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// Merge an interaction range into a company row.
    /// `last_interaction` always bumps via GREATEST; `first_interaction`
    /// only LEAST-merges on `is_sent = true` — received-direction
    /// populates must not pull the anchor backwards.
    async fn merge_company_interactions(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        company_id: &uuid::Uuid,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> Result<(), CrmError> {
        sqlx::query!(
            r#"UPDATE crm_companies
               SET updated_at = now(),
                   first_interaction = CASE
                       WHEN $4 THEN LEAST(first_interaction, $2)
                       ELSE first_interaction
                   END,
                   last_interaction = GREATEST(last_interaction, $3)
               WHERE id = $1"#,
            company_id,
            first_at,
            last_at,
            is_sent,
        )
        .execute(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// Insert a company and, when supplied, its domain, seeding interaction columns from
    /// the caller's known range. `custom_name` is the team-scoped
    /// display-name override (manual creation); populate passes `None`.
    /// `manually_created` stamps user-created rows so the depopulate
    /// orphan cleanup keeps them. When a domain is supplied, the caller must
    /// hold the per-`(team, domain)` advisory lock.
    ///
    /// Returns `(company_id, created)`. The domain insert carries a
    /// defensive ON CONFLICT — the advisory lock should prevent it, but
    /// if it fires we'd orphan the company we just inserted, so we
    /// recover by deleting it and returning the winner's id with
    /// `created = false`.
    #[allow(clippy::too_many_arguments)]
    async fn insert_company(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        company_id: uuid::Uuid,
        team_id: &uuid::Uuid,
        normalized_domain: Option<&str>,
        custom_name: Option<&str>,
        manually_created: bool,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        created_by: Option<&str>,
    ) -> Result<(uuid::Uuid, bool), CrmError> {
        let new_company = sqlx::query!(
            r#"
            INSERT INTO crm_companies
                (id, team_id, custom_name, manually_created, first_interaction, last_interaction, created_by)
            VALUES ($6, $1, $2, $3, $4, $5, $7)
            RETURNING id
            "#,
            team_id,
            custom_name,
            manually_created,
            first_at,
            last_at,
            company_id,
            created_by,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let Some(normalized_domain) = normalized_domain else {
            return Ok((new_company.id, true));
        };

        let domain_insert = sqlx::query!(
            r#"
            INSERT INTO crm_domains (company_id, team_id, domain)
            VALUES ($1, $2, $3)
            ON CONFLICT (team_id, LOWER(domain)) DO NOTHING
            "#,
            new_company.id,
            team_id,
            normalized_domain,
        )
        .execute(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if domain_insert.rows_affected() > 0 {
            return Ok((new_company.id, true));
        }

        sqlx::query!(r#"DELETE FROM crm_companies WHERE id = $1"#, new_company.id,)
            .execute(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let winner = sqlx::query_scalar!(
            r#"
            SELECT c.id
            FROM crm_companies c
            JOIN crm_domains d ON d.company_id = c.id
            WHERE c.team_id = $1
              AND LOWER(d.domain) = $2
            LIMIT 1
            "#,
            team_id,
            normalized_domain,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok((winner, false))
    }

    /// Atomically evaluates contact + parent-company private ownership and
    /// archive state, and hydrates the contact in one SQL statement for
    /// create-replay paths. Returns [`CrmError::ContactNotFoundForTeam`] when
    /// the contact or its parent company is private to another member, or when
    /// either is archived and `include_hidden` is `false`.
    async fn read_replay_contact(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<ReplayContact>, CrmError> {
        let row = sqlx::query!(
            r#"
            SELECT
                ((ct.visibility = 'team' OR ct.user_id = $3)
                 AND (ct.company_id IS NULL
                      OR (co.team_id = ct.team_id AND (co.visibility = 'team' OR co.user_id = $3))))
                    IS TRUE AS "privacy_visible!",
                (ct.hidden OR co.hidden IS TRUE) AS "archive_restricted!",
                ct.id,
                ct.company_id,
                ct.email,
                ct.name,
                ct.linkedin_url,
                ct.role,
                ct.hidden,
                ct.first_interaction,
                ct.last_interaction,
                ct.created_at,
                ct.updated_at,
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                    ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(ce.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY ce.created_at, ce.email
                ) AS "company_domain_emails!"
            FROM (
                SELECT * FROM crm_contacts WHERE id = $1 OFFSET 0
            ) ct
            LEFT JOIN LATERAL (
                SELECT team_id, hidden, visibility, user_id
                FROM crm_companies
                WHERE id = ct.company_id
                OFFSET 0
            ) co ON TRUE
            WHERE ct.team_id = $2
            "#,
            contact_id,
            team_id,
            actor,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let Some(row) = row else {
            return Ok(None);
        };
        if !row.privacy_visible || (!include_hidden && row.archive_restricted) {
            return Err(CrmError::ContactNotFoundForTeam);
        }
        Ok(Some(ReplayContact {
            contact: CrmContact {
                id: row.id,
                company_id: row.company_id,
                email: row.email,
                name: row.name,
                linkedin_url: row.linkedin_url,
                role: row.role,
                phones: row.phones,
                hidden: row.hidden,
                first_interaction: row.first_interaction,
                last_interaction: row.last_interaction,
                created_at: row.created_at,
                updated_at: row.updated_at,
                emails: row.emails,
                company_domain_emails: row.company_domain_emails,
            },
            archive_restricted: row.archive_restricted,
        }))
    }

    /// Revalidates `actor`'s live CRM access (and, when `archive_denial` is
    /// `Some`, their current admin or owner archive privilege) inside `tx`,
    /// holding a `FOR SHARE` lock on `team_user` until commit so a concurrent
    /// CRM access revocation, role demotion, or membership removal waits or
    /// rolls back the transaction.
    async fn recheck_member_crm_access(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: uuid::Uuid,
        actor: Option<&str>,
        archive_denial: Option<CrmError>,
    ) -> Result<(), CrmError> {
        let Some(actor) = actor else {
            return Ok(());
        };
        #[cfg(test)]
        if let Some(notify) = &self.before_member_lock {
            notify.notify_one();
        }
        let membership = sqlx::query!(
            r#"
            SELECT (crm_access OR team_role <> 'member') AS "crm_allowed!",
                   (team_role <> 'member') AS "archive_allowed!"
            FROM team_user
            WHERE team_id = $1 AND user_id = $2
            FOR SHARE
            "#,
            team_id,
            actor,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let Some(membership) = membership else {
            return Err(CrmError::AccessDenied);
        };
        if !membership.crm_allowed {
            return Err(CrmError::AccessDenied);
        }
        if let Some(denial) = archive_denial
            && !membership.archive_allowed
        {
            return Err(denial);
        }
        Ok(())
    }

    /// Validates the acting member's live team/CRM access (and archive role
    /// when `archive_denial` is `Some`) under a `FOR SHARE` lock on `team_user`
    /// before returning an error that would otherwise reveal record conflicts
    /// under an archived target.
    async fn check_contact_write_access(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: uuid::Uuid,
        actor: Option<&str>,
        recheck_member_access: bool,
        import: Option<&ImportMark>,
        archive_denial: Option<CrmError>,
    ) -> Result<(), CrmError> {
        if let Some(import) = import {
            if let Some(member) = &import.member {
                self.lock_import_member(tx, member, &import.request, archive_denial)
                    .await?;
            }
        } else if recheck_member_access {
            self.recheck_member_crm_access(tx, team_id, actor, archive_denial)
                .await?;
        }
        Ok(())
    }

    /// Inserts a `manually_created` contact for the team. With
    /// `file_by_domain`, the contact goes under the company for its email
    /// domain when [`Self::company_for_manual_contact`] names one.
    async fn insert_manual_contact(
        &self,
        team_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        file_by_domain: bool,
        options: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        let crm_core::companies_repo::ManualCreateOptions {
            id,
            import,
            actor,
            recheck_member_access,
            private,
            contact: fields,
        } = options;
        let normalized_email = email.map(str::to_ascii_lowercase);
        let domain = normalized_email
            .as_deref()
            .and_then(|email| email.split_once('@'))
            .map(|(_, domain)| domain);

        async {
            let mut tx = self.begin_population().await?;
            sqlx::query!("SET LOCAL statement_timeout = '15s'")
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            Self::lock_for_manual_create(&mut tx, *team_id, private).await?;

            // Serialize manual identity creation with other writes for this domain.
            // Contribution exclusions never change record visibility.
            if let Some(domain) = domain {
                Self::lock_team_domain(&mut tx, team_id, domain).await?;
            }

            if !Self::team_exists(&mut tx, team_id).await? {
                return Err(team_gone(import.as_ref()));
            }

            if let Some(id) = id {
                Self::lock_team_domain(&mut tx, team_id, &format!("create-contact:{id}")).await?;
                Self::refuse_made_import(&mut tx, import.as_ref()).await?;
                if let Some(replay) =
                    Self::read_replay_contact(&mut tx, team_id, &id, false, actor).await?
                {
                    #[cfg(test)]
                    if let Some(gate) = &self.before_replay_contact_pin {
                        gate.entered.notify_one();
                        gate.resume.notified().await;
                    }
                    // Pin the contact row `FOR SHARE` on the early-return path
                    // (where no company row lock follows) and re-read under that
                    // lock so a concurrent company merge cannot move the contact
                    // under another member's private survivor before commit.
                    let pinned = sqlx::query!(
                        r#"SELECT id FROM (
                               SELECT id, team_id FROM crm_contacts WHERE id = $1 OFFSET 0 FOR SHARE
                           ) ct WHERE ct.team_id = $2"#,
                        id,
                        team_id,
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    if pinned.is_none() {
                        return Err(CrmError::ContactNotFoundForTeam);
                    }
                    let Some(locked_replay) =
                        Self::read_replay_contact(&mut tx, team_id, &id, false, actor).await?
                    else {
                        return Err(CrmError::ContactNotFoundForTeam);
                    };
                    let _ = replay;
                    self.mark_import(&mut tx, import, None).await?;
                    if recheck_member_access {
                        self.recheck_member_crm_access(&mut tx, *team_id, actor, None)
                            .await?;
                    }
                    tx.commit()
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    return Ok(locked_replay.contact);
                }
            }

            let company_id = match domain.filter(|_| file_by_domain) {
                Some(domain) => {
                    match Self::company_for_manual_contact(
                        &mut tx,
                        team_id,
                        domain,
                        now,
                        actor,
                        MissingCompany::for_private(private),
                    )
                    .await?
                    {
                        ManualContactCompany::Company { id, .. } => Some(id),
                        ManualContactCompany::BlockedDomain
                        | ManualContactCompany::Hidden
                        | ManualContactCompany::Missing => None,
                    }
                }
                None => {
                    if let Some(domain) = domain {
                        Self::refuse_private_company_domain(&mut tx, team_id, domain, actor)
                            .await?;
                    }
                    None
                }
            };

            if let Some(email) = normalized_email.as_deref() {
                Self::refuse_private_contact_email(&mut tx, team_id, email, actor).await?;
            }

            // Each unique index covers one side only: a contact filed under the
            // company must not repeat the team's contact without a company.
            let inserted = match company_id {
                Some(company_id) => sqlx::query_scalar!(
                    r#"
                    INSERT INTO crm_contacts
                        (team_id, company_id, email, name, first_interaction, last_interaction, manually_created, id, created_by)
                    SELECT $1, $2, $3, $4, $5, $5, TRUE, COALESCE($6, gen_random_uuid()), $7
                    WHERE NOT EXISTS (
                        SELECT 1 FROM crm_contacts
                        WHERE team_id = $1 AND LOWER(email) = $3 AND company_id IS NULL
                    )
                    ON CONFLICT (company_id, email) DO NOTHING
                    RETURNING id
                    "#,
                    team_id,
                    company_id,
                    normalized_email,
                    name,
                    now,
                    id,
                    actor,
                )
                .fetch_optional(&mut *tx)
                .await,
                None => sqlx::query_scalar!(
                    r#"
                    INSERT INTO crm_contacts
                        (team_id, company_id, email, name, first_interaction, last_interaction, manually_created, id, created_by)
                    VALUES ($1, NULL, $2, $3, $4, $4, TRUE, COALESCE($5, gen_random_uuid()), $6)
                    ON CONFLICT (team_id, LOWER(email)) WHERE company_id IS NULL DO NOTHING
                    RETURNING id
                    "#,
                    team_id,
                    normalized_email,
                    name,
                    now,
                    id,
                    actor,
                )
                .fetch_optional(&mut *tx)
                .await,
            }
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let Some(contact_id) = inserted else {
                return Err(CrmError::ContactAlreadyExistsForCompany);
            };
            Self::store_new_contact_fields(&mut tx, contact_id, &fields).await?;
            if private {
                Self::keep_new_contact_private(&mut tx, *team_id, contact_id, actor).await?;
            }

            // Read back through the shared query: the address rows are written
            // by a trigger, after the insert's own RETURNING is computed.
            let contact = Self::read_contact(&mut *tx, team_id, &contact_id, true, true, actor)
                .await?
                .ok_or(CrmError::ContactNotFoundForTeam)?;

            self.mark_import(&mut tx, import, None).await?;
            if recheck_member_access {
                self.recheck_member_crm_access(&mut tx, *team_id, actor, None)
                    .await?;
            }
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            Ok(contact)
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    /// Refuses `normalized_domain` when another member's private company holds
    /// it in `team_id`, without revealing the holder's identity or mail state.
    pub(super) async fn refuse_private_company_domain(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &Uuid,
        normalized_domain: &str,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        if !Self::team_has_private_records(tx, *team_id).await? {
            return Ok(());
        }
        let Some((holder_id, _)) =
            Self::find_company_by_domain(tx, team_id, normalized_domain).await?
        else {
            return Ok(());
        };
        let private_owner = sqlx::query_scalar!(
            "SELECT user_id FROM crm_companies WHERE id = $1 AND team_id = $2 AND visibility = 'private'",
            holder_id,
            team_id,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .flatten();
        if crm_core::company_domains::reserved_by_teammate(private_owner.as_deref(), actor) {
            return Err(CrmError::CompanyDomainTaken(None));
        }
        Ok(())
    }

    /// Refuses `normalized_email` when another member's private contact or a
    /// contact under another member's private company holds it (primary or
    /// alias) in `team_id`. Runs inside the caller's locked transaction.
    pub(super) async fn refuse_private_contact_email(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &Uuid,
        normalized_email: &str,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        if !Self::team_has_private_records(tx, *team_id).await? {
            return Ok(());
        }
        let reserved = sqlx::query_scalar!(
            r#"
            WITH address AS MATERIALIZED (SELECT $2::text AS email)
            SELECT EXISTS (
                SELECT 1
                FROM address
                CROSS JOIN LATERAL (
                    SELECT ce.contact_id
                    FROM crm_contact_emails ce
                    WHERE ce.team_id = $1 AND ce.email BETWEEN address.email AND address.email
                    ORDER BY ce.email, ce.contact_id
                    OFFSET 0
                ) held
                CROSS JOIN LATERAL (
                    SELECT ct.team_id, ct.company_id, ct.visibility, ct.user_id
                    FROM crm_contacts ct
                    WHERE ct.id = held.contact_id
                    OFFSET 0
                ) ct
                LEFT JOIN LATERAL (
                    SELECT co.team_id, co.visibility, co.user_id
                    FROM crm_companies co
                    WHERE co.id = ct.company_id
                    OFFSET 0
                ) co ON TRUE
                WHERE ct.team_id = $1
                  AND (
                      (ct.visibility = 'private' AND ct.user_id IS DISTINCT FROM $3)
                      OR (co.team_id = $1 AND co.visibility = 'private' AND co.user_id IS DISTINCT FROM $3)
                  )
            ) AS "reserved!"
            "#,
            team_id,
            normalized_email,
            actor,
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if reserved {
            return Err(CrmError::ContactAlreadyExistsForTeam);
        }
        Ok(())
    }

    /// Reads one company's header, domains, directory display metadata, and
    /// `email_blocked` flag inside an open transaction (`contacts` empty).
    /// When `check_privacy` is true, private companies match only `actor`.
    pub(super) async fn read_company_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        check_privacy: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        // Mirrors `list_companies_for_soup`'s domain + directory join shape
        // but scoped to a single id. Domains arrive ordered by their
        // `created_at`, then id (as the preview batch orders them), so the
        // first row carries the "primary" domain and its
        // `crm_domain_directory` row contributes name/description.
        // First-interaction / last-interaction are aliased into the
        // CrmCompany.created_at / updated_at slots — same convention as
        // the soup listing.
        let rows = sqlx::query!(
            r#"
            SELECT
                c.id                AS "company_id!",
                c.custom_logo_file_id AS "custom_logo_file_id?",
                c.team_id           AS "company_team_id!",
                c.email_sync        AS "company_email_sync!",
                c.hidden            AS "company_hidden!",
                c.visibility = 'private' AS "company_private!",
                (NOT c.email_sync OR EXISTS (
                    SELECT 1 FROM (
                        SELECT lower(d.domain) AS domain
                        UNION
                        SELECT lower(substr(d.domain, i + 1))
                        FROM generate_series(1, length(d.domain)) i
                        WHERE substr(d.domain, i, 1) = '.'
                    ) suffix
                    WHERE EXISTS (
                        SELECT 1 FROM crm_blocked_domains b
                        WHERE b.team_id = c.team_id AND b.domain = suffix.domain
                    ) OR EXISTS (
                        SELECT 1 FROM (
                            SELECT company_id FROM crm_domains
                            WHERE team_id = c.team_id AND lower(domain) = suffix.domain
                            OFFSET 0
                        ) bd
                        WHERE (SELECT NOT bc.email_sync FROM (
                                   SELECT team_id, email_sync FROM crm_companies
                                   WHERE id = bd.company_id OFFSET 0
                               ) bc WHERE bc.team_id = c.team_id)
                    )
                )) AS "domain_email_blocked!",
                c.first_interaction AS "company_created_at!",
                c.last_interaction  AS "company_updated_at!",
                d.id                AS "domain_id?",
                d.domain            AS "domain?",
                d.created_at        AS "domain_created_at?",
                COALESCE(c.custom_name, dd.name) AS "display_name?",
                dd.description      AS "dir_description?",
                dd.icon_url         AS "dir_icon_url?"
            FROM (
                SELECT id, team_id, email_sync, hidden, visibility, user_id,
                       custom_name, custom_logo_file_id, first_interaction, last_interaction
                FROM crm_companies
                WHERE id = $1
                OFFSET 0
            ) c
            LEFT JOIN crm_domains d ON d.company_id = c.id
            LEFT JOIN crm_domain_directory dd
                ON LOWER(dd.domain) = LOWER(d.domain)
            WHERE c.team_id = $2
              AND ($3 OR c.hidden = FALSE)
              AND (NOT $4 OR c.visibility = 'team' OR c.user_id = $5)
            ORDER BY d.created_at ASC NULLS LAST, d.id
            "#,
            company_id,
            team_id,
            include_hidden,
            check_privacy,
            actor,
        )
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let email_blocked = rows.iter().any(|row| row.domain_email_blocked);
        let mut iter = rows.into_iter();
        let Some(first) = iter.next() else {
            return Ok(None);
        };

        // Display name is the team-scoped override when set, otherwise
        // the primary domain's directory name (first row by
        // `created_at ASC, id` per the ORDER BY). Description comes from
        // the directory.
        let name = first.display_name.clone();
        let description = first.dir_description.clone();
        let custom_logo_file_id = first.custom_logo_file_id;
        let icon_url = company_logo_url(custom_logo_file_id, first.dir_icon_url.clone())?;
        let private = first.company_private;

        let mut company = CrmCompany {
            id: first.company_id,
            team_id: first.company_team_id,
            email_sync: first.company_email_sync,
            hidden: first.company_hidden,
            created_at: first.company_created_at,
            updated_at: first.company_updated_at,
            domains: Vec::new(),
        };

        for row in std::iter::once(first).chain(iter) {
            if let (Some(id), Some(domain), Some(created_at)) =
                (row.domain_id, row.domain, row.domain_created_at)
            {
                company.domains.push(CrmDomain {
                    id,
                    company_id: company.id,
                    domain,
                    created_at,
                });
            }
        }

        Ok(Some(CrmCompanyWithContacts {
            icon_url,
            custom_logo_file_id,
            company,
            name,
            description,
            contacts: Vec::new(),
            email_blocked,
            private,
        }))
    }
}

struct ReplayContact {
    contact: CrmContact,
    archive_restricted: bool,
}

impl CompaniesRepository for CompaniesRepositoryImpl {
    async fn live_contact_interactions(
        &self,
        team: uuid::Uuid,
        link: uuid::Uuid,
        email: &str,
    ) -> Result<Option<crm_core::email_policy_work::EmailPolicyInteraction>, CrmError> {
        self.population_interactions(team, link, &email.trim().to_ascii_lowercase(), None)
            .await
    }

    async fn reserve_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<ImportReceipt, CrmError> {
        self.reserve_request(request, kind).await
    }

    async fn read_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportReceipt>, CrmError> {
        self.read_request(request, kind).await
    }

    async fn complete_import_request(
        &self,
        request: &ImportRequest,
        member: Option<&str>,
    ) -> Result<(), CrmError> {
        self.complete_request(request, member).await
    }

    async fn import_record_now_for_viewer(
        &self,
        team_id: &Uuid,
        kind: ImportRecordKind,
        record_id: &Uuid,
        actor: Option<&str>,
    ) -> Result<Option<Uuid>, CrmError> {
        self.record_now(team_id, kind, record_id, actor).await
    }

    #[tracing::instrument(
        skip_all,
        fields(listing = ?query.listing, limit = query.limit, rows = tracing::field::Empty),
        err
    )]
    async fn list_contacts_for_soup(
        &self,
        scope: crm_core::contact_listing::CrmContactListScope<'_>,
        viewer_id: &str,
        query: &crm_core::contact_listing::CrmContactListQuery,
    ) -> Result<Vec<crm_core::contact_listing::CrmContactForSoup>, CrmError> {
        let contacts = self
            .query_contacts_for_soup(scope, viewer_id, query)
            .await?;
        tracing::Span::current().record("rows", i64::try_from(contacts.len()).unwrap_or(i64::MAX));
        Ok(contacts)
    }

    #[tracing::instrument(skip(self), err)]
    async fn resolve_association(
        &self,
        scope: crm_core::contact_listing::CrmContactListScope<'_>,
        record: crm_core::association::CrmAssociation,
    ) -> Result<Option<crm_core::association::CrmRecordAssociation>, CrmError> {
        self.query_association(scope, record).await
    }

    async fn resolve_activity(
        &self,
        scope: crm_core::contact_listing::CrmContactListScope<'_>,
    ) -> Result<crm_core::association::CrmRecordAssociation, CrmError> {
        self.query_activity(scope).await
    }

    async fn preview_companies(
        &self,
        viewer_id: &str,
        company_ids: &[uuid::Uuid],
    ) -> Result<Vec<crm_core::previews::CrmCompanyPreview>, CrmError> {
        self.query_company_previews(viewer_id, company_ids).await
    }

    async fn preview_contacts(
        &self,
        viewer_id: &str,
        contact_ids: &[uuid::Uuid],
    ) -> Result<Vec<crm_core::previews::CrmContactPreview>, CrmError> {
        self.query_contact_previews(viewer_id, contact_ids).await
    }

    async fn activity_property_edges(
        &self,
        scope: crm_core::contact_listing::CrmContactListScope<'_>,
        entity_types: &[properties_types::EntityType],
    ) -> Result<Vec<crm_core::association::CrmActivityEdge>, CrmError> {
        self.query_activity_property_edges(scope, entity_types)
            .await
    }

    #[tracing::instrument(skip_all, fields(%team_id, %link_id, skipped = tracing::field::Empty), err)]
    #[allow(clippy::too_many_arguments)]
    async fn populate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
        name: Option<&str>,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> Result<(), CrmError> {
        let normalized_domain = domain.to_ascii_lowercase();
        let normalized_email = email.to_ascii_lowercase();

        let skipped = self
            .populate_changes_nothing(
                team_id,
                link_id,
                &normalized_domain,
                &normalized_email,
                name,
                first_at,
                last_at,
                is_sent,
            )
            .await?;
        tracing::Span::current().record("skipped", skipped);
        if skipped {
            return Ok(());
        }

        self.populate_company_contact(
            team_id,
            link_id,
            &normalized_domain,
            &normalized_email,
            name,
            None,
        )
        .await
        .map_err(lock_timeout_as_contended)
    }

    #[tracing::instrument(
        skip_all,
        fields(%team_id, %link_id, filed = tracing::field::Empty),
        err
    )]
    async fn populate_unfiled_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
        name: Option<&str>,
    ) -> Result<(), CrmError> {
        self.populate_personal_contact(
            team_id,
            link_id,
            &domain.to_ascii_lowercase(),
            &email.to_ascii_lowercase(),
            name,
            None,
        )
        .await
        .map_err(lock_timeout_as_contended)
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn create_contact_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        self.insert_manual_contact(team_id, email, name, now, false, options)
            .await
    }

    #[tracing::instrument(skip_all, fields(%team_id, filed = tracing::field::Empty), err)]
    async fn create_contact_for_email_domain_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        name: &str,
        now: DateTime<Utc>,
        options: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        let contact = self
            .insert_manual_contact(team_id, Some(email), name, now, true, options)
            .await?;
        tracing::Span::current().record("filed", contact.company_id.is_some());
        Ok(contact)
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn create_contact_with_domain_company(
        &self,
        team_id: &uuid::Uuid,
        new: crm_core::companies_repo::NewDomainContact<'_>,
    ) -> Result<(CrmContact, bool), CrmError> {
        let normalized_domain = new.domain.to_ascii_lowercase();
        let normalized_email = new.email.to_ascii_lowercase();

        async {
            let mut tx = self.begin_population().await?;
            sqlx::query!("SET LOCAL statement_timeout = '15s'")
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            Self::lock_private_records(&mut tx, *team_id, false).await?;
            Self::lock_team_domain(&mut tx, team_id, &normalized_domain).await?;

            if !Self::team_exists(&mut tx, team_id).await? {
                return Err(CrmError::CrmDisabledForTeam);
            }

            let existing =
                Self::find_company_by_domain(&mut tx, team_id, &normalized_domain).await?;
            let existing_company = match existing {
                Some((id, _)) => sqlx::query!(
                    "SELECT id, hidden, CASE WHEN visibility = 'private' THEN user_id END AS private_owner FROM crm_companies WHERE id = $1 AND team_id = $2 FOR UPDATE",
                    id,
                    team_id,
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?,
                None => None,
            };

            // A teammate's private company refuses as an archived one does.
            if let Some(company) = &existing_company
                && crm_core::company_domains::reserved_by_teammate(
                    company.private_owner.as_deref(),
                    new.actor,
                )
            {
                return Err(CrmError::CompanyAlreadyExistsForTeam);
            }

            // Check private-contact email reservations before inserting any
            // new company row so a refused contact never leaves an orphan
            // company behind.
            Self::refuse_private_contact_email(&mut tx, team_id, &normalized_email, new.actor)
                .await?;

            let (company_id, company_created) = match existing_company {
                Some(company) if company.hidden => {
                    return Err(if company.private_owner.is_some() {
                        CrmError::CompanyHidden
                    } else {
                        CrmError::CompanyAlreadyExistsForTeam
                    });
                }
                Some(company) => (company.id, false),
                None => {
                    let (id, created) = Self::insert_company(
                        &mut tx,
                        uuid::Uuid::now_v7(),
                        team_id,
                        Some(&normalized_domain),
                        Some(new.company_name),
                        true,
                        new.now,
                        new.now,
                        new.actor,
                    )
                    .await?;
                    if !created {
                        return Err(CrmError::CompanyAlreadyExistsForTeam);
                    }
                    (id, true)
                }
            };

            let new_contact_id = uuid::Uuid::now_v7();
            let inserted = sqlx::query_scalar!(
                r#"
                INSERT INTO crm_contacts
                    (team_id, company_id, email, name, first_interaction, last_interaction, manually_created, id, created_by)
                SELECT $1, $2, $3, $4, $5, $5, TRUE, $6, $7
                WHERE NOT EXISTS (
                    SELECT 1 FROM crm_contacts
                    WHERE team_id = $1 AND LOWER(email) = $3 AND company_id IS NULL
                )
                ON CONFLICT (company_id, email) DO NOTHING
                RETURNING id
                "#,
                team_id,
                company_id,
                Some(normalized_email.as_str()),
                new.contact_name,
                new.now,
                new_contact_id,
                new.actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let Some(contact_id) = inserted else {
                return Err(CrmError::ContactAlreadyExistsForCompany);
            };

            if company_created {
                sqlx::query!(
                    r#"
                    INSERT INTO crm_domain_directory (domain)
                    VALUES ($1)
                    ON CONFLICT (LOWER(domain)) DO NOTHING
                    "#,
                    normalized_domain,
                )
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            }

            let contact = Self::read_contact(&mut *tx, team_id, &contact_id, true, true, new.actor)
                .await?
                .ok_or(CrmError::ContactNotFoundForTeam)?;

            // Revalidate the acting member's CRM access after all privacy,
            // domain, and record locks and hold the share lock until commit so
            // a concurrent access revocation or membership removal waits.
            self.recheck_member_crm_access(&mut tx, *team_id, new.actor, None)
                .await?;

            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            Ok((contact, company_created))
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn list_blocked_domains_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        actor: Option<&str>,
    ) -> Result<Vec<CrmBlockedDomain>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = sqlx::query_as!(
            CrmBlockedDomain,
            r#"
            SELECT b.domain, b.created_at
            FROM crm_blocked_domains b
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
            ORDER BY b.domain
            "#,
            team_id,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(rows)
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn block_domain(&self, team_id: &uuid::Uuid, domain: &str) -> Result<(), CrmError> {
        self.set_domain_blocked(team_id, domain, true, None).await
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn unblock_domain_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        self.set_domain_blocked(team_id, domain, false, actor).await
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn create_company_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        domain: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        let crm_core::companies_repo::ManualCreateOptions {
            id,
            import,
            actor,
            recheck_member_access,
            private,
            contact: _,
        } = options;
        let normalized_domain = domain.map(str::to_ascii_lowercase);

        async {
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
            // Serialize ownership checks with private-record changes before domain locks.
            Self::lock_for_manual_create(&mut tx, *team_id, private).await?;
            // Same lock populate/depopulate take, so a concurrent populate
            // for the domain can't slip a row in between our existence
            // check and insert.
            if let Some(domain) = &normalized_domain {
                Self::lock_team_domain(&mut tx, team_id, domain).await?;
            }

            // Record creation does not require mailbox contribution.
            if !Self::team_exists(&mut tx, team_id).await? {
                return Err(team_gone(import.as_ref()));
            }

            if let Some(id) = id {
                Self::lock_team_domain(&mut tx, team_id, &format!("create-company:{id}")).await?;
                Self::refuse_made_import(&mut tx, import.as_ref()).await?;
                let existing = sqlx::query_scalar!(
                    r#"
                    SELECT (c.visibility = 'team' OR c.user_id = $3) IS TRUE AS "visible!"
                    FROM (
                        SELECT visibility, user_id, team_id
                        FROM crm_companies
                        WHERE id = $1
                        OFFSET 0
                    ) c
                    WHERE c.team_id = $2
                    "#,
                    id,
                    team_id,
                    actor,
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                if existing == Some(false) {
                    return Err(CrmError::CompanyNotFoundForTeam);
                }
                if existing == Some(true) {
                    let company =
                        Self::read_company_in_tx(&mut tx, team_id, &id, false, true, actor)
                            .await?
                            .ok_or(CrmError::CompanyNotFoundForTeam)?;
                    self.mark_import(&mut tx, import, None).await?;
                    if recheck_member_access {
                        self.recheck_member_crm_access(&mut tx, *team_id, actor, None)
                            .await?;
                    }
                    tx.commit()
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    return Ok(company);
                }
            }

            // Visible, archived or private to anyone: the same answer.
            if let Some(domain) = &normalized_domain
                && Self::find_company_by_domain(&mut tx, team_id, domain)
                    .await?
                    .is_some()
            {
                return Err(CrmError::CompanyAlreadyExistsForTeam);
            }

            // No email history yet: seed both interaction endpoints from
            // `now`; future populates merge real timestamps via
            // LEAST/GREATEST.
            let (company_id, created) = Self::insert_company(
                &mut tx,
                id.unwrap_or_else(uuid::Uuid::now_v7),
                team_id,
                normalized_domain.as_deref(),
                Some(name),
                true,
                now,
                now,
                actor,
            )
            .await?;
            if !created {
                // Unreachable while we hold the advisory lock; defensive.
                return Err(CrmError::CompanyAlreadyExistsForTeam);
            }
            if private {
                Self::keep_new_company_private(&mut tx, *team_id, company_id, actor).await?;
            }

            // Hydrate inside the locked transaction so domains + directory
            // metadata resolve identically to the GET endpoint without a
            // post-commit visibility gap. A freshly inserted company has no
            // contacts yet.
            let company =
                Self::read_company_in_tx(&mut tx, team_id, &company_id, true, true, actor)
                    .await?
                    .ok_or_else(|| {
                        CrmError::StorageLayerError(anyhow::anyhow!(
                            "created crm company vanished before hydration"
                        ))
                    })?;

            self.mark_import(&mut tx, import, None).await?;
            if recheck_member_access {
                self.recheck_member_crm_access(&mut tx, *team_id, actor, None)
                    .await?;
            }
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            Ok(company)
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    #[tracing::instrument(skip_all, fields(team_id = %target.team_id, company_id = %target.company_id), err)]
    async fn create_contact_for_company_with_id(
        &self,
        target: crm_core::companies_repo::ContactCompanyTarget,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        let crm_core::companies_repo::ContactCompanyTarget {
            team_id,
            company_id,
            include_hidden,
        } = target;
        let team_id = &team_id;
        let company_id = &company_id;
        let crm_core::companies_repo::ManualCreateOptions {
            id,
            import,
            actor,
            recheck_member_access,
            private,
            contact: fields,
        } = options;
        let normalized_email = email.map(str::to_ascii_lowercase);

        async {
            let mut tx = self.begin_population().await?;
            sqlx::query!("SET LOCAL statement_timeout = '15s'")
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            Self::lock_for_manual_create(&mut tx, *team_id, private).await?;

            if let Some((_, domain)) = normalized_email
                .as_deref()
                .and_then(|email| email.split_once('@'))
            {
                Self::lock_team_domain(&mut tx, team_id, domain).await?;
            }

            if !Self::team_exists(&mut tx, team_id).await? {
                return Err(team_gone(import.as_ref()));
            }

            if let Some(id) = id {
                Self::lock_team_domain(&mut tx, team_id, &format!("create-contact:{id}")).await?;
                Self::refuse_made_import(&mut tx, import.as_ref()).await?;
            }

            // Scope + authorize on the company row. FOR UPDATE serializes
            // with the hide/un-hide contact cascade so the inherited
            // `hidden` can't go stale between this read and our insert.
            // Hidden companies are unreachable for members
            // (`include_hidden = false`) — same 404 semantics as the reads.
            let company = sqlx::query!(
                r#"
                SELECT hidden, visibility = 'private' AS "is_private!"
                FROM crm_companies
                WHERE id = $1
                  AND team_id = $2
                  AND ($3 OR hidden = FALSE)
                  AND (visibility = 'team' OR user_id = $4)
                FOR UPDATE
                "#,
                company_id,
                team_id,
                include_hidden,
                actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let Some(company) = company else {
                return Err(CrmError::CompanyNotFoundForTeam);
            };

            let replay = match id {
                None => None,
                Some(id) => {
                    match Self::read_replay_contact(&mut tx, team_id, &id, include_hidden, actor)
                        .await
                    {
                        Ok(replay) => replay,
                        Err(CrmError::ContactNotFoundForTeam) => {
                            self.check_contact_write_access(
                                &mut tx,
                                *team_id,
                                actor,
                                recheck_member_access,
                                import.as_ref(),
                                company.hidden.then_some(CrmError::CompanyNotFoundForTeam),
                            )
                            .await?;
                            return Err(CrmError::ContactNotFoundForTeam);
                        }
                        Err(err) => return Err(err),
                    }
                }
            };
            if let Some(replay) = replay {
                let archive_denial = if company.hidden {
                    Some(CrmError::CompanyNotFoundForTeam)
                } else if replay.archive_restricted {
                    Some(CrmError::ContactNotFoundForTeam)
                } else {
                    None
                };
                if replay.contact.company_id == Some(*company_id) {
                    if import.is_some() {
                        self.mark_import(&mut tx, import, archive_denial).await?;
                    } else if recheck_member_access {
                        self.recheck_member_crm_access(&mut tx, *team_id, actor, archive_denial)
                            .await?;
                    }
                    tx.commit()
                        .await
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                    return Ok(replay.contact);
                }
                self.check_contact_write_access(
                    &mut tx,
                    *team_id,
                    actor,
                    recheck_member_access,
                    import.as_ref(),
                    archive_denial,
                )
                .await?;
                return Err(CrmError::ContactAlreadyExistsForCompany);
            }

            let archive_denial = company.hidden.then_some(CrmError::CompanyNotFoundForTeam);

            // New contacts inherit the company's `hidden` (matches
            // populate). `manually_created = TRUE` shields the row from the
            // depopulate orphan cleanup — it has no sources by
            // construction. No interaction history yet: both endpoints
            // seed from `now`; later populates merge via LEAST/GREATEST
            // and keep the manual name (first non-NULL wins).
            let inserted: Result<uuid::Uuid, CrmError> = async {
                // Refuse fresh inserts under an archived private parent even
                // when the owner is a team admin (`include_hidden = true`).
                if company.hidden && company.is_private {
                    return Err(CrmError::CompanyHidden);
                }

                if let Some(email) = normalized_email.as_deref() {
                    if let Some((_, domain)) = email.split_once('@') {
                        Self::refuse_private_company_domain(&mut tx, team_id, domain, actor)
                            .await?;
                    }
                    Self::refuse_private_contact_email(&mut tx, team_id, email, actor).await?;
                }

                let row = sqlx::query!(
                    r#"
                    INSERT INTO crm_contacts
                        (company_id, email, name, first_interaction, last_interaction, hidden, manually_created, team_id, id, created_by)
                    VALUES ($1, $2, $3, $4, $4, $5, TRUE, $6, COALESCE($7, gen_random_uuid()), $8)
                    ON CONFLICT (company_id, email) DO NOTHING
                    RETURNING id
                    "#,
                    company_id,
                    normalized_email,
                    name,
                    now,
                    company.hidden,
                    team_id,
                    id,
                    actor,
                )
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

                row.map(|row| row.id)
                    .ok_or(CrmError::ContactAlreadyExistsForCompany)
            }
            .await;

            let contact_id = match inserted {
                Ok(contact_id) => contact_id,
                Err(CrmError::StorageLayerError(err)) => {
                    return Err(CrmError::StorageLayerError(err));
                }
                Err(conflict) => {
                    self.check_contact_write_access(
                        &mut tx,
                        *team_id,
                        actor,
                        recheck_member_access,
                        import.as_ref(),
                        archive_denial,
                    )
                    .await?;
                    return Err(conflict);
                }
            };
            Self::store_new_contact_fields(&mut tx, contact_id, &fields).await?;
            if private {
                Self::keep_new_contact_private(&mut tx, *team_id, contact_id, actor).await?;
            }

            // Read back through the shared query: the address rows are written
            // by a trigger, after the insert's own RETURNING is computed.
            let contact = Self::read_contact(&mut *tx, team_id, &contact_id, true, true, actor)
                .await?
                .ok_or(CrmError::ContactNotFoundForTeam)?;

            if import.is_some() {
                self.mark_import(&mut tx, import, archive_denial).await?;
            } else if recheck_member_access {
                self.recheck_member_crm_access(&mut tx, *team_id, actor, archive_denial)
                    .await?;
            }
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            Ok(contact)
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    #[tracing::instrument(skip(self), err)]
    async fn depopulate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        let normalized_domain = domain.to_ascii_lowercase();
        let normalized_email = email.to_ascii_lowercase();
        let mut outcome = DepopulateContactOutcome::default();

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // Address edits hold this lock exclusively, so the addresses read
        // below are committed ones. Same order as population.
        Self::lock_email_privacy(&mut tx, *team_id, false).await?;
        // A population of this address from this mailbox holds the contact
        // lock from its mailbox scan to its commit; wait it out so the scan's
        // snapshot can't re-add what this teardown removes.
        Self::lock_contact_source(&mut tx, team_id, link_id, &normalized_email).await?;

        // A source stands for the whole contact, not one address: keep it
        // while this mailbox still has mail with another of its addresses.
        // Like population's mailbox scan, this runs before the domain lock,
        // so other writers of the domain don't wait on it.
        let mut checked_addresses = Vec::new();
        if let Some(target) =
            Self::find_depopulate_target(&mut tx, team_id, &normalized_domain, &normalized_email)
                .await?
        {
            checked_addresses =
                Self::other_addresses(&mut tx, target.contact_id, &normalized_email).await?;
            if Self::mailbox_has_mail_with(&mut tx, link_id, &checked_addresses).await? {
                tx.commit()
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                return Ok(outcome);
            }
        }

        let Some(row) =
            Self::lock_depopulate_target(&mut tx, team_id, &normalized_domain, &normalized_email)
                .await?
        else {
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(outcome);
        };

        // Bulk teardown and field edits lock companies before sources/contacts.
        // Re-read after waiting so teardown never acts on a stale orphan snapshot.
        if let Some(company_id) = row.company_id {
            sqlx::query!(
                "SELECT id FROM crm_companies WHERE id = $1 AND team_id = $2 FOR UPDATE",
                company_id,
                team_id
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        let Some(row) =
            Self::find_depopulate_target(&mut tx, team_id, &normalized_domain, &normalized_email)
                .await?
        else {
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(outcome);
        };

        // An address the contact gained since the check above ran is rare
        // enough to check here, under the locks.
        let unchecked: Vec<String> =
            Self::other_addresses(&mut tx, row.contact_id, &normalized_email)
                .await?
                .into_iter()
                .filter(|address| !checked_addresses.contains(address))
                .collect();
        if Self::mailbox_has_mail_with(&mut tx, link_id, &unchecked).await? {
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(outcome);
        }

        // Someone editing this person now works on them: lock the row, so
        // the check below sees the edit or the edit waits for the teardown.
        // Companies are locked above, in the order edits take.
        sqlx::query!(
            "SELECT id FROM crm_contacts WHERE id = $1 FOR UPDATE",
            row.contact_id
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // 1. What goes, by the rule a mailbox teardown uses, for this person
        //    alone: they go when this mailbox was their only source and nobody
        //    worked on them or their company, and their company goes with
        //    its last person if nobody worked on it either.
        let found = Self::qualify_in(&mut tx, *team_id, *link_id, false, Some(row.contact_id))
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // 2. Drop the per-link source row.
        let source_result = sqlx::query!(
            r#"
            DELETE FROM crm_contact_sources
            WHERE contact_id = $1 AND link_id = $2
            "#,
            row.contact_id,
            link_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        outcome.source_deleted = source_result.rows_affected() > 0;
        #[cfg(test)]
        if let Some(gate) = &self.after_depopulate_source {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }

        // 3. Delete the person, then the company (crm_domains cascades).
        if found.contacts.contains(&row.contact_id) {
            let contact_result = sqlx::query!(
                r#"DELETE FROM crm_contacts WHERE id = $1 AND manually_created = FALSE"#,
                row.contact_id,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            outcome.contact_deleted = contact_result.rows_affected() > 0;
            if outcome.contact_deleted {
                Self::record_contact_matching_change(&mut tx, *team_id, row.contact_id).await?;
            }
        }
        if let Some(company_id) = row
            .company_id
            .filter(|company| found.companies.contains(company))
        {
            let company_result =
                sqlx::query!(r#"DELETE FROM crm_companies WHERE id = $1"#, company_id,)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            outcome.company_deleted = company_result.rows_affected() > 0;
            if outcome.company_deleted {
                Self::record_company_matching_change(&mut tx, *team_id, company_id).await?;
            }
        }

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(outcome)
    }

    #[tracing::instrument(skip(self, email), err)]
    async fn has_depopulate_target(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        email: &str,
    ) -> Result<bool, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let target = Self::lock_depopulate_target(
            &mut tx,
            team_id,
            &domain.to_ascii_lowercase(),
            &email.to_ascii_lowercase(),
        )
        .await?;

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(target.is_some())
    }

    #[tracing::instrument(skip(self, pairs), fields(pair_count = pairs.len()), err)]
    async fn link_contact_pairs_with_sources(
        &self,
        pairs: &[(uuid::Uuid, String)],
    ) -> Result<Vec<(uuid::Uuid, String)>, CrmError> {
        if pairs.is_empty() {
            return Ok(Vec::new());
        }

        let (link_ids, emails): (Vec<uuid::Uuid>, Vec<String>) = pairs
            .iter()
            .map(|(link_id, email)| (*link_id, email.to_ascii_lowercase()))
            .unzip();

        let rows = sqlx::query!(
            r#"
            SELECT DISTINCT cs.link_id AS "link_id!", ce.email AS "email!"
            FROM UNNEST($1::uuid[], $2::text[]) AS p(link_id, email)
            JOIN crm_contact_emails ce ON ce.email = p.email
            JOIN crm_contact_sources cs
              ON cs.contact_id = ce.contact_id AND cs.link_id = p.link_id
            "#,
            &link_ids,
            &emails,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(rows
            .into_iter()
            .map(|row| (row.link_id, row.email))
            .collect())
    }

    #[tracing::instrument(
        skip(self),
        fields(companies = tracing::field::Empty, contacts = tracing::field::Empty),
        err
    )]
    async fn depopulate_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        self.depopulate_link_in_team_inner(team_id, link_id, DepopulateFence::Unconditional)
            .await
    }

    #[tracing::instrument(
        skip(self),
        fields(team_id = %team_id, link_id = %link_id, token, companies = tracing::field::Empty, contacts = tracing::field::Empty),
        err
    )]
    async fn depopulate_orphaned_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        token: i64,
    ) -> Result<(), CrmError> {
        self.depopulate_link_in_team_inner(team_id, link_id, DepopulateFence::OrphanedToken(token))
            .await
    }

    #[tracing::instrument(
        skip_all,
        fields(team_id = %team_id, link_id = %link_id, companies = tracing::field::Empty, contacts = tracing::field::Empty),
        err
    )]
    async fn depopulate_departed_member_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        departed_user_id: &str,
        link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        self.depopulate_link_in_team_inner(
            team_id,
            link_id,
            DepopulateFence::DepartedMember(departed_user_id),
        )
        .await
    }

    // The domain stays out of the span: it can come from an imported record.
    #[tracing::instrument(skip_all, err)]
    async fn lookup_domain_metadata(
        &self,
        domain: &str,
    ) -> Result<Option<DomainMetadata>, CrmError> {
        let normalized_domain = domain.to_ascii_lowercase();
        let row = sqlx::query!(
            r#"
            SELECT
                name, description, icon_url,
                apollo_organization_id, website_url, linkedin_url, twitter_url,
                facebook_url, industry, keywords, technologies,
                estimated_num_employees, annual_revenue, annual_revenue_printed,
                total_funding, total_funding_printed, latest_funding_stage,
                latest_funding_round_date, founded_year, publicly_traded_symbol,
                publicly_traded_exchange, phone, raw_address, street_address,
                city, state, postal_code, country, raw
            FROM crm_domain_directory
            WHERE LOWER(domain) = $1
            LIMIT 1
            "#,
            normalized_domain,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(row.map(|r| DomainMetadata {
            name: r.name,
            description: r.description,
            icon_url: r.icon_url,
            apollo_organization_id: r.apollo_organization_id,
            website_url: r.website_url,
            linkedin_url: r.linkedin_url,
            twitter_url: r.twitter_url,
            facebook_url: r.facebook_url,
            industry: r.industry,
            keywords: r.keywords.unwrap_or_default(),
            technologies: r.technologies.unwrap_or_default(),
            estimated_num_employees: r.estimated_num_employees,
            annual_revenue: r.annual_revenue,
            annual_revenue_printed: r.annual_revenue_printed,
            total_funding: r.total_funding,
            total_funding_printed: r.total_funding_printed,
            latest_funding_stage: r.latest_funding_stage,
            latest_funding_round_date: r.latest_funding_round_date,
            founded_year: r.founded_year,
            publicly_traded_symbol: r.publicly_traded_symbol,
            publicly_traded_exchange: r.publicly_traded_exchange,
            phone: r.phone,
            raw_address: r.raw_address,
            street_address: r.street_address,
            city: r.city,
            state: r.state,
            postal_code: r.postal_code,
            country: r.country,
            raw: r.raw,
        }))
    }

    // The domain stays out of the span: it can come from an imported record.
    #[tracing::instrument(skip_all, err)]
    async fn upsert_domain_metadata(
        &self,
        domain: &str,
        metadata: &DomainMetadata,
    ) -> Result<(), CrmError> {
        let normalized_domain = domain.to_ascii_lowercase();
        // First-write-wins for resolved rows; a pending row (NULL
        // `enriched_at`) is filled in. All-empty resolved rows are
        // negative-cache entries that suppress future resolver calls.
        sqlx::query!(
            r#"
            INSERT INTO crm_domain_directory (
                domain, name, description, icon_url,
                apollo_organization_id, website_url, linkedin_url, twitter_url,
                facebook_url, industry, keywords, technologies,
                estimated_num_employees, annual_revenue, annual_revenue_printed,
                total_funding, total_funding_printed, latest_funding_stage,
                latest_funding_round_date, founded_year, publicly_traded_symbol,
                publicly_traded_exchange, phone, raw_address, street_address,
                city, state, postal_code, country, raw, enriched_at
            )
            VALUES (
                $1, $2, $3, $4,
                $5, $6, $7, $8,
                $9, $10, $11, $12,
                $13, $14, $15,
                $16, $17, $18,
                $19, $20, $21,
                $22, $23, $24, $25,
                $26, $27, $28, $29, $30, now()
            )
            ON CONFLICT (LOWER(domain)) DO UPDATE SET
                name = EXCLUDED.name,
                description = EXCLUDED.description,
                icon_url = EXCLUDED.icon_url,
                apollo_organization_id = EXCLUDED.apollo_organization_id,
                website_url = EXCLUDED.website_url,
                linkedin_url = EXCLUDED.linkedin_url,
                twitter_url = EXCLUDED.twitter_url,
                facebook_url = EXCLUDED.facebook_url,
                industry = EXCLUDED.industry,
                keywords = EXCLUDED.keywords,
                technologies = EXCLUDED.technologies,
                estimated_num_employees = EXCLUDED.estimated_num_employees,
                annual_revenue = EXCLUDED.annual_revenue,
                annual_revenue_printed = EXCLUDED.annual_revenue_printed,
                total_funding = EXCLUDED.total_funding,
                total_funding_printed = EXCLUDED.total_funding_printed,
                latest_funding_stage = EXCLUDED.latest_funding_stage,
                latest_funding_round_date = EXCLUDED.latest_funding_round_date,
                founded_year = EXCLUDED.founded_year,
                publicly_traded_symbol = EXCLUDED.publicly_traded_symbol,
                publicly_traded_exchange = EXCLUDED.publicly_traded_exchange,
                phone = EXCLUDED.phone,
                raw_address = EXCLUDED.raw_address,
                street_address = EXCLUDED.street_address,
                city = EXCLUDED.city,
                state = EXCLUDED.state,
                postal_code = EXCLUDED.postal_code,
                country = EXCLUDED.country,
                raw = EXCLUDED.raw,
                enriched_at = EXCLUDED.enriched_at
            WHERE crm_domain_directory.enriched_at IS NULL
            "#,
            normalized_domain,
            metadata.name,
            metadata.description,
            metadata.icon_url,
            metadata.apollo_organization_id,
            metadata.website_url,
            metadata.linkedin_url,
            metadata.twitter_url,
            metadata.facebook_url,
            metadata.industry,
            &metadata.keywords,
            &metadata.technologies,
            metadata.estimated_num_employees,
            metadata.annual_revenue,
            metadata.annual_revenue_printed,
            metadata.total_funding,
            metadata.total_funding_printed,
            metadata.latest_funding_stage,
            metadata.latest_funding_round_date,
            metadata.founded_year,
            metadata.publicly_traded_symbol,
            metadata.publicly_traded_exchange,
            metadata.phone,
            metadata.raw_address,
            metadata.street_address,
            metadata.city,
            metadata.state,
            metadata.postal_code,
            metadata.country,
            metadata.raw,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(())
    }

    // The domain stays out of the span: it can come from an imported record.
    #[tracing::instrument(skip_all, err)]
    async fn insert_pending_domain(&self, domain: &str) -> Result<(), CrmError> {
        sqlx::query!(
            r#"
            INSERT INTO crm_domain_directory (domain)
            VALUES ($1)
            ON CONFLICT (LOWER(domain)) DO NOTHING
            "#,
            domain.to_ascii_lowercase(),
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn claim_pending_domains(
        &self,
        limit: i64,
        max_attempts: i16,
        attempted_before: DateTime<Utc>,
    ) -> Result<Vec<String>, CrmError> {
        // `crm_domains.domain` and directory domains are both stored
        // lower-cased, so plain equality uses `crm_domains_domain_idx`.
        sqlx::query_scalar!(
            r#"
            WITH candidate AS (
                SELECT dd.id
                FROM crm_domain_directory dd
                WHERE dd.enriched_at IS NULL
                  AND dd.enrichment_attempts < $2
                  AND (dd.enrichment_attempted_at IS NULL OR dd.enrichment_attempted_at < $3)
                  AND EXISTS (SELECT 1 FROM crm_domains d WHERE d.domain = dd.domain)
                ORDER BY dd.enrichment_attempted_at NULLS FIRST, dd.created_at
                LIMIT $1
                FOR UPDATE OF dd SKIP LOCKED
            )
            UPDATE crm_domain_directory dd
            SET enrichment_attempts = dd.enrichment_attempts + 1,
                enrichment_attempted_at = now()
            FROM candidate c
            WHERE dd.id = c.id
            RETURNING dd.domain
            "#,
            limit,
            max_attempts,
            attempted_before,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(skip_all, fields(%team_id, %company_id, email_sync), err)]
    async fn set_email_sync_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        email_sync: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Self::set_default_statement_timeout(&mut tx).await?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;

        let visible_company = sqlx::query!(
            r#"SELECT hidden, (visibility = 'private') AS "is_private!"
               FROM (
                   SELECT team_id, hidden, visibility, user_id
                   FROM crm_companies WHERE id = $1 OFFSET 0
               ) scoped
               WHERE team_id = $2 AND (visibility = 'team' OR user_id = $3)"#,
            company_id,
            team_id,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .ok_or(CrmError::CompanyNotFoundForTeam)?;

        if !email_sync && !visible_company.is_private {
            Self::guard_company_domain_exclusion(&mut tx, *team_id, *company_id).await?;
        }

        if email_sync {
            // A hidden company must be unhidden before removing its block.
            // FOR UPDATE blocks a concurrent hide flipping `hidden`
            // out from under us between the SELECT and the UPDATE.
            let row = sqlx::query!(
                r#"
                SELECT c.hidden
                FROM (
                    SELECT hidden, team_id, visibility, user_id
                    FROM crm_companies
                    WHERE id = $1
                    OFFSET 0
                    FOR UPDATE
                ) c
                WHERE c.team_id = $2
                  AND (c.visibility = 'team' OR c.user_id = $3)
                "#,
                company_id,
                team_id,
                actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let Some(row) = row else {
                return Err(CrmError::CompanyNotFoundForTeam);
            };
            if row.hidden {
                return Err(CrmError::CompanyHidden);
            }
        }

        // Scoping on (id, team_id) and visibility rejects cross-team and
        // other members' private companies as NotFound.
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_companies
            SET email_sync = $3
            WHERE id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, visibility, user_id
                    FROM crm_companies
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (target.visibility = 'team' OR target.user_id = $4)
            )
            RETURNING id
            "#,
            company_id,
            team_id,
            email_sync,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.is_none() {
            return Err(CrmError::CompanyNotFoundForTeam);
        }

        if !email_sync {
            // Keep the old API working while making active Team-company exclusions
            // explicit. Private companies never publish domains to the team list.
            sqlx::query!(
                r#"INSERT INTO crm_blocked_domains (team_id, domain)
                   SELECT $1, lower(d.domain)
                   FROM (SELECT id, team_id, hidden, visibility FROM crm_companies
                         WHERE id = $2 OFFSET 0) c
                   JOIN crm_domains d ON d.company_id = c.id
                   WHERE c.team_id = $1 AND NOT c.hidden AND c.visibility = 'team'
                   ON CONFLICT (team_id, domain) DO UPDATE SET archive_company_id = NULL, removal_id = NULL"#,
                team_id,
                company_id,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }

        if email_sync && !visible_company.is_private {
            // The legacy company switch removes exact team domain entries;
            // broader parent-domain and personal exclusions still apply.
            sqlx::query!(
                r#"DELETE FROM crm_blocked_domains b WHERE b.team_id = $1
                   AND EXISTS (SELECT 1 FROM crm_domains d WHERE d.company_id = $2 AND lower(d.domain) = b.domain)"#,
                team_id, company_id
            ).execute(&mut *tx).await.map_err(|e| CrmError::StorageLayerError(e.into()))?;
            Self::schedule_contribution_history(&mut tx, *team_id, None, None).await?;
        }

        Self::invalidate_email_previews(&mut tx, *team_id).await?;

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %company_id, hidden), err)]
    async fn set_company_hidden_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        hidden: bool,
        actor: Option<&str>,
    ) -> Result<CompanyHiddenPeople, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Self::set_default_statement_timeout(&mut tx).await?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        let visible_company = sqlx::query!(
            r#"SELECT archive_preserves_email, (visibility = 'private') AS "is_private!"
               FROM (
                   SELECT team_id, archive_preserves_email, visibility, user_id
                   FROM crm_companies WHERE id = $1 OFFSET 0
               ) c
               WHERE team_id = $2 AND (visibility = 'team' OR user_id = $3)"#,
            company_id,
            team_id,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?
        .ok_or(CrmError::CompanyNotFoundForTeam)?;
        if hidden && !visible_company.archive_preserves_email && !visible_company.is_private {
            Self::guard_company_domain_exclusion(&mut tx, *team_id, *company_id).await?;
        }

        // Domain locks block in-flight populates past their eligibility
        // check on both branches (a populate racing with un-hide must
        // not see a half-applied cascade either).
        Self::lock_company_domains(&mut tx, team_id, company_id).await?;

        let people = if hidden {
            // Keep legacy archive writes until all instances understand the
            // marker. A retry of a future marked archive must preserve its bit.
            // Scoping UPDATE on both id AND team_id rejects cross-team
            // callers as NotFound.
            let updated = sqlx::query_scalar!(
                r#"
                WITH previous AS MATERIALIZED (
                    SELECT id, hidden FROM (
                        SELECT id, team_id, hidden, visibility, user_id FROM crm_companies
                        WHERE id = $1 OFFSET 0 FOR UPDATE
                    ) scoped WHERE team_id = $2 AND (visibility = 'team' OR user_id = $3)
                )
                UPDATE crm_companies co
                SET hidden = TRUE, email_sync = CASE WHEN co.archive_preserves_email
                    THEN co.email_sync ELSE FALSE END
                FROM previous WHERE co.id = previous.id
                RETURNING previous.hidden IS DISTINCT FROM TRUE AS "matching_changed!"
                "#,
                company_id,
                team_id,
                actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let changed = updated.ok_or(CrmError::CompanyNotFoundForTeam)?;
            if changed {
                Self::record_company_matching_change(&mut tx, *team_id, *company_id).await?;
            }
            Self::record_company_contacts_matching_change(
                &mut tx,
                *team_id,
                *company_id,
                changed,
                hidden,
            )
            .await?;

            // Soft-hide contacts under this company that are visible to the
            // acting user so another member's private child contact keeps its
            // own individual archive bit across a Team hide/un-hide cycle.
            sqlx::query!(
                r#"UPDATE crm_contacts SET hidden = TRUE
                   WHERE company_id = $1 AND (visibility = 'team' OR user_id = $2) AND NOT hidden
                   RETURNING id, visibility = 'team' AS "team!", user_id"#,
                company_id,
                actor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|row| (row.id, row.team, row.user_id))
            .collect::<Vec<_>>()
        } else {
            // Serialize with additive deal copies before taking the company row lock.
            sqlx::query!("SELECT pg_advisory_xact_lock(1413824845, 2)")
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let locked = sqlx::query_scalar!(
                r#"SELECT id FROM (
                       SELECT id, team_id, visibility, user_id FROM crm_companies
                       WHERE id = $1 OFFSET 0 FOR UPDATE
                   ) scoped
                   WHERE team_id = $2 AND (visibility = 'team' OR user_id = $3)"#,
                company_id,
                team_id,
                actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            if locked.is_none() {
                return Err(CrmError::CompanyNotFoundForTeam);
            }

            // Remove only migrated archive-derived entries. Explicit adds
            // clear provenance, so an overlapping explicit block survives.
            sqlx::query!(
                "DELETE FROM crm_blocked_domains WHERE archive_company_id = $1 AND team_id = $2",
                company_id,
                team_id
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            // Restore eligibility without removing explicit team exclusions.
            // Probe the blocked-domain key for each domain and its parent suffixes.
            let updated = sqlx::query!(
                r#"
                WITH previous AS MATERIALIZED (
                    SELECT id, hidden, email_sync, archive_preserves_email FROM (
                        SELECT id, team_id, hidden, email_sync, archive_preserves_email, visibility, user_id FROM crm_companies
                        WHERE id = $1 OFFSET 0 FOR UPDATE
                    ) scoped WHERE team_id = $2 AND (visibility = 'team' OR user_id = $3)
                )
                UPDATE crm_companies co
                SET hidden = FALSE, archive_preserves_email = FALSE,
                    email_sync = CASE WHEN NOT previous.hidden OR previous.archive_preserves_email
                        THEN previous.email_sync ELSE NOT EXISTS (
                    SELECT 1 FROM crm_domains d
                    CROSS JOIN LATERAL (
                        SELECT lower(d.domain) AS domain
                        UNION
                        SELECT lower(substr(d.domain, i + 1))
                        FROM generate_series(1, length(d.domain)) i
                        WHERE substr(d.domain, i, 1) = '.'
                    ) suffix
                    WHERE d.company_id = $1
                      AND EXISTS (
                          SELECT 1 FROM crm_blocked_domains b
                          WHERE b.team_id = $2 AND b.domain = suffix.domain
                      )
                ) END
                FROM previous WHERE co.id = previous.id
                RETURNING previous.hidden IS DISTINCT FROM FALSE AS "matching_changed!",
                          co.email_sync,
                          previous.hidden OR NOT previous.email_sync AS "restore_history!"
                "#,
                company_id,
                team_id,
                actor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let updated = updated.ok_or(CrmError::CompanyNotFoundForTeam)?;
            // Copy only after the company becomes visible, and commit the deal,
            // ledger, contacts and email eligibility together. A failed copy rolls
            // restore back so archived values never leak through a shared pipeline.
            sqlx::query!(
                "SELECT crm_copy_company_deal_fields($1, true)",
                &[*company_id]
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            let changed = updated.matching_changed;
            if updated.email_sync && updated.restore_history {
                Self::schedule_contribution_history(&mut tx, *team_id, None, None).await?;
            }
            if changed {
                Self::record_company_matching_change(&mut tx, *team_id, *company_id).await?;
            }
            Self::record_company_contacts_matching_change(
                &mut tx,
                *team_id,
                *company_id,
                changed,
                hidden,
            )
            .await?;

            // Cascade: restore contacts visible to the acting user.
            sqlx::query!(
                r#"UPDATE crm_contacts SET hidden = FALSE
                   WHERE company_id = $1 AND (visibility = 'team' OR user_id = $2)
                   RETURNING id, visibility = 'team' AS "team!", user_id"#,
                company_id,
                actor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|row| (row.id, row.team, row.user_id))
            .collect::<Vec<_>>()
        };
        // Another member's private people keep their own archive bit, but
        // follow the company for their owner.
        let others = sqlx::query!(
            r#"SELECT id, user_id AS "owner!" FROM crm_contacts
               WHERE company_id = $1 AND visibility = 'private' AND NOT hidden
                 AND user_id IS NOT NULL AND user_id IS DISTINCT FROM $2"#,
            company_id,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let mut reached = CompanyHiddenPeople::default();
        for (id, team, owner) in people {
            match (team, owner) {
                (true, _) => reached.team.push(id),
                (false, Some(owner)) => reached.private.push((id, owner)),
                (false, None) => {}
            }
        }
        reached
            .private
            .extend(others.into_iter().map(|row| (row.id, row.owner)));
        Ok(reached)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %company_id, include_hidden), err)]
    async fn set_company_custom_name_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_companies
            SET custom_name = $3
            WHERE id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, hidden, visibility, user_id
                    FROM crm_companies
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (NOT target.hidden OR $4)
                  AND (target.visibility = 'team' OR target.user_id = $5)
            )
            RETURNING id
            "#,
            company_id,
            team_id,
            name,
            include_hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.is_none() {
            return Err(CrmError::CompanyNotFoundForTeam);
        }

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%company_id), err)]
    async fn set_company_custom_logo(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        file_id: Option<uuid::Uuid>,
        actor: &str,
        include_hidden: bool,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_companies
            SET custom_logo_file_id = $3
            WHERE id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, hidden, visibility, user_id
                    FROM crm_companies
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (target.visibility = 'team' OR target.user_id = $4)
                  AND EXISTS (
                      SELECT 1 FROM team_user
                      WHERE team_id = $2 AND user_id = $4
                        AND (crm_access OR team_role <> 'member')
                        AND (NOT target.hidden OR ($5 AND team_role <> 'member'))
                  )
            )
            RETURNING id
            "#,
            company_id,
            team_id,
            file_id,
            actor,
            include_hidden,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        tx.commit()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        updated.ok_or(CrmError::CompanyNotFoundForTeam)?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id, hidden), err)]
    async fn set_contact_hidden_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        hidden: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::set_default_statement_timeout(&mut tx).await?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        // Scope via the contact's team; cross-team = NotFound. Fence the ID
        // before the team predicate so stale statistics cannot scan the team
        // while reading the old visibility value.
        let updated = sqlx::query_scalar!(
            r#"
            WITH previous AS MATERIALIZED (
                SELECT scoped.id, scoped.hidden FROM (
                    SELECT id, team_id, company_id, hidden, visibility, user_id FROM crm_contacts
                    WHERE id = $1 OFFSET 0 FOR UPDATE
                ) scoped
                LEFT JOIN crm_companies co ON co.id = scoped.company_id
                WHERE scoped.team_id = $2
                  AND (scoped.visibility = 'team' OR scoped.user_id = $4)
                  AND (scoped.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $4)))
            )
            UPDATE crm_contacts ct SET hidden = $3
            FROM previous WHERE ct.id = previous.id
            RETURNING previous.hidden IS DISTINCT FROM $3 AS "matching_changed!"
            "#,
            contact_id,
            team_id,
            hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.ok_or(CrmError::ContactNotFoundForTeam)? {
            Self::record_contact_matching_change(&mut tx, *team_id, *contact_id).await?;
        }
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id, include_hidden), err)]
    async fn set_contact_name_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_contacts ct
            SET name = $3, manually_created = TRUE
            WHERE ct.id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, company_id, hidden, visibility, user_id
                    FROM crm_contacts
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (target.visibility = 'team' OR target.user_id = $5)
                  AND ($4 OR target.hidden = FALSE)
                  AND (target.company_id IS NULL OR EXISTS (
                      SELECT 1
                      FROM (
                          SELECT id, team_id, hidden, visibility, user_id
                          FROM crm_companies
                          WHERE id = target.company_id
                          OFFSET 0
                      ) co
                      WHERE co.team_id = $2
                        AND (co.visibility = 'team' OR co.user_id = $5)
                        AND ($4 OR co.hidden = FALSE)
                  ))
            )
            RETURNING ct.id
            "#,
            contact_id,
            team_id,
            name,
            include_hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.is_none() {
            return Err(CrmError::ContactNotFoundForTeam);
        }

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id), err)]
    async fn set_contact_role_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        role: Option<&str>,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        // The scope, private visibility, and hidden guard match set_contact_linkedin_for_viewer.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_contacts ct
            SET role = $3, manually_created = TRUE
            WHERE ct.id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, company_id, hidden, visibility, user_id
                    FROM crm_contacts
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (target.visibility = 'team' OR target.user_id = $5)
                  AND ($4 OR target.hidden = FALSE)
                  AND (target.company_id IS NULL OR EXISTS (
                      SELECT 1
                      FROM (
                          SELECT id, team_id, hidden, visibility, user_id
                          FROM crm_companies
                          WHERE id = target.company_id
                          OFFSET 0
                      ) co
                      WHERE co.team_id = $2
                        AND (co.visibility = 'team' OR co.user_id = $5)
                        AND ($4 OR co.hidden = FALSE)
                  ))
            )
            RETURNING ct.id
            "#,
            contact_id,
            team_id,
            role,
            include_hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.is_none() {
            return Err(CrmError::ContactNotFoundForTeam);
        }

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id), err)]
    async fn set_contact_linkedin_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        linkedin_url: Option<&str>,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE crm_contacts ct
            SET linkedin_url = $3, manually_created = TRUE
            WHERE ct.id = (
                SELECT target.id
                FROM (
                    SELECT id, team_id, company_id, hidden, visibility, user_id
                    FROM crm_contacts
                    WHERE id = $1
                    OFFSET 0
                ) target
                WHERE target.team_id = $2
                  AND (target.visibility = 'team' OR target.user_id = $5)
                  AND ($4 OR target.hidden = FALSE)
                  AND (target.company_id IS NULL OR EXISTS (
                      SELECT 1
                      FROM (
                          SELECT id, team_id, hidden, visibility, user_id
                          FROM crm_companies
                          WHERE id = target.company_id
                          OFFSET 0
                      ) co
                      WHERE co.team_id = $2
                        AND (co.visibility = 'team' OR co.user_id = $5)
                        AND ($4 OR co.hidden = FALSE)
                  ))
            )
            RETURNING ct.id
            "#,
            contact_id,
            team_id,
            linkedin_url,
            include_hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if updated.is_none() {
            return Err(CrmError::ContactNotFoundForTeam);
        }

        Ok(())
    }

    async fn update_contact_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        update: &crm_core::contact_update::ContactFieldUpdate,
        include_hidden: bool,
        actor: Option<&str>,
        may_change_visibility: bool,
    ) -> Result<CrmContact, CrmError> {
        self.update_contact_details(
            team_id,
            contact_id,
            update,
            include_hidden,
            actor,
            may_change_visibility,
        )
        .await
    }

    async fn update_company_domains(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        update: &crm_core::company_domains::CompanyDomainUpdate,
        editor: crm_core::company_domains::CompanyDomainEditor,
        actor: Option<&str>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        self.update_company_domain_rows(team_id, company_id, update, editor, actor)
            .await
    }

    async fn current_member_authority(
        &self,
        user_id: &str,
    ) -> Result<Option<crm_core::companies_repo::CrmMemberAuthority>, CrmError> {
        super::member_access::current_member_authority(&self.pool, user_id).await
    }

    #[tracing::instrument(skip_all, err)]
    async fn get_team_id_for_user(&self, macro_id: &str) -> Result<Option<uuid::Uuid>, CrmError> {
        sqlx::query_scalar!(
            r#"
            SELECT team_id
            FROM team_user
            WHERE user_id = $1
            ORDER BY team_role DESC
            LIMIT 1
            "#,
            macro_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(skip_all, fields(link_id = %link_id, active_only), err)]
    async fn get_team_ids_for_link(
        &self,
        link_id: &uuid::Uuid,
        owner_macro_id: &str,
        active_only: bool,
    ) -> Result<Vec<uuid::Uuid>, CrmError> {
        if active_only {
            sqlx::query_scalar!(
                r#"
                SELECT team_id AS "team_id!" FROM (
                    SELECT team_id FROM team_user WHERE user_id = $2
                    UNION
                    SELECT c.team_id
                    FROM crm_email_consent c
                    WHERE c.link_id = $1 AND c.user_id = $2 AND c.owner_kind = 'shared'
                      AND (c.enabled OR c.selected_enabled)
                ) teams
                ORDER BY team_id
                "#,
                link_id,
                owner_macro_id,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))
        } else {
            // Recursive loose index skip-scan over crm_contact_sources_link_team_idx
            // (link_id, team_id) finds distinct source teams in O(teams) B-tree
            // probes rather than scanning every contact row sourced by link_id.
            sqlx::query_scalar!(
                r#"
                WITH RECURSIVE source_teams(team_id) AS (
                    (
                        SELECT s.team_id
                        FROM crm_contact_sources s
                        WHERE s.link_id = $1 AND s.team_id IS NOT NULL
                        ORDER BY s.team_id
                        LIMIT 1
                    )
                    UNION ALL
                    SELECT next_team.team_id
                    FROM source_teams prev
                    CROSS JOIN LATERAL (
                        SELECT s.team_id
                        FROM crm_contact_sources s
                        WHERE s.link_id = $1 AND s.team_id > prev.team_id
                        ORDER BY s.team_id
                        LIMIT 1
                    ) next_team
                )
                SELECT team_id AS "team_id!"
                FROM (
                    SELECT team_id FROM team_user WHERE user_id = $2
                    UNION
                    SELECT c.team_id FROM crm_email_consent c WHERE c.link_id = $1
                    UNION
                    SELECT st.team_id FROM source_teams st WHERE st.team_id IS NOT NULL
                ) teams
                ORDER BY team_id
                "#,
                link_id,
                owner_macro_id,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))
        }
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id), err)]
    async fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Vec<(uuid::Uuid, i64)>, CrmError> {
        // Every departure runs this. A team with no inbox shared and no
        // teardown queued has nothing to revoke or drain, so it skips the
        // exclusive privacy lock, which waits for population to finish.
        let pending_work = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                       SELECT 1 FROM crm_email_consent
                       WHERE team_id = $1 AND owner_kind = 'shared' AND (enabled OR selected_enabled)
                   ) OR EXISTS (
                       SELECT 1 FROM crm_email_teardown_queue WHERE team_id = $1
                   ) AS "pending_work!""#,
            team_id,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if !pending_work {
            return Ok(Vec::new());
        }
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
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;

        let candidates = sqlx::query_scalar!(
            r#"SELECT link_id
               FROM crm_email_consent
               WHERE team_id = $1
                 AND owner_kind = 'shared'
                 AND (enabled OR selected_enabled)
               ORDER BY link_id"#,
            team_id,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if !candidates.is_empty() {
            // Preserve canonical email_links (ORDER BY id) -> crm_email_consent lock
            // order so inserting into crm_email_policy_audit (FK -> email_links) and
            // crm_email_teardown_queue cannot 40P01-deadlock with PgMailboxSync::remove.
            let locked_candidates: Vec<Uuid> = sqlx::query_scalar!(
                "SELECT id FROM email_links WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE",
                &candidates,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

            let revoked = if locked_candidates.is_empty() {
                Vec::new()
            } else {
                sqlx::query!(
                    r#"UPDATE crm_email_consent c
                       SET enabled = FALSE,
                           selected_enabled = FALSE,
                           updated_at = now()
                       WHERE c.team_id = $1
                         AND c.link_id = ANY($2)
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
                                 WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $1
                                 OFFSET 0
                             ) tu ON TRUE
                         )
                       RETURNING c.user_id, c.link_id, c.consent_incarnation, c.policy_version,
                                 c.mode, c.active_rule_revision"#,
                    team_id,
                    &locked_candidates,
                )
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?
            };

            if !revoked.is_empty() {
                let revoked_links: Vec<Uuid> = revoked.iter().map(|r| r.link_id).collect();
                sqlx::query!(
                    r#"INSERT INTO crm_email_teardown_queue (team_id, link_id, token)
                       SELECT $1,
                              u.link_id,
                              nextval(pg_get_serial_sequence('public.crm_email_teardown_queue', 'token'))
                         FROM unnest($2::uuid[]) AS u(link_id)
                       ON CONFLICT (team_id, link_id) DO UPDATE
                           SET token = EXCLUDED.token,
                               created_at = now()"#,
                    team_id,
                    &revoked_links,
                )
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;

                let action =
                    serde_json::to_value(crm_core::email_rules::EmailPolicyAuditAction::Withdrawn)
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                let actor_kind =
                    serde_json::to_value(crm_core::email_rules::EmailPolicyActorKind::System)
                        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                for row in &revoked {
                    sqlx::query!(
                        r#"INSERT INTO crm_email_policy_audit
                           (team_id, user_id, owner_kind, event_id, link_id, consent_incarnation,
                            policy_version, action, actor_kind, previous_revision, next_revision, details)
                           VALUES ($1, $2, 'shared', $3, $4, $5, $6, $7::jsonb #>> '{}', $8::jsonb #>> '{}', $9, $9, $10)"#,
                        team_id,
                        row.user_id,
                        Uuid::now_v7(),
                        row.link_id,
                        row.consent_incarnation,
                        row.policy_version,
                        action,
                        actor_kind,
                        row.active_rule_revision,
                        serde_json::json!({ "mode": row.mode, "enabled": false, "reason": "no_team_delegates" }),
                    )
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
                }
            }
        }

        let pending = sqlx::query!(
            r#"SELECT link_id, token
               FROM crm_email_teardown_queue
               WHERE team_id = $1
               ORDER BY link_id"#,
            team_id,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if !pending.is_empty() {
            let pending_links: Vec<Uuid> = pending.iter().map(|r| r.link_id).collect();
            Self::invalidate_email_previews(&mut tx, *team_id).await?;
            sqlx::query!(
                "DELETE FROM crm_email_policy_work WHERE team_id = $1 AND link_id = ANY($2)",
                team_id,
                &pending_links,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(pending.into_iter().map(|r| (r.link_id, r.token)).collect())
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn crm_scope_precheck_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        domains: &[String],
        addresses: &[String],
        actor: Option<&str>,
    ) -> Result<CrmScopePrecheck, CrmError> {
        let crm_enabled = true;
        if domains.is_empty() && addresses.is_empty() {
            return Ok(CrmScopePrecheck {
                crm_enabled,
                domains: Vec::new(),
                addresses: Vec::new(),
            });
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::set_default_statement_timeout(&mut tx).await?;

        let domain_statuses: Vec<CrmDomainStatus> = if domains.is_empty() {
            Vec::new()
        } else {
            // `WITH ORDINALITY` + `ORDER BY input.ord` preserves the
            // input order (contract on `CrmScopePrecheck.domains`).
            sqlx::query!(
                r#"
                SELECT
                    input.domain                       AS "domain!",
                    (c.id IS NOT NULL)                 AS "exists!",
                    COALESCE(c.hidden, FALSE)          AS "company_hidden!",
                    COALESCE(c.email_sync, FALSE)      AS "email_sync!"
                FROM UNNEST($2::text[]) WITH ORDINALITY AS input(domain, ord)
                LEFT JOIN LATERAL (
                    SELECT company_id
                    FROM crm_domains
                    WHERE team_id = $1 AND LOWER(domain) = input.domain
                    OFFSET 0
                ) d ON TRUE
                LEFT JOIN LATERAL (
                    SELECT id, hidden, email_sync
                    FROM crm_companies
                    WHERE id = d.company_id
                      AND team_id = $1
                      AND (visibility = 'team' OR user_id = $3)
                    OFFSET 0
                ) c ON d.company_id IS NOT NULL
                ORDER BY input.ord
                "#,
                team_id,
                domains,
                actor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|r| CrmDomainStatus {
                domain: r.domain,
                exists: r.exists,
                company_hidden: r.company_hidden,
                email_sync: r.email_sync,
            })
            .collect()
        };

        let address_statuses: Vec<CrmAddressStatus> = if addresses.is_empty() {
            Vec::new()
        } else {
            // Explicit contacts can repeat an email under different companies.
            // Probe `(team_id, email)` with ordered equal bounds and primary-key
            // lateral fences so stale statistics never widen into a team scan,
            // collapsing visible associations per input in caller order.
            sqlx::query!(
                r#"
                SELECT
                    input.address                          AS "address!",
                    COALESCE(m.found, FALSE)               AS "exists!",
                    COALESCE(m.contact_hidden, FALSE)      AS "contact_hidden!",
                    COALESCE(m.company_hidden, FALSE)      AS "company_hidden!",
                    COALESCE(m.email_sync,     FALSE)      AS "email_sync!"
                FROM UNNEST($2::text[]) WITH ORDINALITY AS input(address, ord)
                LEFT JOIN LATERAL (
                    SELECT
                        COUNT(*) > 0 AS found,
                        BOOL_OR(ct.hidden) AS contact_hidden,
                        BOOL_OR(COALESCE(c.hidden, FALSE)) AS company_hidden,
                        BOOL_AND(COALESCE(c.email_sync, TRUE)) AS email_sync
                    FROM (
                        SELECT ce.contact_id
                        FROM crm_contact_emails ce
                        WHERE ce.team_id = $1
                          AND ce.email BETWEEN input.address AND input.address
                        ORDER BY ce.email, ce.contact_id
                        OFFSET 0
                    ) ce
                    CROSS JOIN LATERAL (
                        SELECT ct.team_id, ct.company_id, ct.hidden, ct.visibility, ct.user_id
                        FROM crm_contacts ct
                        WHERE ct.id = ce.contact_id
                        OFFSET 0
                    ) ct
                    LEFT JOIN LATERAL (
                        SELECT c.id, c.team_id, c.hidden, c.email_sync, c.visibility, c.user_id
                        FROM crm_companies c
                        WHERE c.id = ct.company_id
                        OFFSET 0
                    ) c ON TRUE
                    WHERE ct.team_id = $1
                      AND (ct.visibility = 'team' OR ct.user_id = $3)
                      AND (
                          ct.company_id IS NULL
                          OR (
                              c.id IS NOT NULL
                              AND c.team_id = $1
                              AND (c.visibility = 'team' OR c.user_id = $3)
                          )
                      )
                ) m ON TRUE
                ORDER BY input.ord
                "#,
                team_id,
                addresses,
                actor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .into_iter()
            .map(|r| CrmAddressStatus {
                address: r.address,
                exists: r.exists,
                contact_hidden: r.contact_hidden,
                company_hidden: r.company_hidden,
                email_sync: r.email_sync,
            })
            .collect()
        };

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(CrmScopePrecheck {
            crm_enabled,
            domains: domain_statuses,
            addresses: address_statuses,
        })
    }

    #[tracing::instrument(
        skip_all,
        fields(%team_id, company_ids = company_ids.len(), searching = search.is_some(), limit),
        err
    )]
    async fn list_companies_for_soup_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        user_id: &str,
        actor: Option<&str>,
        company_ids: &[uuid::Uuid],
        hidden: crm_core::companies_repo::CrmCompanyHiddenFilter,
        search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        let sort_method_str = match sort {
            CrmCompanyListSort::UpdatedAt => "updated_at",
            CrmCompanyListSort::CreatedAt => "created_at",
            CrmCompanyListSort::ViewedAt => "viewed_at",
            CrmCompanyListSort::ViewedUpdated => "viewed_updated",
            CrmCompanyListSort::Name { ascending } => {
                return self
                    .list_companies_by_name(
                        team_id,
                        user_id,
                        actor,
                        company_ids,
                        hidden,
                        search,
                        ascending,
                        cursor,
                        limit,
                    )
                    .await;
            }
        };
        // Keyset seek past the previous soup page's last row. Compared as
        // (sort_ts, id::text) to match the main soup query's tiebreak in
        // pg_soup_repo/expanded/by_cursor.rs. NULL = first page.
        let cursor_ts = cursor.as_ref().map(|c| c.last_sort_ts);
        let cursor_id = cursor.as_ref().map(|c| c.last_id.to_string());
        let hidden_param = hidden.as_sql_param();

        // Rows arrive contiguous per company with the primary domain first.
        // `$5` (`hidden_param`): `Some(false)` = active only, `Some(true)` =
        // archived only, `None` = both on bounded (`<= 500`) explicit-id
        // branches (`> 500` and browse branches default `NULL` to `FALSE`).
        // Admin/owner role checks are enforced upstream in
        // `CrmService::list_companies_for_soup`.
        let query = sqlx::query_file_as!(
            CompanySoupRow,
            "src/companies_repo/list_companies_for_soup.sql",
            team_id,
            company_ids,
            limit,
            sort_method_str,
            hidden_param,
            cursor_ts,
            cursor_id,
            user_id,
            search,
            actor,
        );
        // Both search and private-heavy browse pages can scan across the team's
        // companies before filling `LIMIT`, so bound every read consistently.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = query
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        fold_company_soup_rows(rows)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %company_id, include_hidden), err)]
    async fn list_contacts_for_company_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        // Authorize first: a company id that isn't the team's must be
        // indistinguishable from one that doesn't exist, so we 404
        // rather than returning an empty list (which would confirm the
        // id belongs to another team). `include_hidden = false` (the
        // member-role default) also treats hidden companies as not
        // found; `include_hidden = true` (admin/owner) makes hidden
        // companies reachable so admins can manage their contacts.
        let Some(company) = self
            .visible_company(team_id, company_id, include_hidden, actor)
            .await?
        else {
            return Err(CrmError::CompanyNotFoundForTeam);
        };

        self.read_company_contacts(&company).await
    }

    #[tracing::instrument(
        skip_all,
        fields(
            %team_id,
            %company_id,
            include_hidden,
            archived = query.archived,
            searched = !query.search.is_empty(),
            continued = query.cursor.is_some(),
            limit = query.limit,
            contacts = tracing::field::Empty,
        ),
        err
    )]
    async fn list_company_contacts_page_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
        query: &CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        let page = self
            .query_company_contacts_page(team_id, company_id, include_hidden, actor, query)
            .await?;
        tracing::Span::current().record("contacts", page.contacts.len());
        Ok(page)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id, include_hidden), err)]
    async fn get_contact_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        // Team scope comes from the contact's own team (contacts need not
        // have a company). For non-admins (`include_hidden =
        // false`), a hidden contact OR a hidden parent company is
        // treated as "not found" so existence doesn't leak. For
        // admin/owner (`include_hidden = true`) every visible contact is
        // reachable so the admin can see and unhide it.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let contact =
            Self::read_contact(&mut *tx, team_id, contact_id, include_hidden, true, actor).await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(contact)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id, include_hidden), err)]
    async fn get_contact_detail_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmContactDetail>, CrmError> {
        // `read_contact` with its company's summary in the same statement.
        // Visibility is `read_contact`'s: a member never reaches a contact
        // under a hidden company, so a summary is hidden only for admins.
        // The name resolves as `get_company_for_team_for_viewer` resolves it:
        // the team's override, else the directory name of the oldest domain,
        // which is also the domain shown when the company has no name.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let row = sqlx::query!(
            r#"
            SELECT
                ct.id,
                ct.company_id,
                ct.email,
                ct.name,
                ct.linkedin_url,
                ct.role,
                ct.hidden,
                ct.first_interaction,
                ct.last_interaction,
                ct.created_at,
                ct.updated_at,
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                    ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(ce.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY ce.created_at, ce.email
                ) AS "company_domain_emails!",
                CASE WHEN co.team_id = ct.team_id THEN co.id END AS "summary_id?",
                COALESCE(co.custom_name, primary_domain.name) AS "summary_name?",
                primary_domain.domain AS "summary_domain?",
                co.hidden AS "summary_hidden?",
                co.visibility = 'private' AS "summary_private?",
                ct.visibility = 'private' AS "private!"
            FROM (
                SELECT id, team_id, company_id, email, name, linkedin_url, role,
                       hidden, visibility, user_id,
                       first_interaction, last_interaction, created_at, updated_at
                FROM crm_contacts
                WHERE id = $1
                OFFSET 0
            ) ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            LEFT JOIN LATERAL (
                SELECT d.domain, dd.name
                FROM (
                    SELECT d.domain
                    FROM crm_domains d
                    WHERE d.company_id = co.id
                    ORDER BY d.created_at ASC NULLS LAST, d.id
                    LIMIT 1
                ) d
                LEFT JOIN crm_domain_directory dd
                    ON LOWER(dd.domain) = LOWER(d.domain)
            ) primary_domain ON TRUE
            WHERE ct.team_id = $2
              AND ($3 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $4)
              AND (ct.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $4)))
            "#,
            contact_id,
            team_id,
            include_hidden,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let Some(row) = row else {
            return Ok(None);
        };
        let company = row.summary_id.map(|id| CrmCompanySummary {
            id,
            name: row.summary_name,
            domain: row.summary_domain,
            hidden: row.summary_hidden.unwrap_or_default(),
            private: row.summary_private.unwrap_or_default(),
        });
        let private = row.private || company.as_ref().is_some_and(|company| company.private);
        Ok(Some(CrmContactDetail {
            contact: CrmContact {
                id: row.id,
                company_id: row.company_id,
                email: row.email,
                name: row.name,
                linkedin_url: row.linkedin_url,
                role: row.role,
                phones: row.phones,
                hidden: row.hidden,
                first_interaction: row.first_interaction,
                last_interaction: row.last_interaction,
                created_at: row.created_at,
                updated_at: row.updated_at,
                emails: row.emails,
                company_domain_emails: row.company_domain_emails,
            },
            company,
            private,
            own_private: row.private,
        }))
    }

    #[tracing::instrument(skip_all, fields(%team_id, query_len = query.len(), limit, include_hidden), err)]
    async fn search_contacts_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        query: &str,
        limit: i64,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = sqlx::query!(
            r#"
            SELECT
                ct.id,
                ct.company_id,
                ct.email,
                ct.name,
                ct.linkedin_url,
                ct.role,
                ct.hidden,
                ct.first_interaction,
                ct.last_interaction,
                ct.created_at,
                ct.updated_at,
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                    ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(ce.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY ce.created_at, ce.email
                ) AS "company_domain_emails!"
            FROM crm_contacts ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            WHERE ct.team_id = $1
              AND ($4 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $5)
              AND (ct.company_id IS NULL OR (co.team_id = $1 AND (co.visibility = 'team' OR co.user_id = $5)))
              AND (
                  STRPOS(LOWER(ct.email), LOWER($2)) > 0
                  OR STRPOS(LOWER(COALESCE(ct.name, '')), LOWER($2)) > 0
              )
            ORDER BY ct.last_interaction DESC, ct.id DESC
            LIMIT $3
            "#,
            team_id,
            query,
            limit,
            include_hidden,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(rows
            .into_iter()
            .map(|row| CrmContact {
                id: row.id,
                company_id: row.company_id,
                email: row.email,
                name: row.name,
                linkedin_url: row.linkedin_url,
                role: row.role,
                phones: row.phones,
                hidden: row.hidden,
                first_interaction: row.first_interaction,
                last_interaction: row.last_interaction,
                created_at: row.created_at,
                updated_at: row.updated_at,
                emails: row.emails,
                company_domain_emails: row.company_domain_emails,
            })
            .collect())
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id), err)]
    async fn list_contacts_sharing_addresses_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        limit: i64,
        actor: Option<&str>,
    ) -> Result<Vec<SharedAddressContact>, CrmError> {
        // How many people hold one address is the team's data, not the
        // request's, so the read is capped in time as well as in rows.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = sqlx::query!(
            r#"
            SELECT
                held.id AS "id!",
                held.name,
                held.email,
                held.company_id,
                COALESCE(held.custom_name, primary_domain.name, primary_domain.domain) AS company_name,
                ARRAY(
                    SELECT theirs.email
                    FROM crm_contact_emails theirs
                    JOIN crm_contact_emails mine
                      ON mine.team_id = theirs.team_id AND mine.email = theirs.email
                    WHERE theirs.contact_id = held.id AND mine.contact_id = $2
                    ORDER BY theirs.email
                ) AS "shared_addresses!"
            FROM (
                SELECT ct.id, ct.name, ct.email, ct.company_id, ct.last_interaction, co.custom_name
                FROM crm_contacts ct
                LEFT JOIN crm_companies co ON co.id = ct.company_id
                WHERE ct.team_id = $1
                  AND ct.id <> $2
                  AND ct.id IN (
                      SELECT other.contact_id
                      FROM crm_contact_emails mine
                      JOIN crm_contact_emails other
                        ON other.team_id = mine.team_id AND other.email = mine.email
                      WHERE mine.contact_id = $2 AND mine.team_id = $1
                  )
                  AND ct.hidden = FALSE
                  AND co.hidden IS NOT TRUE
                  AND (ct.visibility = 'team' OR ct.user_id = $4)
                  AND (ct.company_id IS NULL OR (co.team_id = $1 AND (co.visibility = 'team' OR co.user_id = $4)))
                ORDER BY ct.last_interaction DESC, ct.id DESC
                LIMIT $3
            ) held
            -- Named after the cut, so the directory is read for the rows
            -- returned only.
            LEFT JOIN LATERAL (
                SELECT d.domain, dd.name
                FROM (
                    SELECT d.domain
                    FROM crm_domains d
                    WHERE d.company_id = held.company_id
                    ORDER BY d.created_at ASC NULLS LAST, d.id
                    LIMIT 1
                ) d
                LEFT JOIN crm_domain_directory dd
                    ON LOWER(dd.domain) = LOWER(d.domain)
            ) primary_domain ON TRUE
            ORDER BY held.last_interaction DESC, held.id DESC
            "#,
            team_id,
            contact_id,
            limit,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(rows
            .into_iter()
            .map(|row| SharedAddressContact {
                id: row.id,
                name: row.name,
                email: row.email,
                company_id: row.company_id,
                company_name: row.company_name,
                shared_addresses: row.shared_addresses,
            })
            .collect())
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn get_contact_by_email_for_team(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        // Filter ownership before ambiguity detection or hydration. An admin
        // can include archives but cannot see another member's private record.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = sqlx::query!(
            r#"
            WITH address AS MATERIALIZED (SELECT LOWER($1::text) AS email)
            SELECT
                ct.id,
                ct.company_id,
                ct.email,
                ct.name,
                ct.linkedin_url,
                ct.role,
                ct.hidden,
                ct.first_interaction,
                ct.last_interaction,
                ct.created_at,
                ct.updated_at,
                ARRAY(
                    SELECT held.email FROM crm_contact_emails held
                    WHERE held.contact_id = ct.id
                    ORDER BY held.email <> LOWER(BTRIM(ct.email)), held.created_at, held.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT held.email FROM crm_contact_emails held
                    WHERE held.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(held.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY held.created_at, held.email
                ) AS "company_domain_emails!"
            FROM address
            CROSS JOIN LATERAL (
                SELECT contact_id FROM crm_contact_emails
                WHERE team_id = $2 AND email BETWEEN address.email AND address.email
                ORDER BY email, contact_id OFFSET 0
            ) ce
            CROSS JOIN LATERAL (
                SELECT * FROM crm_contacts WHERE id = ce.contact_id OFFSET 0
            ) ct
            LEFT JOIN LATERAL (
                SELECT team_id, hidden, visibility, user_id FROM crm_companies
                WHERE id = ct.company_id OFFSET 0
            ) co ON TRUE
            WHERE ct.team_id = $2
              AND ($3 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $4)
              AND (ct.company_id IS NULL OR
                   (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $4)))
            LIMIT 2
            "#,
            email,
            team_id,
            include_hidden,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if rows.len() > 1 {
            return Err(CrmError::InvalidRequest(
                "Multiple contacts use this email. Select a contact by ID instead.".into(),
            ));
        }

        Ok(rows.into_iter().next().map(|row| CrmContact {
            id: row.id,
            company_id: row.company_id,
            email: row.email,
            name: row.name,
            linkedin_url: row.linkedin_url,
            role: row.role,
            phones: row.phones,
            hidden: row.hidden,
            first_interaction: row.first_interaction,
            last_interaction: row.last_interaction,
            created_at: row.created_at,
            updated_at: row.updated_at,
            emails: row.emails,
            company_domain_emails: row.company_domain_emails,
        }))
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn get_company_by_domain_for_team(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::set_default_statement_timeout(&mut tx).await?;

        // `crm_domains_team_id_lower_domain_unique` holds at most one row.
        let company_id = sqlx::query_scalar!(
            "SELECT d.company_id FROM crm_domains d
             CROSS JOIN LATERAL (
                 SELECT team_id, visibility, user_id FROM crm_companies
                 WHERE id = d.company_id OFFSET 0
             ) c
             WHERE d.team_id = $1 AND LOWER(d.domain) = $2 AND c.team_id = $1
               AND (c.visibility = 'team' OR c.user_id = $3)",
            team_id,
            domain,
            actor,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // Re-check visibility on the returning read so a concurrent flip to
        // private between domain resolution and hydration cannot leak fields.
        let company = match company_id {
            Some(company_id) => {
                Self::read_company_in_tx(&mut tx, team_id, &company_id, include_hidden, true, actor)
                    .await?
            }
            None => None,
        };
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(company)
    }

    #[tracing::instrument(skip_all, fields(%team_id, domain_count = domains.len()), err)]
    async fn find_visible_company_ids_by_domains(
        &self,
        team_id: &uuid::Uuid,
        domains: &[String],
        actor: Option<&str>,
    ) -> Result<std::collections::HashMap<String, uuid::Uuid>, CrmError> {
        const DOMAIN_LOOKUP_BATCH: usize = 1_000;
        let mut resolved = std::collections::HashMap::with_capacity(domains.len());
        if domains.is_empty() {
            return Ok(resolved);
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::set_default_statement_timeout(&mut tx).await?;
        for chunk in domains.chunks(DOMAIN_LOOKUP_BATCH) {
            let rows = sqlx::query!(
                r#"
                SELECT LOWER(d.domain) AS "domain!", d.company_id
                FROM UNNEST($2::text[]) AS req(domain)
                CROSS JOIN LATERAL (
                    SELECT company_id, domain
                    FROM crm_domains
                    WHERE team_id = $1 AND LOWER(domain) = req.domain
                    OFFSET 0
                ) d
                CROSS JOIN LATERAL (
                    SELECT team_id, hidden, visibility, user_id
                    FROM crm_companies
                    WHERE id = d.company_id
                    OFFSET 0
                ) c
                WHERE c.team_id = $1
                  AND c.hidden = FALSE
                  AND (c.visibility = 'team' OR c.user_id = $3)
                "#,
                team_id,
                chunk,
                actor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            for row in rows {
                resolved.insert(row.domain, row.company_id);
            }
        }
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(resolved)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %company_id, include_hidden, include_contacts), err)]
    async fn get_company_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        include_contacts: bool,
        actor: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::set_default_statement_timeout(&mut tx).await?;
        let found =
            Self::read_company_in_tx(&mut tx, team_id, company_id, include_hidden, true, actor)
                .await?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        let Some(mut found) = found else {
            return Ok(None);
        };

        // The read above checked the company's team, hidden flag, and private
        // ownership; child contacts still filter per-contact ownership.
        if include_contacts {
            let Some(visible) =
                VisibleCompany::from_read(&found.company, team_id, include_hidden, actor)
            else {
                return Ok(None);
            };
            found.contacts = self.read_company_contacts(&visible).await?;
        }

        Ok(Some(found))
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_team_settings(&self, team_id: &Uuid) -> Result<CrmTeamSettings, CrmError> {
        let row = sqlx::query!(
            r#"
            SELECT edit_stages_role AS "edit_stages_role: CrmPermissionRole",
                   move_closed_deals_role AS "move_closed_deals_role: CrmPermissionRole",
                   delete_records_role AS "delete_records_role: CrmPermissionRole",
                   closed_stage_ids,
                   legacy_stage_ids AS "legacy_stage_ids: sqlx::types::Json<BTreeMap<Uuid, Uuid>>",
                   default_stages AS "default_stages: sqlx::types::Json<Vec<TeamStage>>",
                   team_views,
                   default_team_view_id,
                   exclude_personal_emails,
                   default_currency
            FROM team_crm_settings
            WHERE team_id = $1
            "#,
            team_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(row
            .map(|r| CrmTeamSettings {
                edit_stages_role: r.edit_stages_role.into(),
                move_closed_deals_role: r.move_closed_deals_role.into(),
                delete_records_role: r.delete_records_role.into(),
                closed_stage_ids: r.closed_stage_ids,
                legacy_stage_ids: r.legacy_stage_ids.0,
                default_stages: r.default_stages.map(|stages| stages.0),
                team_views: r.team_views,
                default_team_view_id: r.default_team_view_id,
                exclude_personal_emails: r.exclude_personal_emails,
                default_currency: r.default_currency,
            })
            .unwrap_or_default())
    }

    #[tracing::instrument(skip(self, patch), err)]
    async fn update_team_settings(
        &self,
        team_id: &Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        // Roles bind as text and cast in SQL; NULL = keep current value.
        let edit_stages = patch.edit_stages_role.map(|r| r.as_db_str());
        let move_closed = patch.move_closed_deals_role.map(|r| r.as_db_str());
        let delete_records = patch.delete_records_role.map(|r| r.as_db_str());
        // The two nullable columns need a separate "provided" flag: NULL
        // is a meaningful new value, so COALESCE can't express "keep".
        let closed_provided = patch.closed_stage_ids.is_some();
        let closed_value: Option<Vec<Uuid>> = patch.closed_stage_ids.clone().flatten();
        let default_provided = patch.default_team_view_id.is_some();
        let default_value: Option<String> = patch.default_team_view_id.clone().flatten();
        let legacy_value = patch.legacy_stage_ids.as_ref().map(sqlx::types::Json);
        let stages_provided = patch.default_stages.is_some();
        let stages_value = patch
            .default_stages
            .as_ref()
            .and_then(Option::as_ref)
            .map(sqlx::types::Json);

        let row = sqlx::query!(
            r#"
            INSERT INTO team_crm_settings (
                team_id, edit_stages_role, move_closed_deals_role, delete_records_role,
                closed_stage_ids, team_views, default_team_view_id, legacy_stage_ids,
                exclude_personal_emails, default_stages, default_currency
            )
            VALUES (
                $1,
                COALESCE($2::text::team_role, 'admin'),
                COALESCE($3::text::team_role, 'admin'),
                COALESCE($4::text::team_role, 'admin'),
                CASE WHEN $5 THEN $6::uuid[] END,
                COALESCE($7, '[]'::jsonb),
                CASE WHEN $8 THEN $9 END,
                COALESCE($10, '{}'::jsonb),
                COALESCE($11, TRUE),
                CASE WHEN $12 THEN $13::jsonb END,
                COALESCE($14, 'USD')
            )
            ON CONFLICT (team_id) DO UPDATE SET
                edit_stages_role       = COALESCE($2::text::team_role, team_crm_settings.edit_stages_role),
                move_closed_deals_role = COALESCE($3::text::team_role, team_crm_settings.move_closed_deals_role),
                delete_records_role    = COALESCE($4::text::team_role, team_crm_settings.delete_records_role),
                closed_stage_ids       = CASE WHEN $5 THEN $6::uuid[] ELSE team_crm_settings.closed_stage_ids END,
                team_views             = COALESCE($7, team_crm_settings.team_views),
                default_team_view_id   = CASE WHEN $8 THEN $9 ELSE team_crm_settings.default_team_view_id END,
                legacy_stage_ids       = COALESCE($10, team_crm_settings.legacy_stage_ids),
                exclude_personal_emails = COALESCE($11, team_crm_settings.exclude_personal_emails),
                default_stages         = CASE WHEN $12 THEN $13::jsonb ELSE team_crm_settings.default_stages END,
                default_currency       = COALESCE($14, team_crm_settings.default_currency),
                updated_at             = now()
            RETURNING
                edit_stages_role AS "edit_stages_role!: CrmPermissionRole",
                move_closed_deals_role AS "move_closed_deals_role!: CrmPermissionRole",
                delete_records_role AS "delete_records_role!: CrmPermissionRole",
                closed_stage_ids,
                team_views AS "team_views!",
                default_team_view_id,
                legacy_stage_ids AS "legacy_stage_ids!: sqlx::types::Json<BTreeMap<Uuid, Uuid>>",
                exclude_personal_emails AS "exclude_personal_emails!",
                default_stages AS "default_stages: sqlx::types::Json<Vec<TeamStage>>",
                default_currency AS "default_currency!"
            "#,
            team_id,
            edit_stages as Option<&str>,
            move_closed as Option<&str>,
            delete_records as Option<&str>,
            closed_provided,
            closed_value.as_deref(),
            patch.team_views.as_ref(),
            default_provided,
            default_value.as_deref(),
            legacy_value as Option<sqlx::types::Json<&BTreeMap<Uuid, Uuid>>>,
            patch.exclude_personal_emails,
            stages_provided,
            stages_value as Option<sqlx::types::Json<&Vec<TeamStage>>>,
            patch.default_currency.as_deref(),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        if patch.exclude_personal_emails.is_some() {
            Self::invalidate_email_previews(&mut tx, *team_id).await?;
        }

        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(CrmTeamSettings {
            edit_stages_role: row.edit_stages_role.into(),
            move_closed_deals_role: row.move_closed_deals_role.into(),
            delete_records_role: row.delete_records_role.into(),
            closed_stage_ids: row.closed_stage_ids,
            legacy_stage_ids: row.legacy_stage_ids.0,
            default_stages: row.default_stages.map(|stages| stages.0),
            team_views: row.team_views,
            default_team_view_id: row.default_team_view_id,
            exclude_personal_emails: row.exclude_personal_emails,
            default_currency: row.default_currency,
        })
    }
}

impl DefaultStageStore for CompaniesRepositoryImpl {
    async fn default_stages(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Option<Vec<TeamStage>>, CrmError> {
        Ok(self
            .get_team_settings(&access.team_id())
            .await?
            .default_stages)
    }
}

impl TeamSettingsStore for CompaniesRepositoryImpl {
    async fn read_team_settings(&self, team_id: &Uuid) -> Result<CrmTeamSettings, CrmError> {
        self.get_team_settings(team_id).await
    }

    async fn patch_team_settings(
        &self,
        team_id: &Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        self.update_team_settings(team_id, patch).await
    }
}

impl crm_core::auth::CrmMemberAccess for CompaniesRepositoryImpl {
    async fn member_has_crm_access(
        &self,
        team_id: Uuid,
        user_id: &str,
    ) -> Result<bool, crm_core::model::CrmError> {
        super::member_access::member_has_crm_access(&self.pool, team_id, user_id).await
    }
}

/// Why a create found its team gone: an import's team was deleted since its
/// preflight; anything else writes to a team without a CRM.
fn team_gone<Mark>(import: Option<&Mark>) -> CrmError {
    match import {
        Some(_) => CrmError::ImportTeamChanged,
        None => CrmError::CrmDisabledForTeam,
    }
}

/// Resolve only after company access has admitted the row. Static image bytes
/// use the same unguessable-id model as channel and profile pictures.
pub(crate) fn company_logo_url(
    file_id: Option<uuid::Uuid>,
    automatic: Option<String>,
) -> Result<Option<String>, CrmError> {
    match file_id {
        Some(id) => {
            let base = service_urls::StaticFilePublicUrl::new()
                .map_err(|error| CrmError::StorageLayerError(error.into()))?;
            Ok(Some(format!(
                "{}/file/{id}",
                base.as_ref().trim_end_matches('/')
            )))
        }
        None => Ok(automatic),
    }
}
