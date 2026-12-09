//! Removals and the CRM Trash: what only one mailbox added, deleted with a
//! copy kept in `crm_record_removals` / `crm_removed_records`.
//!
//! Lock order, as every CRM writer takes them: a removal locks the actor's
//! `team_user` row and the mailbox owner's consent `FOR SHARE`, then the
//! companies and then the people it removes, each in id order. It takes no
//! privacy lock: like mailbox teardown it is a bulk delete, and a consent
//! change must never wait on it. A restore takes the exclusive privacy lock
//! first (a restored archived company excludes its domains again), then the
//! mailbox guard, then the removal's row, then writes the records.

use std::collections::HashSet;

use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    email_rules::{EmailPolicyActorKind, EmailPolicyAuditAction},
    mailbox_removal::{
        QualifiedRecords, RecordRemoval, RecordRemovalDetail, RemovalCommand, RemovalCommitted,
        RemovalError, RemovalScope, RemovedCompany, RemovedContact, RemovedRecord, RestoreOutcome,
        SharedMailbox, TRASH_DAYS, TRASH_DETAIL_LIMIT, TRASH_LIST_LIMIT,
        service::MailboxRemovalRepository,
    },
    model::CrmError,
};

struct LockedActor {
    admin: bool,
}

fn db(error: sqlx::Error) -> RemovalError {
    match error.as_database_error().and_then(|e| e.code()).as_deref() {
        // A lock wait past the transaction's lock_timeout, a deadlock, or a
        // record created meanwhile with a restored record's domain or address.
        Some("55P03" | "40P01" | "23505") => RemovalError::Crm(CrmError::Contended),
        _ => RemovalError::Crm(CrmError::StorageLayerError(error.into())),
    }
}

fn count(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl CompaniesRepositoryImpl {
    /// What only `link_id` added to the team and nobody worked on: the set a
    /// removal moves to the Trash and mailbox teardown deletes. With
    /// `contact`, only that person and their company are considered.
    #[tracing::instrument(
        name = "crm.mailbox_records.qualify",
        skip_all,
        fields(
            team_id = %team_id,
            link_id = %link_id,
            contact_id = ?contact,
            archived_companies,
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
        ),
        err
    )]
    pub(in crate::companies_repo) async fn qualify_in(
        conn: &mut PgConnection,
        team_id: Uuid,
        link_id: Uuid,
        archived_companies: bool,
        contact: Option<Uuid>,
    ) -> Result<QualifiedRecords, sqlx::Error> {
        // Teardown also uses this query, without the removal endpoint's timeout.
        // Bound that path while preserving any timeout its caller already set.
        sqlx::query!(
            "SELECT set_config('statement_timeout', CASE WHEN current_setting('statement_timeout') = '0' THEN '60s' ELSE current_setting('statement_timeout') END, true)"
        )
        .fetch_one(&mut *conn)
        .await?;
        let rows = sqlx::query_file!(
            "src/companies_repo/mailbox_removal/qualify.sql",
            team_id,
            link_id,
            archived_companies,
            contact
        )
        .fetch_all(&mut *conn)
        .await?;
        let mut records = QualifiedRecords::default();
        for row in rows {
            match row.record_type.as_str() {
                "company" => {
                    records.companies.push(row.id);
                    records.archived_companies += usize::from(row.archived);
                }
                _ => records.contacts.push(row.id),
            }
        }
        records.companies.sort_unstable();
        records.contacts.sort_unstable();
        let span = tracing::Span::current();
        span.record("companies", records.companies.len());
        span.record("contacts", records.contacts.len());
        Ok(records)
    }

    /// Locks the people `found` holds, for a caller that already locked the
    /// team's companies, and qualifies again until every person in the set is
    /// locked. A rename that committed meanwhile makes its person worked on,
    /// and deleting a company takes its people with it, so only a set read
    /// under these locks is safe to delete. Returns it and the rounds taken.
    #[tracing::instrument(
        name = "crm.mailbox_records.lock_people",
        skip_all,
        fields(team_id = %team_id, link_id = %link_id, rounds = tracing::field::Empty),
        err
    )]
    pub(in crate::companies_repo) async fn lock_qualified_people(
        conn: &mut PgConnection,
        team_id: Uuid,
        link_id: Uuid,
        mut found: QualifiedRecords,
    ) -> Result<QualifiedRecords, CrmError> {
        // Each round only adds locks; a set still growing after this many
        // fails the teardown rather than hold the team's companies longer.
        const ROUNDS: u32 = 3;
        let db = |e: sqlx::Error| CrmError::StorageLayerError(e.into());
        let mut locked = HashSet::new();
        for round in 1..=ROUNDS {
            let unlocked: Vec<Uuid> = found
                .contacts
                .iter()
                .filter(|id| !locked.contains(*id))
                .copied()
                .collect();
            if unlocked.is_empty() {
                tracing::Span::current().record("rounds", round - 1);
                return Ok(found);
            }
            sqlx::query!(
                "SELECT id FROM crm_contacts WHERE id = ANY($1) ORDER BY id FOR UPDATE",
                &unlocked,
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            locked.extend(unlocked);
            found = Self::qualify_in(conn, team_id, link_id, false, None)
                .await
                .map_err(db)?;
        }
        tracing::Span::current().record("rounds", ROUNDS);
        if found.contacts.iter().all(|id| locked.contains(id)) {
            Ok(found)
        } else {
            Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "the people a mailbox teardown qualified kept changing"
            )))
        }
    }

    /// The actor's role and CRM access, re-read under a share lock so a
    /// demotion, a revoked access or a removal from the team waits for the
    /// transaction. `None` once they left the team; a member whose CRM access
    /// was revoked since the service checked it is refused here.
    async fn lock_actor(
        conn: &mut PgConnection,
        scope: &RemovalScope,
    ) -> Result<Option<LockedActor>, RemovalError> {
        let Some(actor) = sqlx::query!(
            r#"SELECT team_role IN ('admin', 'owner') AS "admin!",
                      (crm_access OR team_role <> 'member') AS "allowed!"
               FROM team_user WHERE team_id = $1 AND user_id = $2 FOR SHARE"#,
            scope.team_id,
            scope.actor,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        else {
            return Ok(None);
        };
        if !actor.allowed {
            return Err(RemovalError::Crm(CrmError::AccessDenied));
        }
        Ok(Some(LockedActor { admin: actor.admin }))
    }

    async fn removal_by_key(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        command: &RemovalCommand,
    ) -> Result<Option<RemovalCommitted>, RemovalError> {
        let Some(removal) = sqlx::query!(
            r#"SELECT id, link_id, purge_after FROM crm_record_removals
               WHERE team_id = $1 AND request_key = $2"#,
            scope.team_id,
            command.request_key,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        else {
            return Ok(None);
        };
        if removal.link_id != command.link_id {
            return Err(RemovalError::RequestReused);
        }
        let records = sqlx::query!(
            r#"SELECT record_type, record_id FROM crm_removed_records
               WHERE removal_id = $1 ORDER BY record_type, record_id"#,
            removal.id,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let (companies, contacts): (Vec<_>, Vec<_>) = records
            .into_iter()
            .partition(|record| record.record_type == "company");
        Ok(Some(RemovalCommitted {
            removal_id: Some(removal.id),
            companies: companies.into_iter().map(|r| r.record_id).collect(),
            contacts: contacts.into_iter().map(|r| r.record_id).collect(),
            purge_after: Some(removal.purge_after),
            replayed: true,
        }))
    }

    /// A retry that overlapped its first attempt finds the records gone once it
    /// has waited for them. Each statement sees what committed meanwhile, so
    /// the first attempt's removal answers it instead of a stale preview.
    async fn stale_unless_replayed(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        command: &RemovalCommand,
    ) -> Result<RemovalCommitted, RemovalError> {
        Self::removal_by_key(conn, scope, command)
            .await?
            .ok_or(RemovalError::PreviewStale)
    }

    /// Copy the records into the removal and delete them. Companies are copied
    /// first so each person's copy can tell, by a key lookup that holds under
    /// any plan, whether their company goes with them; people are deleted
    /// before companies, whose delete would otherwise cascade to them uncopied.
    async fn snapshot_and_delete(
        conn: &mut PgConnection,
        removal_id: Uuid,
        records: &QualifiedRecords,
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"INSERT INTO crm_removed_records (removal_id, record_type, record_id, snapshot)
               SELECT $1, 'company', c.id, jsonb_build_object(
                   'company', to_jsonb(c.*),
                   'domains', COALESCE((SELECT jsonb_agg(to_jsonb(d.*) ORDER BY d.created_at, d.id)
                                        FROM crm_domains d WHERE d.company_id = c.id), '[]'::jsonb))
               FROM crm_companies c WHERE c.id = ANY($2)"#,
            removal_id,
            &records.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"WITH kept AS (
                   INSERT INTO crm_removed_records (removal_id, record_type, record_id, company_id, snapshot)
                   SELECT $1, 'contact', ct.id,
                          CASE WHEN EXISTS (SELECT 1 FROM crm_removed_records r
                                            WHERE r.removal_id = $1 AND r.record_type = 'company'
                                              AND r.record_id = ct.company_id)
                               THEN ct.company_id END,
                          jsonb_build_object(
                              'contact', to_jsonb(ct.*),
                              'emails', COALESCE((SELECT jsonb_agg(to_jsonb(e.*) ORDER BY e.created_at, e.email)
                                                  FROM crm_contact_emails e WHERE e.contact_id = ct.id), '[]'::jsonb),
                              'sources', COALESCE((SELECT jsonb_agg(to_jsonb(s.*) ORDER BY s.created_at, s.id)
                                                   FROM crm_contact_sources s WHERE s.contact_id = ct.id), '[]'::jsonb))
                   FROM crm_contacts ct WHERE ct.id = ANY($2)
               )
               DELETE FROM crm_contacts WHERE id = ANY($2)"#,
            removal_id,
            &records.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM crm_companies WHERE id = ANY($1)",
            &records.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    async fn removal_row(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        removed_by: Option<&str>,
    ) -> Result<Option<RecordRemoval>, RemovalError> {
        let row = sqlx::query!(
            r#"SELECT id, link_id, mailbox, mailbox_user_id, removed_by, removed_at, purge_after,
                      company_count, contact_count
               FROM crm_record_removals
               WHERE id = $1 AND team_id = $2 AND ($3::text IS NULL OR removed_by = $3)
                 AND purge_after > now()"#,
            removal_id,
            team_id,
            removed_by,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(row.map(|row| RecordRemoval {
            id: row.id,
            link_id: row.link_id,
            mailbox: row.mailbox,
            mailbox_user_id: row.mailbox_user_id,
            removed_by: row.removed_by,
            removed_at: row.removed_at,
            purge_after: row.purge_after,
            companies: count(row.company_count.into()),
            contacts: count(row.contact_count.into()),
        }))
    }
}

/// The records a restore brings back, and those it leaves out because CRM
/// holds their domain or address again.
struct RestorePlan {
    companies: Vec<Uuid>,
    contacts: Vec<Uuid>,
    skipped_companies: Vec<Uuid>,
    skipped_contacts: Vec<Uuid>,
    /// Domains of archived or sync-off companies coming back, which exclude
    /// their mail again.
    excluded_domains: Vec<String>,
}

impl CompaniesRepositoryImpl {
    async fn plan_restore(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        records: Option<&[RemovedRecord]>,
    ) -> Result<RestorePlan, RemovalError> {
        let (mut companies, mut contacts) = (Vec::new(), Vec::new());
        for record in records.unwrap_or_default() {
            match record {
                RemovedRecord::Company { id } => companies.push(*id),
                RemovedRecord::Contact { id } => contacts.push(*id),
            }
        }
        // A company comes back with its people in the removal, and a person
        // under a removed company with that company.
        let companies = sqlx::query!(
            r#"WITH chosen AS (
                   SELECT record_id AS id FROM crm_removed_records
                   WHERE removal_id = $1 AND record_type = 'company'
                     AND ($2 OR record_id = ANY($3)
                          OR record_id IN (SELECT company_id FROM crm_removed_records
                                           WHERE removal_id = $1 AND record_type = 'contact'
                                             AND record_id = ANY($4)))
               )
               SELECT r.record_id AS "id!",
                      COALESCE(NOT (r.snapshot->'company'->>'email_sync')::boolean, FALSE) AS "excludes!",
                      ARRAY(SELECT d->>'domain' FROM jsonb_array_elements(r.snapshot->'domains') d) AS "domains!",
                      EXISTS (SELECT 1 FROM jsonb_array_elements(r.snapshot->'domains') d
                              JOIN crm_domains live
                                ON live.team_id = $5 AND lower(live.domain) = lower(d->>'domain')) AS "taken!"
               FROM crm_removed_records r
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id IN (SELECT id FROM chosen)
               ORDER BY r.record_id"#,
            removal_id,
            records.is_none(),
            &companies,
            &contacts,
            team_id,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let chosen_companies: Vec<Uuid> = companies.iter().map(|c| c.id).collect();
        let skipped_companies: Vec<Uuid> =
            companies.iter().filter(|c| c.taken).map(|c| c.id).collect();
        let excluded_domains = companies
            .iter()
            .filter(|c| !c.taken && c.excludes)
            .flat_map(|c| c.domains.iter().cloned())
            .collect();
        let people = sqlx::query!(
            r#"SELECT r.record_id AS "id!", r.company_id,
                      EXISTS (SELECT 1 FROM jsonb_array_elements(r.snapshot->'emails') e
                              JOIN crm_contact_emails held ON held.email = e->>'email'
                              JOIN crm_contacts live ON live.id = held.contact_id AND live.team_id = $4) AS "taken!"
               FROM crm_removed_records r
               WHERE r.removal_id = $1 AND r.record_type = 'contact'
                 AND ($2 OR r.record_id = ANY($3) OR r.company_id = ANY($5))
               ORDER BY r.record_id"#,
            removal_id,
            records.is_none(),
            &contacts,
            team_id,
            &chosen_companies,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut plan = RestorePlan {
            companies: companies
                .iter()
                .filter(|c| !c.taken)
                .map(|c| c.id)
                .collect(),
            contacts: Vec::new(),
            skipped_companies,
            skipped_contacts: Vec::new(),
            excluded_domains,
        };
        let skipped: HashSet<Uuid> = plan.skipped_companies.iter().copied().collect();
        for person in people {
            let company_skipped = person
                .company_id
                .is_some_and(|company| skipped.contains(&company));
            if person.taken || company_skipped {
                plan.skipped_contacts.push(person.id);
            } else {
                plan.contacts.push(person.id);
            }
        }
        Ok(plan)
    }

    /// Insert the planned records under their own ids, companies first.
    async fn restore_records(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        plan: &RestorePlan,
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"INSERT INTO crm_companies (id, team_id, email_sync, created_at, hidden, updated_at,
                                         first_interaction, last_interaction, custom_name, manually_created,
                                         custom_logo_file_id, archive_preserves_email)
               SELECT c.id, $2, c.email_sync, c.created_at, c.hidden, now(),
                      c.first_interaction, c.last_interaction, c.custom_name, c.manually_created,
                      c.custom_logo_file_id, COALESCE(c.archive_preserves_email, FALSE)
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_record(NULL::crm_companies, r.snapshot->'company') c
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id = ANY($3)"#,
            removal_id,
            team_id,
            &plan.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"INSERT INTO crm_domains (id, company_id, domain, created_at, team_id)
               SELECT d.id, r.record_id, d.domain, d.created_at, $2
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_domains, r.snapshot->'domains') d
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id = ANY($3)"#,
            removal_id,
            team_id,
            &plan.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // A person whose company stayed goes back under it, or under the
        // company it was merged into since; without either, under none.
        sqlx::query!(
            r#"INSERT INTO crm_contacts (id, company_id, email, created_at, name, hidden, updated_at,
                                        first_interaction, last_interaction, manually_created, team_id)
               SELECT c.id,
                      COALESCE((SELECT x.id FROM crm_companies x WHERE x.id = c.company_id AND x.team_id = $2),
                               (SELECT x.id FROM crm_company_aliases a
                                JOIN crm_companies x ON x.id = a.company_id AND x.team_id = $2
                                WHERE a.retired_id = c.company_id)),
                      c.email, c.created_at, c.name, c.hidden, now(),
                      c.first_interaction, c.last_interaction, c.manually_created, $2
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_record(NULL::crm_contacts, r.snapshot->'contact') c
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.record_id = ANY($3)"#,
            removal_id,
            team_id,
            &plan.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // The primary address is recorded by trigger on insert; keep its
        // original date so the oldest address stays the one promoted.
        sqlx::query!(
            r#"INSERT INTO crm_contact_emails (contact_id, email, created_at)
               SELECT r.record_id, e.email, e.created_at
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_contact_emails, r.snapshot->'emails') e
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.record_id = ANY($2)
               ON CONFLICT (contact_id, email) DO UPDATE SET created_at = EXCLUDED.created_at"#,
            removal_id,
            &plan.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // A source whose mailbox was disconnected since is dropped.
        sqlx::query!(
            r#"INSERT INTO crm_contact_sources (id, contact_id, link_id, created_at)
               SELECT s.id, r.record_id, s.link_id, s.created_at
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_contact_sources, r.snapshot->'sources') s
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.record_id = ANY($2)
                 AND EXISTS (SELECT 1 FROM email_links l WHERE l.id = s.link_id)
               ON CONFLICT DO NOTHING"#,
            removal_id,
            &plan.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }
}

impl MailboxRemovalRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(skip_all, fields(team_id = %team_id), err)]
    async fn shared_mailboxes(&self, team_id: Uuid) -> Result<Vec<SharedMailbox>, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mailboxes = shared_mailboxes(&mut tx, team_id, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(mailboxes)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, link_id = %link_id), err)]
    async fn shared_mailbox(
        &self,
        team_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<SharedMailbox>, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mailbox = shared_mailboxes(&mut tx, team_id, Some(link_id))
            .await?
            .into_iter()
            .next();
        tx.commit().await.map_err(db)?;
        Ok(mailbox)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, link_id = %link_id), err)]
    async fn qualify(
        &self,
        team_id: Uuid,
        link_id: Uuid,
        archived_companies: bool,
    ) -> Result<QualifiedRecords, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let records = Self::qualify_in(&mut tx, team_id, link_id, archived_companies, None)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(records)
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, link_id = %mailbox.link_id), err)]
    async fn standing_admin_stop(
        &self,
        team_id: Uuid,
        mailbox: &SharedMailbox,
    ) -> Result<Option<Uuid>, RemovalError> {
        // The consent's version moves one step on every change to its
        // sharing, including the older Settings toggle that writes no history
        // entry. A merge that rewrites a stopped owner's rules moves it too,
        // one step with its `records_merged` entry, so the stop stands while
        // those entries account for every step since it. Only the newest stop
        // can stand: a later stop's own step is no merge.
        sqlx::query_scalar!(
            r#"SELECT a.event_id AS "event_id!"
               FROM crm_email_consent c
               CROSS JOIN LATERAL (
                   SELECT s.event_id, s.policy_version
                   FROM crm_email_policy_audit s
                   WHERE s.team_id = c.team_id AND s.user_id = c.user_id
                     AND s.link_id = c.link_id
                     AND s.consent_incarnation IS NOT DISTINCT FROM c.consent_incarnation
                     AND s.action = 'stopped_by_admin'
                   ORDER BY s.event_id DESC
                   LIMIT 1
               ) a
               WHERE c.team_id = $1 AND c.user_id = $2 AND c.link_id = $3
                 AND c.policy_version - a.policy_version = (
                     SELECT count(*)
                     FROM crm_email_policy_audit m
                     WHERE m.team_id = c.team_id AND m.user_id = c.user_id
                       AND m.link_id = c.link_id
                       AND m.event_id > a.event_id
                       AND m.action = 'records_merged'
                       AND m.consent_incarnation IS NOT DISTINCT FROM c.consent_incarnation
                 )"#,
            team_id,
            mailbox.user_id,
            mailbox.link_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db)
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id, link_id = %mailbox.link_id), err)]
    async fn stop_sharing(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        request_key: Uuid,
    ) -> Result<Option<Uuid>, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // A consent change, like the member's own Stop: exclusive privacy
        // coordination before the consent row.
        Self::lock_email_privacy(&mut tx, scope.team_id, true).await?;
        if !Self::lock_actor(&mut tx, scope)
            .await?
            .is_some_and(|actor| actor.admin)
        {
            return Err(RemovalError::PermissionRequired);
        }
        // A retry whose removal already committed leaves sharing that started
        // again since alone; the removal answers it.
        let replayed = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM crm_record_removals WHERE team_id = $1 AND request_key = $2
               ) AS "replayed!""#,
            scope.team_id,
            request_key,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if replayed {
            tx.commit().await.map_err(db)?;
            return Ok(None);
        }
        // Preserve canonical team_user -> email_links -> crm_email_consent lock
        // order before updating consent and inserting into crm_email_policy_audit
        // (FKs -> team_user and email_links), preventing 40P01 deadlocks with
        // concurrent team departure or PgMailboxSync::remove.
        if !mailbox.is_shared_inbox && mailbox.user_id != scope.actor {
            sqlx::query_scalar!(
                "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id = $2 FOR KEY SHARE",
                scope.team_id,
                mailbox.user_id,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query!(
            "SELECT id FROM email_links WHERE id = $1 FOR KEY SHARE",
            mailbox.link_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(stopped) = sqlx::query!(
            r#"UPDATE crm_email_consent SET enabled = FALSE, selected_enabled = FALSE
               WHERE team_id = $1 AND link_id = $3 AND user_id = $2 AND (enabled OR selected_enabled)
               RETURNING link_id, owner_kind, consent_incarnation, policy_version, mode, active_rule_revision"#,
            scope.team_id,
            mailbox.user_id,
            mailbox.link_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        else {
            tx.commit().await.map_err(db)?;
            return Ok(None);
        };
        // What the member's own Stop cancels: unfinished history for this mailbox only.
        sqlx::query!(
            "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $2",
            scope.team_id,
            mailbox.link_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query!(
            "DELETE FROM crm_email_policy_work WHERE team_id = $1 AND link_id = $2",
            scope.team_id,
            mailbox.link_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::invalidate_email_previews(&mut tx, scope.team_id).await?;
        let action = serde_json::to_value(EmailPolicyAuditAction::StoppedByAdmin)
            .map_err(|e| RemovalError::Crm(CrmError::StorageLayerError(e.into())))?;
        let actor = serde_json::to_value(EmailPolicyActorKind::System)
            .map_err(|e| RemovalError::Crm(CrmError::StorageLayerError(e.into())))?;
        let event_id = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO crm_email_policy_audit
               (team_id, user_id, owner_kind, actor_user_id, event_id, link_id,
                consent_incarnation, policy_version, action, actor_kind,
                previous_revision, next_revision, details)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb #>> '{}', $10::jsonb #>> '{}', $11, $11, $12)"#,
            scope.team_id,
            mailbox.user_id,
            stopped.owner_kind,
            scope.actor,
            event_id,
            stopped.link_id,
            stopped.consent_incarnation,
            stopped.policy_version,
            action,
            actor,
            stopped.active_rule_revision,
            json!({ "mode": stopped.mode, "enabled": false }),
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Some(event_id))
    }

    #[tracing::instrument(
        skip_all,
        fields(team_id = %scope.team_id, link_id = %command.link_id, phase = tracing::field::Empty),
        err
    )]
    async fn remove(
        &self,
        scope: &RemovalScope,
        mailbox: &SharedMailbox,
        command: &RemovalCommand,
    ) -> Result<RemovalCommitted, RemovalError> {
        let span = tracing::Span::current();
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(replayed) = Self::removal_by_key(&mut tx, scope, command).await? {
            return Ok(replayed);
        }
        let own = !mailbox.is_shared_inbox && mailbox.user_id.eq_ignore_ascii_case(&scope.actor);
        // The role read under the lock decides whether archived companies go,
        // so a demotion since the preview changes the set and is re-asked.
        let admin = match Self::lock_actor(&mut tx, scope).await? {
            Some(actor) if actor.admin || own => actor.admin,
            _ => return Err(RemovalError::PermissionRequired),
        };
        // Lock crm_email_consent FOR SHARE first, then verify live shared
        // delegation in a separate statement whose snapshot starts after the
        // consent lock was granted (preventing mid-check resume races).
        let consent = sqlx::query!(
            r#"SELECT owner_kind, user_id, (enabled OR selected_enabled) AS "active!"
               FROM crm_email_consent
               WHERE team_id = $1 AND link_id = $2
               FOR SHARE"#,
            scope.team_id,
            mailbox.link_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(consent) = consent
            && consent.active
        {
            let still_sharing = if consent.owner_kind == "member" {
                true
            } else {
                sqlx::query_scalar!(
                    r#"SELECT EXISTS (
                           SELECT 1
                           FROM (
                               SELECT primary_macro_id
                               FROM macro_user_links
                               WHERE link_id = $2 AND child_macro_id = $3
                               OFFSET 0
                           ) mul
                           JOIN LATERAL (
                               SELECT 1
                               FROM team_user tu
                               WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $1
                               OFFSET 0
                           ) tu ON TRUE
                       ) AS "live!""#,
                    scope.team_id,
                    mailbox.link_id,
                    consent.user_id,
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
            };
            if still_sharing {
                return Err(RemovalError::StillSharing);
            }
        }

        span.record("phase", "qualify");
        let found = Self::qualify_in(&mut tx, scope.team_id, mailbox.link_id, admin, None)
            .await
            .map_err(db)?;
        if found.revision(mailbox.link_id) != command.revision {
            return Self::stale_unless_replayed(&mut tx, scope, command).await;
        }
        if found.is_empty() {
            tx.commit().await.map_err(db)?;
            return Ok(RemovalCommitted {
                removal_id: None,
                companies: Vec::new(),
                contacts: Vec::new(),
                purge_after: None,
                replayed: false,
            });
        }
        // Companies before their people, as every CRM writer locks them; then
        // the set again, which must not have changed while we waited.
        span.record("phase", "lock");
        sqlx::query!(
            "SELECT id FROM crm_companies WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            &found.companies,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query!(
            "SELECT id FROM crm_contacts WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            &found.contacts,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if Self::qualify_in(&mut tx, scope.team_id, mailbox.link_id, admin, None)
            .await
            .map_err(db)?
            != found
        {
            return Self::stale_unless_replayed(&mut tx, scope, command).await;
        }

        span.record("phase", "delete");
        let removal_id = Uuid::now_v7();
        let purge_after = sqlx::query_scalar!(
            r#"INSERT INTO crm_record_removals
               (id, team_id, link_id, mailbox, mailbox_user_id, removed_by, request_key,
                purge_after, company_count, contact_count)
               VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8), $9, $10)
               RETURNING purge_after"#,
            removal_id,
            scope.team_id,
            mailbox.link_id,
            mailbox.email,
            mailbox.user_id,
            scope.actor,
            command.request_key,
            i32::try_from(TRASH_DAYS).unwrap_or(30),
            i32::try_from(found.companies.len()).unwrap_or(i32::MAX),
            i32::try_from(found.contacts.len()).unwrap_or(i32::MAX),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Self::snapshot_and_delete(&mut tx, removal_id, &found).await?;
        // Plain deletes of records no active rule names; a rule activated
        // meanwhile is caught by one fresh team probe, as in mailbox teardown.
        Self::reconcile_new_teardown_references(&mut tx, scope.team_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(RemovalCommitted {
            removal_id: Some(removal_id),
            companies: found.companies,
            contacts: found.contacts,
            purge_after: Some(purge_after),
            replayed: false,
        })
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id), err)]
    async fn replayed_removal(
        &self,
        scope: &RemovalScope,
        command: &RemovalCommand,
    ) -> Result<Option<RemovalCommitted>, RemovalError> {
        let mut conn = self.pool.acquire().await.map_err(db)?;
        let Some(owner) = sqlx::query_scalar!(
            r#"SELECT mailbox_user_id FROM crm_record_removals
               WHERE team_id = $1 AND request_key = $2"#,
            scope.team_id,
            command.request_key,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        else {
            return Ok(None);
        };
        if !scope.admin && !owner.eq_ignore_ascii_case(&scope.actor) {
            return Ok(None);
        }
        Self::removal_by_key(&mut conn, scope, command).await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id), err)]
    async fn removals(
        &self,
        team_id: Uuid,
        removed_by: Option<&str>,
    ) -> Result<Vec<RecordRemoval>, RemovalError> {
        let rows = sqlx::query!(
            r#"SELECT id, link_id, mailbox, mailbox_user_id, removed_by, removed_at, purge_after,
                      company_count, contact_count
               FROM crm_record_removals
               WHERE team_id = $1 AND ($2::text IS NULL OR removed_by = $2)
                 AND purge_after > now()
               ORDER BY removed_at DESC, id DESC
               LIMIT $3"#,
            team_id,
            removed_by,
            TRASH_LIST_LIMIT,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|row| RecordRemoval {
                id: row.id,
                link_id: row.link_id,
                mailbox: row.mailbox,
                mailbox_user_id: row.mailbox_user_id,
                removed_by: row.removed_by,
                removed_at: row.removed_at,
                purge_after: row.purge_after,
                companies: count(row.company_count.into()),
                contacts: count(row.contact_count.into()),
            })
            .collect())
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, removal_id = %removal_id), err)]
    async fn removal(
        &self,
        team_id: Uuid,
        removal_id: Uuid,
        removed_by: Option<&str>,
    ) -> Result<Option<RecordRemovalDetail>, RemovalError> {
        // One snapshot, so a restore landing between these reads cannot leave
        // the header counting records the lists no longer hold.
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let Some(removal) = Self::removal_row(&mut tx, team_id, removal_id, removed_by).await?
        else {
            return Ok(None);
        };
        // A member never reads archived records elsewhere, so their Trash
        // lists none; Restore all still brings them back.
        let members_view = removed_by.is_some();
        let companies = sqlx::query!(
            r#"WITH people AS (
                   SELECT company_id, count(*) AS n FROM crm_removed_records
                   WHERE removal_id = $1 AND record_type = 'contact' AND company_id IS NOT NULL
                   GROUP BY company_id
               )
               SELECT r.record_id AS "id!",
                      COALESCE(r.snapshot->'company'->>'custom_name', dir.name) AS name,
                      first.domain,
                      COALESCE(people.n, 0) AS "contacts!",
                      COALESCE((r.snapshot->'company'->>'hidden')::boolean, FALSE) AS "hidden!"
               FROM crm_removed_records r
               LEFT JOIN LATERAL (
                   SELECT d->>'domain' AS domain FROM jsonb_array_elements(r.snapshot->'domains') d
                   ORDER BY (d->>'created_at')::timestamptz, d->>'id' LIMIT 1
               ) first ON TRUE
               LEFT JOIN LATERAL (
                   SELECT name FROM crm_domain_directory WHERE domain = first.domain LIMIT 1
               ) dir ON TRUE
               LEFT JOIN people ON people.company_id = r.record_id
               WHERE r.removal_id = $1 AND r.record_type = 'company'
                 AND NOT ($3 AND COALESCE((r.snapshot->'company'->>'hidden')::boolean, FALSE))
               ORDER BY lower(COALESCE(r.snapshot->'company'->>'custom_name', dir.name, first.domain)), r.record_id
               LIMIT $2"#,
            removal_id,
            TRASH_DETAIL_LIMIT,
            members_view,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let contacts = sqlx::query!(
            r#"SELECT r.record_id AS "id!",
                      r.snapshot->'contact'->>'name' AS name,
                      r.snapshot->'contact'->>'email' AS email,
                      (r.snapshot->'contact'->>'company_id')::uuid AS company_id,
                      COALESCE((r.snapshot->'contact'->>'hidden')::boolean, FALSE) AS "hidden!"
               FROM crm_removed_records r
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.company_id IS NULL
                 AND NOT ($3 AND COALESCE((r.snapshot->'contact'->>'hidden')::boolean, FALSE))
               ORDER BY lower(COALESCE(r.snapshot->'contact'->>'name', r.snapshot->'contact'->>'email')), r.record_id
               LIMIT $2"#,
            removal_id,
            TRASH_DETAIL_LIMIT,
            members_view,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Some(RecordRemovalDetail {
            removal,
            companies: companies
                .into_iter()
                .map(|row| RemovedCompany {
                    id: row.id,
                    name: row.name,
                    domain: row.domain,
                    contacts: count(row.contacts),
                    hidden: row.hidden,
                })
                .collect(),
            contacts: contacts
                .into_iter()
                .map(|row| RemovedContact {
                    id: row.id,
                    name: row.name,
                    email: row.email,
                    company_id: row.company_id,
                    hidden: row.hidden,
                })
                .collect(),
        }))
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id, removal_id = %removal_id), err)]
    async fn restore(
        &self,
        scope: &RemovalScope,
        removal_id: Uuid,
        records: Option<&[RemovedRecord]>,
    ) -> Result<RestoreOutcome, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // A restore matches each removed row against arrays of up to the
        // whole removal. A generic plan, which a pooled connection can switch
        // to after five runs, searches such an array once per row (minutes
        // for 100,000 people); a custom plan hashes it.
        sqlx::query!(
            r#"SELECT set_config('statement_timeout', '60s', true) AS "statement_timeout",
                      set_config('plan_cache_mode', 'force_custom_plan', true) AS "plan_cache_mode""#
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Self::lock_email_privacy(&mut tx, scope.team_id, true).await?;
        let removal = sqlx::query!(
            r#"SELECT removed_by FROM crm_record_removals
               WHERE id = $1 AND team_id = $2 AND purge_after > now() FOR UPDATE"#,
            removal_id,
            scope.team_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(RemovalError::RemovalUnavailable)?;
        let own = removal.removed_by == scope.actor;
        match Self::lock_actor(&mut tx, scope).await? {
            Some(actor) if actor.admin || own => {}
            Some(_) => return Err(RemovalError::RemovalUnavailable),
            None => return Err(RemovalError::PermissionRequired),
        }
        let plan = Self::plan_restore(&mut tx, scope.team_id, removal_id, records).await?;
        if !plan.excluded_domains.is_empty() {
            Self::guard_team_domain_exclusions(&mut tx, scope.team_id, &plan.excluded_domains)
                .await?;
        }
        Self::restore_records(&mut tx, scope.team_id, removal_id, &plan).await?;
        let done: Vec<Uuid> = plan
            .companies
            .iter()
            .chain(&plan.skipped_companies)
            .chain(&plan.contacts)
            .chain(&plan.skipped_contacts)
            .copied()
            .collect();
        sqlx::query!(
            "DELETE FROM crm_removed_records WHERE removal_id = $1 AND record_id = ANY($2)",
            removal_id,
            &done,
        )
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let remaining = sqlx::query!(
            r#"SELECT count(*) FILTER (WHERE record_type = 'company') AS "companies!",
                      count(*) FILTER (WHERE record_type = 'contact') AS "contacts!"
               FROM crm_removed_records WHERE removal_id = $1"#,
            removal_id,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if remaining.companies == 0 && remaining.contacts == 0 {
            sqlx::query!("DELETE FROM crm_record_removals WHERE id = $1", removal_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query!(
                "UPDATE crm_record_removals SET company_count = $2, contact_count = $3 WHERE id = $1",
                removal_id,
                i32::try_from(remaining.companies).unwrap_or(i32::MAX),
                i32::try_from(remaining.contacts).unwrap_or(i32::MAX),
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if !plan.companies.is_empty() || !plan.contacts.is_empty() {
            // New addresses and domains: invalidate previews and let any rule
            // naming a restored record catch up.
            Self::reconcile_new_teardown_references(&mut tx, scope.team_id).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RestoreOutcome {
            skipped_companies: count(
                i64::try_from(plan.skipped_companies.len()).unwrap_or(i64::MAX),
            ),
            skipped_contacts: count(i64::try_from(plan.skipped_contacts.len()).unwrap_or(i64::MAX)),
            restored_companies: plan.companies,
            restored_contacts: plan.contacts,
            remaining_companies: count(remaining.companies),
            remaining_contacts: count(remaining.contacts),
        })
    }
}

/// The team's mailboxes (member mailboxes and promoted shared inboxes) that
/// share with the team now, or are a source of one of its records.
async fn shared_mailboxes(
    conn: &mut PgConnection,
    team_id: Uuid,
    link_id: Option<Uuid>,
) -> Result<Vec<SharedMailbox>, RemovalError> {
    if let Some(target_link) = link_id {
        let rows = sqlx::query!(
            r#"SELECT l.id AS "link_id!", l.email_address AS "email!",
                      CASE WHEN c.owner_kind = 'member' THEN c.user_id ELSE l.macro_id END AS "user_id!",
                      CASE
                          WHEN p.macro_id IS NOT NULL THEN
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
                          ELSE
                              COALESCE(
                                  c.owner_kind = 'member'
                                  AND (c.enabled OR c.selected_enabled),
                                  FALSE
                              )
                      END AS "sharing!",
                      (p.macro_id IS NOT NULL AND COALESCE(c.owner_kind, 'shared') <> 'member') AS "is_shared_inbox!"
               FROM email_links l
               LEFT JOIN team_user tu
                 ON tu.team_id = $1 AND tu.user_id = l.macro_id
               LEFT JOIN promoted_shared_mailboxes p
                 ON p.macro_id = l.macro_id
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id
               WHERE l.id = $2
                 AND (tu.user_id IS NOT NULL OR p.macro_id IS NOT NULL)
                 AND (
                     (
                         p.macro_id IS NULL
                         AND c.owner_kind = 'member'
                         AND (c.enabled OR c.selected_enabled)
                     )
                     OR (
                         p.macro_id IS NOT NULL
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
                                 FROM team_user tu2
                                 WHERE tu2.user_id = mul.primary_macro_id
                                   AND tu2.team_id = $1
                                 OFFSET 0
                             ) tu2 ON TRUE
                         )
                     )
                     OR EXISTS (
                         SELECT 1
                         FROM crm_contact_sources s
                         WHERE s.team_id = $1 AND s.link_id = $2
                     )
                 )"#,
            team_id,
            target_link,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        return Ok(rows
            .into_iter()
            .map(|row| SharedMailbox {
                link_id: row.link_id,
                email: row.email,
                user_id: row.user_id,
                sharing: row.sharing,
                is_shared_inbox: row.is_shared_inbox,
            })
            .collect());
    }

    // List view: discover this team's sourced link IDs via a loose index
    // skip-scan over crm_contact_sources_team_link_idx (O(distinct links) probes,
    // never scanning crm_contacts or another team's source rows).
    let rows = sqlx::query!(
        r#"WITH RECURSIVE team_source_links(link_id) AS (
               (
                   SELECT s.link_id
                   FROM crm_contact_sources s
                   WHERE (s.team_id, s.link_id) >= ($1, '00000000-0000-0000-0000-000000000000'::uuid)
                     AND (s.team_id, s.link_id) <= ($1, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
                   ORDER BY s.team_id, s.link_id
                   LIMIT 1
               )
               UNION ALL
               SELECT next_link.link_id
               FROM team_source_links cur
               CROSS JOIN LATERAL (
                   SELECT s.link_id
                   FROM crm_contact_sources s
                   WHERE (s.team_id, s.link_id) > ($1, cur.link_id)
                     AND (s.team_id, s.link_id) <= ($1, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
                   ORDER BY s.team_id, s.link_id
                   LIMIT 1
               ) next_link
           ),
           source_links AS MATERIALIZED (
               SELECT link_id FROM team_source_links
           ),
           team_members AS MATERIALIZED (
               SELECT user_id FROM team_user
               WHERE team_id = $1
               OFFSET 0
           ),
           shared_candidates AS MATERIALIZED (
               SELECT c.link_id
               FROM (
                   SELECT link_id
                   FROM crm_email_consent
                   WHERE team_id = $1 AND owner_kind = 'shared'
                     AND (enabled OR selected_enabled)
                   OFFSET 0
               ) c
               UNION
               SELECT sl.link_id
               FROM source_links sl
               CROSS JOIN LATERAL (
                   SELECT l.id
                   FROM email_links l
                   JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                   WHERE l.id = sl.link_id
                   OFFSET 0
               ) l
           )
           SELECT link_id AS "link_id!", email AS "email!", user_id AS "user_id!",
                  sharing AS "sharing!", is_shared_inbox AS "is_shared_inbox!"
           FROM (
               SELECT l.id AS link_id, l.email_address AS email, l.macro_id AS user_id,
                      COALESCE(c.enabled OR c.selected_enabled, FALSE) AS sharing,
                      FALSE AS is_shared_inbox
               FROM team_members tm
               CROSS JOIN LATERAL (
                   SELECT id, email_address, macro_id
                   FROM email_links
                   WHERE macro_id = tm.user_id
                   OFFSET 0
               ) l
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id
                AND c.user_id = tm.user_id AND c.owner_kind = 'member'
               WHERE (c.enabled OR c.selected_enabled)
                  OR l.id IN (SELECT link_id FROM source_links)
               UNION ALL
               SELECT l.id AS link_id, l.email_address AS email,
                      CASE WHEN c.owner_kind = 'member' THEN c.user_id ELSE l.macro_id END AS user_id,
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
                      ) AS sharing,
                      (COALESCE(c.owner_kind, 'shared') <> 'member') AS is_shared_inbox
               FROM shared_candidates sc
               CROSS JOIN LATERAL (
                   SELECT l.id, l.email_address, l.macro_id
                   FROM email_links l
                   JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
                   WHERE l.id = sc.link_id
                   OFFSET 0
               ) l
               LEFT JOIN crm_email_consent c
                 ON c.team_id = $1 AND c.link_id = l.id
               WHERE (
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
                   )
               )
                  OR sc.link_id IN (SELECT link_id FROM source_links)
           ) all_mailboxes
           ORDER BY lower(email), link_id"#,
        team_id,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|row| SharedMailbox {
            link_id: row.link_id,
            email: row.email,
            user_id: row.user_id,
            sharing: row.sharing,
            is_shared_inbox: row.is_shared_inbox,
        })
        .collect())
}
