use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use activity_core::models::{Action, ActionTag, Actor, CommonAction, PropertyChange};
use activity_core::ports::EntityActivityReads;

mod teammate_feed;
mod transaction;
mod user_activity;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sdk_verb_survives_activity_storage_and_read(pool: PgPool) {
    let correlation = Uuid::now_v7();
    let activity = agent_attribution::context::scope_with_verb(
        Some(correlation),
        Some(agent_attribution::AgentVerb::Edited),
        async {
            Activity::common(
                Uuid::now_v7(),
                0,
                Actor::new_from_user(user("macro|actor@example.com")),
                None,
                EntityType::Document,
                "verb-document",
                CommonAction::Edited,
                Utc::now(),
            )
        },
    )
    .await;
    let repo = PgActivityRepo::new(pool);
    repo.insert_activities(&[activity]).await.unwrap();
    let page = repo
        .entity_feed(EntityType::Document, "verb-document", None, nz(10))
        .await
        .unwrap();
    assert_eq!(page.records.len(), 1);
    assert_eq!(page.records[0].agent_correlation_id, Some(correlation));
    assert_eq!(
        page.records[0].agent_verb,
        Some(agent_attribution::AgentVerb::Edited)
    );
    let wire = activity_core::events::ActivityWireRow::from(page.records[0].clone());
    assert_eq!(wire.agent_verb.as_deref(), Some("edited"));
    assert_eq!(
        wire.into_record().unwrap().agent_verb,
        Some(agent_attribution::AgentVerb::Edited)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn presence_counts_touches_inside_the_range_but_not_views(pool: PgPool) {
    let subject = user("macro|presence@example.com");
    let day = chrono::DateTime::parse_from_rfc3339("2026-06-17T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let next = day + chrono::Duration::days(1);
    let act = |action, at| {
        Activity::common(
            Uuid::now_v7(),
            0,
            Actor::new_from_user(subject.clone()),
            None,
            EntityType::Document,
            "presence-document",
            action,
            at,
        )
    };
    let repo = PgActivityRepo::new(pool);
    repo.insert_activities(&[
        act(CommonAction::Opened, day + chrono::Duration::hours(9)),
        act(CommonAction::Edited, next),
        act(CommonAction::Edited, day - chrono::Duration::seconds(1)),
    ])
    .await
    .unwrap();
    assert!(
        !repo
            .touched_between(subject.as_ref(), day, next)
            .await
            .unwrap(),
        "views and edits outside the day do not count"
    );
    repo.insert_activities(&[act(CommonAction::Edited, day)])
        .await
        .unwrap();
    assert!(
        repo.touched_between(subject.as_ref(), day, next)
            .await
            .unwrap()
    );
    assert!(
        !repo
            .touched_between("macro|other@example.com", day, next)
            .await
            .unwrap()
    );
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_string()).expect("valid user id")
}

fn nz(limit: u32) -> NonZeroU32 {
    NonZeroU32::new(limit).expect("non-zero test limit")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entity_history_cursor_is_stable_and_scoped_to_one_entity(
    pool: PgPool,
) -> Result<(), sqlx::Error> {
    let repo = PgActivityRepo::new(pool);
    let rows = vec![
        seed(1, CommonAction::Created, "one"),
        seed(2, CommonAction::Edited, "one"),
        seed(3, CommonAction::Edited, "one"),
        seed(4, CommonAction::Created, "other"),
    ];
    repo.insert_activities(&rows).await?;
    repo.insert_activities(&rows).await?;
    let first = repo
        .entity_feed(EntityType::Document, "one", None, nz(2))
        .await?;
    assert_eq!(first.records.len(), 2);
    assert!(first.records.iter().all(|row| row.entity_id == "one"));
    let next = first.next.expect("second page");
    let second = repo
        .entity_feed(EntityType::Document, "one", Some(next), nz(2))
        .await?;
    assert_eq!(second.records.len(), 1);
    assert!(second.next.is_none());
    assert!(
        first
            .records
            .iter()
            .all(|row| row.id != second.records[0].id)
    );
    Ok(())
}

fn seed(source_event: u128, action: CommonAction, entity_id: &str) -> Activity {
    Activity::common(
        Uuid::from_u128(source_event),
        0,
        Actor::new_from_user(user("macro|actor@example.com")),
        None,
        entity_kind::EntityType::Document,
        entity_id,
        action,
        Utc::now(),
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inserts_activities_with_split_action_columns(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());

    repo.insert_activities(&[seed(1, CommonAction::Opened, "doc-1")])
        .await
        .unwrap();

    let row = sqlx::query!(
        r#"
        SELECT actor_id, subject_id, action, action_payload, entity_type, entity_id
        FROM activity_events
        "#
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(row.actor_id, "macro|actor@example.com");
    assert_eq!(row.subject_id, "macro|actor@example.com");
    assert_eq!(row.action, "opened");
    assert_eq!(row.action_payload, None);
    assert_eq!(row.entity_type, "document");
    assert_eq!(row.entity_id, "doc-1");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn replayed_activities_are_absorbed_by_the_id_conflict(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let seed_activity = seed(2, CommonAction::Edited, "doc-2");

    repo.insert_activities(std::slice::from_ref(&seed_activity))
        .await
        .unwrap();
    repo.insert_activities(std::slice::from_ref(&seed_activity))
        .await
        .unwrap();

    let count = sqlx::query_scalar!(r#"SELECT COUNT(*) FROM activity_events"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, Some(1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn purge_removes_only_that_entitys_activities(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    repo.insert_activities(&[
        seed(3, CommonAction::Created, "doc-purged"),
        seed(4, CommonAction::Opened, "doc-purged"),
        seed(5, CommonAction::Created, "doc-kept"),
    ])
    .await
    .unwrap();

    repo.purge_entities(&[(entity_kind::EntityType::Document, "doc-purged".to_string())])
        .await
        .unwrap();

    let remaining = sqlx::query_scalar!(r#"SELECT entity_id FROM activity_events"#)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, vec!["doc-kept".to_string()]);
}

/// Adds `email` as a Macro user in `team`.
async fn join_team(pool: &PgPool, team: Uuid, email: &str) {
    let macro_user_id = Uuid::now_v7();
    let user_id = format!("macro|{email}");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user_id,
        email,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2) ON CONFLICT (id) DO NOTHING",
        team,
        user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        user_id,
        team,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn purge_returns_the_removed_rows_subjects_and_their_teammates(pool: PgPool) {
    let actors_team = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    join_team(&pool, actors_team, "actor@example.com").await;
    join_team(&pool, actors_team, "teammate@example.com").await;
    join_team(&pool, other_team, "outsider@example.com").await;
    let repo = PgActivityRepo::new(pool.clone());
    repo.insert_activities(&[
        seed(3, CommonAction::Created, "doc-purged"),
        seed(4, CommonAction::Edited, "doc-purged"),
        seed(5, CommonAction::Created, "doc-kept"),
    ])
    .await
    .unwrap();

    let purged = repo
        .purge_entities(&[(entity_kind::EntityType::Document, "doc-purged".to_string())])
        .await
        .unwrap();

    assert_eq!(
        purged.subjects,
        [(
            "macro|actor@example.com".to_owned(),
            [(entity_kind::EntityType::Document, "doc-purged".to_owned())].into(),
        )]
        .into()
    );
    assert_eq!(
        purged.teammates,
        [
            "macro|actor@example.com".to_owned(),
            "macro|teammate@example.com".to_owned(),
        ]
        .into()
    );

    let replayed = repo
        .purge_entities(&[(entity_kind::EntityType::Document, "doc-purged".to_string())])
        .await
        .unwrap();
    assert_eq!(
        replayed,
        PurgedActivity::default(),
        "a replay finds no rows left"
    );
}

fn seed_at(
    source_event: u128,
    action: CommonAction,
    entity_id: &str,
    occurred_at: chrono::DateTime<Utc>,
) -> Activity {
    Activity::common(
        Uuid::from_u128(source_event),
        0,
        Actor::new_from_user(user("macro|actor@example.com")),
        None,
        entity_kind::EntityType::Document,
        entity_id,
        action,
        occurred_at,
    )
}

fn base_time() -> chrono::DateTime<Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn overview_window(
    zone: chrono_tz::Tz,
    start: &str,
    end: &str,
) -> activity_core::overview::ActivityWindow {
    activity_core::overview::ActivityWindow::new(
        zone,
        chrono::NaiveDate::parse_from_str(start, "%Y-%m-%d").unwrap(),
        chrono::NaiveDate::parse_from_str(end, "%Y-%m-%d").unwrap(),
    )
    .unwrap()
}

fn seed_for_subject_at(
    source_event: u128,
    subject_id: &str,
    entity_id: &str,
    occurred_at: chrono::DateTime<Utc>,
) -> Activity {
    Activity::common(
        Uuid::from_u128(source_event),
        0,
        Actor::new_from_user(user("macro|actor@example.com")),
        Some(user(subject_id)),
        entity_kind::EntityType::Document,
        entity_id,
        CommonAction::Edited,
        occurred_at,
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_feed_pages_by_keyset_newest_first(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let t = base_time();
    let seeded: Vec<Activity> = (0..5u32)
        .map(|i| {
            seed_at(
                u128::from(10 + i),
                CommonAction::Edited,
                &format!("doc-{i}"),
                t + chrono::Duration::seconds(i64::from(i)),
            )
        })
        .collect();
    repo.insert_activities(&seeded).await.unwrap();

    let first = repo
        .subject_feed("macro|actor@example.com", None, nz(2))
        .await
        .unwrap();
    assert_eq!(first.records.len(), 2);
    assert_eq!(first.records[0].entity_id, "doc-4");
    assert_eq!(first.records[1].entity_id, "doc-3");
    assert_eq!(
        first.records[0].action,
        RecordedAction::Known(Action::Edited)
    );

    let second = repo
        .subject_feed("macro|actor@example.com", first.next, nz(2))
        .await
        .unwrap();
    assert_eq!(second.records.len(), 2);
    assert_eq!(second.records[0].entity_id, "doc-2");
    assert_eq!(second.records[1].entity_id, "doc-1");

    let last = repo
        .subject_feed("macro|actor@example.com", second.next, nz(2))
        .await
        .unwrap();
    assert_eq!(last.records.len(), 1);
    assert_eq!(last.records[0].entity_id, "doc-0");
    assert_eq!(last.next, None, "exhausted feed carries no cursor");

    let other = repo
        .subject_feed("macro|someone-else@example.com", None, nz(10))
        .await
        .unwrap();
    assert!(other.records.is_empty());
    assert_eq!(other.next, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_feed_breaks_timestamp_ties_by_id(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let t = base_time();
    // Same occurred_at on every row: order must fall back to id DESC.
    let seeded: Vec<Activity> = (0..3u32)
        .map(|i| {
            seed_at(
                u128::from(20 + i),
                CommonAction::Edited,
                &format!("doc-{i}"),
                t,
            )
        })
        .collect();
    repo.insert_activities(&seeded).await.unwrap();

    let mut expected_ids: Vec<Uuid> = seeded.iter().map(|a| a.id).collect();
    expected_ids.sort();
    expected_ids.reverse();

    let first = repo
        .subject_feed("macro|actor@example.com", None, nz(2))
        .await
        .unwrap();
    let rest = repo
        .subject_feed("macro|actor@example.com", first.next, nz(2))
        .await
        .unwrap();

    let fetched_ids: Vec<Uuid> = first
        .records
        .iter()
        .chain(rest.records.iter())
        .map(|r| r.id)
        .collect();
    assert_eq!(fetched_ids, expected_ids);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_activity_range_filters_half_open_interval_and_subject(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let from = base_time();
    let to = from + chrono::Duration::seconds(3);
    repo.insert_activities(&[
        seed_at(
            60,
            CommonAction::Edited,
            "before",
            from - chrono::Duration::seconds(1),
        ),
        seed_at(61, CommonAction::Created, "at-from", from),
        seed_at(
            62,
            CommonAction::Opened,
            "inside",
            from + chrono::Duration::seconds(2),
        ),
        seed_at(63, CommonAction::Deleted, "at-to", to),
        Activity::common(
            Uuid::from_u128(64),
            0,
            Actor::new_from_user(user("macro|someone-else@example.com")),
            None,
            entity_kind::EntityType::Document,
            "other-subject",
            CommonAction::Edited,
            from + chrono::Duration::seconds(1),
        ),
    ])
    .await
    .unwrap();

    let range = repo
        .subject_activity_range("macro|actor@example.com", from, to, nz(10))
        .await
        .unwrap();

    let entity_ids: Vec<&str> = range
        .records
        .iter()
        .map(|record| record.entity_id.as_str())
        .collect();
    assert_eq!(entity_ids, vec!["inside", "at-from"]);
    assert!(!range.truncated);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_activity_range_reports_truncation(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let from = base_time();
    let activities: Vec<Activity> = (0..3u32)
        .map(|i| {
            seed_at(
                u128::from(70 + i),
                CommonAction::Edited,
                &format!("doc-{i}"),
                from + chrono::Duration::seconds(i64::from(i)),
            )
        })
        .collect();
    repo.insert_activities(&activities).await.unwrap();

    let range = repo
        .subject_activity_range(
            "macro|actor@example.com",
            from,
            from + chrono::Duration::seconds(10),
            nz(2),
        )
        .await
        .unwrap();

    assert_eq!(range.records.len(), 2);
    assert_eq!(range.records[0].entity_id, "doc-2");
    assert_eq!(range.records[1].entity_id, "doc-1");
    assert!(range.truncated);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entity_activity_batches_with_a_per_entity_limit(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let t = base_time();
    repo.insert_activities(&[
        seed_at(30, CommonAction::Created, "doc-a", t),
        seed_at(
            31,
            CommonAction::Edited,
            "doc-a",
            t + chrono::Duration::seconds(1),
        ),
        seed_at(
            32,
            CommonAction::Edited,
            "doc-a",
            t + chrono::Duration::seconds(2),
        ),
        seed_at(33, CommonAction::Created, "doc-b", t),
    ])
    .await
    .unwrap();

    let keys = vec![
        (entity_kind::EntityType::Document, "doc-a".to_string()),
        (entity_kind::EntityType::Document, "doc-b".to_string()),
        (
            entity_kind::EntityType::Document,
            "doc-untouched".to_string(),
        ),
        // Repeated on purpose: duplicates must not stack extra rows.
        (entity_kind::EntityType::Document, "doc-a".to_string()),
    ];
    let by_entity = repo
        .entity_activity(
            &macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|viewer@example.com")
                .unwrap(),
            &keys,
            2,
        )
        .await
        .unwrap();

    let doc_a = &by_entity[&keys[0]];
    assert_eq!(doc_a.len(), 2, "limit caps per entity, duplicates deduped");
    assert_eq!(doc_a[0].action, RecordedAction::Known(Action::Edited));
    assert!(doc_a[0].occurred_at > doc_a[1].occurred_at, "newest first");

    assert_eq!(by_entity[&keys[1]].len(), 1);
    assert!(
        !by_entity.contains_key(&keys[2]),
        "entities with no activity are absent"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn appearance_changes_remain_in_entity_history_but_not_personal_feeds(pool: PgPool) {
    let repo = PgActivityRepo::new(pool);
    let change = activity_core::models::AppearanceChange {
        from: None,
        to: Some(entity_kind::EntityAppearance {
            icon: None,
            color: Some(entity_kind::AppearanceColor::Blue),
        }),
    };
    repo.insert_activities(&[seed(
        41,
        CommonAction::AppearanceChanged(change.clone()),
        "doc-appearance",
    )])
    .await
    .unwrap();

    let keys = [(EntityType::Document, "doc-appearance".to_string())];
    let activity = repo
        .entity_activity(
            &macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|viewer@example.com")
                .unwrap(),
            &keys,
            10,
        )
        .await
        .unwrap();
    assert_eq!(
        activity[&keys[0]][0].action,
        RecordedAction::Known(Action::AppearanceChanged(change))
    );
    let history = repo
        .entity_feed(EntityType::Document, "doc-appearance", None, nz(10))
        .await
        .unwrap();
    assert_eq!(history.records.len(), 1);
    let feed = repo
        .subject_feed("macro|actor@example.com", None, nz(10))
        .await
        .unwrap();
    assert!(feed.records.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_written_by_a_newer_vocabulary_read_as_unknown(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    sqlx::query!(
        r#"
        INSERT INTO activity_events
            (id, actor_id, subject_id, action, action_payload,
             entity_type, entity_id, occurred_at)
        VALUES ($1, 'macro|actor@example.com', 'macro|actor@example.com',
                'transmogrified', '{"into": "a newt"}',
                'document', 'doc-new', $2)
        "#,
        Uuid::from_u128(40),
        base_time(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let feed = repo
        .subject_feed("macro|actor@example.com", None, nz(10))
        .await
        .unwrap();
    assert_eq!(feed.records.len(), 1);
    assert_eq!(
        feed.records[0].action,
        RecordedAction::Unknown {
            tag: "transmogrified".to_string(),
            payload: Some(serde_json::json!({ "into": "a newt" })),
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn corrupt_rows_are_skipped_not_page_failures(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    // An actor without a recognizable principal prefix is unrepresentable in
    // the model; the row is dropped from the page rather than failing it.
    sqlx::query!(
        r#"
        INSERT INTO activity_events
            (id, actor_id, subject_id, action, action_payload,
             entity_type, entity_id, occurred_at)
        VALUES ($1, 'garbled', 'macro|actor@example.com', 'edited', NULL,
                'document', 'doc-corrupt', $2)
        "#,
        Uuid::from_u128(41),
        base_time(),
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.insert_activities(&[seed_at(
        42,
        CommonAction::Edited,
        "doc-fine",
        base_time() + chrono::Duration::seconds(1),
    )])
    .await
    .unwrap();

    let feed = repo
        .subject_feed("macro|actor@example.com", None, nz(10))
        .await
        .unwrap();
    assert_eq!(feed.records.len(), 1);
    assert_eq!(feed.records[0].entity_id, "doc-fine");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_corrupt_row_shrinks_the_page_but_never_ends_pagination(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let t = base_time();
    // Newest-first raw order: doc-new (2s), corrupt (1s), doc-old (0s).
    // With limit 2 the corrupt row sits inside the first raw page.
    repo.insert_activities(&[
        seed_at(50, CommonAction::Edited, "doc-old", t),
        seed_at(
            51,
            CommonAction::Edited,
            "doc-new",
            t + chrono::Duration::seconds(2),
        ),
    ])
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO activity_events
            (id, actor_id, subject_id, action, action_payload,
             entity_type, entity_id, occurred_at)
        VALUES ($1, 'garbled', 'macro|actor@example.com', 'edited', NULL,
                'document', 'doc-corrupt', $2)
        "#,
        Uuid::from_u128(52),
        t + chrono::Duration::seconds(1),
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = repo
        .subject_feed("macro|actor@example.com", None, nz(2))
        .await
        .unwrap();
    assert_eq!(first.records.len(), 1, "the corrupt row shrinks the page");
    assert_eq!(first.records[0].entity_id, "doc-new");
    let next = first.next.expect("a skipped row must not end pagination");

    let second = repo
        .subject_feed("macro|actor@example.com", Some(next), nz(2))
        .await
        .unwrap();
    assert_eq!(second.records.len(), 1);
    assert_eq!(second.records[0].entity_id, "doc-old");
    assert_eq!(second.next, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_overview_filters_subject_and_window_and_orders_sparse_aggregates(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let subject = "macro|overview@example.com";
    let start = base_time();
    let mut activities = Vec::new();
    let mut source = 100_u128;
    for (entity_id, day, copies) in [("doc-a", 0_i64, 2_u32), ("doc-c", 1, 3), ("doc-b", 2, 2)] {
        for minute in 0..copies {
            activities.push(seed_for_subject_at(
                source,
                subject,
                entity_id,
                start + chrono::Duration::days(day) + chrono::Duration::minutes(i64::from(minute)),
            ));
            source += 1;
        }
    }
    activities.push(seed_for_subject_at(
        source,
        subject,
        "doc-outside",
        start + chrono::Duration::days(3),
    ));
    activities.push(seed_for_subject_at(
        source + 1,
        "macro|someone-else@example.com",
        "doc-other-subject",
        start + chrono::Duration::days(1),
    ));
    repo.insert_activities(&activities).await.unwrap();
    sqlx::query!(
        r#"
        INSERT INTO activity_events
            (id, actor_id, subject_id, action, action_payload,
             entity_type, entity_id, occurred_at)
        VALUES ($1, 'macro|actor@example.com', $2, 'edited', NULL,
                'future_entity', 'future-1', $3)
        "#,
        Uuid::from_u128(source + 2),
        subject,
        start + chrono::Duration::days(1),
    )
    .execute(&pool)
    .await
    .unwrap();

    let overview = repo
        .subject_overview(
            subject,
            overview_window(chrono_tz::UTC, "2026-08-01", "2026-08-04"),
        )
        .await
        .unwrap();

    assert_eq!(
        overview
            .days
            .iter()
            .map(|day| (day.day.to_string(), day.count.get()))
            .collect::<Vec<_>>(),
        vec![
            ("2026-08-01".to_owned(), 2),
            ("2026-08-02".to_owned(), 4),
            ("2026-08-03".to_owned(), 2),
        ]
    );
    assert_eq!(overview.total(), 8);
    assert_eq!(
        overview
            .top_entities
            .iter()
            .map(|rank| (rank.entity_id.as_str(), rank.count.get()))
            .collect::<Vec<_>>(),
        vec![("doc-c", 3), ("doc-a", 2), ("doc-b", 2)]
    );

    let empty = repo
        .subject_overview(
            "macro|empty@example.com",
            overview_window(chrono_tz::UTC, "2026-08-01", "2026-08-04"),
        )
        .await
        .unwrap();
    assert!(empty.days.is_empty());
    assert!(empty.top_entities.is_empty());
    assert_eq!(empty.total(), 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_overview_buckets_fifteen_minute_rows_across_havana_midnights(pool: PgPool) {
    let repo = PgActivityRepo::new(pool);
    let subject = "macro|havana@example.com";
    // Cuba's last spring forward was 2026-03-08 and its next fall back is
    // 2027-11-07 (IANA tzdata 2026f); both dates hold in older releases too.
    let transition_starts = [
        ("2026-03-08T04:00:00Z", "spring"),
        ("2027-11-07T04:00:00Z", "fall"),
    ];
    let mut activities = Vec::new();
    let mut source = 200_u128;
    for (start, entity_id) in transition_starts {
        let start = chrono::DateTime::parse_from_rfc3339(start)
            .unwrap()
            .with_timezone(&Utc);
        for quarter_hour in 0..=8_i64 {
            activities.push(seed_for_subject_at(
                source,
                subject,
                entity_id,
                start + chrono::Duration::minutes(quarter_hour * 15),
            ));
            source += 1;
        }
    }
    repo.insert_activities(&activities).await.unwrap();

    let mut days = Vec::new();
    let mut total = 0;
    for (start, end) in [("2026-03-07", "2026-03-09"), ("2027-11-06", "2027-11-08")] {
        let overview = repo
            .subject_overview(
                subject,
                overview_window(chrono_tz::America::Havana, start, end),
            )
            .await
            .unwrap();
        days.extend(
            overview
                .days
                .iter()
                .map(|day| (day.day.to_string(), day.count.get())),
        );
        total += overview.total();
    }

    assert_eq!(
        days,
        vec![
            ("2026-03-07".to_owned(), 4),
            ("2026-03-08".to_owned(), 5),
            ("2027-11-07".to_owned(), 9),
        ]
    );
    assert_eq!(total, 18);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_overview_ranks_known_entities_when_unknown_type_outcounts_them(pool: PgPool) {
    let repo = PgActivityRepo::new(pool.clone());
    let subject = "macro|rank-unknown@example.com";
    let start = base_time();
    let mut activities = Vec::new();
    let mut source = 300_u128;
    for index in 0..TOP_ENTITY_LIMIT {
        let copies = (TOP_ENTITY_LIMIT - index) as u32;
        for minute in 0..copies {
            activities.push(seed_for_subject_at(
                source,
                subject,
                &format!("doc-{index}"),
                start + chrono::Duration::minutes(i64::from(minute)),
            ));
            source += 1;
        }
    }
    repo.insert_activities(&activities).await.unwrap();
    for copy in 0..(TOP_ENTITY_LIMIT + 1) {
        sqlx::query!(
            r#"
            INSERT INTO activity_events
                (id, actor_id, subject_id, action, action_payload,
                 entity_type, entity_id, occurred_at)
            VALUES ($1, 'macro|actor@example.com', $2, 'edited', NULL,
                    'future_entity', 'future-top', $3)
            "#,
            Uuid::from_u128(source),
            subject,
            start + chrono::Duration::hours(i64::from(copy)),
        )
        .execute(&pool)
        .await
        .unwrap();
        source += 1;
    }

    let overview = repo
        .subject_overview(
            subject,
            overview_window(chrono_tz::UTC, "2026-08-01", "2026-08-02"),
        )
        .await
        .unwrap();

    let ranked: Vec<(String, u64)> = overview
        .top_entities
        .iter()
        .map(|rank| (rank.entity_id.clone(), rank.count.get()))
        .collect();
    let expected: Vec<(String, u64)> = (0..TOP_ENTITY_LIMIT)
        .map(|index| (format!("doc-{index}"), (TOP_ENTITY_LIMIT - index) as u64))
        .collect();
    assert_eq!(ranked, expected);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subject_overview_includes_first_havana_midnight_when_window_starts_on_fallback(
    pool: PgPool,
) {
    let repo = PgActivityRepo::new(pool);
    let subject = "macro|havana-start@example.com";
    let first_midnight = chrono::DateTime::parse_from_rfc3339("2027-11-07T04:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let mut activities = Vec::new();
    let mut source = 400_u128;
    for (offset_minutes, entity_id) in [
        (0_i64, "before-later-midnight"),
        (15, "still-before-later-midnight"),
        (60, "at-later-midnight"),
        (75, "after-later-midnight"),
    ] {
        activities.push(seed_for_subject_at(
            source,
            subject,
            entity_id,
            first_midnight + chrono::Duration::minutes(offset_minutes),
        ));
        source += 1;
    }
    activities.push(seed_for_subject_at(
        source,
        subject,
        "previous-day",
        first_midnight - chrono::Duration::minutes(15),
    ));
    repo.insert_activities(&activities).await.unwrap();

    let starting_on_fallback = repo
        .subject_overview(
            subject,
            overview_window(chrono_tz::America::Havana, "2027-11-07", "2027-11-08"),
        )
        .await
        .unwrap();
    assert_eq!(
        starting_on_fallback
            .days
            .iter()
            .map(|day| (day.day.to_string(), day.count.get()))
            .collect::<Vec<_>>(),
        vec![("2027-11-07".to_owned(), 4)]
    );
    assert_eq!(starting_on_fallback.total(), 4);

    let ending_on_fallback = repo
        .subject_overview(
            subject,
            overview_window(chrono_tz::America::Havana, "2027-11-06", "2027-11-07"),
        )
        .await
        .unwrap();
    assert_eq!(
        ending_on_fallback
            .days
            .iter()
            .map(|day| (day.day.to_string(), day.count.get()))
            .collect::<Vec<_>>(),
        vec![("2027-11-06".to_owned(), 1)]
    );
    assert_eq!(ending_on_fallback.total(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn timeline_filters_parents_actions_and_pages_both_directions(pool: PgPool) {
    use activity_core::timeline::{ActivityTimeline, ActivityTimelineQuery, TimelineSelection};
    let repo = PgActivityRepo::new(pool);
    let rows: Vec<_> = [
        (101, CommonAction::Created, "timeline"),
        (102, CommonAction::Deleted, "timeline"),
        (103, CommonAction::Opened, "timeline"),
        (104, CommonAction::Created, "other"),
        (105, CommonAction::Created, "timeline"),
    ]
    .into_iter()
    .map(|(id, action, entity)| {
        Activity::common(
            Uuid::from_u128(id),
            0,
            Actor::new_from_user(user("macro|actor@example.com")),
            None,
            EntityType::Document,
            entity,
            action,
            chrono::DateTime::from_timestamp(1_000, 0).unwrap(),
        )
    })
    .collect();
    repo.insert_activities(&rows).await.unwrap();
    let mut expected: Vec<_> = rows
        .iter()
        .filter(|row| row.entity_id == "timeline" && row.action != Action::Opened)
        .map(|row| row.id)
        .collect();
    expected.sort_by(|a, b| b.cmp(a));
    let query = |cursor, newer, limit| ActivityTimelineQuery {
        entity_type: EntityType::Document,
        entity_id: "timeline".into(),
        selection: TimelineSelection::new(&[ActionTag::Created, ActionTag::Deleted], &[]),
        cursor,
        newer,
        limit,
    };
    let first = repo.read(query(None, false, 2)).await.unwrap();
    assert_eq!(
        first.iter().map(|r| r.id).collect::<Vec<_>>(),
        expected[..2]
    );
    let last = first.last().unwrap();
    let older = repo
        .read(query(Some((last.occurred_at, last.id)), false, 2))
        .await
        .unwrap();
    assert_eq!(
        older.iter().map(|r| r.id).collect::<Vec<_>>(),
        expected[2..]
    );
    let newer = repo
        .read(query(Some((older[0].occurred_at, older[0].id)), true, 2))
        .await
        .unwrap();
    assert_eq!(
        newer.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![expected[1], expected[0]]
    );
    let from_start = repo.read(query(None, true, 2)).await.unwrap();
    assert_eq!(
        from_start.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![expected[2], expected[1]]
    );
    for (newer, boundary) in [(true, &first[0]), (false, &older[0])] {
        assert!(
            repo.read(query(Some((boundary.occurred_at, boundary.id)), newer, 2))
                .await
                .unwrap()
                .is_empty(),
            "exhausted cursors never repeat the boundary entry"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn timeline_properties_narrow_property_changes_in_storage(pool: PgPool) {
    use activity_core::timeline::{ActivityTimeline, ActivityTimelineQuery, TimelineSelection};
    const STATUS: Uuid = Uuid::from_u128(1);
    let repo = PgActivityRepo::new(pool);
    let changed = |property: Uuid| {
        CommonAction::PropertyChanged(PropertyChange {
            property: property.to_string(),
            from: None,
            to: Some(serde_json::json!("Done")),
        })
    };
    let rows: Vec<_> = [
        (201, changed(STATUS)),
        (202, changed(Uuid::from_u128(2))),
        (203, CommonAction::Created),
        (204, CommonAction::Edited),
    ]
    .into_iter()
    .map(|(id, action)| {
        Activity::common(
            Uuid::from_u128(id),
            0,
            Actor::new_from_user(user("macro|actor@example.com")),
            None,
            EntityType::Document,
            "task",
            action,
            chrono::DateTime::from_timestamp(1_000 + id as i64, 0).unwrap(),
        )
    })
    .collect();
    repo.insert_activities(&rows).await.unwrap();
    for properties in [&[STATUS][..], &[]] {
        let selection = TimelineSelection::new(
            &[ActionTag::PropertyChanged, ActionTag::Created],
            properties,
        );
        let read = repo
            .read(ActivityTimelineQuery {
                entity_type: EntityType::Document,
                entity_id: "task".into(),
                selection,
                cursor: None,
                newer: false,
                limit: 10,
            })
            .await
            .unwrap();
        // Storage and live delivery must agree on every row.
        let mut expected: Vec<_> = rows
            .iter()
            .filter(|row| selection.includes(&row.action))
            .map(|row| row.id)
            .collect();
        expected.reverse();
        assert_eq!(read.iter().map(|row| row.id).collect::<Vec<_>>(), expected);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn timeline_index_skips_exactly_the_unindexed_actions(pool: PgPool) {
    use activity_core::timeline::UNINDEXED_TIMELINE_ACTIONS;
    let predicate: String = sqlx::query_scalar(
        "SELECT pg_get_expr(indpred, indrelid) FROM pg_index
         WHERE indexrelid = 'idx_activity_events_entity_action_timeline'::regclass",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    // Timeline queries repeat this predicate; a drift would leave them
    // falling back to the wider entity index.
    let tags: Vec<String> = UNINDEXED_TIMELINE_ACTIONS
        .iter()
        .map(|&tag| format!("'{}'::text", <&str>::from(tag)))
        .collect();
    assert_eq!(
        predicate,
        format!("(action <> ALL (ARRAY[{}]))", tags.join(", "))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn session_activity_preserves_invocations_and_paginates_without_entity_grants(pool: PgPool) {
    use activity_core::ports::AgentActivityReads;
    let session = Uuid::now_v7();
    let other = Uuid::now_v7();
    let first_run = Uuid::now_v7();
    let second_run = Uuid::now_v7();
    let foreign_run = Uuid::now_v7();
    for id in [session, other] {
        sqlx::query!("INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace) VALUES ($1, 'macro|owner@example.com', $2, 'test', 'test', '/workspace')", id, Uuid::now_v7()).execute(&pool).await.unwrap();
    }
    for (id, parent) in [
        (first_run, session),
        (second_run, session),
        (foreign_run, other),
    ] {
        sqlx::query!(
            "INSERT INTO agent_correlations (id, agent_session_id) VALUES ($1, $2)",
            id,
            parent
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let repo = PgActivityRepo::new(pool.clone());
    let timestamp = Utc::now();
    let rows: Vec<_> = [
        Some(first_run),
        Some(second_run),
        Some(first_run),
        Some(foreign_run),
        None,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, correlation)| {
        Activity::common(
            Uuid::from_u128(100 + index as u128),
            0,
            Actor::new_from_user(user("macro|actor@example.com")),
            None,
            EntityType::Document,
            "private-document",
            CommonAction::Edited,
            timestamp,
        )
        .with_agent_correlation(correlation)
    })
    .collect();
    repo.insert_activities(&rows).await.unwrap();
    repo.insert_activities(&rows).await.unwrap();
    let page = repo
        .agent_activity(session, None, None, nz(2))
        .await
        .unwrap();
    assert_eq!(page.records.len(), 2);
    let next = repo
        .agent_activity(session, None, page.next, nz(2))
        .await
        .unwrap();
    assert_eq!(next.records.len(), 1);
    assert!(next.next.is_none());
    assert!(page.records.iter().all(|row| row.id != next.records[0].id));
    let filtered = repo
        .agent_activity(session, Some(first_run), None, nz(10))
        .await
        .unwrap();
    assert_eq!(filtered.records.len(), 2);
    assert!(
        filtered
            .records
            .iter()
            .all(|row| row.agent_correlation_id == Some(first_run))
    );
    assert!(
        repo.agent_activity(session, Some(foreign_run), None, nz(10))
            .await
            .unwrap()
            .records
            .is_empty()
    );
    // Session deletion removes its mapping, never the entity's existing history.
    // The route refuses a deleted session at its access check before reading.
    sqlx::query!("DELETE FROM agent_session WHERE id = $1", session)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.entity_feed(EntityType::Document, "private-document", None, nz(10))
            .await
            .unwrap()
            .records
            .len(),
        5
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn session_activity_is_stamped_on_insert_and_leaves_out_reads(pool: PgPool) {
    use activity_core::ports::AgentActivityReads;
    let session = Uuid::now_v7();
    let run = Uuid::now_v7();
    sqlx::query!("INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace) VALUES ($1, 'macro|owner@example.com', $2, 'test', 'test', '/workspace')", session, Uuid::now_v7()).execute(&pool).await.unwrap();
    sqlx::query!(
        "INSERT INTO agent_correlations (id, agent_session_id) VALUES ($1, $2)",
        run,
        session
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgActivityRepo::new(pool.clone());
    let timestamp = Utc::now();
    let row = |ordinal: u32, action: CommonAction, correlation: Option<Uuid>| {
        Activity::common(
            Uuid::from_u128(500),
            ordinal,
            Actor::new_from_user(user("macro|actor@example.com")),
            None,
            EntityType::Document,
            "document",
            action,
            timestamp,
        )
        .with_agent_correlation(correlation)
    };
    repo.insert_activities(&[
        row(0, CommonAction::Edited, Some(run)),
        row(1, CommonAction::Opened, Some(run)),
        row(2, CommonAction::Edited, None),
    ])
    .await
    .unwrap();

    // The trigger stamps correlated rows only, whatever the writer sent.
    let stamped = sqlx::query_scalar!(
        "SELECT agent_session_id FROM activity_events WHERE entity_id = 'document' ORDER BY id"
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stamped.iter().filter(|id| **id == Some(session)).count(), 2);
    assert_eq!(stamped.iter().filter(|id| id.is_none()).count(), 1);

    let page = repo
        .agent_activity(session, None, None, nz(10))
        .await
        .unwrap();
    assert_eq!(page.records.len(), 1);
    assert!(
        page.records
            .iter()
            .all(|record| record.agent_correlation_id == Some(run))
    );
}
