//! Query for email thread access level.

use crate::sql_types::AccessLevel;
#[cfg(test)]
mod test;

use crate::pg_access_repo::check_failure;
#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
use crate::pg_access_repo::queries::{PublicLinks, SourceIds};
#[cfg(feature = "explain_binary")]
use crate::sql_types::TeamRole;
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
use entity_access_core::models::{CheckFailure, EmailThreadsAccess};
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use futures::future::{join, join_all};
#[cfg(feature = "explain_binary")]
use macro_user_id::user_id::MacroUserIdStr;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use sqlx::PgPool;
use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
};
use tracing::Instrument;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct OwnedEmailThreadRow {
    id: Uuid,
}

/// Return the requested threads owned by, or inbox-delegated to, `user_id`.
#[allow(
    clippy::disallowed_methods,
    reason = "runtime query is covered by the repository integration test"
)]
pub async fn get_owned_email_thread_ids(
    pool: &PgPool,
    thread_ids: &[Uuid],
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let rows = sqlx::query_as::<_, OwnedEmailThreadRow>(
        r#"
        SELECT t.id
        FROM email_threads t
        JOIN email_links l ON l.id = t.link_id
        WHERE t.id = ANY($1)
          AND (
              l.macro_id = $2
              OR EXISTS (
                  SELECT 1
                  FROM macro_user_links mul
                  WHERE mul.link_id = l.id
                    AND mul.primary_macro_id = $2
              )
          )
        "#,
    )
    .bind(thread_ids)
    .bind(user_id.as_ref())
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Get the highest access level a user has for an email thread.
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn get_thread_access(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    thread_access(pool, thread_id, source_ids, user_id, PublicLinks::Grant).await
}

/// The highest level a signed-in user holds on an email thread through a
/// relationship with it, as [`get_thread_access`] decides it with
/// anyone-with-the-link shares left out.
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn get_thread_relationship_access(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    thread_access(
        pool,
        thread_id,
        source_ids,
        Some(user_id),
        PublicLinks::Ignore,
    )
    .await
}

async fn thread_access(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
    public_links: PublicLinks,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    let user_id_str = user_id.map(AsRef::as_ref).unwrap_or("");

    // Thread-specific: the caller owns the thread's inbox, or a macro_user_links
    // edge delegates that inbox to the caller (the caller is its primary).
    let is_owner = sqlx::query_scalar!(
        r#"
            SELECT EXISTS (
                SELECT 1
                FROM public.email_threads t
                JOIN public.email_links l ON l.id = t.link_id
                WHERE t.id = $1::uuid
                  AND (
                      l.macro_id = $2
                      OR EXISTS (
                          SELECT 1
                          FROM public.macro_user_links mul
                          WHERE mul.link_id = l.id
                            AND mul.primary_macro_id = $2
                      )
                  )
            ) AS "exists!"
            "#,
        thread_id,
        user_id_str
    )
    .fetch_one(pool)
    .await?;

    if is_owner {
        return Ok(Some(DomainAccessLevel::Owner));
    }

    // Check share permission access only
    if source_ids.0.is_empty() {
        if public_links == PublicLinks::Ignore {
            return Ok(None);
        }
        let access_level = sqlx::query_scalar!(
            r#"
            SELECT
                "linkShareAccessLevel" as "access_level!: AccessLevel"
            FROM "SharePermission"
            WHERE "linkShare" = 'PUBLIC'
            AND "linkShareAccessLevel" IS NOT NULL
            AND id IN (
                SELECT "sharePermissionId" FROM "EmailThreadPermission" WHERE "threadId" = $1
            )

            "#,
            &thread_id.to_string()
        )
        .fetch_optional(pool)
        .await
        .map(|value| value.map(DomainAccessLevel::from))?;

        return Ok(access_level);
    }

    // Owner is handled above and short-circuits. The remaining sources —
    // share-permission/entity_access (including View via the thread's
    // containing project) and team-CRM — can only grant access, so run them
    // concurrently and take the highest level across both.
    let thread_id_str = thread_id.to_string();

    let share_fut = sqlx::query_scalar!(
        r#"
        SELECT access_level FROM (
            -- Source 1: entity_access source_id match
            SELECT
                access_level::text FROM entity_access
            WHERE entity_id = $1
            AND entity_type = 'email_thread'
            AND source_id = ANY($2)

            UNION ALL
            -- Source 2: item share permission
            SELECT
                sp."linkShareAccessLevel"::text AS access_level
            FROM "SharePermission" sp
            WHERE sp."linkShareAccessLevel" IS NOT NULL
            AND (
                (sp."linkShare" = 'PUBLIC' AND $4::boolean)
                OR (
                    sp."linkShare" = 'TEAM'
                    AND EXISTS (
                        SELECT 1
                        FROM email_threads t
                        JOIN email_links l ON l.id = t.link_id
                        JOIN team_user owner_tu ON owner_tu.user_id = l.macro_id
                        WHERE t.id = $1::uuid
                          AND owner_tu.team_id::text = ANY($2)
                    )
                )
            )
            AND sp.id IN (
                SELECT "sharePermissionId" FROM "EmailThreadPermission" WHERE "threadId" = $3
            )

            UNION ALL
            -- Source 3: access to the thread's containing project grants View
            SELECT 'view' AS access_level
            FROM email_threads t
            JOIN entity_access pea ON pea.entity_id::text = t.project_id
                AND pea.entity_type = 'project'
                AND pea.source_id = ANY($2)
            WHERE t.id = $1::uuid
        ) AS combined_access
        "#,
        thread_id,
        &source_ids.0,
        &thread_id_str,
        public_links.grants(),
    )
    .fetch_all(pool);

    // Team CRM access: a teammate of the thread owner gets Comment access when
    // they share a team with the owner, that mailbox has explicit consent,
    // the thread has an external participant, and no participant is excluded
    // by the team's or the contributor's domain blocks.
    //
    // Opt-out signals are role-aware:
    //   * email_sync=false on a tracked company is a HARD opt-out — the
    //     team explicitly suppressed CRM email sync for that company, and
    //     no role (member, admin, or owner) can see threads through CRM
    //     grant for participants tracked there.
    //   * contact.hidden or company.hidden is a SOFT opt-out — admins and
    //     owners see hidden CRM rows; only plain members are blocked. A
    //     contact without a company opts out through its own hidden flag.
    //
    // Untracked external addresses remain subject to both domain blocklists.
    let crm_fut = sqlx::query_scalar!(
        r#"
        WITH thread_owner AS (
            SELECT el.id AS link_id,
                   el.macro_id,
                   LOWER(el.email_address) AS owner_email,
                   LOWER(split_part(el.email_address, '@', 2)) AS owner_domain
            FROM email_threads t
            JOIN email_links el ON el.id = t.link_id
            WHERE t.id = $1::uuid
        ),
        candidate_teams AS MATERIALIZED (
            -- Materialize team-match before evaluating crm_email_thread_allowed
            -- so foreign-team threads short-circuit without invoking the function.
            SELECT requester.team_id, requester.team_role
            FROM team_user requester
            JOIN thread_owner o ON TRUE
            WHERE requester.user_id = $2
              AND (requester.crm_access OR requester.team_role <> 'member')
              AND (
                  EXISTS (
                      SELECT 1 FROM team_user owner_member
                      WHERE owner_member.team_id = requester.team_id
                        AND owner_member.user_id = o.macro_id
                  )
                  OR EXISTS (
                      SELECT 1 FROM crm_email_consent sc
                      WHERE sc.team_id = requester.team_id
                        AND sc.link_id = o.link_id
                        AND sc.user_id = o.macro_id
                        AND sc.owner_kind = 'shared'
                        AND (sc.enabled OR sc.selected_enabled)
                  )
              )
        ),
        shared_teams AS (
            SELECT ct.team_id, ct.team_role
            FROM candidate_teams ct
            WHERE crm_email_thread_allowed(ct.team_id, $1::uuid)
        ),
        participants AS (
            -- Distinct addresses across from + to/cc/bcc on the thread.
            SELECT DISTINCT LOWER(ec.email_address) AS email
            FROM email_messages m
            JOIN email_contacts ec ON ec.id = m.from_contact_id
            WHERE m.thread_id = $1::uuid
            UNION
            SELECT DISTINCT LOWER(ec.email_address)
            FROM email_messages m
            JOIN email_message_recipients r ON r.message_id = m.id
            JOIN email_contacts ec ON ec.id = r.contact_id
            WHERE m.thread_id = $1::uuid
        )
        SELECT EXISTS (
            SELECT 1
            FROM shared_teams st
            -- Require at least one *external* participant outside both the
            -- requester's own email domain and the contributing mailbox's own
            -- non-personal corporate domain(s). Purely internal threads never
            -- grant CRM access.
            WHERE EXISTS (
                SELECT 1
                FROM participants p
                CROSS JOIN thread_owner o
                WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                  AND p.email <> o.owner_email
                  AND (
                      crm_is_personal_email_domain(o.owner_domain)
                      OR split_part(p.email, '@', 2) <> o.owner_domain
                  )
                  AND NOT EXISTS (
                      SELECT 1
                      FROM email_links own
                      WHERE own.macro_id = o.macro_id
                        AND own.deleting_at IS NULL
                        AND own.disconnect_requested_at IS NULL
                        AND (own.is_primary OR NOT own.needs_reauth)
                        AND (
                            LOWER(own.email_address) = p.email
                            OR (
                                NOT crm_is_personal_email_domain(
                                    LOWER(split_part(own.email_address, '@', 2))
                                )
                                AND LOWER(split_part(own.email_address, '@', 2))
                                    = split_part(p.email, '@', 2)
                                AND (
                                    own.id = o.link_id
                                    OR own.is_primary
                                    OR EXISTS (
                                        SELECT 1
                                        FROM crm_email_consent c_own
                                        WHERE c_own.team_id = st.team_id
                                          AND c_own.link_id = own.id
                                          AND (c_own.enabled OR c_own.selected_enabled)
                                    )
                                )
                            )
                        )
                  )
            )
              AND NOT EXISTS (
                  -- An external participant flagged for opt-out on this
                  -- team. email_sync=false blocks everyone; hidden flags
                  -- only block plain members.
                  SELECT 1
                  FROM participants p
                  -- Fence address and primary-key lookups so stale statistics
                  -- cannot turn one thread's participants into a team-wide scan.
                  CROSS JOIN LATERAL (
                      SELECT ce.contact_id
                      FROM crm_contact_emails ce
                      WHERE ce.email = p.email
                      OFFSET 0
                  ) held
                  CROSS JOIN LATERAL (
                      SELECT ct.team_id, ct.company_id, ct.hidden
                      FROM crm_contacts ct
                      WHERE ct.id = held.contact_id
                      OFFSET 0
                  ) ct
                  -- Contacts without a company opt out through their own
                  -- hidden flag; email_sync is a company setting.
                  LEFT JOIN LATERAL (
                      SELECT c.email_sync, c.hidden
                      FROM crm_companies c
                      WHERE c.id = ct.company_id
                      OFFSET 0
                  ) c ON TRUE
                  WHERE ct.team_id = st.team_id
                    AND split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                    AND (
                        NOT COALESCE(c.email_sync, TRUE)
                        OR (
                            (ct.hidden OR COALESCE(c.hidden, FALSE))
                            AND st.team_role = 'member'
                        )
                    )
              )
              AND NOT EXISTS (
                  -- Company-domain opt-out / hidden veto for addresses not yet
                  -- materialized in crm_contact_emails.
                  SELECT 1
                  FROM (
                      SELECT DISTINCT split_part(p.email, '@', 2) AS domain
                      FROM participants p
                      WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                  ) ext_domain
                  CROSS JOIN LATERAL (
                      SELECT ext_domain.domain AS suffix
                      UNION ALL
                      SELECT substr(ext_domain.domain, dot + 1)
                      FROM generate_series(1, length(ext_domain.domain)) dot
                      WHERE substr(ext_domain.domain, dot, 1) = '.'
                  ) suffix
                  CROSS JOIN LATERAL (
                      SELECT d.company_id
                      FROM crm_domains d
                      WHERE d.team_id = st.team_id
                        AND lower(d.domain) = suffix.suffix
                      OFFSET 0
                  ) matched_domain
                  CROSS JOIN LATERAL (
                      SELECT c.email_sync, c.hidden
                      FROM crm_companies c
                      WHERE c.id = matched_domain.company_id
                      OFFSET 0
                  ) c
                  WHERE NOT c.email_sync
                     OR (c.hidden AND st.team_role = 'member')
              )
        ) AS "granted!"
        "#,
        thread_id,
        user_id_str
    )
    .fetch_one(pool);

    let (share_rows, crm_granted) = tokio::join!(share_fut, crm_fut);

    let highest_level = share_rows?
        .iter()
        .filter_map(|opt| {
            opt.as_ref()
                .and_then(|s| DomainAccessLevel::from_str(s).ok())
        })
        .max();

    let crm_level = crm_granted?.then_some(DomainAccessLevel::Comment);

    Ok([highest_level, crm_level].into_iter().flatten().max())
}

/// How many statements, on separate connections, a batched check splits its
/// CRM statement into. The statement walks each requested thread's messages,
/// and one statement does that serially in one backend, so a page waits for
/// the sum. On a production-size seed each of four chunks of a 100-row page
/// took about 25 ms, against about 80 ms for one statement over the page,
/// while holding at most four connections for the CRM part. More chunks wait
/// less but add database time and connections per page.
const CRM_CHUNKS: usize = 4;

/// The highest access level a signed-in user has on each requested email
/// thread; threads without access are left out. Each answer is the one
/// [`get_thread_access`] gives that thread, from a fixed number of
/// statements for the whole list instead of up to three per thread.
///
/// A statement that fails leaves the other statements' answers and lists the
/// threads it covered as failed, with how it failed and no level: a failure
/// is never answered from the parts that ran. A failed owned read fails the
/// threads of its check, since each of their answers starts from it.
///
/// A list longer than [`MAX_THREADS_PER_CHECK`] is checked in consecutive
/// checks of at most that many threads.
///
/// The share and CRM statements are [`get_thread_access`]'s, evaluated once
/// per requested id: change the two together.
pub async fn get_threads_access(
    pool: &PgPool,
    thread_ids: &[Uuid],
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> EmailThreadsAccess {
    threads_access_in_checks(
        pool,
        thread_ids,
        source_ids,
        user_id,
        MAX_THREADS_PER_CHECK,
        CRM_CHUNKS,
    )
    .await
}

/// The most threads one check binds into its statements, the largest page a
/// Soup query returns. A longer list runs as consecutive checks, one at a
/// time, so no statement grows with the list and a list holds at most
/// `CRM_CHUNKS + 1` connections at once.
const MAX_THREADS_PER_CHECK: usize = 500;

/// [`get_threads_access`] in consecutive checks of at most `check_len`
/// distinct threads, each with its CRM statement in `crm_chunks` chunks.
async fn threads_access_in_checks(
    pool: &PgPool,
    thread_ids: &[Uuid],
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
    check_len: usize,
    crm_chunks: usize,
) -> EmailThreadsAccess {
    // Each thread lands in one check, so its answer and failure come from one.
    let mut seen = HashSet::new();
    let distinct: Vec<Uuid> = thread_ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect();
    let mut access = EmailThreadsAccess::default();
    for check in distinct.chunks(check_len.max(1)) {
        match threads_access_in_chunks(pool, check, source_ids, user_id, crm_chunks).await {
            Ok(part) => {
                access.levels.extend(part.levels);
                access.failed.extend(part.failed);
            }
            Err(error) => {
                tracing::error!(
                    error = ?error,
                    thread_count = check.len(),
                    "email thread owned read failed"
                );
                mark_failed(&mut access.failed, check, check_failure(&error));
            }
        }
    }
    access
}

/// Lists `thread_ids` as failed with `failure`, keeping a thread's worse
/// failure when another part of its check also failed.
fn mark_failed(
    failed: &mut HashMap<Uuid, CheckFailure>,
    thread_ids: &[Uuid],
    failure: CheckFailure,
) {
    for thread_id in thread_ids {
        let entry = failed.entry(*thread_id).or_insert(failure);
        *entry = (*entry).max(failure);
    }
}

/// One check of [`get_threads_access`], with the CRM statement split into
/// `crm_chunks` concurrent statements. A failed owned read is `Err`. Every id lands in exactly one chunk and is
/// evaluated by the same SQL, so the chunk count changes timing only.
async fn threads_access_in_chunks(
    pool: &PgPool,
    thread_ids: &[Uuid],
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
    crm_chunks: usize,
) -> Result<EmailThreadsAccess, sqlx::Error> {
    let owned_span = tracing::info_span!(
        "entity_access.threads_owned",
        thread_count = thread_ids.len(),
        owned_count = tracing::field::Empty,
    );
    let owned = get_owned_email_thread_ids(pool, thread_ids, user_id)
        .instrument(owned_span.clone())
        .await?;
    owned_span.record("owned_count", owned.len());
    let mut levels: HashMap<Uuid, DomainAccessLevel> = owned
        .into_iter()
        .map(|id| (id, DomainAccessLevel::Owner))
        .collect();

    // Owner short-circuits, as it does one thread at a time. The rest keep
    // their requested order, so the chunks a list splits into are stable.
    let mut seen = HashSet::new();
    let remaining: Vec<Uuid> = thread_ids
        .iter()
        .copied()
        .filter(|id| !levels.contains_key(id) && seen.insert(*id))
        .collect();
    if remaining.is_empty() {
        return Ok(EmailThreadsAccess {
            levels,
            failed: HashMap::new(),
        });
    }

    let share_span = tracing::info_span!(
        "entity_access.threads_share",
        thread_count = remaining.len(),
        granted_count = tracing::field::Empty,
    );
    let share = threads_share_levels(pool, &remaining, source_ids).instrument(share_span.clone());
    // With no source ids the single-thread check consults public links
    // only. The share statement then matches public links alone (no grant,
    // team, or project can match an empty list), so only the CRM statement
    // is skipped.
    let chunks = if source_ids.0.is_empty() {
        Vec::new()
    } else {
        split_evenly(&remaining, crm_chunks)
    };
    let chunk_count = chunks.len();
    let crm = join_all(chunks.into_iter().map(|chunk| async move {
        let span = tracing::info_span!(
            "entity_access.threads_crm_chunk",
            thread_count = chunk.len(),
            chunk_count,
        );
        let granted = threads_crm_granted(pool, chunk, user_id)
            .instrument(span.clone())
            .await;
        (chunk, span, granted)
    }));
    let (shared, granted) = join(share, crm).await;

    let mut failed = HashMap::new();
    match shared {
        Ok(rows) => {
            share_span.record("granted_count", rows.len());
            for (thread_id, level) in rows {
                let entry = levels.entry(thread_id).or_insert(level);
                *entry = (*entry).max(level);
            }
        }
        Err(error) => {
            share_span.in_scope(|| {
                tracing::error!(error = ?error, "email thread share statement failed");
            });
            mark_failed(&mut failed, &remaining, check_failure(&error));
        }
    }
    for (chunk, span, granted) in granted {
        match granted {
            Ok(thread_ids) => {
                for thread_id in thread_ids {
                    let entry = levels
                        .entry(thread_id)
                        .or_insert(DomainAccessLevel::Comment);
                    *entry = (*entry).max(DomainAccessLevel::Comment);
                }
            }
            Err(error) => {
                span.in_scope(|| {
                    tracing::error!(error = ?error, "email thread CRM statement failed");
                });
                mark_failed(&mut failed, chunk, check_failure(&error));
            }
        }
    }
    // A thread with a failed part has no answer: the parts that ran could
    // only give it a level at or below its real one.
    levels.retain(|thread_id, _| !failed.contains_key(thread_id));

    Ok(EmailThreadsAccess { levels, failed })
}

/// `ids` in at most `parts` contiguous chunks whose sizes differ by at most
/// one; no chunk is empty.
fn split_evenly(ids: &[Uuid], parts: usize) -> Vec<&[Uuid]> {
    let parts = parts.clamp(1, ids.len().max(1));
    let (base, extra) = (ids.len() / parts, ids.len() % parts);
    let mut chunks = Vec::with_capacity(parts);
    let mut rest = ids;
    for index in 0..parts {
        let Some((chunk, tail)) = rest.split_at_checked(base + usize::from(index < extra)) else {
            break;
        };
        if !chunk.is_empty() {
            chunks.push(chunk);
        }
        rest = tail;
    }
    chunks
}

/// [`get_thread_access`]'s share statement for each id: grants to the
/// caller's sources, link shares, and View through the containing project.
/// Index lookups per id (a few milliseconds a page), so it runs without the
/// CRM statement's timeout, as the one-thread statement does.
async fn threads_share_levels(
    pool: &PgPool,
    thread_ids: &[Uuid],
    source_ids: &SourceIds,
) -> Result<Vec<(Uuid, DomainAccessLevel)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT ids.thread_id AS "thread_id!", combined_access.access_level
        FROM unnest($1::uuid[]) AS ids(thread_id)
        CROSS JOIN LATERAL (
            -- Source 1: entity_access source_id match
            SELECT
                access_level::text FROM entity_access
            WHERE entity_id = ids.thread_id
            AND entity_type = 'email_thread'
            AND source_id = ANY($2)

            UNION ALL
            -- Source 2: item share permission
            SELECT
                sp."linkShareAccessLevel"::text AS access_level
            FROM "SharePermission" sp
            WHERE sp."linkShareAccessLevel" IS NOT NULL
            AND (
                sp."linkShare" = 'PUBLIC'
                OR (
                    sp."linkShare" = 'TEAM'
                    AND EXISTS (
                        SELECT 1
                        FROM email_threads t
                        JOIN email_links l ON l.id = t.link_id
                        JOIN team_user owner_tu ON owner_tu.user_id = l.macro_id
                        WHERE t.id = ids.thread_id
                          AND owner_tu.team_id::text = ANY($2)
                    )
                )
            )
            AND sp.id IN (
                SELECT "sharePermissionId" FROM "EmailThreadPermission"
                WHERE "threadId" = ids.thread_id::text
            )

            UNION ALL
            -- Source 3: access to the thread's containing project grants View
            SELECT 'view' AS access_level
            FROM email_threads t
            JOIN entity_access pea ON pea.entity_id::text = t.project_id
                AND pea.entity_type = 'project'
                AND pea.source_id = ANY($2)
            WHERE t.id = ids.thread_id
        ) AS combined_access
        "#,
        thread_ids,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let level = DomainAccessLevel::from_str(row.access_level.as_deref()?).ok()?;
            Some((row.thread_id, level))
        })
        .collect())
}

/// The ids [`get_thread_access`]'s team-CRM statement grants Comment on. The
/// statement is that one, unchanged, run once for each id as a correlated
/// subquery.
async fn threads_crm_granted(
    pool: &PgPool,
    thread_ids: &[Uuid],
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    // Its cost follows the chunk's length and each thread's, and the
    // services' pools set no timeout.
    let mut transaction = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *transaction)
        .await?;
    let granted = sqlx::query_scalar!(
        r#"
        SELECT ids.thread_id AS "thread_id!"
        FROM unnest($1::uuid[]) AS ids(thread_id)
        WHERE (
            WITH thread_owner AS (
                SELECT el.id AS link_id,
                       el.macro_id,
                       LOWER(el.email_address) AS owner_email,
                       LOWER(split_part(el.email_address, '@', 2)) AS owner_domain
                FROM email_threads t
                JOIN email_links el ON el.id = t.link_id
                WHERE t.id = ids.thread_id
            ),
            candidate_teams AS MATERIALIZED (
                SELECT requester.team_id, requester.team_role
                FROM team_user requester
                JOIN thread_owner o ON TRUE
                WHERE requester.user_id = $2
                  AND (requester.crm_access OR requester.team_role <> 'member')
                  AND (
                      EXISTS (
                          SELECT 1 FROM team_user owner_member
                          WHERE owner_member.team_id = requester.team_id
                            AND owner_member.user_id = o.macro_id
                      )
                      OR EXISTS (
                          SELECT 1 FROM crm_email_consent sc
                          WHERE sc.team_id = requester.team_id
                            AND sc.link_id = o.link_id
                            AND sc.user_id = o.macro_id
                            AND sc.owner_kind = 'shared'
                            AND (sc.enabled OR sc.selected_enabled)
                      )
                  )
            ),
            shared_teams AS (
                SELECT ct.team_id, ct.team_role
                FROM candidate_teams ct
                WHERE crm_email_thread_allowed(ct.team_id, ids.thread_id)
            ),
            participants AS (
                SELECT DISTINCT LOWER(ec.email_address) AS email
                FROM email_messages m
                JOIN email_contacts ec ON ec.id = m.from_contact_id
                WHERE m.thread_id = ids.thread_id
                UNION
                SELECT DISTINCT LOWER(ec.email_address)
                FROM email_messages m
                JOIN email_message_recipients r ON r.message_id = m.id
                JOIN email_contacts ec ON ec.id = r.contact_id
                WHERE m.thread_id = ids.thread_id
            )
            SELECT EXISTS (
                SELECT 1
                FROM shared_teams st
                WHERE EXISTS (
                    SELECT 1
                    FROM participants p
                    CROSS JOIN thread_owner o
                    WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                      AND p.email <> o.owner_email
                      AND (
                          crm_is_personal_email_domain(o.owner_domain)
                          OR split_part(p.email, '@', 2) <> o.owner_domain
                      )
                      AND NOT EXISTS (
                          SELECT 1
                          FROM email_links own
                          WHERE own.macro_id = o.macro_id
                            AND own.deleting_at IS NULL
                            AND own.disconnect_requested_at IS NULL
                            AND (own.is_primary OR NOT own.needs_reauth)
                            AND (
                                LOWER(own.email_address) = p.email
                                OR (
                                    NOT crm_is_personal_email_domain(
                                        LOWER(split_part(own.email_address, '@', 2))
                                    )
                                    AND LOWER(split_part(own.email_address, '@', 2))
                                        = split_part(p.email, '@', 2)
                                    AND (
                                        own.id = o.link_id
                                        OR own.is_primary
                                        OR EXISTS (
                                            SELECT 1
                                            FROM crm_email_consent c_own
                                            WHERE c_own.team_id = st.team_id
                                              AND c_own.link_id = own.id
                                              AND (c_own.enabled OR c_own.selected_enabled)
                                        )
                                    )
                                )
                            )
                      )
                )
                  AND NOT EXISTS (
                      SELECT 1
                      FROM participants p
                      CROSS JOIN LATERAL (
                          SELECT ce.contact_id
                          FROM crm_contact_emails ce
                          WHERE ce.email = p.email
                          OFFSET 0
                      ) held
                      CROSS JOIN LATERAL (
                          SELECT ct.team_id, ct.company_id, ct.hidden
                          FROM crm_contacts ct
                          WHERE ct.id = held.contact_id
                          OFFSET 0
                      ) ct
                      LEFT JOIN LATERAL (
                          SELECT c.email_sync, c.hidden
                          FROM crm_companies c
                          WHERE c.id = ct.company_id
                          OFFSET 0
                      ) c ON TRUE
                      WHERE ct.team_id = st.team_id
                        AND split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                        AND (
                            NOT COALESCE(c.email_sync, TRUE)
                            OR (
                                (ct.hidden OR COALESCE(c.hidden, FALSE))
                                AND st.team_role = 'member'
                            )
                        )
                  )
                  AND NOT EXISTS (
                      SELECT 1
                      FROM (
                          SELECT DISTINCT split_part(p.email, '@', 2) AS domain
                          FROM participants p
                          WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                      ) ext_domain
                      CROSS JOIN LATERAL (
                          SELECT ext_domain.domain AS suffix
                          UNION ALL
                          SELECT substr(ext_domain.domain, dot + 1)
                          FROM generate_series(1, length(ext_domain.domain)) dot
                          WHERE substr(ext_domain.domain, dot, 1) = '.'
                      ) suffix
                      CROSS JOIN LATERAL (
                          SELECT d.company_id
                          FROM crm_domains d
                          WHERE d.team_id = st.team_id
                            AND lower(d.domain) = suffix.suffix
                          OFFSET 0
                      ) matched_domain
                      CROSS JOIN LATERAL (
                          SELECT c.email_sync, c.hidden
                          FROM crm_companies c
                          WHERE c.id = matched_domain.company_id
                          OFFSET 0
                      ) c
                      WHERE NOT c.email_sync
                         OR (c.hidden AND st.team_role = 'member')
                  )
            )
        )
        "#,
        thread_ids,
        user_id.as_ref(),
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(granted)
}

#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn explain_thread_access(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants = Vec::new();
    if let Some(user_id) = user_id {
        grants.extend(explain_thread_inbox(pool, thread_id, user_id).await?);
        grants.extend(explain_thread_crm(pool, thread_id, user_id).await?);
    }

    grants.extend(
        list_entity_access_grants(pool, thread_id, EntityType::EmailThread, source_ids).await?,
    );
    grants.extend(explain_thread_link_shares(pool, thread_id, source_ids).await?);
    if !source_ids.0.is_empty() {
        grants.extend(explain_thread_containing_project(pool, thread_id, source_ids).await?);
    }

    Ok(grants)
}

#[cfg(feature = "explain_binary")]
async fn explain_thread_inbox(
    pool: &PgPool,
    thread_id: &Uuid,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let user_id_str = user_id.as_ref();
    let row = sqlx::query!(
        r#"
        SELECT
            l.macro_id AS "mailbox_owner!",
            (l.macro_id = $2) AS "is_owner!"
        FROM public.email_threads t
        JOIN public.email_links l ON l.id = t.link_id
        WHERE t.id = $1::uuid
          AND (
              l.macro_id = $2
              OR EXISTS (
                  SELECT 1
                  FROM public.macro_user_links mul
                  WHERE mul.link_id = l.id
                    AND mul.primary_macro_id = $2
              )
          )
        "#,
        thread_id,
        user_id_str
    )
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(vec![]);
    };

    if row.is_owner {
        Ok(vec![AccessGrant::InboxOwner])
    } else {
        let mailbox_owner = MacroUserIdStr::try_from(row.mailbox_owner)
            .map_err(|error| sqlx::Error::Decode(error.into()))?;
        Ok(vec![AccessGrant::InboxDelegate { mailbox_owner }])
    }
}

#[cfg(feature = "explain_binary")]
async fn explain_thread_link_shares(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let thread_id_str = thread_id.to_string();
    let mut grants = Vec::new();

    let public_levels = sqlx::query_scalar!(
        r#"
        SELECT
            "linkShareAccessLevel" AS "access_level!: AccessLevel"
        FROM "SharePermission"
        WHERE "linkShare" = 'PUBLIC'
          AND "linkShareAccessLevel" IS NOT NULL
          AND id IN (
              SELECT "sharePermissionId" FROM "EmailThreadPermission" WHERE "threadId" = $1
          )
        "#,
        &thread_id_str
    )
    .fetch_all(pool)
    .await
    .map(|value| {
        value
            .into_iter()
            .map(DomainAccessLevel::from)
            .collect::<Vec<_>>()
    })?;
    grants.extend(
        public_levels
            .into_iter()
            .map(|access_level| AccessGrant::PublicLink { access_level }),
    );

    if source_ids.0.is_empty() {
        return Ok(grants);
    }

    let team_rows = sqlx::query!(
        r#"
        SELECT
            sp."linkShareAccessLevel" AS "access_level!: AccessLevel",
            owner_tu.team_id AS "owner_team_id!"
        FROM "SharePermission" sp
        JOIN team_user owner_tu
          ON owner_tu.team_id::text = ANY($2)
        WHERE sp."linkShareAccessLevel" IS NOT NULL
          AND sp."linkShare" = 'TEAM'
          AND sp.id IN (
              SELECT "sharePermissionId" FROM "EmailThreadPermission" WHERE "threadId" = $1
          )
          AND EXISTS (
              SELECT 1
              FROM email_threads t
              JOIN email_links l ON l.id = t.link_id
              WHERE t.id = $3::uuid
                AND owner_tu.user_id = l.macro_id
          )
        "#,
        &thread_id_str,
        &source_ids.0,
        thread_id,
    )
    .fetch_all(pool)
    .await?;
    grants.extend(team_rows.into_iter().map(|row| AccessGrant::TeamLink {
        access_level: row.access_level.into(),
        owner_team_id: row.owner_team_id,
    }));

    Ok(grants)
}

#[cfg(feature = "explain_binary")]
async fn explain_thread_containing_project(
    pool: &PgPool,
    thread_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT DISTINCT pea.entity_id::text AS "project_id!"
        FROM email_threads t
        JOIN entity_access pea
          ON pea.entity_id::text = t.project_id
         AND pea.entity_type = 'project'
         AND pea.source_id = ANY($2)
        WHERE t.id = $1::uuid
        "#,
        thread_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| AccessGrant::ContainingProject {
            project_id: row.project_id,
        })
        .collect())
}

#[cfg(feature = "explain_binary")]
async fn explain_thread_crm(
    pool: &PgPool,
    thread_id: &Uuid,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let user_id_str = user_id.as_ref();
    let rows = sqlx::query!(
        r#"
        WITH thread_owner AS (
            SELECT el.id AS link_id,
                   el.macro_id,
                   LOWER(el.email_address) AS owner_email,
                   LOWER(split_part(el.email_address, '@', 2)) AS owner_domain
            FROM email_threads t
            JOIN email_links el ON el.id = t.link_id
            WHERE t.id = $1::uuid
        ),
        candidate_teams AS MATERIALIZED (
            SELECT requester.team_id, requester.team_role
            FROM team_user requester
            JOIN thread_owner o ON TRUE
            WHERE requester.user_id = $2
              AND (requester.crm_access OR requester.team_role <> 'member')
              AND (
                  EXISTS (
                      SELECT 1 FROM team_user owner_member
                      WHERE owner_member.team_id = requester.team_id
                        AND owner_member.user_id = o.macro_id
                  )
                  OR EXISTS (
                      SELECT 1 FROM crm_email_consent sc
                      WHERE sc.team_id = requester.team_id
                        AND sc.link_id = o.link_id
                        AND sc.user_id = o.macro_id
                        AND sc.owner_kind = 'shared'
                        AND (sc.enabled OR sc.selected_enabled)
                  )
              )
        ),
        shared_teams AS (
            SELECT ct.team_id, ct.team_role
            FROM candidate_teams ct
            WHERE crm_email_thread_allowed(ct.team_id, $1::uuid)
        ),
        participants AS (
            SELECT DISTINCT LOWER(ec.email_address) AS email
            FROM email_messages m
            JOIN email_contacts ec ON ec.id = m.from_contact_id
            WHERE m.thread_id = $1::uuid
            UNION
            SELECT DISTINCT LOWER(ec.email_address)
            FROM email_messages m
            JOIN email_message_recipients r ON r.message_id = m.id
            JOIN email_contacts ec ON ec.id = r.contact_id
            WHERE m.thread_id = $1::uuid
        )
        SELECT st.team_id, st.team_role AS "team_role!: TeamRole"
        FROM shared_teams st
        WHERE EXISTS (
            SELECT 1
            FROM participants p
            CROSS JOIN thread_owner o
            WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
              AND p.email <> o.owner_email
              AND (
                  crm_is_personal_email_domain(o.owner_domain)
                  OR split_part(p.email, '@', 2) <> o.owner_domain
              )
              AND NOT EXISTS (
                  SELECT 1
                  FROM email_links own
                  WHERE own.macro_id = o.macro_id
                    AND own.deleting_at IS NULL
                    AND own.disconnect_requested_at IS NULL
                    AND (own.is_primary OR NOT own.needs_reauth)
                    AND (
                        LOWER(own.email_address) = p.email
                        OR (
                            NOT crm_is_personal_email_domain(
                                LOWER(split_part(own.email_address, '@', 2))
                            )
                            AND LOWER(split_part(own.email_address, '@', 2))
                                = split_part(p.email, '@', 2)
                            AND (
                                own.id = o.link_id
                                OR own.is_primary
                                OR EXISTS (
                                    SELECT 1
                                    FROM crm_email_consent c_own
                                    WHERE c_own.team_id = st.team_id
                                      AND c_own.link_id = own.id
                                      AND (c_own.enabled OR c_own.selected_enabled)
                                )
                            )
                        )
                    )
              )
        )
          AND NOT EXISTS (
              SELECT 1
              FROM participants p
              -- Keep the participant-first lookup order even with stale statistics.
              CROSS JOIN LATERAL (
                  SELECT ce.contact_id
                  FROM crm_contact_emails ce
                  WHERE ce.email = p.email
                  OFFSET 0
              ) held
              CROSS JOIN LATERAL (
                  SELECT ct.team_id, ct.company_id, ct.hidden
                  FROM crm_contacts ct
                  WHERE ct.id = held.contact_id
                  OFFSET 0
              ) ct
              LEFT JOIN LATERAL (
                  SELECT c.email_sync, c.hidden
                  FROM crm_companies c
                  WHERE c.id = ct.company_id
                  OFFSET 0
              ) c ON TRUE
              WHERE ct.team_id = st.team_id
                AND split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
                AND (
                    NOT COALESCE(c.email_sync, TRUE)
                    OR (
                        (ct.hidden OR COALESCE(c.hidden, FALSE))
                        AND st.team_role = 'member'
                    )
                )
          )
          AND NOT EXISTS (
              SELECT 1
              FROM (
                  SELECT DISTINCT split_part(p.email, '@', 2) AS domain
                  FROM participants p
                  WHERE split_part(p.email, '@', 2) <> split_part(LOWER($2), '@', 2)
              ) ext_domain
              CROSS JOIN LATERAL (
                  SELECT ext_domain.domain AS suffix
                  UNION ALL
                  SELECT substr(ext_domain.domain, dot + 1)
                  FROM generate_series(1, length(ext_domain.domain)) dot
                  WHERE substr(ext_domain.domain, dot, 1) = '.'
              ) suffix
              CROSS JOIN LATERAL (
                  SELECT d.company_id
                  FROM crm_domains d
                  WHERE d.team_id = st.team_id
                    AND lower(d.domain) = suffix.suffix
                  OFFSET 0
              ) matched_domain
              CROSS JOIN LATERAL (
                  SELECT c.email_sync, c.hidden
                  FROM crm_companies c
                  WHERE c.id = matched_domain.company_id
                  OFFSET 0
              ) c
              WHERE NOT c.email_sync
                 OR (c.hidden AND st.team_role = 'member')
          )
        "#,
        thread_id,
        user_id_str
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| AccessGrant::CrmTeam {
            team_id: row.team_id,
            team_role: row.team_role.into(),
            access_level: DomainAccessLevel::Comment,
        })
        .collect())
}
