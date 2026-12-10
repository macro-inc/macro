//! Plans of a saved CRM list (`list_companies_for_soup.sql` with explicit
//! ids) for a viewer who has opened many companies. The list reads the
//! viewer's views of its companies once, under custom and generic plans and
//! with fresh or stale statistics. A view-time seek per listed company, with
//! many short histories beside one long one, was planned as a sort of the
//! viewer's whole history for every company.

use super::helpers::seed_team;
use crate::companies_repo::*;
use crm_core::companies_repo::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const LISTING_SQL: &str = include_str!("../list_companies_for_soup.sql");
const VIEWER: &str = "macro|viewer@example.com";
/// The team's companies. The viewer has opened every other one.
const COMPANIES: u32 = 4_000;
const VIEWER_COMPANY_VIEWS: u32 = COMPANIES / 2;
const VIEWER_DOCUMENT_VIEWS: u32 = 2_000;
/// Other users with short document histories. Many users make each user's
/// history look like a small part of the table, which is what made the seek
/// per company look cheap.
const OTHER_USERS: u32 = 1_000;
const OTHER_USER_VIEWS: u32 = 120;
/// The list: the team's first companies, half of them opened by the viewer.
const LISTED: u32 = 200;

fn company_id(index: u32) -> Uuid {
    Uuid::parse_str(&format!("30000000-0000-0000-0000-{index:012x}")).expect("valid uuid")
}

async fn seed_companies(pool: &PgPool, team: Uuid) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction)
           SELECT ('30000000-0000-0000-0000-' || lpad(to_hex(i), 12, '0'))::uuid, '{team}', true,
                  now() - i * interval '1 hour', now() - i * interval '1 minute'
           FROM generate_series(0, {COMPANIES} - 1) i"#
    ))
    .execute(pool)
    .await?;
    Ok(())
}

async fn seed_other_users(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        SELECT ('00000000-0000-0000-0001-' || lpad(i::text, 12, '0'))::uuid,
               'macro|other' || i || '@example.com', 'macro|other' || i || '@example.com',
               'stripe_other_' || i
        FROM generate_series(1, {OTHER_USERS}) i;
        INSERT INTO "User" (id, email, macro_user_id)
        SELECT 'macro|other' || i || '@example.com', 'macro|other' || i || '@example.com',
               ('00000000-0000-0000-0001-' || lpad(i::text, 12, '0'))::uuid
        FROM generate_series(1, {OTHER_USERS}) i;
        "#
    ))
    .execute(pool)
    .await?;
    Ok(())
}

/// The viewer's company views, newest for the lowest index, and their
/// document views.
fn viewer_views() -> String {
    format!(
        r#"SELECT '{VIEWER}', '30000000-0000-0000-0000-' || lpad(to_hex(i), 12, '0'), 'crm_company',
                  now(), now() - i * interval '1 second'
           FROM generate_series(0, {COMPANIES} - 1) i WHERE i % 2 = 0
           UNION ALL
           SELECT '{VIEWER}', gen_random_uuid()::text, 'document', now(), now() - i * interval '1 second'
           FROM generate_series(1, {VIEWER_DOCUMENT_VIEWS}) i"#
    )
}

fn other_users_views() -> String {
    format!(
        r#"SELECT 'macro|other' || u || '@example.com', gen_random_uuid()::text, 'document',
                  now(), now() - i * interval '1 second'
           FROM generate_series(1, {OTHER_USERS}) u, generate_series(1, {OTHER_USER_VIEWS}) i"#
    )
}

/// Inserts history rows in random order, so no user's views share pages, as
/// in a table written by many users over time.
async fn insert_history(pool: &PgPool, rows: &str) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"INSERT INTO "UserHistory" ("userId", "itemId", "itemType", "createdAt", "updatedAt")
           SELECT * FROM ({rows}) seeded ORDER BY random()"#
    ))
    .execute(pool)
    .await?;
    Ok(())
}

/// `UserHistory` rows the plan read: what each scan returned plus what its
/// filter dropped, over all its loops.
fn history_rows_read(plan: &[String]) -> f64 {
    fn number_after(line: &str, key: &str) -> f64 {
        line.split_once(key)
            .map(|(_, rest)| {
                rest.chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect::<String>()
            })
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0.0)
    }

    let mut rows_read = 0.0;
    let mut loops = 0.0;
    let mut in_history_scan = false;
    for line in plan {
        if line.contains("(actual") || line.contains("(never executed)") {
            in_history_scan = line.contains(r#"on "UserHistory""#);
            loops = number_after(line, "loops=");
            if in_history_scan {
                rows_read += number_after(line, "actual rows=") * loops;
            }
        } else if in_history_scan && line.contains("Rows Removed by Filter:") {
            rows_read += number_after(line, "Rows Removed by Filter: ") * loops;
        }
    }
    rows_read
}

/// Explains the list under each sort, with custom and generic plans, and
/// returns the history rows each read.
async fn history_rows_read_per_plan(
    pool: &PgPool,
    team: Uuid,
    listed: &[Uuid],
) -> anyhow::Result<Vec<(String, f64)>> {
    let ids = listed
        .iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut connection = pool.acquire().await?;
    // Production's planner settings for a random read.
    sqlx::raw_sql(&format!(
        "SET random_page_cost = 1.1;
         SET work_mem = '16MB';
         SET jit = off;
         PREPARE listing(uuid, uuid[], bigint, text, bool, timestamptz, text, text, text, text) AS {LISTING_SQL}"
    ))
    .execute(&mut *connection)
    .await?;

    let mut reads = Vec::new();
    for plan_mode in ["force_custom_plan", "force_generic_plan"] {
        sqlx::raw_sql(&format!("SET plan_cache_mode = {plan_mode}"))
            .execute(&mut *connection)
            .await?;
        for sort in ["updated_at", "created_at", "viewed_at", "viewed_updated"] {
            let plan: Vec<(String,)> = sqlx::query_as(&format!(
                "EXPLAIN (ANALYZE, TIMING OFF, FORMAT TEXT)
                 EXECUTE listing('{team}', '{{{ids}}}', 100, '{sort}', NULL, NULL, NULL, '{VIEWER}', NULL, '{VIEWER}')"
            ))
            .fetch_all(&mut *connection)
            .await?;
            let plan = plan.into_iter().map(|(line,)| line).collect::<Vec<_>>();
            reads.push((format!("{plan_mode} {sort}"), history_rows_read(&plan)));
        }
    }
    Ok(reads)
}

/// One read of the viewer's history, or one probe per listed company: never
/// the viewer's history once per company.
fn assert_history_read_once(reads: &[(String, f64)]) {
    let bound = f64::from(VIEWER_COMPANY_VIEWS + VIEWER_DOCUMENT_VIEWS + LISTED);
    for (plan, rows_read) in reads {
        assert!(
            *rows_read <= bound,
            "{plan} read {rows_read} history rows, more than {bound}"
        );
    }
}

fn listed() -> Vec<Uuid> {
    (0..LISTED).map(company_id).collect()
}

/// The listed companies the viewer opened, most recently opened first.
fn listed_by_view_time() -> Vec<Uuid> {
    (0..LISTED).filter(|i| i % 2 == 0).map(company_id).collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_list_reads_its_viewers_history_once_with_fresh_statistics(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    seed_companies(&pool, team).await?;
    seed_other_users(&pool).await?;
    insert_history(
        &pool,
        &format!("{} UNION ALL {}", viewer_views(), other_users_views()),
    )
    .await?;
    sqlx::raw_sql(r#"VACUUM ANALYZE "UserHistory", crm_companies"#)
        .execute(&pool)
        .await?;

    assert_history_read_once(&history_rows_read_per_plan(&pool, team, &listed()).await?);

    let repo = CompaniesRepositoryImpl::new(pool);
    let page = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &listed(),
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::ViewedAt,
            None,
            i64::from(LISTED / 2),
        )
        .await?;
    let page_ids = page.iter().map(|c| c.company.id).collect::<Vec<_>>();
    assert_eq!(page_ids, listed_by_view_time());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_list_reads_its_viewers_history_once_with_stale_statistics(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    sqlx::raw_sql(
        r#"ALTER TABLE "UserHistory" SET (autovacuum_enabled = false);
           ALTER TABLE crm_companies SET (autovacuum_enabled = false);"#,
    )
    .execute(&pool)
    .await?;
    // Statistics from before the team's companies and the viewer's views.
    seed_other_users(&pool).await?;
    insert_history(&pool, &other_users_views()).await?;
    sqlx::raw_sql(r#"VACUUM ANALYZE "UserHistory", crm_companies"#)
        .execute(&pool)
        .await?;
    seed_companies(&pool, team).await?;
    insert_history(&pool, &viewer_views()).await?;

    assert_history_read_once(&history_rows_read_per_plan(&pool, team, &listed()).await?);
    Ok(())
}
