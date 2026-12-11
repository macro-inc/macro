use super::*;
use crate::email_pg_repo::dynamic::resolve::{ResolvedFilters, resolve_filters};
use chrono::{TimeZone, Utc};
use item_filters::NotificationState;
use item_filters::ast::date::DateLiteral;
use item_filters::ast::email::{AttachmentKind, Email, SubjectQuery};
use item_filters::ast::properties::{PropertiesLiteral, PropertyMatchValue};
use macro_user_id::cowlike::CowLike;
use macro_user_id::email::EmailStr;
use pagination_types::{Query, SimpleSortMethod};
use sqlx::Execute;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use tokio::sync::oneshot;

pub(super) mod selected;
mod stream_plan;
mod viewed;
mod withheld;

const TEAM: Uuid = Uuid::from_u128(0xf1);
const OWN: Uuid = Uuid::from_u128(1);
const TEAMMATE: Uuid = Uuid::from_u128(2);
const NOT_CONTRIBUTING: Uuid = Uuid::from_u128(3);
/// The team of the `email_crm_team_read` fixture.
const GAMMA: &str = "e0000003-0000-0000-0000-000000000003";
const GAMMA_CALLER: &str = "macro|u0@gamma.test";
/// The fixture's other team, whose member u9 consents.
const DELTA: &str = "e0000004-0000-0000-0000-000000000004";

fn all_mail() -> PreviewView {
    PreviewView::StandardLabel(PreviewViewStandardLabel::All)
}

fn any_direction(domain: &str) -> Expr<EmailLiteral> {
    let literal =
        |make: fn(Email) -> EmailLiteral| Expr::Literal(make(Email::Domain(domain.to_string())));
    Expr::Or(
        Box::new(Expr::Or(
            Box::new(literal(EmailLiteral::Sender)),
            Box::new(literal(EmailLiteral::Cc)),
        )),
        Box::new(Expr::Or(
            Box::new(literal(EmailLiteral::Bcc)),
            Box::new(literal(EmailLiteral::Recipient)),
        )),
    )
}

/// The CRM page's filter: the record's addresses AND Signal AND Me.
fn signal_and_me(owner: Uuid) -> Expr<EmailLiteral> {
    Expr::And(
        Box::new(any_direction("example.test")),
        Box::new(Expr::And(
            Box::new(Expr::Literal(EmailLiteral::Importance(true))),
            Box::new(Expr::Literal(EmailLiteral::Owner(owner))),
        )),
    )
}

fn params(sort: SimpleSortMethod) -> QueryParams {
    QueryParams {
        link_ids: vec![OWN],
        sort_method_str: sort.to_string(),
        query_limit: 100,
        cursor_timestamp: None,
        cursor_id_str: None,
        is_important: false,
        shared: SharedEmailFilter::Exclude,
        user_id: "test-user".to_string(),
        resolved: ResolvedFilters::empty()
            .with_team_links(vec![OWN, TEAMMATE, NOT_CONTRIBUTING])
            .with_contributing_links(vec![OWN, TEAMMATE]),
        team_id: Some(TEAM),
        project_scope: None,
    }
}

fn team_read<'a>(
    view: &'a PreviewView,
    filter: &'a Expr<EmailLiteral>,
    params: QueryParams,
) -> Option<TeamRead<'a>> {
    TeamRead::new(view, filter, params, TeamReadTuning::DEFAULT).ok()
}

fn sql(mut builder: QueryBuilder<'static, Postgres>) -> String {
    builder.build().sql().to_string()
}

#[test]
fn reads_a_crm_record_across_contributing_inboxes() {
    let view = all_mail();
    let filter = any_direction("example.test");
    let read = team_read(&view, &filter, params(SimpleSortMethod::UpdatedAt)).unwrap();
    assert_eq!(read.inboxes, vec![OWN, TEAMMATE]);
}

#[test]
fn top_level_owner_narrows_the_inboxes() {
    let view = all_mail();
    let filter = signal_and_me(TEAMMATE);
    let read = team_read(&view, &filter, params(SimpleSortMethod::UpdatedAt)).unwrap();
    assert_eq!(read.inboxes, vec![TEAMMATE]);

    let filter = signal_and_me(NOT_CONTRIBUTING);
    let read = team_read(&view, &filter, params(SimpleSortMethod::UpdatedAt)).unwrap();
    assert!(read.inboxes.is_empty());
}

#[test]
fn leaves_other_requests_to_the_general_builder() {
    let filter = any_direction("example.test");
    let inbox = PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox);
    assert!(team_read(&inbox, &filter, params(SimpleSortMethod::UpdatedAt)).is_none());

    let view = all_mail();
    assert!(team_read(&view, &filter, params(SimpleSortMethod::ViewedAt)).is_none());
    assert!(team_read(&view, &filter, params(SimpleSortMethod::ViewedUpdated)).is_some());
    let viewed_filter = record_and(Expr::Literal(EmailLiteral::ViewedAt(
        DateLiteral::GreaterThan(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()),
    )));
    assert!(
        team_read(
            &view,
            &viewed_filter,
            params(SimpleSortMethod::ViewedUpdated)
        )
        .is_none()
    );

    let mut shared = params(SimpleSortMethod::UpdatedAt);
    shared.shared = SharedEmailFilter::Include;
    assert!(team_read(&view, &filter, shared).is_none());

    let mut personal = params(SimpleSortMethod::UpdatedAt);
    personal.team_id = None;
    assert!(team_read(&view, &filter, personal).is_none());

    let two_records = Expr::And(
        Box::new(any_direction("example.test")),
        Box::new(any_direction("other.test")),
    );
    assert!(team_read(&view, &two_records, params(SimpleSortMethod::UpdatedAt)).is_none());

    let no_addresses = Expr::Literal(EmailLiteral::Importance(true));
    assert!(team_read(&view, &no_addresses, params(SimpleSortMethod::UpdatedAt)).is_none());
}

#[test]
fn inbox_stream_walks_each_inbox_in_order() {
    let view = all_mail();
    let filter = any_direction("example.test");
    let read = team_read(&view, &filter, params(SimpleSortMethod::UpdatedAt)).unwrap();
    let page = sql(read.build_page(Stream::Inboxes).unwrap());

    // One limited walk per inbox, merged, then the window.
    assert_eq!(
        page.matches("ORDER BY effective_ts DESC, id DESC LIMIT")
            .count(),
        2
    );
    assert!(page.contains(") AS inbox_threads"));
    assert!(!page.contains("matching_threads"));
    // The privacy rule is set-based, not a per-thread function call.
    assert!(!page.contains("crm_email_thread_allowed"));
    assert!(page.contains("contributing AS MATERIALIZED"));
    assert!(page.contains("team_blocked AS MATERIALIZED"));
    assert!(page.contains("personal_blocked AS MATERIALIZED"));
    // No cursor on the first page.
    assert!(!page.contains("::timestamptz, "));
}

#[test]
fn thread_terms_and_cursor_are_stream_conditions() {
    let view = all_mail();
    let filter = signal_and_me(OWN);
    let mut params = params(SimpleSortMethod::UpdatedAt);
    params.cursor_timestamp = Some(Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap());
    params.cursor_id_str = Some(Uuid::from_u128(9).to_string());
    let read = team_read(&view, &filter, params).unwrap();
    let page = sql(read.build_page(Stream::Superset).unwrap());

    let stream = page
        .split(") AS stream")
        .next()
        .and_then(|head| {
            head.rsplit("FROM (SELECT DISTINCT thread_id FROM matching_threads) matched")
                .next()
        })
        .unwrap();
    assert!(stream.contains("WHERE id = matched.thread_id OFFSET 0"));
    assert!(stream.contains("t.is_signal"));
    assert!(stream.contains("t.link_id = $"));
    assert!(stream.contains("(COALESCE(t.latest_non_spam_message_ts, t.updated_at), t.id) < ($"));
    assert!(page.contains("matching_threads AS MATERIALIZED"));
}

#[test]
fn probe_counts_the_superset_up_to_its_limit() {
    let view = all_mail();
    let filter = any_direction("example.test");
    let read = team_read(&view, &filter, params(SimpleSortMethod::UpdatedAt)).unwrap();
    let probe = sql(read.probe());
    assert!(probe.starts_with("WITH matching_contacts_0 AS MATERIALIZED"));
    assert!(probe.contains("UNION ALL"));
    assert!(probe.contains("SELECT count(*) FROM (SELECT 1 FROM ("));
    assert!(probe.ends_with(") AS capped"));
    // The superset skips the mailbox facts the page's checks apply.
    assert!(!probe.contains("email_message_mailbox_facts"));
}

/// A contact page's filter: its address in any direction.
fn contact(address: &str) -> Expr<EmailLiteral> {
    let email = || Email::Complete(EmailStr::parse_from_str(address).unwrap().into_owned());
    let literal = |make: fn(Email) -> EmailLiteral| Expr::Literal(make(email()));
    Expr::Or(
        Box::new(Expr::Or(
            Box::new(literal(EmailLiteral::Sender)),
            Box::new(literal(EmailLiteral::Cc)),
        )),
        Box::new(Expr::Or(
            Box::new(literal(EmailLiteral::Bcc)),
            Box::new(literal(EmailLiteral::Recipient)),
        )),
    )
}

fn superset_binds(read: &TeamRead<'_>, id: &Uuid) -> bool {
    read.superset
        .branches
        .iter()
        .any(|branch| branch.has_bind_uuid(id))
}

#[test]
fn superset_lists_only_the_inboxes_contacts() {
    let view = all_mail();
    let address = "p@example.test";
    let own = Uuid::from_u128(0xc1);
    let teammate = Uuid::from_u128(0xc2);
    let not_contributing = Uuid::from_u128(0xc3);
    let mut every = params(SimpleSortMethod::UpdatedAt);
    every.resolved = every
        .resolved
        .with_contact(address, own, OWN)
        .with_contact(address, teammate, TEAMMATE)
        .with_contact(address, not_contributing, NOT_CONTRIBUTING);
    let filter = contact(address);
    let read = team_read(&view, &filter, every).unwrap();
    assert!(superset_binds(&read, &own));
    assert!(superset_binds(&read, &teammate));
    assert!(!superset_binds(&read, &not_contributing));

    let mut two = params(SimpleSortMethod::UpdatedAt);
    two.resolved = two
        .resolved
        .with_contact(address, own, OWN)
        .with_contact(address, teammate, TEAMMATE);
    let me = Expr::And(
        Box::new(contact(address)),
        Box::new(Expr::Literal(EmailLiteral::Owner(OWN))),
    );
    let read = team_read(&view, &me, two).unwrap();
    assert!(superset_binds(&read, &own));
    assert!(!superset_binds(&read, &teammate));
}

#[test]
fn record_without_contacts_in_the_inboxes_has_no_superset() {
    let view = all_mail();
    let address = "p@example.test";
    let mut params = params(SimpleSortMethod::UpdatedAt);
    params.resolved =
        params
            .resolved
            .with_contact(address, Uuid::from_u128(0xc3), NOT_CONTRIBUTING);
    let filter = contact(address);
    let read = team_read(&view, &filter, params).unwrap();
    assert!(read.superset.branches.is_empty());
}

/// The record's addresses AND `term`.
fn record_and(term: Expr<EmailLiteral>) -> Expr<EmailLiteral> {
    Expr::And(Box::new(any_direction("example.test")), Box::new(term))
}

/// The page's checks (`push_checks`) see a streamed thread as its id and
/// inbox alone, so they may read no other column of `t`. The pages of both
/// streams, for each kind of thread and message term a team read takes
/// beside the record, plain, negated and in a mixed OR, must plan.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn checks_read_only_the_threads_id_and_inbox(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let date = Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
    let subject = || SubjectQuery::try_from("quarterly".to_owned());
    let terms = [
        EmailLiteral::Importance(true),
        EmailLiteral::Read(false),
        EmailLiteral::InboxVisible(true),
        EmailLiteral::CalendarOnly(true),
        EmailLiteral::Attachment(AttachmentKind::Pdf),
        EmailLiteral::Subject(subject()?),
        EmailLiteral::ThreadId(Uuid::from_u128(0xa1)),
        EmailLiteral::ProjectId("project".to_owned()),
        EmailLiteral::NotificationState(NotificationState::Unseen),
        EmailLiteral::CreatedAt(DateLiteral::GreaterThan(date)),
        EmailLiteral::UpdatedAt(DateLiteral::LessThanOrEqual(date)),
        EmailLiteral::Property(PropertiesLiteral {
            property_definition_id: Uuid::from_u128(0xa2),
            entity_type: None,
            value: PropertyMatchValue::SelectOption(Uuid::from_u128(0xa3)),
        }),
        EmailLiteral::Owner(OWN),
    ];
    let mut filters = vec![
        any_direction("example.test"),
        signal_and_me(OWN),
        record_and(Expr::Or(
            Box::new(Expr::Literal(EmailLiteral::Subject(subject()?))),
            Box::new(Expr::Literal(EmailLiteral::Read(true))),
        )),
    ];
    for term in terms {
        filters.push(record_and(Expr::Literal(term.clone())));
        filters.push(record_and(Expr::Not(Box::new(Expr::Literal(term)))));
    }

    let view = all_mail();
    for sort in [
        SimpleSortMethod::UpdatedAt,
        SimpleSortMethod::CreatedAt,
        SimpleSortMethod::ViewedUpdated,
    ] {
        for filter in &filters {
            let read = team_read(&view, filter, params(sort))
                .ok_or_else(|| anyhow::anyhow!("no team read for {sort:?} {filter:?}"))?;
            for stream in [Stream::Superset, Stream::Inboxes] {
                read.build_page(stream)?
                    .build()
                    .fetch_all(&pool)
                    .await
                    .map_err(|e| anyhow::anyhow!("{sort:?} {filter:?}: {e}"))?;
            }
        }
    }
    Ok(())
}

/// Link `i` of the `email_crm_team_read` fixture.
fn gamma_link(i: u128) -> Uuid {
    Uuid::from_u128(0xf000_0000_0000_0000_0000_0000_0000_0000 | i)
}

/// For every thread of the fixture: how many `crm_email_thread_allowed`
/// allows for `team`, how many get another verdict from the inline rule,
/// and how many there are. Every inbox of the fixture is offered, so the
/// `contributing` CTE's own mailbox conditions decide.
async fn verdicts(pool: &sqlx::PgPool, team: Uuid) -> anyhow::Result<(i64, i64, i64)> {
    verdicts_with_extra_links(pool, team, &[]).await
}

async fn verdicts_with_extra_links(
    pool: &sqlx::PgPool,
    team: Uuid,
    extra: &[Uuid],
) -> anyhow::Result<(i64, i64, i64)> {
    let mut links: Vec<Uuid> = (0..=10).map(gamma_link).collect();
    links.extend_from_slice(extra);
    let view = all_mail();
    let filter = any_direction("dense.test");
    let mut params = params(SimpleSortMethod::UpdatedAt);
    params.team_id = Some(team);
    params.resolved = ResolvedFilters::empty()
        .with_team_links(links.clone())
        .with_contributing_links(links);
    let read = team_read(&view, &filter, params).unwrap();

    let mut builder = QueryBuilder::new("");
    read.push_ctes(&mut builder, Stream::Inboxes)?;
    builder.push(
        r#"
        SELECT count(*) FILTER (WHERE allowed),
               count(*) FILTER (WHERE allowed IS DISTINCT FROM inline),
               count(*)
        FROM (
            SELECT crm_email_thread_allowed("#,
    );
    builder.push_bind(team);
    builder.push(", t.id) AS allowed, (TRUE");
    read.push_allowed(&mut builder);
    // The page runs the rule over a thread's id and inbox alone.
    builder.push(") AS inline FROM (SELECT id, link_id FROM email_threads) AS t) AS verdict");
    Ok(builder.build_query_as().fetch_one(pool).await?)
}

/// Sorted contributing inboxes and member inboxes `resolve_filters` finds
/// for `caller`'s read in `team`.
async fn resolved_inboxes(
    pool: &sqlx::PgPool,
    team: Uuid,
    caller: Uuid,
) -> anyhow::Result<(Vec<Uuid>, Vec<Uuid>)> {
    let resolved =
        resolve_filters(pool, &[caller], Some(team), &any_direction("dense.test")).await?;
    let mut contributing = resolved.contributing_link_ids().unwrap().to_vec();
    contributing.sort();
    let mut members = resolved.team_link_ids().unwrap().to_vec();
    members.sort();
    Ok((contributing, members))
}

/// The inboxes a team read takes are the ones `crm_email_thread_allowed`
/// lets contribute. In Gamma u5's primary inbox (link 6) has no consent of its
/// own while u5's opted-in secondary inbox (link 7) does contribute; u6's
/// inbox (link 8) is being deleted; u7's (link 9) has consent off; and u3's
/// (link 3) is named only by u8's consent. Delta's u9 consents on link 10,
/// which only Delta reads.
#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn contributing_inboxes_restate_the_privacy_function(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let cases: [(&str, u128, Vec<u128>, Vec<u128>); 2] = [
        (GAMMA, 0, vec![0, 1, 2, 7], vec![0, 1, 2, 3, 6, 7, 8, 9]),
        (DELTA, 10, vec![10], vec![10]),
    ];
    for (team, caller, contributing_links, member_links) in cases {
        let team = Uuid::parse_str(team)?;
        let (contributing, members) = resolved_inboxes(&pool, team, gamma_link(caller)).await?;
        let allowed = sqlx::query_scalar!(
            r#"
            SELECT DISTINCT t.link_id AS "link_id!" FROM email_threads t
            WHERE crm_email_thread_allowed($1, t.id)
            ORDER BY 1
            "#,
            team,
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(contributing, allowed, "{team}");
        let expected: Vec<Uuid> = contributing_links.into_iter().map(gamma_link).collect();
        assert_eq!(allowed, expected, "{team}");
        // Every member's primary inbox, contributing or not.
        let expected: Vec<Uuid> = member_links.into_iter().map(gamma_link).collect();
        assert_eq!(members, expected, "{team}");
    }
    Ok(())
}

/// With one team per user (`team_user_user_id_unique`), another team's
/// consent and personal lists can't reach a team's read through its members,
/// so no valid data tests the read's own team conditions on them. This test
/// drops the constraint: u3, a Gamma member without Gamma consent, joins
/// Delta and consents there, and u1, who contributes to Gamma, joins Delta
/// and blocks dense.test there.
#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn another_teams_consent_and_lists_never_apply(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let gamma = Uuid::parse_str(GAMMA)?;
    let delta = Uuid::parse_str(DELTA)?;
    sqlx::query!("ALTER TABLE team_user DROP CONSTRAINT team_user_user_id_unique")
        .execute(&pool)
        .await?;
    sqlx::query!(
        r#"
        INSERT INTO team_user (team_id, user_id, team_role)
        VALUES ($1, 'macro|u1@gamma.test', 'member'), ($1, 'macro|u3@gamma.test', 'member')
        "#,
        delta,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
        VALUES ($1, 'macro|u3@gamma.test', $2, TRUE)
        "#,
        delta,
        gamma_link(3),
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain)
        VALUES ($1, 'macro|u1@gamma.test', 'dense.test')
        "#,
        delta,
    )
    .execute(&pool)
    .await?;

    // u3's Delta consent is live: Delta now reads u3's inbox.
    let (contributing, _) = resolved_inboxes(&pool, delta, gamma_link(10)).await?;
    assert_eq!(contributing, [3, 10].map(gamma_link));

    let (contributing, _) = resolved_inboxes(&pool, gamma, gamma_link(0)).await?;
    assert_eq!(contributing, [0, 1, 2, 7].map(gamma_link));
    for team in [gamma, delta] {
        let (_, differ, total) = verdicts(&pool, team).await?;
        assert_eq!(
            differ, 0,
            "{team}: {differ} of {total} threads get another verdict"
        );
    }
    Ok(())
}

/// The inline privacy rule agrees with `crm_email_thread_allowed` on every
/// thread, for both teams. Some addresses sit at the edges of the suffix
/// test. The fixture's hand-made threads are where only a draft or a spam
/// message carries a participant.
#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn allowed_restates_the_privacy_function(pool: sqlx::PgPool) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE email_contacts SET email_address = CASE email_address
            WHEN 'p0@other1.test' THEN 'p0@notblocked.test'
            WHEN 'p1@other1.test' THEN 'p1@Sub.BLOCKED.test'
            WHEN 'p2@other1.test' THEN 'p2@blocked.test.example'
            WHEN 'p0@other2.test' THEN 'no-at-sign'
            WHEN 'p1@other2.test' THEN 'p1@x..hidden.test'
            WHEN 'p2@other2.test' THEN 'p2@personal.test.'
        END
        WHERE email_address IN ('p0@other1.test', 'p1@other1.test', 'p2@other1.test',
                                'p0@other2.test', 'p1@other2.test', 'p2@other2.test')
        "#
    )
    .execute(&pool)
    .await?;

    let team = Uuid::parse_str(GAMMA)?;
    let hand_made = sqlx::query!(
        r#"
        SELECT t.provider_id AS "provider_id!", crm_email_thread_allowed($1, t.id) AS "allowed!"
        FROM email_threads t WHERE t.provider_id LIKE 'ph:%'
        ORDER BY 1
        "#,
        team,
    )
    .fetch_all(&pool)
    .await?;
    let hand_made: Vec<(&str, bool)> = hand_made
        .iter()
        .map(|thread| (thread.provider_id.as_str(), thread.allowed))
        .collect();
    assert_eq!(
        hand_made,
        [
            ("ph:blocked-draft", true),
            ("ph:blocked-spam", false),
            ("ph:blocked-spam-to", false),
            ("ph:dense-spam", true),
            ("ph:draft-only", false),
            ("ph:spam-and-draft", true),
        ]
    );

    let (allowed, differ, total) = verdicts(&pool, team).await?;
    assert_eq!(differ, 0, "{differ} of {total} threads get another verdict");
    assert!(
        allowed > 500 && allowed < total,
        "both verdicts occur: {allowed} of {total}"
    );

    let excluded = sqlx::query_scalar!(
        r#"
        INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id)
        SELECT $1, l.macro_id, l.id, t.id
        FROM email_threads t JOIN email_links l ON l.id = t.link_id
        WHERE t.provider_id = 'ph:blocked-draft'
        RETURNING thread_id
        "#,
        team,
    )
    .fetch_one(&pool)
    .await?;
    let (after_exclusion, differ, total) = verdicts(&pool, team).await?;
    assert_eq!(after_exclusion, allowed - 1);
    assert_eq!(differ, 0, "{differ} of {total} threads get another verdict");

    sqlx::query!(
        "DELETE FROM crm_email_thread_exclusions WHERE team_id = $1 AND thread_id = $2",
        team,
        excluded,
    )
    .execute(&pool)
    .await?;
    assert_eq!(verdicts(&pool, team).await?, (allowed, 0, total));

    // Delta reads only its own inbox, less what its blocklist and hidden
    // company cut.
    let (allowed, differ, total) = verdicts(&pool, Uuid::parse_str(DELTA)?).await?;
    assert_eq!(
        differ, 0,
        "Delta: {differ} of {total} threads get another verdict"
    );
    let delta_threads = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_threads WHERE link_id = $1"#,
        gamma_link(10),
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        allowed > 100 && allowed < delta_threads,
        "Delta allows most of its inbox's threads: {allowed} of {delta_threads}"
    );
    Ok(())
}

struct ProbePause {
    reached: oneshot::Sender<i64>,
    resume: oneshot::Receiver<()>,
}

tokio::task_local! {
    static PROBE_PAUSE: RefCell<Option<ProbePause>>;
    static EXPIRE_VIEWED_AFTER_WINDOW: Cell<Option<usize>>;
}

/// Expire only the scoped request, after a real underfilled page query.
pub(super) fn expire_viewed_after_window(rows: usize) -> bool {
    EXPIRE_VIEWED_AFTER_WINDOW
        .try_with(|slot| slot.set(Some(rows)))
        .is_ok()
}

/// Pause only the request scoped by a concurrency test, after its real probe.
pub(super) async fn pause_after_probe(rows: i64) {
    let Ok(Some(pause)) = PROBE_PAUSE.try_with(|slot| slot.borrow_mut().take()) else {
        return;
    };
    let _ = pause.reached.send(rows);
    let _ = pause.resume.await;
}

async fn sparse_page(pool: &sqlx::PgPool) -> anyhow::Result<Vec<ThreadPreviewCursorDbRow>> {
    let query = Query::new(
        None,
        SimpleSortMethod::UpdatedAt,
        Arc::new(any_direction("sparse.test")),
    );
    Ok(super::super::dynamic_email_thread_cursor_with(
        pool,
        &[gamma_link(0)],
        100,
        &all_mail(),
        query,
        GAMMA_CALLER,
        Some(Uuid::parse_str(GAMMA)?),
        Some(TeamReadTuning::DEFAULT),
    )
    .await?)
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn a_mid_request_import_cannot_outgrow_the_sparse_probe(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let expected = sparse_page(&pool).await?;
    assert!(!expected.is_empty() && expected.len() < 100);
    let (reached, counted) = oneshot::channel();
    let (resume, resumed) = oneshot::channel();
    let request = PROBE_PAUSE.scope(
        RefCell::new(Some(ProbePause {
            reached,
            resume: resumed,
        })),
        sparse_page(&pool),
    );
    let import = async {
        let count = counted.await?;
        assert!(count > 0 && count <= TeamReadTuning::DEFAULT.superset_limit);
        // A second connection commits more recipient hits than the sparse cap.
        let written = sqlx::query_file!(
            "src/email_pg_repo/dynamic/query/team_scope/test/import_after_probe.sql",
            gamma_link(0),
        )
        .execute(&pool)
        .await?;
        assert_eq!(written.rows_affected(), 5001);
        let _ = resume.send(());
        anyhow::Ok(())
    };
    let (actual, imported) = tokio::join!(request, import);
    imported?;
    assert_eq!(
        actual?.iter().map(|row| row.id).collect::<Vec<_>>(),
        expected.iter().map(|row| row.id).collect::<Vec<_>>()
    );

    let next = sparse_page(&pool).await?;
    assert_eq!(next.len(), 100);
    assert!(next.iter().all(|row| {
        row.provider_id
            .as_deref()
            .is_some_and(|id| id.starts_with("snapshot-import-"))
    }));
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn a_mid_request_withdrawal_applies_to_the_next_request(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let expected = sparse_page(&pool).await?;
    assert!(expected.iter().any(|row| row.link_id == gamma_link(0)));
    let (reached, counted) = oneshot::channel();
    let (resume, resumed) = oneshot::channel();
    let request = PROBE_PAUSE.scope(
        RefCell::new(Some(ProbePause {
            reached,
            resume: resumed,
        })),
        sparse_page(&pool),
    );
    let withdraw = async {
        assert!(counted.await? > 0);
        sqlx::query!(
            "UPDATE crm_email_consent SET enabled = false WHERE team_id = $1 AND user_id = $2",
            Uuid::parse_str(GAMMA)?,
            GAMMA_CALLER,
        )
        .execute(&pool)
        .await?;
        let _ = resume.send(());
        anyhow::Ok(())
    };
    let (actual, withdrawn) = tokio::join!(request, withdraw);
    withdrawn?;
    assert_eq!(
        actual?.iter().map(|row| row.id).collect::<Vec<_>>(),
        expected.iter().map(|row| row.id).collect::<Vec<_>>()
    );
    let next = sparse_page(&pool).await?;
    assert!(next.iter().all(|row| row.link_id != gamma_link(0)));
    assert!(!next.is_empty(), "other contributors stay visible");
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn a_mid_request_exclusion_applies_to_the_next_request(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let expected = sparse_page(&pool).await?;
    let thread = expected
        .iter()
        .find(|row| row.link_id == gamma_link(0))
        .expect("fixture has a matching thread in the caller's inbox")
        .id;
    let (reached, counted) = oneshot::channel();
    let (resume, resumed) = oneshot::channel();
    let request = PROBE_PAUSE.scope(
        RefCell::new(Some(ProbePause {
            reached,
            resume: resumed,
        })),
        sparse_page(&pool),
    );
    let exclude = async {
        assert!(counted.await? > 0);
        sqlx::query!(
            r#"
            INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id)
            VALUES ($1, $2, $3, $4)
            "#,
            Uuid::parse_str(GAMMA)?,
            GAMMA_CALLER,
            gamma_link(0),
            thread,
        )
        .execute(&pool)
        .await?;
        let _ = resume.send(());
        anyhow::Ok(())
    };
    let (actual, excluded) = tokio::join!(request, exclude);
    excluded?;
    assert_eq!(
        actual?.iter().map(|row| row.id).collect::<Vec<_>>(),
        expected.iter().map(|row| row.id).collect::<Vec<_>>()
    );
    let next = sparse_page(&pool).await?;
    assert!(next.iter().all(|row| row.id != thread));
    assert!(!next.is_empty(), "other threads stay visible");
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../fixtures",
        scripts("email_crm_team_read", "email_sender_probe_cap")
    )
)]
async fn sender_probe_caps_message_rows(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let team = Uuid::parse_str(GAMMA)?;
    let own = Uuid::from_u128(0xf000_0000_0000_0000_0000_0000_0000_0000);
    let view = all_mail();
    let filter = Expr::Literal(EmailLiteral::Sender(Email::Partial("@probe.test".into())));
    let resolved = resolve_filters(&pool, &[own], Some(team), &filter).await?;
    let make_params = || QueryParams {
        link_ids: vec![own],
        query_limit: 3,
        user_id: GAMMA_CALLER.to_owned(),
        team_id: Some(team),
        resolved: resolved.clone(),
        ..params(SimpleSortMethod::UpdatedAt)
    };
    let expected = super::super::read_team_page(
        &pool,
        &view,
        &filter,
        make_params(),
        None,
        Some(&crm_outbound::email_rule_discovery::PgEmailRuleDiscovery),
    )
    .await?;
    assert_eq!(expected.len(), 3);

    // Thirteen message rows fit at cap 13, exceed cap 12 by one, and exceed
    // cap 6 while still belonging to only three distinct threads.
    for cap in [13, 12, 6] {
        let tuning = TeamReadTuning {
            superset_limit: cap,
            window_per_row: 1,
        };
        let read = TeamRead::new(&view, &filter, make_params(), tuning)
            .ok()
            .unwrap();
        let branch_rows: i64 = read.probe().build_query_scalar().fetch_one(&pool).await?;
        assert_eq!(branch_rows, 13.min(cap + 1), "probe at cap {cap}");
        let actual = super::super::read_team_page(
            &pool,
            &view,
            &filter,
            make_params(),
            Some(tuning),
            Some(&crm_outbound::email_rule_discovery::PgEmailRuleDiscovery),
        )
        .await?;
        assert_eq!(
            format!("{actual:?}"),
            format!("{expected:?}"),
            "page at cap {cap}"
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("email_crm_team_read"))
)]
async fn promoted_shared_inbox_appears_dedupes_preferring_own_copy_and_stops_when_orphaned(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let gamma = Uuid::parse_str(GAMMA)?;
    let caller_own = gamma_link(0);
    let shared_macro = "macro|sales@gamma-shared.test";
    let shared_link = Uuid::from_u128(0xf000_0000_0000_0000_0000_0000_0000_00aa);

    let shared_uid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        shared_uid,
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        shared_macro,
        shared_uid
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'sales@gamma-shared.test', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    // Connect u1 (NOT caller u0) as the team delegate for the shared inbox.
    sqlx::query!(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ('macro|u1@gamma.test', $1, $2)"#,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled)
           VALUES ($1, $2, 'shared', $3, TRUE)"#,
        gamma,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;

    // Seed two threads in the shared inbox touching a dedicated partner domain:
    //  - shared_only: exists ONLY in the shared inbox
    //  - dup_shared + dup_own: share global_id; caller's own copy must win dedupe even when slightly older.
    let shared_contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, 'buyer@sharedonly.test')",
        shared_contact,
        shared_link
    )
    .execute(&pool)
    .await?;
    let own_contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, 'buyer@sharedonly.test')",
        own_contact,
        caller_own
    )
    .execute(&pool)
    .await?;

    let shared_only_thread = Uuid::now_v7();
    let dup_shared_thread = Uuid::now_v7();
    let dup_own_thread = Uuid::now_v7();
    let shared_global_id = "<shared-dedupe-conversation@sharedonly.test>";
    for (tid, link, contact, gid, ts_offset) in [
        (
            shared_only_thread,
            shared_link,
            shared_contact,
            "<shared-unique@sharedonly.test>",
            30i64,
        ),
        (
            dup_shared_thread,
            shared_link,
            shared_contact,
            shared_global_id,
            20i64,
        ),
        (
            dup_own_thread,
            caller_own,
            own_contact,
            shared_global_id,
            10i64,
        ),
    ] {
        let ts = chrono::DateTime::from_timestamp(1_700_100_000 + ts_offset, 0).unwrap();
        sqlx::query!(
            r#"INSERT INTO email_threads
               (id, link_id, provider_id, inbox_visible, is_read,
                latest_inbound_message_ts, latest_non_spam_message_ts, created_at, updated_at)
               VALUES ($1, $2, $3, TRUE, FALSE, $4, $4, $4, $4)"#,
            tid,
            link,
            tid.to_string(),
            ts
        )
        .execute(&pool)
        .await?;
        let msg_id = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO email_messages
               (id, thread_id, link_id, provider_id, from_contact_id,
                subject, snippet, internal_date_ts, global_id,
                is_draft, is_sent, is_starred, is_read, mailbox_state, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, 'Subj', 'Snippet', $6, $7,
                       FALSE, FALSE, FALSE, FALSE, '{}'::jsonb, $6, $6)"#,
            msg_id,
            tid,
            link,
            msg_id.to_string(),
            contact,
            ts,
            gid
        )
        .execute(&pool)
        .await?;
    }

    // Inline privacy rule still agrees with crm_email_thread_allowed on every thread in Gamma.
    let (_, differ, total) = verdicts_with_extra_links(&pool, gamma, &[shared_link]).await?;
    assert_eq!(differ, 0, "{differ} of {total} threads differed");

    // Macro's sign-in mail in the shared inbox, the newest thread naming the
    // record, is flagged as it lands and never joins a page.
    let sign_in_thread = Uuid::now_v7();
    let sign_in_ts = chrono::DateTime::from_timestamp(1_700_100_040, 0).unwrap();
    sqlx::query!(
        r#"INSERT INTO email_threads
           (id, link_id, provider_id, inbox_visible, is_read,
            latest_inbound_message_ts, latest_non_spam_message_ts, created_at, updated_at)
           VALUES ($1, $2, $3, TRUE, FALSE, $4, $4, $4, $4)"#,
        sign_in_thread,
        shared_link,
        sign_in_thread.to_string(),
        sign_in_ts
    )
    .execute(&pool)
    .await?;
    let sign_in_contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)",
        sign_in_contact,
        shared_link,
        email_types::sign_in_email::SIGN_IN_SENDERS[0]
    )
    .execute(&pool)
    .await?;
    for (contact, gid) in [
        (shared_contact, "<sign-in-buyer@sharedonly.test>"),
        (sign_in_contact, "<sign-in-code@sharedonly.test>"),
    ] {
        let msg_id = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO email_messages
               (id, thread_id, link_id, provider_id, from_contact_id,
                subject, snippet, internal_date_ts, global_id,
                is_draft, is_sent, is_starred, is_read, mailbox_state, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, 'Subj', 'Snippet', $6, $7,
                       FALSE, FALSE, FALSE, FALSE, '{}'::jsonb, $6, $6)"#,
            msg_id,
            sign_in_thread,
            shared_link,
            msg_id.to_string(),
            contact,
            sign_in_ts,
            gid
        )
        .execute(&pool)
        .await?;
    }

    let filter = Expr::Literal(EmailLiteral::Sender(Email::Complete(
        macro_user_id::email::EmailStr::try_from("buyer@sharedonly.test".to_string()).unwrap(),
    )));
    let view = all_mail();
    let make_params = |resolved| QueryParams {
        link_ids: vec![caller_own],
        query_limit: 10,
        user_id: GAMMA_CALLER.to_owned(),
        team_id: Some(gamma),
        resolved,
        ..params(SimpleSortMethod::UpdatedAt)
    };
    let resolved = resolve_filters(&pool, &[caller_own], Some(gamma), &filter).await?;
    assert!(
        resolved
            .contributing_link_ids()
            .unwrap()
            .contains(&shared_link),
        "enrolled promoted shared inbox must be resolved as contributing"
    );

    // Both optimized TeamRead and general build_query return 2 deduped conversations:
    // shared_only_thread (from shared inbox) and dup_own_thread (caller's own copy beats dup_shared_thread).
    // The flagged sign_in_thread is newer than both and still left out.
    for tuning in [
        None,
        Some(TeamReadTuning {
            superset_limit: 50,
            window_per_row: 4,
        }),
    ] {
        let rows = super::super::read_team_page(
            &pool,
            &view,
            &filter,
            make_params(resolved.clone()),
            tuning,
            Some(&crm_outbound::email_rule_discovery::PgEmailRuleDiscovery),
        )
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        assert_eq!(
            ids,
            vec![shared_only_thread, dup_own_thread],
            "tuning={tuning:?} must include shared-only thread, prefer caller's own copy on global_id collision and leave out the sign-in thread"
        );
    }

    // Detaching the last team delegate immediately drops shared_link from resolution and reads.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1",
        shared_link
    )
    .execute(&pool)
    .await?;
    let resolved_after = resolve_filters(&pool, &[caller_own], Some(gamma), &filter).await?;
    assert!(
        !resolved_after
            .contributing_link_ids()
            .unwrap()
            .contains(&shared_link)
    );
    let rows_after = super::super::read_team_page(
        &pool,
        &view,
        &filter,
        make_params(resolved_after),
        Some(TeamReadTuning {
            superset_limit: 50,
            window_per_row: 4,
        }),
        Some(&crm_outbound::email_rule_discovery::PgEmailRuleDiscovery),
    )
    .await?;
    let ids_after: Vec<Uuid> = rows_after.iter().map(|r| r.id).collect();
    assert_eq!(ids_after, vec![dup_own_thread]);

    Ok(())
}
