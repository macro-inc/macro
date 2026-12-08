use super::*;

const SERIES: &str = "stand-in-series";
const FIRST: &str = "stand-in-series_20260724T140000Z";
const SECOND: &str = "stand-in-series_20260725T140000Z";

/// A copy of one weekly meeting on `provider`'s calendar under
/// `provider_event_id`: the series itself, or one occurrence standing in for
/// it when `stands_in_for` names the series the calendar holds no master of.
fn copy(
    owner_id: &str,
    link_id: Uuid,
    provider: (Uuid, Uuid),
    provider_event_id: &str,
    stands_in_for: Option<&str>,
    sequence: u32,
) -> CalendarEventUpsert {
    let mut upsert = timed_upsert(
        owner_id,
        link_id,
        provider,
        "stand-in@example.com",
        "Weekly sync",
        sequence,
    );
    let source = upsert.source.details_mut();
    source.provider_event_id = provider_event_id.to_string();
    source.provider_recurring_event_id = stands_in_for.map(str::to_string);
    if stands_in_for.is_some() {
        upsert.event.recurrence_lines = Vec::new();
        upsert.occurrences.truncate(1);
    }
    upsert
}

async fn copies_on(pool: &PgPool, event_id: Uuid, calendar_id: Uuid) -> Vec<String> {
    sqlx::query_scalar!(
        r#"
        SELECT provider_event_id AS "provider_event_id!"
        FROM calendar_event_sources
        WHERE event_id = $1 AND calendar_id = $2
        ORDER BY provider_event_id
        "#,
        event_id,
        calendar_id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn reader_calendar(
    repo: &PgCalendarRepository,
    account_id: Uuid,
    provider_calendar_id: &str,
) -> Uuid {
    repo.upsert_calendar_fixture(
        account_id,
        ProviderCalendar {
            provider_calendar_id: provider_calendar_id.to_string(),
            name: provider_calendar_id.to_string(),
            description: None,
            time_zone: Some("UTC".to_string()),
            color: None,
            access_role: Some("reader".to_string()),
            is_primary: false,
            is_selected: true,
            default_reminders: Vec::new(),
        },
    )
    .await
    .unwrap()
}

async fn copy_id(pool: &PgPool, event_id: Uuid, calendar_id: Uuid) -> Uuid {
    sqlx::query_scalar!(
        "SELECT id FROM calendar_event_sources WHERE event_id = $1 AND calendar_id = $2",
        event_id,
        calendar_id,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn schedule_copy(pool: &PgPool, event_id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar!(
        "SELECT schedule_source_id FROM calendar_events WHERE id = $1",
        event_id,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn occurrence_count(pool: &PgPool, event_id: Uuid) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM calendar_event_occurrences WHERE event_id = $1"#,
        event_id,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_series_replaces_the_occurrence_standing_in_for_it_and_back(pool: PgPool) {
    let owner_id = "macro|stand-in@example.com";
    let link_id = insert_link(&pool, owner_id).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let primary = provider_ids(&repo, link_id).await;
    let (account_id, calendar_id) = primary;
    let secondary_id = reader_calendar(&repo, account_id, "team@example.com").await;

    // Invited to one occurrence: it stands in for the series. Its sequence
    // outranks the master's, as an edited occurrence's does.
    let event_id = repo
        .upsert_event_fixture(copy(owner_id, link_id, primary, FIRST, Some(SERIES), 3))
        .await
        .unwrap();
    repo.upsert_event_fixture(copy(
        owner_id,
        link_id,
        (account_id, secondary_id),
        SERIES,
        None,
        1,
    ))
    .await
    .unwrap();
    assert_eq!(occurrence_count(&pool, event_id).await, 1);

    // Invited to the whole series: the master takes the occurrence's place
    // on that calendar and the meeting repeats again.
    let series_event_id = repo
        .upsert_event_fixture(copy(owner_id, link_id, primary, SERIES, None, 1))
        .await
        .unwrap();
    assert_eq!(series_event_id, event_id);
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SERIES]);
    assert_eq!(
        copies_on(&pool, event_id, secondary_id).await,
        vec![SERIES],
        "another calendar's copy is its own"
    );
    assert_eq!(occurrence_count(&pool, event_id).await, 2);

    // Left on another occurrence alone: it stands in, and the master goes.
    repo.upsert_event_fixture(copy(owner_id, link_id, primary, SECOND, Some(SERIES), 4))
        .await
        .unwrap();
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SECOND]);
    assert_eq!(copies_on(&pool, event_id, secondary_id).await, vec![SERIES]);

    // One stand-in gives way to the next.
    repo.upsert_event_fixture(copy(owner_id, link_id, primary, FIRST, Some(SERIES), 5))
        .await
        .unwrap();
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![FIRST]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_replaced_stand_in_hands_its_schedule_back_to_the_meetings_copy(pool: PgPool) {
    let owner_id = "macro|stand-in@example.com";
    let link_id = insert_link(&pool, owner_id).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let (account_id, _) = provider_ids(&repo, link_id).await;
    let team = reader_calendar(&repo, account_id, "team@example.com").await;
    let crew = reader_calendar(&repo, account_id, "crew@example.com").await;

    // The stand-in outranks the crew calendar's series and writes the
    // meeting's one occurrence.
    let event_id = repo
        .upsert_event_fixture(copy(
            owner_id,
            link_id,
            (account_id, team),
            FIRST,
            Some(SERIES),
            5,
        ))
        .await
        .unwrap();
    repo.upsert_event_fixture(copy(owner_id, link_id, (account_id, crew), SERIES, None, 2))
        .await
        .unwrap();
    assert_eq!(occurrence_count(&pool, event_id).await, 1);

    // Invited to the whole series, the team calendar's master replaces the
    // stand-in but ranks below the crew calendar's copy, which takes the
    // schedule back.
    repo.upsert_event_fixture(copy(owner_id, link_id, (account_id, team), SERIES, None, 1))
        .await
        .unwrap();
    assert_eq!(copies_on(&pool, event_id, team).await, vec![SERIES]);
    assert_eq!(
        schedule_copy(&pool, event_id).await,
        Some(copy_id(&pool, event_id, crew).await)
    );
    assert_eq!(occurrence_count(&pool, event_id).await, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_delayed_stand_in_does_not_replace_a_newer_master(pool: PgPool) {
    let owner_id = "macro|stand-in@example.com";
    let link_id = insert_link(&pool, owner_id).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let primary = provider_ids(&repo, link_id).await;
    let (_, calendar_id) = primary;

    let mut master = copy(owner_id, link_id, primary, SERIES, None, 1);
    let master_updated = master.event.updated_at + chrono::Duration::minutes(5);
    master.event.updated_at = master_updated;
    let event_id = repo.upsert_event_fixture(master).await.unwrap();
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SERIES]);
    assert_eq!(occurrence_count(&pool, event_id).await, 2);

    // A delayed sync read of an earlier stand-in arrives after the master was
    // committed: it must not insert or retire the newer master.
    let mut delayed = copy(owner_id, link_id, primary, FIRST, Some(SERIES), 3);
    delayed.event.updated_at = master_updated - chrono::Duration::minutes(2);
    let outcome = repo
        .upsert_event(CalendarEventWrite::UserMutation(delayed))
        .await
        .unwrap();
    assert_eq!(outcome.change, CalendarEventChange::Unchanged);
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SERIES]);
    assert_eq!(occurrence_count(&pool, event_id).await, 2);

    // A genuinely newer stand-in still replaces the master.
    let mut newer_stand_in = copy(owner_id, link_id, primary, SECOND, Some(SERIES), 4);
    newer_stand_in.event.updated_at = master_updated + chrono::Duration::minutes(1);
    repo.upsert_event_fixture(newer_stand_in).await.unwrap();
    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SECOND]);
    assert_eq!(occurrence_count(&pool, event_id).await, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_existing_master_takes_the_schedule_when_it_replaces_a_stand_in(pool: PgPool) {
    let owner_id = "macro|stand-in@example.com";
    let link_id = insert_link(&pool, owner_id).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let primary = provider_ids(&repo, link_id).await;
    let (account_id, calendar_id) = primary;

    // Seed a legacy pre-PR calendar that holds both a newer stand-in (owning
    // the schedule) and a lower-sequence, older master row.
    let mut stand_in = copy(owner_id, link_id, primary, FIRST, Some(SERIES), 5);
    let stand_in_updated = stand_in.event.updated_at + chrono::Duration::minutes(5);
    stand_in.event.updated_at = stand_in_updated;
    let event_id = repo.upsert_event_fixture(stand_in).await.unwrap();
    assert_eq!(occurrence_count(&pool, event_id).await, 1);

    let mut legacy_master = copy(owner_id, link_id, primary, SERIES, None, 1);
    let master_updated = stand_in_updated - chrono::Duration::minutes(3);
    legacy_master.event.updated_at = master_updated;
    legacy_master.occurrences.truncate(1);
    let legacy_payload =
        serde_json::to_value(StoredSourceProjection::from(&legacy_master)).unwrap();
    sqlx::query!(
        r#"
        INSERT INTO calendar_event_sources (
            id, event_id, source_link_id, source_kind, account_id, calendar_id,
            provider_event_id, provider_recurring_event_id,
            raw_payload, source_sequence, source_updated_at, normalized_payload,
            title, event_type, visibility, transparency, is_read_only,
            reminders_use_default, reminder_overrides
        )
        VALUES (
            $1, $2, $3, 'google', $4, $5,
            $6, NULL,
            '{}'::jsonb, 1, $7, $8,
            'Weekly sync', 'default', 'default', 'opaque', false,
            true, '[]'::jsonb
        )
        "#,
        Uuid::now_v7(),
        event_id,
        link_id,
        account_id,
        calendar_id,
        SERIES,
        master_updated,
        legacy_payload,
    )
    .execute(&pool)
    .await
    .unwrap();

    // A tail refresh updates the existing master's occurrences without
    // advancing its sequence or timestamp: retiring the stand-in must hand the
    // schedule to this master rather than leaving schedule_source_id NULL.
    let mut refreshed_master = copy(owner_id, link_id, primary, SERIES, None, 1);
    refreshed_master.event.updated_at = master_updated;
    repo.upsert_event_fixture(refreshed_master).await.unwrap();

    assert_eq!(copies_on(&pool, event_id, calendar_id).await, vec![SERIES]);
    assert_eq!(
        schedule_copy(&pool, event_id).await,
        Some(copy_id(&pool, event_id, calendar_id).await)
    );
    assert_eq!(occurrence_count(&pool, event_id).await, 2);
}
