//! Removals and the CRM Trash: what only one mailbox added, deleted with a
//! copy kept in `crm_record_removals` / `crm_removed_records`.
//!
//! Lock order, as every CRM writer takes them: a removal locks the actor's
//! `team_user` row and the mailbox owner's consent `FOR SHARE`, then the
//! companies and then the people it removes, each in id order. It takes no
//! privacy lock: like mailbox teardown it is a bulk delete, and a consent
//! change must never wait on it. A restore takes the exclusive privacy lock
//! first (a restored archived company excludes its domains again), then the
//! mailbox guard, then the removal's row, then writes the records. A deletion
//! ([`deletion`]) takes the exclusive privacy lock first too: it may block
//! domains, and an archived company it deletes takes its blocks with it.

mod deletion;

use std::{collections::HashSet, str::FromStr as _};

use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    email_rules::{EmailPolicyActorKind, EmailPolicyAuditAction},
    mailbox_removal::{
        QualifiedRecords, RecordRemoval, RecordRemovalDetail, RemovalCommand, RemovalCommitted,
        RemovalError, RemovalKind, RemovalScope, RemovedCompany, RemovedContact, RemovedRecord,
        RestoreConflict, RestoreConflictReason, RestoreOutcome, SharedMailbox, TRASH_DAYS,
        TRASH_DETAIL_LIMIT, TRASH_LIST_LIMIT,
        deletion::{DeletionCommand, DeletionCommitted, DeletionSet},
        service::MailboxRemovalRepository,
    },
    model::CrmError,
};
use messages_outbound::{record_merge::MergedParent, record_removal::restore_discussions_in};

struct LockedActor {
    admin: bool,
    owner: bool,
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

fn kind(stored: &str) -> Result<RemovalKind, RemovalError> {
    RemovalKind::from_str(stored).map_err(|_| {
        RemovalError::Crm(CrmError::StorageLayerError(anyhow::anyhow!(
            "a Trash entry has an unknown kind"
        )))
    })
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
                      team_role = 'owner' AS "owner!",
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
        Ok(Some(LockedActor {
            admin: actor.admin,
            owner: actor.owner,
        }))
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
        if removal.link_id != Some(command.link_id) {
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
    /// A person's copy keeps their company's visibility, which a restore needs
    /// once that company is gone. A private copy keeps its owner, the only
    /// one the Trash shows it to. Each copy also keeps the rows that go with
    /// the record's delete: the old ids merges retired into it, a company's
    /// deal copy and its archive's domain blocks, a person's phones.
    async fn snapshot_and_delete(
        conn: &mut PgConnection,
        removal_id: Uuid,
        companies: &[Uuid],
        contacts: &[Uuid],
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"INSERT INTO crm_removed_records (removal_id, record_type, record_id, user_id, snapshot)
               SELECT $1, 'company', c.id, CASE WHEN c.visibility = 'private' THEN c.user_id END,
                      jsonb_build_object(
                   'company', to_jsonb(c.*),
                   'domains', COALESCE((SELECT jsonb_agg(to_jsonb(d.*) ORDER BY d.created_at, d.id)
                                        FROM crm_domains d WHERE d.company_id = c.id), '[]'::jsonb),
                   'aliases', COALESCE((SELECT jsonb_agg(to_jsonb(a.*) ORDER BY a.retired_id)
                                        FROM crm_company_aliases a WHERE a.company_id = c.id), '[]'::jsonb),
                   'deal_copy', (SELECT to_jsonb(dc.*) FROM crm_company_deal_copies dc
                                 WHERE dc.company_id = c.id),
                   'archive_blocks', COALESCE((SELECT jsonb_agg(b.domain ORDER BY b.domain)
                                               FROM crm_blocked_domains b
                                               WHERE b.archive_company_id = c.id AND b.team_id = c.team_id), '[]'::jsonb))
               FROM crm_companies c WHERE c.id = ANY($2)"#,
            removal_id,
            companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"WITH kept AS (
                   INSERT INTO crm_removed_records (removal_id, record_type, record_id, company_id, user_id, snapshot)
                   SELECT $1, 'contact', ct.id,
                          CASE WHEN EXISTS (SELECT 1 FROM crm_removed_records r
                                            WHERE r.removal_id = $1 AND r.record_type = 'company'
                                              AND r.record_id = ct.company_id)
                               THEN ct.company_id END,
                          CASE WHEN ct.visibility = 'private' THEN ct.user_id
                               ELSE (SELECT x.user_id FROM crm_companies x
                                     WHERE x.id = ct.company_id AND x.visibility = 'private') END,
                          jsonb_build_object(
                              'contact', to_jsonb(ct.*),
                              'parent_visibility', (SELECT x.visibility FROM crm_companies x WHERE x.id = ct.company_id),
                              'emails', COALESCE((SELECT jsonb_agg(to_jsonb(e.*) ORDER BY e.created_at, e.email)
                                                  FROM crm_contact_emails e WHERE e.contact_id = ct.id), '[]'::jsonb),
                              'sources', COALESCE((SELECT jsonb_agg(to_jsonb(s.*) ORDER BY s.created_at, s.id)
                                                   FROM crm_contact_sources s WHERE s.contact_id = ct.id), '[]'::jsonb),
                              'phones', COALESCE((SELECT jsonb_agg(to_jsonb(p.*) ORDER BY p.created_at, p.phone)
                                                  FROM crm_contact_phones p WHERE p.contact_id = ct.id), '[]'::jsonb),
                              'aliases', COALESCE((SELECT jsonb_agg(to_jsonb(a.*) ORDER BY a.retired_id)
                                                   FROM crm_contact_aliases a WHERE a.contact_id = ct.id), '[]'::jsonb))
                   FROM crm_contacts ct WHERE ct.id = ANY($2)
               )
               DELETE FROM crm_contacts WHERE id = ANY($2)"#,
            removal_id,
            contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!("DELETE FROM crm_companies WHERE id = ANY($1)", companies)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        Ok(())
    }

    async fn removal_row(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        removal_id: Uuid,
    ) -> Result<Option<RecordRemoval>, RemovalError> {
        let row = sqlx::query!(
            r#"SELECT m.id, m.kind, m.link_id, m.mailbox, m.mailbox_user_id, m.removed_by,
                      m.removed_at, m.purge_after,
                      m.company_count - hidden.companies AS "company_count!",
                      m.contact_count - hidden.contacts AS "contact_count!"
               FROM crm_record_removals m
               CROSS JOIN LATERAL (
                   SELECT count(*) FILTER (WHERE r.record_type = 'company') AS companies,
                          count(*) FILTER (WHERE r.record_type = 'contact') AS contacts
                   FROM crm_removed_records r
                   WHERE r.removal_id = m.id AND m.removed_by <> $4
                     AND r.user_id IS NOT NULL AND r.user_id <> $4
                     AND EXISTS (SELECT 1 FROM team_user tu
                                 WHERE tu.user_id = r.user_id AND tu.team_id = $2)
               ) hidden
               WHERE m.id = $1 AND m.team_id = $2 AND ($3::text IS NULL OR m.removed_by = $3)
                 AND m.purge_after > now() AND m.restored_at IS NULL
                 AND m.company_count + m.contact_count > hidden.companies + hidden.contacts"#,
            removal_id,
            scope.team_id,
            scope.removed_by_filter(),
            scope.actor,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        row.map(|row| {
            Ok(RecordRemoval {
                id: row.id,
                kind: kind(&row.kind)?,
                link_id: row.link_id,
                mailbox: row.mailbox,
                mailbox_user_id: row.mailbox_user_id,
                removed_by: row.removed_by,
                removed_at: row.removed_at,
                purge_after: row.purge_after,
                companies: count(row.company_count),
                contacts: count(row.contact_count),
            })
        })
        .transpose()
    }

    /// The removal's copies private to another member, which `scope`'s actor
    /// gets no sign of unless they made the removal. A copy whose owner left
    /// the team is the team's, as a restore brings it back.
    async fn hidden_copies(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        removal_id: Uuid,
        removed_by: &str,
    ) -> Result<HashSet<RemovedRecord>, RemovalError> {
        if removed_by == scope.actor {
            return Ok(HashSet::new());
        }
        let rows = sqlx::query!(
            r#"SELECT r.record_type, r.record_id FROM crm_removed_records r
               WHERE r.removal_id = $1 AND r.user_id IS NOT NULL AND r.user_id <> $2
                 AND EXISTS (SELECT 1 FROM team_user tu
                             WHERE tu.user_id = r.user_id AND tu.team_id = $3)"#,
            removal_id,
            scope.actor,
            scope.team_id,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|row| match row.record_type.as_str() {
                "company" => RemovedRecord::Company { id: row.record_id },
                _ => RemovedRecord::Contact { id: row.record_id },
            })
            .collect())
    }
}

/// The records a restore brings back, and those it leaves out because CRM
/// holds their domain or address again.
struct RestorePlan {
    companies: Vec<Uuid>,
    contacts: Vec<Uuid>,
    skipped_companies: Vec<Uuid>,
    skipped_contacts: Vec<Uuid>,
    /// The skipped records, each with why.
    conflicts: Vec<RestoreConflict>,
    /// People left in the Trash because the private company they were removed
    /// from is no longer in CRM.
    held_contacts: usize,
    /// Domains of archived or sync-off companies coming back, which exclude
    /// their mail again.
    excluded_domains: Vec<String>,
    /// Whether any restored company or contact (or its live parent company)
    /// carries private ownership, requiring `lock_private_records` before write.
    restores_private_records: bool,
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
                      (COALESCE(r.snapshot->'company'->>'visibility', 'team') = 'private') AS "is_private!",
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
        // A person removed from a private company stays in the Trash while
        // `restore_records` would find no company to put them under: back
        // without it, they would be visible to the whole team instead of only
        // its owner. Scalar key lookups, as there, so neither is hashed into a
        // read of every company in the team.
        let people = sqlx::query!(
            r#"SELECT r.record_id AS "id!", r.company_id,
                      (r.company_id IS NULL
                       AND COALESCE(r.snapshot->>'parent_visibility', 'team') = 'private'
                       AND COALESCE((SELECT x.id FROM crm_companies x
                                     WHERE x.id = (r.snapshot->'contact'->>'company_id')::uuid
                                       AND x.team_id = $4),
                                    (SELECT x.id FROM crm_company_aliases a
                                     JOIN crm_companies x ON x.id = a.company_id AND x.team_id = $4
                                     WHERE a.retired_id = (r.snapshot->'contact'->>'company_id')::uuid)) IS NULL) AS "held!",
                      (COALESCE(r.snapshot->'contact'->>'visibility', 'team') = 'private'
                       OR EXISTS (
                           SELECT 1 FROM crm_companies x
                           WHERE x.team_id = $4
                             AND x.visibility = 'private'
                             AND (
                                 x.id = (r.snapshot->'contact'->>'company_id')::uuid
                                 OR x.id IN (
                                     SELECT a.company_id FROM crm_company_aliases a
                                     WHERE a.retired_id = (r.snapshot->'contact'->>'company_id')::uuid
                                 )
                             )
                       )) AS "is_private!",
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
            conflicts: skipped_companies
                .iter()
                .map(|&id| RestoreConflict {
                    record: RemovedRecord::Company { id },
                    reason: RestoreConflictReason::DomainInUse,
                })
                .collect(),
            skipped_companies,
            skipped_contacts: Vec::new(),
            held_contacts: 0,
            excluded_domains,
            restores_private_records: companies.iter().any(|c| !c.taken && c.is_private),
        };
        let skipped: HashSet<Uuid> = plan.skipped_companies.iter().copied().collect();
        for person in people {
            let company_skipped = person
                .company_id
                .is_some_and(|company| skipped.contains(&company));
            if person.taken || company_skipped {
                plan.skipped_contacts.push(person.id);
                plan.conflicts.push(RestoreConflict {
                    record: RemovedRecord::Contact { id: person.id },
                    reason: if person.taken {
                        RestoreConflictReason::AddressInUse
                    } else {
                        RestoreConflictReason::CompanyLeftOut
                    },
                });
            } else if person.held {
                plan.held_contacts += 1;
            } else {
                plan.restores_private_records |= person.is_private;
                plan.contacts.push(person.id);
            }
        }
        Ok(plan)
    }

    /// Whether `removal_id` contains any private company or contact snapshot
    /// (or a contact filing under a currently private company), checked before
    /// `plan_restore` so `crm-private-records:{team}` serializes conflict
    /// planning with concurrent manual and CSV creations.
    async fn removal_involves_private_records(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
    ) -> Result<bool, RemovalError> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1
                   FROM crm_removed_records r
                   WHERE r.removal_id = $1
                     AND (
                         (r.record_type = 'company'
                          AND COALESCE(r.snapshot->'company'->>'visibility', 'team') = 'private')
                         OR (r.record_type = 'contact'
                             AND (
                                 COALESCE(r.snapshot->'contact'->>'visibility', 'team') = 'private'
                                 OR EXISTS (
                                     SELECT 1
                                     FROM (
                                         SELECT (r.snapshot->'contact'->>'company_id')::uuid AS id
                                         UNION ALL
                                         SELECT a.company_id
                                         FROM crm_company_aliases a
                                         WHERE a.retired_id = (r.snapshot->'contact'->>'company_id')::uuid
                                     ) target
                                     CROSS JOIN LATERAL (
                                         SELECT team_id, visibility
                                         FROM crm_companies
                                         WHERE id = target.id
                                         OFFSET 0
                                     ) x
                                     WHERE target.id IS NOT NULL
                                       AND x.team_id = $2
                                       AND x.visibility = 'private'
                                 )
                             ))
                     )
               ) AS "involves!""#,
            removal_id,
            team_id,
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// The members who own a private copy this restore brings back, locked
    /// `FOR SHARE`: a copy stays private only while its owner is a member, and
    /// the lock makes their leaving, which turns their records Team, wait for
    /// the restore (or the restore for it) instead of missing what it inserts.
    async fn lock_private_owners(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        plan: &RestorePlan,
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"SELECT tu.user_id FROM team_user tu
               WHERE tu.team_id = $1 AND tu.user_id IN (
                   SELECT r.snapshot->'company'->>'user_id' FROM crm_removed_records r
                   WHERE r.removal_id = $2 AND r.record_type = 'company' AND r.record_id = ANY($3)
                     AND r.snapshot->'company'->>'visibility' = 'private'
                   UNION
                   SELECT r.snapshot->'contact'->>'user_id' FROM crm_removed_records r
                   WHERE r.removal_id = $2 AND r.record_type = 'contact' AND r.record_id = ANY($4)
                     AND r.snapshot->'contact'->>'visibility' = 'private')
               ORDER BY tu.user_id
               FOR SHARE"#,
            team_id,
            removal_id,
            &plan.companies,
            &plan.contacts,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Insert the planned records under their own ids, companies first. A
    /// private copy whose owner has left the team comes back Team, as their
    /// live records did when they left.
    async fn restore_records(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        plan: &RestorePlan,
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"INSERT INTO crm_companies (id, team_id, email_sync, created_at, hidden, updated_at,
                                         first_interaction, last_interaction, custom_name, manually_created,
                                         custom_logo_file_id, archive_preserves_email, visibility, user_id, created_by)
               SELECT c.id, $2, c.email_sync, c.created_at, c.hidden, now(),
                      c.first_interaction, c.last_interaction, c.custom_name, c.manually_created,
                      c.custom_logo_file_id, COALESCE(c.archive_preserves_email, FALSE),
                      CASE WHEN c.visibility = 'private' AND owner.member IS NULL THEN 'team'
                           ELSE COALESCE(c.visibility, 'team') END,
                      CASE WHEN c.visibility = 'private' AND owner.member IS NULL THEN NULL
                           ELSE c.user_id END,
                      (SELECT u.id FROM "User" u WHERE u.id = c.created_by)
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_record(NULL::crm_companies, r.snapshot->'company') c
               LEFT JOIN LATERAL (
                   SELECT TRUE AS member FROM team_user tu
                   WHERE c.visibility = 'private' AND tu.team_id = $2 AND tu.user_id = c.user_id
               ) owner ON TRUE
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
        // company it was merged into since; without either, under none. A
        // private person whose company became private to a teammate meanwhile
        // comes back without it, as a deletion leaves them: a person is read
        // only with their company, so under it no one would see them.
        sqlx::query!(
            r#"INSERT INTO crm_contacts (id, company_id, email, created_at, name, hidden, updated_at,
                                        first_interaction, last_interaction, manually_created, team_id,
                                        visibility, user_id, created_by, role, linkedin_url)
               SELECT c.id,
                      CASE WHEN c.visibility = 'private' AND owner.member IS NOT NULL
                                AND parent.visibility = 'private'
                                AND parent.user_id IS DISTINCT FROM c.user_id THEN NULL
                           ELSE parent.id END,
                      c.email, c.created_at, c.name, c.hidden, now(),
                      c.first_interaction, c.last_interaction, c.manually_created, $2,
                      CASE WHEN c.visibility = 'private' AND owner.member IS NULL THEN 'team'
                           ELSE COALESCE(c.visibility, 'team') END,
                      CASE WHEN c.visibility = 'private' AND owner.member IS NULL THEN NULL
                           ELSE c.user_id END,
                      (SELECT u.id FROM "User" u WHERE u.id = c.created_by),
                      c.role, c.linkedin_url
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_record(NULL::crm_contacts, r.snapshot->'contact') c
               LEFT JOIN LATERAL (
                   SELECT TRUE AS member FROM team_user tu
                   WHERE c.visibility = 'private' AND tu.team_id = $2 AND tu.user_id = c.user_id
               ) owner ON TRUE
               LEFT JOIN LATERAL (
                   SELECT x.id, x.visibility, x.user_id FROM crm_companies x
                   WHERE x.team_id = $2
                     AND x.id = COALESCE((SELECT y.id FROM crm_companies y
                                          WHERE y.id = c.company_id AND y.team_id = $2),
                                         (SELECT a.company_id FROM crm_company_aliases a
                                          WHERE a.retired_id = c.company_id))
               ) parent ON TRUE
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
        Self::restore_record_rows(conn, team_id, removal_id, plan).await
    }

    /// The rows a record's delete took with it beyond its fields, domains,
    /// addresses and sources. Copies made before they were kept hold none.
    async fn restore_record_rows(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        plan: &RestorePlan,
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"INSERT INTO crm_contact_phones (contact_id, phone, source, created_at)
               SELECT r.record_id, p.phone, p.source, p.created_at
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_contact_phones,
                   COALESCE(r.snapshot->'phones', '[]'::jsonb)) p
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.record_id = ANY($2)
               ON CONFLICT DO NOTHING"#,
            removal_id,
            &plan.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // An old id comes back only while the merge that retired it is kept.
        sqlx::query!(
            r#"INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id)
               SELECT a.retired_id, r.record_id, a.merge_id
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_contact_aliases,
                   COALESCE(r.snapshot->'aliases', '[]'::jsonb)) a
               WHERE r.removal_id = $1 AND r.record_type = 'contact' AND r.record_id = ANY($2)
                 AND EXISTS (SELECT 1 FROM crm_merges m WHERE m.id = a.merge_id)
               ON CONFLICT DO NOTHING"#,
            removal_id,
            &plan.contacts,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"INSERT INTO crm_company_aliases (retired_id, company_id, merge_id)
               SELECT a.retired_id, r.record_id, a.merge_id
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_recordset(NULL::crm_company_aliases,
                   COALESCE(r.snapshot->'aliases', '[]'::jsonb)) a
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id = ANY($2)
                 AND EXISTS (SELECT 1 FROM crm_merges m WHERE m.id = a.merge_id)
               ON CONFLICT DO NOTHING"#,
            removal_id,
            &plan.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query!(
            r#"INSERT INTO crm_company_deal_copies
                   (company_id, pipeline_id, row_id, copied, source_values, stage_label, created_at)
               SELECT r.record_id, dc.pipeline_id, dc.row_id, dc.copied, dc.source_values,
                      dc.stage_label, dc.created_at
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_populate_record(NULL::crm_company_deal_copies,
                   r.snapshot->'deal_copy') dc
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id = ANY($2)
                 AND jsonb_typeof(r.snapshot->'deal_copy') = 'object'
               ON CONFLICT DO NOTHING"#,
            removal_id,
            &plan.companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // An explicit block of the same domain stays as it is.
        sqlx::query!(
            r#"INSERT INTO crm_blocked_domains (team_id, domain, archive_company_id)
               SELECT $3, b.domain, r.record_id
               FROM crm_removed_records r
               CROSS JOIN LATERAL jsonb_array_elements_text(
                   COALESCE(r.snapshot->'archive_blocks', '[]'::jsonb)) b(domain)
               WHERE r.removal_id = $1 AND r.record_type = 'company' AND r.record_id = ANY($2)
               ON CONFLICT (team_id, domain) DO NOTHING"#,
            removal_id,
            &plan.companies,
            team_id,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Lift the blocks a deletion added for the domains of `companies`, which
    /// a restore brings back. Returns how many it lifted.
    async fn lift_deletion_blocks(
        conn: &mut PgConnection,
        team_id: Uuid,
        removal_id: Uuid,
        companies: &[Uuid],
    ) -> Result<u64, RemovalError> {
        if companies.is_empty() {
            return Ok(0);
        }
        Ok(sqlx::query!(
            r#"DELETE FROM crm_blocked_domains b
               WHERE b.removal_id = $2 AND b.team_id = $1
                 AND b.domain IN (
                     SELECT lower(d->>'domain')
                     FROM crm_removed_records r
                     CROSS JOIN LATERAL jsonb_array_elements(r.snapshot->'domains') d
                     WHERE r.removal_id = $2 AND r.record_type = 'company' AND r.record_id = ANY($3))"#,
            team_id,
            removal_id,
            companies,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected())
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
        // The role read under the lock decides whether archived companies go,
        // so a demotion since the preview changes the set and is re-asked.
        // Preserve canonical team_user -> email_links -> crm_email_consent
        // lock order, serializing against first-time enrollment (which holds
        // email_links FOR SHARE before inserting crm_email_consent) and
        // rechecking non-admin ownership against the live consent owner.
        let actor = Self::lock_actor(&mut tx, scope)
            .await?
            .ok_or(RemovalError::PermissionRequired)?;
        let live_link = sqlx::query!(
            r#"SELECT l.macro_id,
                      EXISTS (
                          SELECT 1 FROM promoted_shared_mailboxes p WHERE p.macro_id = l.macro_id
                      ) AS "is_promoted!"
               FROM email_links l
               WHERE l.id = $1
               FOR NO KEY UPDATE OF l"#,
            mailbox.link_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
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
        let own_under_lock = match (&live_link, &consent) {
            (_, Some(c)) => {
                c.owner_kind == "member" && c.user_id.eq_ignore_ascii_case(&scope.actor)
            }
            (Some(l), None) => !l.is_promoted && l.macro_id.eq_ignore_ascii_case(&scope.actor),
            (None, None) => {
                !mailbox.is_shared_inbox && mailbox.user_id.eq_ignore_ascii_case(&scope.actor)
            }
        };
        if !actor.admin && !own_under_lock {
            return Err(RemovalError::PermissionRequired);
        }
        let admin = actor.admin;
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
        Self::snapshot_and_delete(&mut tx, removal_id, &found.companies, &found.contacts).await?;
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
        // A deletion's key names no mailbox owner.
        let Some(owner) = sqlx::query_scalar!(
            r#"SELECT mailbox_user_id FROM crm_record_removals
               WHERE team_id = $1 AND request_key = $2"#,
            scope.team_id,
            command.request_key,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .flatten() else {
            return Ok(None);
        };
        if !scope.admin && !owner.eq_ignore_ascii_case(&scope.actor) {
            return Ok(None);
        }
        Self::removal_by_key(&mut conn, scope, command).await
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id), err)]
    async fn removals(&self, scope: &RemovalScope) -> Result<Vec<RecordRemoval>, RemovalError> {
        // A private copy is its owner's alone while they are a member: anyone
        // else gets no sign of it, not even in a count. Whoever made the
        // removal saw every copy when they did, and still sees them all.
        let rows = sqlx::query!(
            r#"SELECT m.id, m.kind, m.link_id, m.mailbox, m.mailbox_user_id, m.removed_by,
                      m.removed_at, m.purge_after,
                      m.company_count - hidden.companies AS "company_count!",
                      m.contact_count - hidden.contacts AS "contact_count!"
               FROM crm_record_removals m
               CROSS JOIN LATERAL (
                   SELECT count(*) FILTER (WHERE r.record_type = 'company') AS companies,
                          count(*) FILTER (WHERE r.record_type = 'contact') AS contacts
                   FROM crm_removed_records r
                   WHERE r.removal_id = m.id AND m.removed_by <> $4
                     AND r.user_id IS NOT NULL AND r.user_id <> $4
                     AND EXISTS (SELECT 1 FROM team_user tu
                                 WHERE tu.user_id = r.user_id AND tu.team_id = $1)
               ) hidden
               WHERE m.team_id = $1 AND ($2::text IS NULL OR m.removed_by = $2)
                 AND m.purge_after > now() AND m.restored_at IS NULL
                 AND m.company_count + m.contact_count > hidden.companies + hidden.contacts
               ORDER BY m.removed_at DESC, m.id DESC
               LIMIT $3"#,
            scope.team_id,
            scope.removed_by_filter(),
            TRASH_LIST_LIMIT,
            scope.actor,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        rows.into_iter()
            .map(|row| {
                Ok(RecordRemoval {
                    id: row.id,
                    kind: kind(&row.kind)?,
                    link_id: row.link_id,
                    mailbox: row.mailbox,
                    mailbox_user_id: row.mailbox_user_id,
                    removed_by: row.removed_by,
                    removed_at: row.removed_at,
                    purge_after: row.purge_after,
                    companies: count(row.company_count),
                    contacts: count(row.contact_count),
                })
            })
            .collect()
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id, removal_id = %removal_id), err)]
    async fn removal(
        &self,
        scope: &RemovalScope,
        removal_id: Uuid,
    ) -> Result<Option<RecordRemovalDetail>, RemovalError> {
        // One snapshot, so a restore landing between these reads cannot leave
        // the header counting records the lists no longer hold.
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let Some(removal) = Self::removal_row(&mut tx, scope, removal_id).await? else {
            return Ok(None);
        };
        // A member never reads archived records elsewhere, so their Trash
        // lists none; Restore all still brings them back. Neither lists
        // another member's private copies, unless they made the removal, and
        // Restore all brings those back private to their owner.
        let members_view = scope.removed_by_filter().is_some();
        let removers_view = removal.removed_by == scope.actor;
        let companies = sqlx::query!(
            r#"WITH people AS (
                   SELECT p.company_id, count(*) AS n FROM crm_removed_records p
                   WHERE p.removal_id = $1 AND p.record_type = 'contact' AND p.company_id IS NOT NULL
                     AND ($6 OR p.user_id IS NULL OR p.user_id = $4
                          OR NOT EXISTS (SELECT 1 FROM team_user tu
                                         WHERE tu.user_id = p.user_id AND tu.team_id = $5))
                   GROUP BY p.company_id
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
                 AND ($6 OR r.user_id IS NULL OR r.user_id = $4
                      OR NOT EXISTS (SELECT 1 FROM team_user tu
                                     WHERE tu.user_id = r.user_id AND tu.team_id = $5))
               ORDER BY lower(COALESCE(r.snapshot->'company'->>'custom_name', dir.name, first.domain)), r.record_id
               LIMIT $2"#,
            removal_id,
            TRASH_DETAIL_LIMIT,
            members_view,
            scope.actor,
            scope.team_id,
            removers_view,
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
                 AND ($6 OR r.user_id IS NULL OR r.user_id = $4
                      OR NOT EXISTS (SELECT 1 FROM team_user tu
                                     WHERE tu.user_id = r.user_id AND tu.team_id = $5))
               ORDER BY lower(COALESCE(r.snapshot->'contact'->>'name', r.snapshot->'contact'->>'email')), r.record_id
               LIMIT $2"#,
            removal_id,
            TRASH_DETAIL_LIMIT,
            members_view,
            scope.actor,
            scope.team_id,
            removers_view,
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

    #[tracing::instrument(
        skip_all,
        fields(
            team_id = %scope.team_id,
            removal_id = %removal_id,
            held_contacts = tracing::field::Empty,
        ),
        err
    )]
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
            r#"SELECT removed_by, kind, company_count, contact_count FROM crm_record_removals
               WHERE id = $1 AND team_id = $2 AND purge_after > now() AND restored_at IS NULL
               FOR UPDATE"#,
            removal_id,
            scope.team_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(RemovalError::RemovalUnavailable)?;
        let own = removal.removed_by == scope.actor;
        let removal_kind = kind(&removal.kind)?;
        let actor = Self::lock_actor(&mut tx, scope)
            .await?
            .ok_or(RemovalError::PermissionRequired)?;
        // Whoever may delete records may restore a deletion; a mailbox
        // removal is its remover's or an admin's.
        match removal_kind {
            RemovalKind::Mailbox if actor.admin || own => {}
            RemovalKind::Mailbox => return Err(RemovalError::RemovalUnavailable),
            RemovalKind::Deletion => Self::check_may_delete(&mut tx, scope.team_id, &actor).await?,
        }
        if Self::removal_involves_private_records(&mut tx, scope.team_id, removal_id).await? {
            #[cfg(test)]
            if let Some(gate) = &self.before_restore_private_lock {
                gate.entered.notify_one();
                gate.resume.notified().await;
            }
            Self::lock_private_records(&mut tx, scope.team_id, true)
                .await
                .map_err(super::lock_timeout_as_contended)?;
        }
        // Another member's private copies are not the caller's to see unless
        // they made the removal: a removal of only those is unavailable, a
        // named one is not in it, and nothing the restore answers names or
        // counts them. Restore all still brings them back, private to their
        // owner.
        let hidden = Self::hidden_copies(&mut tx, scope, removal_id, &removal.removed_by).await?;
        let stored = i64::from(removal.company_count) + i64::from(removal.contact_count);
        if stored <= i64::try_from(hidden.len()).unwrap_or(i64::MAX) {
            return Err(RemovalError::RemovalUnavailable);
        }
        let named: Option<Vec<RemovedRecord>> = records.map(|records| {
            records
                .iter()
                .filter(|record| !hidden.contains(record))
                .copied()
                .collect()
        });
        #[cfg(test)]
        if let Some(gate) = &self.before_plan_restore {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        let plan = Self::plan_restore(&mut tx, scope.team_id, removal_id, named.as_deref()).await?;
        tracing::Span::current().record("held_contacts", plan.held_contacts);
        if plan.restores_private_records {
            // Defensive assertion: `removal_involves_private_records` already
            // acquired the exclusive private-records lock before planning.
            Self::lock_private_records(&mut tx, scope.team_id, true)
                .await
                .map_err(super::lock_timeout_as_contended)?;
        }
        if !plan.excluded_domains.is_empty() {
            Self::guard_team_domain_exclusions(&mut tx, scope.team_id, &plan.excluded_domains)
                .await?;
        }
        if plan.restores_private_records {
            Self::lock_private_owners(&mut tx, scope.team_id, removal_id, &plan).await?;
        }
        #[cfg(test)]
        if let Some(gate) = &self.after_restore_owner_lock {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        // A block the deletion added goes before the records come back, so a
        // restored archived company's own block can take its place.
        let lifted =
            Self::lift_deletion_blocks(&mut tx, scope.team_id, removal_id, &plan.companies).await?;
        Self::restore_records(&mut tx, scope.team_id, removal_id, &plan).await?;
        // A deletion parked their discussions. They return before the copies
        // go, whose removal deletes whatever is still parked.
        restore_discussions_in(&mut tx, MergedParent::CrmCompany, &plan.companies)
            .await
            .map_err(db)?;
        restore_discussions_in(&mut tx, MergedParent::CrmContact, &plan.contacts)
            .await
            .map_err(db)?;
        if lifted > 0 {
            // Mail the block kept out while the records were in the Trash.
            Self::schedule_contribution_history(&mut tx, scope.team_id, None, None).await?;
        }
        // A mailbox removal's skipped copies leave the Trash with it. A
        // deletion's are worked-on records only the Trash still holds: they
        // stay until a restore can bring them back or the Trash purges them.
        let skipped: &[&[Uuid]] = match removal_kind {
            RemovalKind::Mailbox => &[
                plan.skipped_companies.as_slice(),
                plan.skipped_contacts.as_slice(),
            ],
            RemovalKind::Deletion => &[],
        };
        let done: Vec<Uuid> = [plan.companies.as_slice(), plan.contacts.as_slice()]
            .iter()
            .chain(skipped)
            .flat_map(|ids| ids.iter().copied())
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
            match removal_kind {
                RemovalKind::Mailbox => {
                    sqlx::query!("DELETE FROM crm_record_removals WHERE id = $1", removal_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                }
                // Kept out of the Trash until its purge, so a retry of the
                // deletion's request finds it and deletes nothing again.
                RemovalKind::Deletion => {
                    sqlx::query!(
                        r#"UPDATE crm_record_removals
                           SET restored_at = now(), company_count = 0, contact_count = 0
                           WHERE id = $1"#,
                        removal_id,
                    )
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
            }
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
        let done: HashSet<Uuid> = done.into_iter().collect();
        let seen = |ids: Vec<Uuid>, record: fn(Uuid) -> RemovedRecord| -> Vec<Uuid> {
            ids.into_iter()
                .filter(|&id| !hidden.contains(&record(id)))
                .collect()
        };
        let still_hidden = |of: fn(&RemovedRecord) -> bool| -> i64 {
            let n = hidden
                .iter()
                .filter(|record| {
                    let (RemovedRecord::Company { id } | RemovedRecord::Contact { id }) = record;
                    of(record) && !done.contains(id)
                })
                .count();
            i64::try_from(n).unwrap_or(i64::MAX)
        };
        let skipped_companies = seen(plan.skipped_companies, |id| RemovedRecord::Company { id });
        let skipped_contacts = seen(plan.skipped_contacts, |id| RemovedRecord::Contact { id });
        Ok(RestoreOutcome {
            skipped_companies: count(i64::try_from(skipped_companies.len()).unwrap_or(i64::MAX)),
            skipped_contacts: count(i64::try_from(skipped_contacts.len()).unwrap_or(i64::MAX)),
            restored_companies: seen(plan.companies, |id| RemovedRecord::Company { id }),
            restored_contacts: seen(plan.contacts, |id| RemovedRecord::Contact { id }),
            remaining_companies: count(
                remaining.companies
                    - still_hidden(|record| matches!(record, RemovedRecord::Company { .. })),
            ),
            remaining_contacts: count(
                remaining.contacts
                    - still_hidden(|record| matches!(record, RemovedRecord::Contact { .. })),
            ),
            conflicts: plan
                .conflicts
                .into_iter()
                .filter(|conflict| !hidden.contains(&conflict.record))
                .collect(),
        })
    }

    #[tracing::instrument(skip_all, fields(team_id = %scope.team_id), err)]
    async fn deletion_set(
        &self,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> Result<DeletionSet, RemovalError> {
        self.preview_deletion_set(scope, records).await
    }

    #[tracing::instrument(
        skip_all,
        fields(team_id = %scope.team_id, phase = tracing::field::Empty),
        err
    )]
    async fn delete_records(
        &self,
        scope: &RemovalScope,
        command: &DeletionCommand,
    ) -> Result<DeletionCommitted, RemovalError> {
        self.commit_deletion(scope, command).await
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
