use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use model_owner::Owner;
use models_properties::shared::task_status::TaskStatusCategory;
use uuid::Uuid;

use super::{CurrentTask, TaskDate, TaskDateFiring, TaskDateKind};

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn zone(name: &str) -> Option<Tz> {
    Some(name.parse().expect("test zone"))
}

#[test]
fn a_date_with_a_time_fires_at_that_moment_in_any_zone() {
    let date = TaskDate::new(at("2026-12-05T15:30:00Z"), true);

    assert_eq!(
        date.fires_at(zone("America/New_York")),
        at("2026-12-05T15:30:00Z")
    );
    assert_eq!(date.fires_at(None), at("2026-12-05T15:30:00Z"));
}

#[test]
fn a_whole_day_date_fires_at_nine_on_the_day_its_owner_sees() {
    // The web app keeps a due date at the picker's end of day and a start
    // date at its start: 5 December in New York, both ways.
    let end_of_day = TaskDate::new(at("2026-12-06T04:59:59.999Z"), false);
    let start_of_day = TaskDate::new(at("2026-12-05T05:00:00Z"), false);

    assert_eq!(
        end_of_day.fires_at(zone("America/New_York")),
        at("2026-12-05T14:00:00Z")
    );
    assert_eq!(
        start_of_day.fires_at(zone("America/New_York")),
        at("2026-12-05T14:00:00Z")
    );
    // An owner in Tokyo sees New York's late 5 December as 6 December.
    assert_eq!(
        end_of_day.fires_at(zone("Asia/Tokyo")),
        at("2026-12-06T00:00:00Z")
    );
}

#[test]
fn a_whole_day_date_follows_daylight_saving_on_its_day() {
    // 8 March 2026 starts daylight saving time in New York: 9:00 is EDT.
    let date = TaskDate::new(at("2026-03-09T03:59:59.999Z"), false);

    assert_eq!(
        date.fires_at(zone("America/New_York")),
        at("2026-03-08T13:00:00Z")
    );
}

#[test]
fn without_a_zone_a_whole_day_date_fires_at_nine_where_it_was_picked() {
    // End of 5 December in New York (UTC-5).
    assert_eq!(
        TaskDate::new(at("2026-12-06T04:59:59.999Z"), false).fires_at(None),
        at("2026-12-05T14:00:00Z")
    );
    // Start of 5 December in India (UTC+5:30).
    assert_eq!(
        TaskDate::new(at("2026-12-04T18:30:00Z"), false).fires_at(None),
        at("2026-12-05T03:30:00Z")
    );
    // End of 5 December in Hawaii (UTC-10), read as the day before rather
    // than as Kiribati's (UTC+14) next day.
    assert_eq!(
        TaskDate::new(at("2026-12-06T09:59:59.999Z"), false).fires_at(None),
        at("2026-12-05T19:00:00Z")
    );
    // Neither a start nor an end of day anywhere: its day in UTC.
    assert_eq!(
        TaskDate::new(at("2026-12-05T13:07:42Z"), false).fires_at(None),
        at("2026-12-05T09:00:00Z")
    );
}

#[test]
fn a_whole_day_date_wakes_no_later_than_it_fires_and_fires_by_its_latest() {
    let instants = [
        "2026-12-06T04:59:59.999Z",
        "2026-12-05T05:00:00Z",
        "2026-12-04T14:59:59.999Z",
        "2026-12-05T00:00:00Z",
        // Midnight on the day daylight saving time ends in New York.
        "2026-11-01T04:00:00Z",
    ];
    let zones = [
        "Pacific/Kiritimati",
        "Pacific/Pago_Pago",
        "Asia/Kolkata",
        "America/Los_Angeles",
        "America/New_York",
        "Europe/London",
        "UTC",
    ];
    for instant in instants {
        let date = TaskDate::new(at(instant), false);
        for name in zones {
            let fire = date.fires_at(zone(name));
            assert!(date.wake_at() <= fire, "{instant} in {name}");
            assert!(fire <= date.latest_fire(), "{instant} in {name}");
        }
        let fallback = date.fires_at(None);
        assert!(
            date.wake_at() <= fallback && fallback <= date.latest_fire(),
            "{instant}"
        );
    }
}

#[test]
fn a_date_keeps_the_databases_precision() {
    let written = at("2026-12-05T15:30:00.123456789Z");

    assert_eq!(
        TaskDate::new(written, true),
        TaskDate::new(at("2026-12-05T15:30:00.123456Z"), true)
    );
}

#[test]
fn completed_and_canceled_tasks_are_closed() {
    let task = |status_category: Option<TaskStatusCategory>| CurrentTask {
        owner: Owner::Team(Uuid::nil()),
        trashed: false,
        status_category,
        date: None,
    };

    assert!(task(Some(TaskStatusCategory::Completed)).closed());
    assert!(task(Some(TaskStatusCategory::Canceled)).closed());
    assert!(!task(Some(TaskStatusCategory::Started)).closed());
    assert!(!task(Some(TaskStatusCategory::Backlog)).closed());
    assert!(!task(None).closed());
}

#[test]
fn a_firing_has_one_identity_stamped_with_its_moment() {
    let firing = TaskDateFiring {
        task_id: Uuid::from_u128(0xa11ce),
        kind: TaskDateKind::Due,
        minutes_before: 0,
        fire_at: at("2026-12-05T14:00:00Z"),
        owner: Owner::Team(Uuid::nil()),
    };
    let moved = TaskDateFiring {
        fire_at: at("2026-12-05T14:00:00Z") + Duration::minutes(5),
        ..firing.clone()
    };
    let start = TaskDateFiring {
        kind: TaskDateKind::Start,
        ..firing.clone()
    };

    assert_eq!(firing.id(), firing.clone().id());
    assert_ne!(firing.id(), moved.id());
    assert_ne!(firing.id(), start.id());
    assert_eq!(firing.id().get_version_num(), 7);
    let (seconds, _) = firing.id().get_timestamp().expect("v7 timestamp").to_unix();
    assert_eq!(seconds, 1_796_479_200);
}

#[test]
fn a_value_read_back_rounded_is_the_same_date() {
    let written = TaskDate::new(at("2026-12-05T15:30:00.1234567Z"), true);
    let rounded = TaskDate::new(at("2026-12-05T15:30:00.123457Z"), true);
    let moved = TaskDate::new(at("2026-12-05T15:31:00Z"), true);

    assert!(written.same_as(&rounded));
    assert!(!written.same_as(&moved));
    assert!(!written.same_as(&TaskDate::new(written.at(), false)));
}
