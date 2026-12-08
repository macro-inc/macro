use chrono::TimeZone;
use macro_user_id::cowlike::CowLike;

use super::*;

const PLANNER: &str = "macro|planner@example.com";

fn at(day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, hour, minute, second)
        .single()
        .unwrap()
}

fn now() -> DateTime<Utc> {
    at(20, 12, 0, 0)
}

fn session(starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> PlannedSession {
    PlannedSession {
        id: Uuid::from_u128(7),
        task_id: "task".to_string(),
        user_id: MacroUserIdStr::parse_from_str(PLANNER)
            .unwrap()
            .into_owned(),
        starts_at,
        ends_at,
        minutes: u16::try_from((ends_at - starts_at).num_minutes()).unwrap(),
        created_at: now(),
        updated_at: now(),
    }
}

#[test]
fn a_span_is_kept_to_the_minute() {
    let span = SessionSpan::new(at(21, 9, 0, 42), at(21, 9, 30, 59), now()).unwrap();

    assert_eq!(span.starts_at(), at(21, 9, 0, 0));
    assert_eq!(span.ends_at(), at(21, 9, 30, 0));
    assert_eq!(span.minutes(), 30);
}

#[test]
fn a_session_is_one_minute_to_a_day_long() {
    assert_eq!(
        SessionSpan::new(at(21, 9, 0, 0), at(21, 9, 1, 0), now())
            .unwrap()
            .minutes(),
        MIN_SESSION_MINUTES
    );
    assert_eq!(
        SessionSpan::new(at(21, 9, 0, 0), at(22, 9, 0, 0), now())
            .unwrap()
            .minutes(),
        MAX_SESSION_MINUTES
    );

    for (starts_at, ends_at) in [
        (at(21, 9, 0, 0), at(21, 9, 0, 59)),
        (at(21, 9, 0, 0), at(21, 9, 0, 0)),
        (at(21, 9, 30, 0), at(21, 9, 0, 0)),
        (at(21, 9, 0, 0), at(22, 9, 1, 0)),
    ] {
        assert!(
            matches!(
                SessionSpan::new(starts_at, ends_at, now()),
                Err(TimeTrackingError::InvalidInput(_))
            ),
            "{starts_at} to {ends_at}"
        );
    }
}

#[test]
fn a_session_starts_from_2000_to_a_year_ahead() {
    let year_ahead = now().checked_add_months(LATEST_ENTRY_MONTHS_AHEAD).unwrap();
    assert!(SessionSpan::new(year_ahead, year_ahead + TimeDelta::hours(1), now()).is_ok());

    let too_late = year_ahead + TimeDelta::minutes(1);
    let too_early = Utc
        .with_ymd_and_hms(1999, 12, 31, 23, 0, 0)
        .single()
        .unwrap();
    for starts_at in [too_late, too_early] {
        assert!(matches!(
            SessionSpan::new(starts_at, starts_at + TimeDelta::hours(1), now()),
            Err(TimeTrackingError::InvalidInput(_))
        ));
    }
}

#[test]
fn a_listed_span_runs_forward_for_at_most_62_days() {
    let from = at(1, 0, 0, 0);
    let range = SessionRange::new(from, from + TimeDelta::days(MAX_RANGE_DAYS)).unwrap();
    assert_eq!(range.earliest_start(), from - TimeDelta::hours(24));

    for to in [
        from,
        from - TimeDelta::hours(1),
        from + TimeDelta::days(MAX_RANGE_DAYS) + TimeDelta::seconds(1),
    ] {
        assert!(matches!(
            SessionRange::new(from, to),
            Err(TimeTrackingError::InvalidInput(_))
        ));
    }
}

#[test]
fn listed_days_run_forward_for_at_most_62_days() {
    let from = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
    assert!(DayRange::new(from, from).is_ok());
    assert!(DayRange::new(from, from + TimeDelta::days(MAX_RANGE_DAYS - 1)).is_ok());

    for to in [
        from - TimeDelta::days(1),
        from + TimeDelta::days(MAX_RANGE_DAYS),
    ] {
        assert!(matches!(
            DayRange::new(from, to),
            Err(TimeTrackingError::InvalidInput(_))
        ));
    }
}

#[test]
fn a_logged_session_keeps_its_id_and_span_and_takes_its_starts_day_in_the_zone() {
    let planned = session(at(20, 3, 30, 0), at(20, 5, 0, 0));
    let log = LogPlannedSession {
        time_zone: Some(chrono_tz::America::Los_Angeles),
        note: Some("first draft".to_string()),
    };

    let row = session_entry(&planned, &log, now()).unwrap();

    assert_eq!(row.id, planned.id);
    assert_eq!(row.task_id, planned.task_id);
    assert_eq!(row.user_id, planned.user_id);
    assert_eq!(row.source, TimeEntrySource::Manual);
    assert_eq!(row.values.minutes, 90);
    assert_eq!(
        row.values.date,
        NaiveDate::from_ymd_opt(2026, 11, 19).unwrap()
    );
    assert_eq!(row.values.note.as_deref(), Some("first draft"));
    assert_eq!(
        row.values.span,
        Some(EntrySpan {
            started_at: planned.starts_at,
            ended_at: planned.ends_at,
        })
    );
}

#[test]
fn a_session_logged_without_a_zone_takes_its_starts_day_in_utc() {
    let planned = session(at(20, 3, 30, 0), at(20, 5, 0, 0));

    let row = session_entry(&planned, &LogPlannedSession::default(), now()).unwrap();

    assert_eq!(
        row.values.date,
        NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()
    );
}

#[test]
fn a_session_can_be_logged_once_it_has_started() {
    let started = session(now(), now() + TimeDelta::hours(1));
    assert!(session_entry(&started, &LogPlannedSession::default(), now()).is_ok());

    let ahead = session(now() + TimeDelta::minutes(1), now() + TimeDelta::hours(1));
    assert!(matches!(
        session_entry(&ahead, &LogPlannedSession::default(), now()),
        Err(TimeTrackingError::InvalidInput(_))
    ));
}
