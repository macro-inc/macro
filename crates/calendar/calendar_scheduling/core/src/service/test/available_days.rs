use super::*;
use chrono::TimeZone;

/// The same hours on each listed weekday (0 is Sunday) and none on the others.
fn weekly(days: &[u8], start: &str, end: &str) -> Vec<WeeklyDay> {
    (0..7)
        .map(|day| WeeklyDay {
            day,
            windows: if days.contains(&day) {
                vec![TimeWindow {
                    start: start.into(),
                    end: end.into(),
                }]
            } else {
                vec![]
            },
        })
        .collect()
}

#[tokio::test]
async fn only_the_schedules_weekdays_have_times_from_one_busy_read() {
    let calendar = Arc::new(Calendar::default());
    let service = TestService::new(Arc::new(Memory::default()), calendar.clone(), Members);
    let mut p = profile(None);
    p.schedules[0].weekly = weekly(&[1, 2, 3, 4], "09:00", "17:00");
    p.event_types[0].horizon_days = 365;
    let p = service.save("admin", None, p).await.unwrap();

    let available = service
        .available_days_at(
            p.id,
            p.event_types[0].id,
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            chrono_tz::UTC,
            Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        available.days,
        [
            1, 2, 3, 7, 8, 9, 10, 14, 15, 16, 17, 21, 22, 23, 24, 28, 29, 30, 31
        ]
        .map(|day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap())
    );
    assert_eq!(calendar.busy_inboxes.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn days_before_the_notice_and_after_the_horizon_have_no_times() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let mut p = profile(None);
    p.event_types[0].notice_minutes = 2 * 24 * 60;
    p.event_types[0].horizon_days = 10;
    let p = service.save("admin", None, p).await.unwrap();

    let available = service
        .available_days_at(
            p.id,
            p.event_types[0].id,
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            chrono_tz::UTC,
            Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        available.days,
        [3, 4, 5, 6, 7, 8, 9, 10, 11].map(|day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap())
    );
    assert_eq!(
        available.bookable_through,
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()
    );
}

#[tokio::test]
async fn one_busy_host_closes_a_collective_day_but_not_a_round_robin_one() {
    let calendar = Arc::new(Calendar::default());
    let service = TestService::new(Arc::new(Memory::default()), calendar.clone(), Members);
    let team = Uuid::now_v7();
    let mut p = profile(Some(team));
    p.event_types[0].mode = SchedulingMode::Collective;
    let p = service.save("admin", Some(team), p).await.unwrap();
    calendar.busy.lock().unwrap().push(BusyRange {
        host: "member".into(),
        start: Utc.with_ymd_and_hms(2026, 12, 2, 0, 0, 0).unwrap(),
        end: Utc.with_ymd_and_hms(2026, 12, 3, 0, 0, 0).unwrap(),
    });
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap();
    let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let to = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();

    let collective = service
        .available_days_at(p.id, p.event_types[0].id, from, to, chrono_tz::UTC, now)
        .await
        .unwrap();
    assert_eq!(
        collective.days,
        [1, 3, 4].map(|day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap())
    );

    let mut round_robin = p;
    round_robin.event_types[0].mode = SchedulingMode::RoundRobin;
    let p = service
        .save("admin", Some(team), round_robin)
        .await
        .unwrap();
    let round_robin = service
        .available_days_at(p.id, p.event_types[0].id, from, to, chrono_tz::UTC, now)
        .await
        .unwrap();
    assert_eq!(
        round_robin.days,
        [1, 2, 3, 4].map(|day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap())
    );
}

#[tokio::test]
async fn a_hosts_morning_falls_on_the_visitors_own_dates() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let mut p = profile(None);
    p.schedules[0].time_zone = chrono_tz::America::New_York;
    p.schedules[0].weekly = weekly(&[1], "09:00", "12:00");
    p.event_types[0].horizon_days = 365;
    let p = service.save("admin", None, p).await.unwrap();

    // New York's Monday 9:00 to 12:00 is 23:00 Monday to 2:00 Tuesday in
    // Tokyo, so each Monday gives Tokyo a Monday and a Tuesday; November
    // 30th's later times reach Tokyo's December 1st.
    let available = service
        .available_days_at(
            p.id,
            p.event_types[0].id,
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            chrono_tz::Asia::Tokyo,
            Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        available.days,
        [1, 7, 8, 14, 15, 21, 22, 28, 29]
            .map(|day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap())
    );
}

#[tokio::test]
async fn a_daylight_saving_change_moves_the_days_with_it() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let mut p = profile(None);
    p.schedules[0].time_zone = chrono_tz::America::New_York;
    p.schedules[0].weekly = weekly(&[3], "19:00", "20:00");
    p.event_types[0].horizon_days = 365;
    let p = service.save("admin", None, p).await.unwrap();

    // Wednesday 19:00 in New York is Thursday 0:00 UTC until clocks go
    // forward on March 14th, and Wednesday 23:00 UTC after.
    let available = service
        .available_days_at(
            p.id,
            p.event_types[0].id,
            NaiveDate::from_ymd_opt(2027, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2027, 3, 31).unwrap(),
            chrono_tz::UTC,
            Utc.with_ymd_and_hms(2027, 2, 28, 0, 0, 0).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        available.days,
        [4, 11, 17, 24, 31].map(|day| NaiveDate::from_ymd_opt(2027, 3, day).unwrap())
    );
}

#[tokio::test]
async fn a_day_at_its_booking_limit_has_no_times() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let mut p = profile(None);
    p.event_types[0].daily_limit = Some(1);
    let p = service.save("admin", None, p).await.unwrap();
    let booked = request();
    service
        .book(p.id, p.event_types[0].id, booked.clone())
        .await
        .unwrap();
    let booked_day = booked.starts_at.date_naive();

    let available = service
        .available_days_at(
            p.id,
            p.event_types[0].id,
            booked_day - Duration::days(1),
            booked_day + Duration::days(1),
            chrono_tz::UTC,
            Utc::now(),
        )
        .await
        .unwrap();

    assert_eq!(
        available.days,
        [
            booked_day - Duration::days(1),
            booked_day + Duration::days(1)
        ]
    );
}
