//! Deleting records into the Trash.
//!
//! Lock order: the exclusive privacy lock, the actor's `team_user` row and
//! the team's CRM settings `FOR SHARE`, the mailbox guard and the advisory
//! locks of the domains it blocks, then the companies and then the people,
//! each in id order. The set is read again under the row locks and must
//! match the preview's revision.

use std::collections::{BTreeMap, HashSet};

use crm_core::model::{CrmError, CrmPermissionRole as Role};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    CompaniesRepositoryImpl, DeletionCommand, DeletionCommitted, DeletionSet, LockedActor,
    RemovalError, RemovalScope, RemovedRecord, TRASH_DAYS, db,
};
use crate::companies_repo::sql_types::CrmPermissionRole;
use crm_core::{
    email_privacy::{EmailBlockScope, mailbox_domains},
    mailbox_removal::deletion::{DeletedCompanyPeople, DeletionOutcome, MAX_DELETE_CASCADE},
};
use messages_outbound::{record_merge::MergedParent, record_removal::park_discussions_in};

/// A lock wait past the transaction's `lock_timeout`, or a deadlock, as
/// contention the caller retries.
fn crm(error: CrmError) -> RemovalError {
    RemovalError::Crm(crate::companies_repo::lock_timeout_as_contended(error))
}

/// What a deletion's revision covers, read before the mailbox domains are
/// set aside.
#[derive(PartialEq, Eq)]
struct RecordsRead {
    companies: Vec<Uuid>,
    contacts: Vec<Uuid>,
    /// People at the companies private to someone other than the actor,
    /// sorted: the deletion leaves them, without a company.
    detached: Vec<Uuid>,
    /// The people each company takes with it, sorted by company.
    company_people: Vec<DeletedCompanyPeople>,
    /// The team companies' domains a block could keep out, mailboxes'
    /// domains included.
    candidates: Vec<String>,
}

/// Whether `actor` holds the team's `delete_records_role`, admins and owners
/// when the team never set it.
fn may_delete(role: Option<CrmPermissionRole>, actor: &LockedActor) -> Result<(), RemovalError> {
    let role = role.map_or(Role::Admin, Role::from);
    let allowed = match role {
        Role::Admin => actor.admin,
        Role::Owner => actor.owner,
    };
    if allowed {
        Ok(())
    } else {
        Err(RemovalError::DeletionPermissionRequired(role))
    }
}

impl CompaniesRepositoryImpl {
    /// Refuse an actor without the team's delete role, read under a share
    /// lock so a change to the setting waits for the transaction.
    pub(super) async fn check_may_delete(
        conn: &mut PgConnection,
        team_id: Uuid,
        actor: &LockedActor,
    ) -> Result<(), RemovalError> {
        let role = sqlx::query_scalar!(
            r#"SELECT delete_records_role AS "role: CrmPermissionRole"
               FROM team_crm_settings WHERE team_id = $1 FOR SHARE"#,
            team_id,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        may_delete(role, actor)
    }

    /// The same check without locks, for a preview.
    async fn read_may_delete(
        conn: &mut PgConnection,
        scope: &RemovalScope,
    ) -> Result<(), RemovalError> {
        let Some(actor) = sqlx::query!(
            r#"SELECT tu.team_role IN ('admin', 'owner') AS "admin!",
                      tu.team_role = 'owner' AS "owner!",
                      (tu.crm_access OR tu.team_role <> 'member') AS "allowed!",
                      (SELECT s.delete_records_role FROM team_crm_settings s
                       WHERE s.team_id = tu.team_id) AS "role: CrmPermissionRole"
               FROM team_user tu WHERE tu.team_id = $1 AND tu.user_id = $2"#,
            scope.team_id,
            scope.actor,
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        else {
            return Err(RemovalError::PermissionRequired);
        };
        if !actor.allowed {
            return Err(RemovalError::Crm(crm_core::model::CrmError::AccessDenied));
        }
        may_delete(
            actor.role,
            &LockedActor {
                admin: actor.admin,
                owner: actor.owner,
            },
        )
    }

    /// What deleting the named records takes: the named companies and people
    /// the actor can see, and every person of those companies the actor can
    /// see, whose delete cascades to them. A named record the actor can't
    /// see, or that is gone, refuses the whole set.
    pub(super) async fn deletion_set_in(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> Result<DeletionSet, RemovalError> {
        let read = Self::deletion_records_in(conn, scope, records).await?;
        let domains = Self::without_mailbox_domains(conn, scope, read.candidates).await?;
        let synced_companies = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM crm_companies
               WHERE id = ANY($1) AND NOT manually_created"#,
            &read.companies,
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let pipelines = Self::pipelines_naming(conn, &read.companies, &read.contacts).await?;
        let discussions = Self::discussions_of(conn, &read.companies, &read.contacts).await?;
        Ok(DeletionSet {
            companies: read.companies,
            contacts: read.contacts,
            domains,
            synced_companies: usize::try_from(synced_companies).unwrap_or(usize::MAX),
            pipelines,
            discussions,
        })
    }

    /// The records and domains a deletion's revision covers. Refuses a set
    /// past [`MAX_DELETE_CASCADE`] before reading its domains.
    async fn deletion_records_in(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> Result<RecordsRead, RemovalError> {
        let (named_companies, named_contacts) = DeletionCommand::split(records);
        let companies = sqlx::query_scalar!(
            r#"SELECT c.id AS "id!"
               FROM UNNEST($1::uuid[]) AS named(id)
               CROSS JOIN LATERAL (
                   SELECT id, team_id, visibility, user_id FROM crm_companies
                   WHERE id = named.id OFFSET 0
               ) c
               WHERE c.team_id = $2 AND (c.visibility = 'team' OR c.user_id = $3)
               ORDER BY c.id"#,
            &named_companies,
            scope.team_id,
            scope.actor,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        // A person is visible only with their company, as every contact read
        // decides.
        let named = sqlx::query_scalar!(
            r#"SELECT ct.id AS "id!"
               FROM UNNEST($1::uuid[]) AS named(id)
               CROSS JOIN LATERAL (
                   SELECT id, team_id, company_id, visibility, user_id FROM crm_contacts
                   WHERE id = named.id OFFSET 0
               ) ct
               LEFT JOIN crm_companies co ON co.id = ct.company_id
               WHERE ct.team_id = $2 AND (ct.visibility = 'team' OR ct.user_id = $3)
                 AND (ct.company_id IS NULL
                      OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $3)))"#,
            &named_contacts,
            scope.team_id,
            scope.actor,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if companies.len() != named_companies.len() || named.len() != named_contacts.len() {
            return Err(RemovalError::RecordsUnavailable);
        }
        // One past the cap is enough to refuse.
        let people = sqlx::query!(
            r#"SELECT ct.id AS "id!", company.id AS "company!", ct.visibility = 'team' AS "team!",
                      ct.hidden AND NOT co.hidden AS "archived_alone!"
               FROM UNNEST($1::uuid[]) AS company(id)
               JOIN crm_companies co ON co.id = company.id
               CROSS JOIN LATERAL (
                   SELECT id, visibility, user_id, hidden FROM crm_contacts
                   WHERE company_id = company.id OFFSET 0
               ) ct
               WHERE ct.visibility = 'team' OR ct.user_id = $3
               LIMIT $2"#,
            &companies,
            i64::try_from(MAX_DELETE_CASCADE + 1).unwrap_or(i64::MAX),
            scope.actor,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        // Not the actor's to delete or to count: a teammate's private people
        // stay theirs, without a company.
        let detached = sqlx::query!(
            r#"SELECT ct.id AS "id!", lower(ct.email) AS address
               FROM UNNEST($1::uuid[]) AS company(id)
               CROSS JOIN LATERAL (
                   SELECT id, user_id, email FROM crm_contacts
                   WHERE company_id = company.id AND visibility = 'private' OFFSET 0
               ) ct
               WHERE ct.user_id IS DISTINCT FROM $2
               LIMIT $3"#,
            &companies,
            scope.actor,
            i64::try_from(MAX_DELETE_CASCADE + 1).unwrap_or(i64::MAX),
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        // Only one person without a company may hold an address, so one whose
        // address is held already can't be left without theirs: refused like
        // a record out of reach, as moving them out would be.
        let mut addresses = HashSet::new();
        let shared = detached
            .iter()
            .filter_map(|person| person.address.clone())
            .any(|address| !addresses.insert(address));
        let held = shared
            || (!addresses.is_empty()
                && sqlx::query_scalar!(
                    r#"SELECT EXISTS (
                           SELECT 1 FROM UNNEST($1::text[]) AS address(email)
                           WHERE EXISTS (SELECT 1 FROM crm_contacts u
                                         WHERE u.team_id = $2 AND u.company_id IS NULL
                                           AND lower(u.email) = address.email)
                       ) AS "held!""#,
                    &addresses.into_iter().collect::<Vec<_>>(),
                    scope.team_id,
                )
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?);
        if held || detached.len() > MAX_DELETE_CASCADE {
            tracing::warn!(
                detached = detached.len(),
                held,
                "a teammate's private people at a deleted company can't be left without it"
            );
            return Err(RemovalError::RecordsUnavailable);
        }
        let mut detached: Vec<Uuid> = detached.into_iter().map(|person| person.id).collect();
        detached.sort_unstable();
        let mut by_company: BTreeMap<Uuid, DeletedCompanyPeople> = companies
            .iter()
            .map(|&company| {
                (
                    company,
                    DeletedCompanyPeople {
                        company,
                        ..DeletedCompanyPeople::default()
                    },
                )
            })
            .collect();
        let mut contacts = Vec::with_capacity(people.len() + named.len());
        for person in people {
            if let Some(entry) = by_company.get_mut(&person.company) {
                match (person.team, person.archived_alone) {
                    (true, false) => entry.team.push(person.id),
                    (true, true) => {}
                    (false, _) => entry.own.push(person.id),
                }
            }
            contacts.push(person.id);
        }
        let mut company_people: Vec<DeletedCompanyPeople> = by_company.into_values().collect();
        for entry in &mut company_people {
            entry.team.sort_unstable();
            entry.own.sort_unstable();
        }
        contacts.extend(named);
        contacts.sort_unstable();
        contacts.dedup();
        if companies.len() + contacts.len() > MAX_DELETE_CASCADE {
            return Err(RemovalError::DeletionTooLarge);
        }

        // A Team company's domains, less those a block that outlives the
        // deletion already keeps out. A private company's domains never
        // reach the team's list.
        let candidates = sqlx::query_scalar!(
            r#"SELECT DISTINCT lower(d.domain) AS "domain!"
               FROM UNNEST($1::uuid[]) AS company(id)
               JOIN crm_companies c ON c.id = company.id AND c.visibility = 'team'
               JOIN crm_domains d ON d.company_id = c.id
               WHERE NOT EXISTS (
                   SELECT 1 FROM crm_blocked_domains b
                   WHERE b.team_id = $2 AND b.domain = lower(d.domain)
                     AND b.archive_company_id IS DISTINCT FROM c.id)
               ORDER BY 1"#,
            &companies,
            scope.team_id,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(RecordsRead {
            companies,
            contacts,
            detached,
            company_people,
            candidates,
        })
    }

    /// The candidate domains no team member's mailbox uses.
    async fn without_mailbox_domains(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        candidates: Vec<String>,
    ) -> Result<Vec<String>, RemovalError> {
        if candidates.is_empty() {
            return Ok(candidates);
        }
        let mailboxes = Self::read_mailbox_domains(conn, scope.team_id, &scope.actor)
            .await
            .map_err(crm)?;
        Ok(candidates
            .into_iter()
            .filter(|domain| {
                mailbox_domains::validate(domain, EmailBlockScope::Team, &mailboxes).is_ok()
            })
            .collect())
    }

    /// The records with a discussion that still has a message.
    async fn discussions_of(
        conn: &mut PgConnection,
        companies: &[Uuid],
        contacts: &[Uuid],
    ) -> Result<usize, RemovalError> {
        let discussions = sqlx::query_scalar!(
            r#"SELECT
                   (SELECT count(*) FROM UNNEST($1::uuid[]) AS company(id)
                    WHERE EXISTS (SELECT 1 FROM comms_messages m
                                  WHERE m.crm_company_message_parent_id = company.id
                                    AND m.deleted_at IS NULL))
                 + (SELECT count(*) FROM UNNEST($2::uuid[]) AS contact(id)
                    WHERE EXISTS (SELECT 1 FROM comms_messages m
                                  WHERE m.crm_contact_message_parent_id = contact.id
                                    AND m.deleted_at IS NULL))
               AS "n!""#,
            companies,
            contacts,
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(usize::try_from(discussions).unwrap_or(usize::MAX))
    }

    /// The live pipelines with an entry for one of the records: a row whose
    /// primary column names it. The fence makes each record's spelling probe
    /// `idx_ep_database_row_references_gin`; unfenced, a long list of
    /// spellings gets a plan that scans every team's references.
    async fn pipelines_naming(
        conn: &mut PgConnection,
        companies: &[Uuid],
        contacts: &[Uuid],
    ) -> Result<usize, RemovalError> {
        let spellings: Vec<String> = companies
            .iter()
            .chain(contacts)
            .flat_map(|id| {
                let lower = id.to_string();
                let upper = lower.to_uppercase();
                [lower, upper]
            })
            .collect();
        let pipelines = sqlx::query_scalar!(
            r#"SELECT count(DISTINCT p.id) AS "n!"
               FROM UNNEST($1::text[]) AS record(id)
               CROSS JOIN LATERAL (
                   SELECT ep.entity_id, ep.property_definition_id FROM entity_properties ep
                   WHERE ep.entity_type = 'DATABASE_ROW'
                     AND ep.values ->> 'type' = 'EntityReference'
                     AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', record.id))
                   OFFSET 0
               ) ep
               JOIN database_rows r
                 ON r.id = (CASE
                     WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                     THEN ep.entity_id
                 END)::uuid
               JOIN crm_pipeline_entities p ON p.table_id = r.table_id AND p.trashed_at IS NULL
               JOIN database_columns c
                 ON c.id = p.primary_column_id
                AND c.table_id = r.table_id
                AND c.property_definition_id = ep.property_definition_id"#,
            &spellings,
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(usize::try_from(pipelines).unwrap_or(usize::MAX))
    }

    /// The deletion the command's request key already made, as it answered
    /// then, whatever has been restored since.
    async fn deletion_by_key(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        command: &DeletionCommand,
    ) -> Result<Option<DeletionCommitted>, RemovalError> {
        let Some(removal) = sqlx::query!(
            r#"SELECT id, kind, purge_after, deleted_companies, deleted_contacts, blocked_domains
               FROM crm_record_removals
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
        let (Some(companies), Some(contacts), Some(blocked_domains)) = (
            removal.deleted_companies,
            removal.deleted_contacts,
            removal.blocked_domains,
        ) else {
            return Err(RemovalError::RequestReused);
        };
        if removal.kind != "deletion" {
            return Err(RemovalError::RequestReused);
        }
        let (named_companies, named_contacts) = DeletionCommand::split(&command.records);
        let (deleted_companies, deleted_contacts): (HashSet<_>, HashSet<_>) =
            (companies.iter().collect(), contacts.iter().collect());
        if !named_companies
            .iter()
            .all(|id| deleted_companies.contains(id))
            || !named_contacts
                .iter()
                .all(|id| deleted_contacts.contains(id))
        {
            return Err(RemovalError::RequestReused);
        }
        Ok(Some(DeletionCommitted {
            outcome: DeletionOutcome {
                removal_id: removal.id,
                companies,
                contacts,
                blocked_domains,
                purge_after: removal.purge_after,
            },
            detached: Vec::new(),
            company_people: Vec::new(),
            replayed: true,
        }))
    }

    /// A retry that overlapped its first attempt finds the records gone, or
    /// changed, once it has waited for them: the first attempt answers it.
    async fn deletion_stale_unless_replayed(
        conn: &mut PgConnection,
        scope: &RemovalScope,
        command: &DeletionCommand,
    ) -> Result<DeletionCommitted, RemovalError> {
        Self::deletion_by_key(conn, scope, command)
            .await?
            .ok_or(RemovalError::PreviewStale)
    }

    /// Take the per-domain advisory locks populate and manual creation take,
    /// in sorted order, so a population past its eligibility check finishes
    /// before the block lands.
    async fn lock_team_domains(
        conn: &mut PgConnection,
        team_id: Uuid,
        domains: &[String],
    ) -> Result<(), RemovalError> {
        sqlx::query!(
            r#"SELECT pg_advisory_xact_lock(hashtextextended($1 || ':' || sorted.domain, 0))
               FROM (SELECT domain FROM UNNEST($2::text[]) AS d(domain) ORDER BY domain) sorted"#,
            team_id.to_string(),
            domains,
        )
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub(super) async fn preview_deletion_set(
        &self,
        scope: &RemovalScope,
        records: &[RemovedRecord],
    ) -> Result<DeletionSet, RemovalError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::read_may_delete(&mut tx, scope).await?;
        let set = Self::deletion_set_in(&mut tx, scope, records).await?;
        tx.commit().await.map_err(db)?;
        Ok(set)
    }

    pub(super) async fn commit_deletion(
        &self,
        scope: &RemovalScope,
        command: &DeletionCommand,
    ) -> Result<DeletionCommitted, RemovalError> {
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
        if let Some(replayed) = Self::deletion_by_key(&mut tx, scope, command).await? {
            return Ok(replayed);
        }

        // The first read takes no lock, so the team's exclusive privacy lock
        // covers only the read that confirms it once the rows are locked.
        span.record("phase", "qualify");
        Self::read_may_delete(&mut tx, scope).await?;
        let first = match Self::deletion_records_in(&mut tx, scope, &command.records).await {
            Ok(first) => first,
            Err(RemovalError::RecordsUnavailable) => {
                return Self::deletion_stale_unless_replayed(&mut tx, scope, command).await;
            }
            Err(error) => return Err(error),
        };
        let found = DeletionSet {
            domains: Self::without_mailbox_domains(&mut tx, scope, first.candidates.clone())
                .await?,
            companies: first.companies.clone(),
            contacts: first.contacts.clone(),
            ..DeletionSet::default()
        };
        if found.revision() != command.revision {
            return Self::deletion_stale_unless_replayed(&mut tx, scope, command).await;
        }

        span.record("phase", "lock");
        Self::lock_email_privacy(&mut tx, scope.team_id, true)
            .await
            .map_err(crm)?;
        let actor = Self::lock_actor(&mut tx, scope)
            .await?
            .ok_or(RemovalError::PermissionRequired)?;
        Self::check_may_delete(&mut tx, scope.team_id, &actor).await?;
        let blocking = command.block_domains && !found.domains.is_empty();
        if blocking {
            Self::guard_team_domain_exclusions(&mut tx, scope.team_id, &found.domains)
                .await
                .map_err(crm)?;
            Self::lock_team_domains(&mut tx, scope.team_id, &found.domains).await?;
        }
        sqlx::query!(
            "SELECT id FROM crm_companies WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            &found.companies,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let people: Vec<Uuid> = found
            .contacts
            .iter()
            .chain(&first.detached)
            .copied()
            .collect();
        sqlx::query!(
            "SELECT id FROM crm_contacts WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            &people,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Mailbox domains are not read again: the guard holds them for a
        // block, and without one they only inform the preview.
        match Self::deletion_records_in(&mut tx, scope, &command.records).await {
            Ok(locked) if locked == first => {}
            Ok(_) | Err(RemovalError::RecordsUnavailable) => {
                return Self::deletion_stale_unless_replayed(&mut tx, scope, command).await;
            }
            Err(error) => return Err(error),
        }

        span.record("phase", "delete");
        let removal_id = Uuid::now_v7();
        let purge_after = sqlx::query_scalar!(
            r#"INSERT INTO crm_record_removals
               (id, team_id, kind, removed_by, request_key, purge_after, company_count, contact_count,
                deleted_companies, deleted_contacts, blocked_domains)
               VALUES ($1, $2, 'deletion', $3, $4, now() + make_interval(days => $5), $6, $7,
                       $8, $9, '{}')
               RETURNING purge_after"#,
            removal_id,
            scope.team_id,
            scope.actor,
            command.request_key,
            i32::try_from(TRASH_DAYS).unwrap_or(30),
            i32::try_from(found.companies.len()).unwrap_or(i32::MAX),
            i32::try_from(found.contacts.len()).unwrap_or(i32::MAX),
            &found.companies,
            &found.contacts,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Before the delete, whose cascade would take the discussions: they
        // wait in the Trash with the records.
        park_discussions_in(&mut tx, MergedParent::CrmCompany, &found.companies)
            .await
            .map_err(db)?;
        park_discussions_in(&mut tx, MergedParent::CrmContact, &found.contacts)
            .await
            .map_err(db)?;
        // Before the companies' delete, which would cascade to them.
        if !first.detached.is_empty() {
            sqlx::query!(
                "UPDATE crm_contacts SET company_id = NULL WHERE id = ANY($1)",
                &first.detached,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            Self::record_contacts_matching_change(&mut tx, scope.team_id, &first.detached)
                .await
                .map_err(crm)?;
        }
        Self::snapshot_and_delete(&mut tx, removal_id, &found.companies, &found.contacts).await?;
        // After the delete, whose cascade takes an archived company's own
        // blocks; one that outlives the deletion was never offered.
        let mut blocked_domains = if blocking {
            sqlx::query_scalar!(
                r#"INSERT INTO crm_blocked_domains (team_id, domain, removal_id)
                   SELECT $1, domain, $3 FROM UNNEST($2::text[]) AS d(domain)
                   ON CONFLICT (team_id, domain) DO NOTHING
                   RETURNING domain"#,
                scope.team_id,
                &found.domains,
                removal_id,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        blocked_domains.sort_unstable();
        if !blocked_domains.is_empty() {
            sqlx::query!(
                "UPDATE crm_record_removals SET blocked_domains = $2 WHERE id = $1",
                removal_id,
                &blocked_domains,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Rules naming a deleted record, or new blocks, catch up through one
        // team probe, as after a mailbox removal.
        Self::reconcile_new_teardown_references(&mut tx, scope.team_id)
            .await
            .map_err(crm)?;
        tx.commit().await.map_err(db)?;
        Ok(DeletionCommitted {
            outcome: DeletionOutcome {
                removal_id,
                companies: found.companies,
                contacts: found.contacts,
                blocked_domains,
                purge_after,
            },
            detached: first.detached,
            company_people: first.company_people,
            replayed: false,
        })
    }
}
