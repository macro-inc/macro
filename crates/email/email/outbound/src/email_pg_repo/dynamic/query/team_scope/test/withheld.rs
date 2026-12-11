//! A Team read skips a thread `email_threads.hidden_reason` withholds in its
//! stream, before the message match reads the thread's messages.
use super::*;

const TEAM_KAPPA: &str = "00000000-0000-4000-8000-000000000200";
const OLGA_LINK: &str = "00000000-0000-4000-8000-000000000211";

/// The actual loops of every plan node that reads `email_messages`.
fn message_reads(plan: &serde_json::Value) -> u64 {
    let own = if plan["Relation Name"] == "email_messages" {
        plan["Actual Loops"].as_u64().unwrap_or_default()
    } else {
        0
    };
    own + plan["Plans"]
        .as_array()
        .map(|plans| plans.iter().map(message_reads).sum::<u64>())
        .unwrap_or_default()
}

/// The `email_messages` reads of Olga's first Me page on Macro's domain,
/// read from her inbox's newest threads.
async fn page_message_reads(pool: &PgPool) -> anyhow::Result<u64> {
    let olga = Uuid::parse_str(OLGA_LINK)?;
    let filter = Expr::and(
        Expr::Literal(EmailLiteral::Owner(olga)),
        any_direction("macro.com"),
    );
    let mut params = params(SimpleSortMethod::UpdatedAt);
    params.link_ids = vec![olga];
    params.user_id = "macro|olga@kappa.example.com".to_owned();
    params.team_id = Some(Uuid::parse_str(TEAM_KAPPA)?);
    let mut connection = pool.acquire().await?;
    params.resolved = resolve_filters_on(
        &mut connection,
        &params.link_ids,
        params.team_id,
        &filter,
        None,
    )
    .await?;
    let view = all_mail();
    let read = team_read(&view, &filter, params).expect("a Team read");
    let mut builder = read.build_page_with_limit(Stream::Inboxes, 100)?;
    let mut query = builder.build();
    let explain = format!("EXPLAIN (ANALYZE, FORMAT JSON) {}", query.sql());
    let arguments = query
        .take_arguments()
        .map_err(|error| anyhow::anyhow!(error))?
        .expect("the page binds its inputs");
    let plan: serde_json::Value =
        sqlx::query_scalar_with::<Postgres, serde_json::Value, _>(&explain, arguments)
            .fetch_one(&mut *connection)
            .await?;
    Ok(message_reads(&plan[0]["Plan"]))
}

/// Flagging the fixture's sign-in threads takes their message reads out of
/// the owner's page: the stream drops them before the match, where #798's
/// check walked every message of each. When this fails the sign-in
/// exclusion costs a message walk per thread again.
#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn a_withheld_thread_is_skipped_before_its_messages_are_read(
    pool: PgPool,
) -> anyhow::Result<()> {
    let flagged = page_message_reads(&pool).await?;
    sqlx::query("UPDATE email_threads SET hidden_reason = NULL")
        .execute(&pool)
        .await?;
    let unflagged = page_message_reads(&pool).await?;
    assert!(
        flagged < unflagged,
        "{flagged} message reads with the flag, {unflagged} without"
    );
    Ok(())
}
