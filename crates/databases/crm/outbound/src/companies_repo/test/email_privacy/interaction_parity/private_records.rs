//! Plans of the interaction scan for teams with private records. A private
//! target withholds every thread, so the scan reads no mail history. When every
//! candidate thread has a private co-participant, each one is checked against
//! the private addresses and domains resolved once, never by calling a privacy
//! function per thread: a nested SQL function is planned again on every call,
//! which took dense histories past the scan's 15 s limit.

use super::cap_fallbacks::seed_blocked_received_thread;
use super::witness_cases::{fixed_uuid, insert_contact_with_id, seed_bulk_blocked_sent_messages};
use super::*;

const SCAN_SQL: &str = include_str!("../../../email_privacy/interactions.sql");
const PRIVACY_FUNCTIONS: [&str; 2] = ["crm_email_thread_private(", "crm_email_address_private("];
const HISTORY_TABLES: [&str; 2] = [
    " on public.email_messages ",
    " on public.email_message_recipients ",
];

#[derive(Default)]
struct PlanNode {
    rows: f64,
    loops: f64,
    removed: f64,
    reads_history: bool,
    calls_privacy_function: bool,
}

impl PlanNode {
    /// Rows the node produced or filtered out, over all its loops.
    fn rows_seen(&self) -> f64 {
        (self.rows + self.removed) * self.loops
    }
}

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

fn plan_nodes(plan: &[String]) -> Vec<PlanNode> {
    let mut nodes: Vec<PlanNode> = Vec::new();
    for line in plan {
        if line.contains("(actual") || line.contains("(never executed)") {
            nodes.push(PlanNode {
                rows: number_after(line, "actual rows="),
                loops: number_after(line, "loops="),
                reads_history: HISTORY_TABLES.iter().any(|table| line.contains(table)),
                ..PlanNode::default()
            });
        } else if let Some(node) = nodes.last_mut() {
            node.removed += number_after(line, "Rows Removed by Filter: ")
                + number_after(line, "Rows Removed by Join Filter: ");
            node.calls_privacy_function |= PRIVACY_FUNCTIONS.iter().any(|f| line.contains(f));
        }
    }
    nodes
}

async fn explain_scan(
    pool: &PgPool,
    team: Uuid,
    link: Uuid,
    email: &str,
) -> anyhow::Result<Vec<PlanNode>> {
    let mut connection = pool.acquire().await?;
    // Production's planner settings.
    sqlx::raw_sql(&format!(
        "SET random_page_cost = 1.1;
         SET work_mem = '16MB';
         SET jit = off;
         PREPARE scan(uuid, uuid, text) AS {SCAN_SQL}"
    ))
    .execute(&mut *connection)
    .await?;
    let plan: Vec<(String,)> = sqlx::query_as(&format!(
        "EXPLAIN (ANALYZE, VERBOSE, TIMING OFF, FORMAT TEXT) EXECUTE scan('{team}', '{link}', '{email}')"
    ))
    .fetch_all(&mut *connection)
    .await?;
    sqlx::raw_sql("DEALLOCATE scan; RESET random_page_cost; RESET work_mem; RESET jit")
        .execute(&mut *connection)
        .await?;
    Ok(plan_nodes(
        &plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
    ))
}

fn history_rows_read(nodes: &[PlanNode]) -> f64 {
    nodes
        .iter()
        .filter(|node| node.reads_history)
        .map(PlanNode::rows_seen)
        .sum()
}

async fn make_contact_private(pool: &PgPool, contact: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        contact,
        OWNER,
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_private_target_reads_no_mail_history(pool: PgPool) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let company = insert_company(&pool, team, true, &["quiet.example"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        company,
        OWNER,
    )
    .execute(&pool)
    .await?;
    let person = repo
        .create_contact_for_team(
            &team,
            Some("person@open.example"),
            "[dev-verify] Private person",
            Utc::now(),
        )
        .await?;
    make_contact_private(&pool, person.id).await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'alias@other.example')",
        person.id,
    )
    .execute(&pool)
    .await?;

    for target in [
        "someone@quiet.example",
        "someone@sub.quiet.example",
        "person@open.example",
        "alias@other.example",
        "public@open.example",
    ] {
        for month in 1..=3 {
            insert_interaction(&pool, link, target, at(month), true).await?;
            insert_interaction(&pool, link, target, at(month + 3), false).await?;
        }
    }

    for target in [
        "someone@quiet.example",
        "someone@sub.quiet.example",
        "person@open.example",
        "alias@other.example",
    ] {
        assert_eq!(scan(&pool, team, link, target).await?, (None, None, None));
        let read = history_rows_read(&explain_scan(&pool, team, link, target).await?);
        assert_eq!(
            read, 0.0,
            "{target}: the scan read {read} mail history rows"
        );
    }
    assert!(
        scan(&pool, team, link, "public@open.example")
            .await?
            .0
            .is_some()
    );
    assert!(
        history_rows_read(&explain_scan(&pool, team, link, "public@open.example").await?) > 0.0,
        "a public target's history is read"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_co_participants_call_no_privacy_function_per_thread(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let person = repo
        .create_contact_for_team(
            &team,
            Some("secret@quiet.example"),
            "[dev-verify] Private person",
            Utc::now(),
        )
        .await?;
    make_contact_private(&pool, person.id).await?;
    let private =
        insert_contact_with_id(&pool, fixed_uuid(900), link, "secret@quiet.example").await?;
    let target = insert_contact_with_id(&pool, fixed_uuid(901), link, "busy@cap.example").await?;
    // Past every per-stage cap on both sides, so the sent (10, 11) and
    // received (12, 14) fallbacks check every thread.
    seed_bulk_blocked_sent_messages(&pool, link, target, private, 40, at(1)).await?;
    for month in 3..=12 {
        for _ in 0..4 {
            seed_blocked_received_thread(&pool, link, target, private, 1, at(month)).await?;
        }
    }

    // Once with the one private contact, then among 1000 more, with a later
    // thread one of them withholds and an open thread with public participants.
    for private_contacts in ["few", "many"] {
        let mut expected = (None, None);
        if private_contacts == "many" {
            sqlx::query!(
                r#"INSERT INTO crm_contacts
                       (id, email, team_id, first_interaction, last_interaction, visibility, user_id)
                   SELECT gen_random_uuid(), 'bulk-' || n || '@quiet.example', $1, now(), now(),
                          'private', $2
                   FROM generate_series(1, 1000) n"#,
                team,
                OWNER,
            )
            .execute(&pool)
            .await?;
            let withheld = insert_interaction(
                &pool,
                link,
                "busy@cap.example",
                at(2) + chrono::Duration::days(1),
                true,
            )
            .await?;
            add_participant(&pool, link, withheld, "bulk-7@quiet.example", "CC", false).await?;
            let open = insert_interaction(&pool, link, "busy@cap.example", at(2), true).await?;
            add_participant(&pool, link, open, "colleague@open.example", "CC", false).await?;
            expected = (Some(at(2)), Some(at(2)));
        }
        let (first_at, last_at, _) = scan(&pool, team, link, "busy@cap.example").await?;
        assert_eq!(
            (first_at, last_at),
            expected,
            "{private_contacts} private contacts"
        );
        let nodes = explain_scan(&pool, team, link, "busy@cap.example").await?;
        let calls = nodes
            .iter()
            .filter(|node| node.calls_privacy_function)
            .map(PlanNode::rows_seen)
            .collect::<Vec<_>>();
        assert!(
            !calls.is_empty(),
            "the target's own privacy is checked once"
        );
        assert!(
            calls.iter().all(|rows| *rows <= 1.0),
            "{private_contacts} private contacts: a privacy function ran per row: {calls:?}"
        );
    }
    Ok(())
}
