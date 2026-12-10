use super::*;
use chrono::TimeZone;

#[test]
fn timed_points_are_valid_and_use_start_inclusive_end_exclusive_membership() {
    let start = Utc.with_ymd_and_hms(2026, 10, 8, 9, 0, 0).unwrap();
    let window = range(start, start + chrono::Duration::hours(1));
    for (offset, included) in [(-1, false), (0, true), (30, true), (60, false)] {
        let point = start + chrono::Duration::minutes(offset);
        let time = EventTime::Timed {
            starts_at: point,
            ends_at: point,
            time_zone: None,
        };
        assert!(time.is_valid());
        assert!(!time.has_positive_duration());
        assert_eq!(time.overlaps(&window), included);
    }
    assert!(
        !EventTime::Timed {
            starts_at: start,
            ends_at: start - chrono::Duration::seconds(1),
            time_zone: None
        }
        .is_valid()
    );
    assert!(
        !EventTime::AllDay {
            start_date: start.date_naive(),
            end_date: start.date_naive()
        }
        .is_valid()
    );
}

fn range(starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> OccurrenceRange {
    OccurrenceRange {
        starts_at,
        ends_at,
        start_date: starts_at.date_naive(),
        end_date: ends_at.date_naive(),
    }
}

#[test]
fn materialized_range_accepts_supported_viewports() {
    let now = Utc.with_ymd_and_hms(2026, 7, 24, 12, 0, 0).unwrap();
    let viewport = range(
        now - chrono::Duration::days(30),
        now + chrono::Duration::days(30),
    );

    assert!(viewport.is_materialized_at(now));
}

#[test]
fn materialized_range_rejects_viewports_outside_the_sync_horizon() {
    let now = Utc.with_ymd_and_hms(2026, 7, 24, 12, 0, 0).unwrap();
    let too_old = range(
        now - chrono::Duration::days(366),
        now - chrono::Duration::days(360),
    );
    let too_far_ahead = range(
        now + chrono::Duration::days(725),
        now + chrono::Duration::days(731),
    );

    assert!(!too_old.is_materialized_at(now));
    assert!(!too_far_ahead.is_materialized_at(now));
}

#[test]
fn sync_plan_extends_only_the_uncovered_tail() {
    let now = Utc.with_ymd_and_hms(2026, 7, 25, 12, 0, 0).unwrap();
    let materialized = OccurrenceRange::historical_sync(now);
    let stored = StoredGoogleCalendar {
        id: Uuid::now_v7(),
        team_ooo_changed: false,
        sync_token: Some("token".to_string()),
        materialized_range: Some(materialized.clone()),
        synced_at: None,
        watch_expires_at: None,
        watch_unsupported_at: None,
    };

    assert_eq!(
        stored.sync_plan(&OccurrenceRange::historical_sync(now)),
        GoogleSyncPlan::Incremental
    );
    assert_eq!(
        stored.sync_plan(&OccurrenceRange::historical_sync(
            now + chrono::Duration::hours(12)
        )),
        GoogleSyncPlan::ExtendTail {
            from: materialized.ends_at,
            from_date: materialized.end_date,
        }
    );

    let more_history = OccurrenceRange {
        starts_at: materialized.starts_at - chrono::Duration::days(1),
        ..materialized.clone()
    };
    assert_eq!(
        stored.sync_plan(&more_history),
        GoogleSyncPlan::FullSnapshot
    );

    let uninitialized = StoredGoogleCalendar {
        id: Uuid::now_v7(),
        team_ooo_changed: false,
        sync_token: None,
        materialized_range: Some(materialized.clone()),
        synced_at: None,
        watch_expires_at: None,
        watch_unsupported_at: None,
    };
    assert_eq!(
        uninitialized.sync_plan(&OccurrenceRange::historical_sync(now)),
        GoogleSyncPlan::FullSnapshot
    );

    let unmaterialized = StoredGoogleCalendar {
        id: Uuid::now_v7(),
        team_ooo_changed: false,
        sync_token: Some("token".to_string()),
        materialized_range: None,
        synced_at: None,
        watch_expires_at: None,
        watch_unsupported_at: None,
    };
    assert_eq!(
        unmaterialized.sync_plan(&OccurrenceRange::historical_sync(now)),
        GoogleSyncPlan::FullSnapshot
    );
}

#[test]
fn watch_renewal_skips_calendars_that_recently_refused_push() {
    let now = Utc.with_ymd_and_hms(2026, 9, 23, 12, 0, 0).unwrap();
    let calendar = StoredGoogleCalendar {
        id: Uuid::now_v7(),
        team_ooo_changed: false,
        sync_token: None,
        materialized_range: None,
        synced_at: None,
        watch_expires_at: None,
        watch_unsupported_at: None,
    };
    assert!(calendar.needs_watch_renewal(now));

    let healthy = StoredGoogleCalendar {
        watch_expires_at: Some(now + chrono::Duration::days(3)),
        ..calendar.clone()
    };
    assert!(!healthy.needs_watch_renewal(now));

    let expiring = StoredGoogleCalendar {
        watch_expires_at: Some(now + chrono::Duration::hours(1)),
        ..calendar.clone()
    };
    assert!(expiring.needs_watch_renewal(now));

    let refused = StoredGoogleCalendar {
        watch_unsupported_at: Some(now - chrono::Duration::days(1)),
        ..calendar.clone()
    };
    assert!(!refused.needs_watch_renewal(now));

    let refusal_aged_out = StoredGoogleCalendar {
        watch_unsupported_at: Some(now - chrono::Duration::days(8)),
        ..calendar
    };
    assert!(refusal_aged_out.needs_watch_renewal(now));
}

#[test]
fn maintenance_horizon_is_stable_within_a_month_and_covers_reads() {
    let early = Utc.with_ymd_and_hms(2026, 7, 2, 8, 0, 0).unwrap();
    let late = Utc.with_ymd_and_hms(2026, 7, 30, 22, 0, 0).unwrap();
    let next_month = Utc.with_ymd_and_hms(2026, 8, 3, 8, 0, 0).unwrap();

    let horizon = OccurrenceRange::maintenance_horizon(early);
    assert_eq!(
        horizon.ends_at,
        OccurrenceRange::maintenance_horizon(late).ends_at
    );
    assert!(horizon.ends_at < OccurrenceRange::maintenance_horizon(next_month).ends_at);

    for now in [early, late, next_month] {
        let horizon = OccurrenceRange::maintenance_horizon(now);
        let readable = OccurrenceRange::historical_sync(now);
        assert!(horizon.starts_at <= readable.starts_at);
        assert!(horizon.start_date <= readable.start_date);
        assert!(horizon.ends_at >= readable.ends_at);
        assert!(horizon.end_date >= readable.end_date);
        assert!(horizon.is_valid_for_backfill());
    }
}

#[test]
fn near_window_is_this_month_and_next_padded_by_a_day_inside_the_horizon() {
    for (now, starts_at, ends_at) in [
        (
            Utc.with_ymd_and_hms(2026, 11, 17, 11, 11, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 10, 31, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2027, 1, 2, 0, 0, 0).unwrap(),
        ),
        (
            Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2027, 2, 2, 0, 0, 0).unwrap(),
        ),
        (
            Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 31, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2027, 3, 2, 0, 0, 0).unwrap(),
        ),
    ] {
        let near = OccurrenceRange::near_window(now);
        assert_eq!((near.starts_at, near.ends_at), (starts_at, ends_at));
        assert_eq!(
            (near.start_date, near.end_date),
            (starts_at.date_naive(), ends_at.date_naive())
        );
        let horizon = OccurrenceRange::maintenance_horizon(now);
        assert!(horizon.starts_at < near.starts_at && near.ends_at < horizon.ends_at);
    }
}

#[test]
fn event_time_serializes_nested_fields_as_camel_case() {
    let starts_at = Utc.with_ymd_and_hms(2026, 7, 24, 12, 0, 0).unwrap();
    let ends_at = Utc.with_ymd_and_hms(2026, 7, 24, 13, 0, 0).unwrap();

    let value = serde_json::to_value(EventTime::Timed {
        starts_at,
        ends_at,
        time_zone: Some("America/New_York".to_owned()),
    })
    .unwrap();

    assert_eq!(value["kind"], "timed");
    assert_eq!(value["startsAt"], "2026-07-24T12:00:00Z");
    assert_eq!(value["endsAt"], "2026-07-24T13:00:00Z");
    assert_eq!(value["timeZone"], "America/New_York");
    assert!(value.get("starts_at").is_none());
}

#[test]
fn default_reminders_stay_out_of_serialized_projections() {
    let starts_at = Utc.with_ymd_and_hms(2026, 8, 10, 14, 0, 0).unwrap();
    let mut event = CalendarEvent {
        id: uuid::Uuid::now_v7(),
        owner_id: "macro|projection@example.com".to_string(),
        ical_uid: "projection@example.com".to_string(),
        calendar_id: None,
        sources: Vec::new(),
        title: "Projection".to_string(),
        description: None,
        location: None,
        status: EventStatus::Confirmed,
        visibility: EventVisibility::Default,
        transparency: EventTransparency::Opaque,
        event_type: EventType::Default,
        time: EventTime::Timed {
            starts_at,
            ends_at: starts_at + chrono::Duration::hours(1),
            time_zone: None,
        },
        recurrence_lines: Vec::new(),
        organizer_email: None,
        organizer_name: None,
        creator_email: None,
        creator_name: None,
        color_id: None,
        conference_url: None,
        conference_provider: None,
        sequence: 0,
        is_read_only: false,
        attendees: Vec::new(),
        reminders: EventReminders::default(),
        guest_policy: GuestPolicy::default(),
        is_snapshot: false,
        viewer_can: ViewerCapabilities::NONE,
        created_at: starts_at,
        updated_at: starts_at,
    };

    // Projections stored before reminders were modeled have no `reminders`
    // key. Serializing the default as nothing keeps them comparing equal to
    // fresh normalizations, so full snapshots stay no-ops. The same holds
    // for creator fields and the event type added later.
    let serialized = serde_json::to_value(&event).unwrap();
    assert!(serialized.get("reminders").is_none());
    assert!(serialized.get("creatorEmail").is_none());
    assert!(serialized.get("creatorName").is_none());
    assert!(serialized.get("colorId").is_none());
    assert!(serialized.get("eventType").is_none());
    assert!(serialized.get("sources").is_none());
    // Every event response carries the guest policy and the viewer's
    // capabilities, defaults included; source projections strip both.
    assert_eq!(
        serialized["guestPolicy"],
        serde_json::json!({
            "canModify": false,
            "canInviteOthers": true,
            "canSeeOtherGuests": true
        })
    );
    assert_eq!(serialized["viewerCan"]["inviteGuests"], false);
    let mut legacy = serialized;
    let fields = legacy.as_object_mut().unwrap();
    fields.remove("guestPolicy");
    fields.remove("viewerCan");
    let legacy: CalendarEvent = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.reminders, EventReminders::default());
    assert_eq!(legacy.event_type, EventType::Default);
    assert_eq!(legacy.guest_policy, GuestPolicy::default());
    assert_eq!(legacy.viewer_can, ViewerCapabilities::NONE);

    event.event_type = EventType::WorkingLocation;
    let serialized = serde_json::to_value(&event).unwrap();
    assert_eq!(serialized["eventType"], "working_location");
    let status_event: CalendarEvent = serde_json::from_value(serialized).unwrap();
    assert_eq!(status_event.event_type, EventType::WorkingLocation);
    event.event_type = EventType::Default;

    event.reminders = EventReminders {
        use_default: false,
        overrides: vec![EventReminderOverride {
            method: REMINDER_METHOD_POPUP.to_string(),
            minutes: 10,
        }],
    };
    let serialized = serde_json::to_value(&event).unwrap();
    assert_eq!(serialized["reminders"]["useDefault"], false);
    let explicit: CalendarEvent = serde_json::from_value(serialized).unwrap();
    assert_eq!(explicit.reminders, event.reminders);
}

#[test]
fn popup_minutes_resolve_defaults_and_deduplicate() {
    let defaults = vec![
        EventReminderOverride {
            method: REMINDER_METHOD_POPUP.to_string(),
            minutes: 30,
        },
        EventReminderOverride {
            method: REMINDER_METHOD_EMAIL.to_string(),
            minutes: 60,
        },
    ];

    assert_eq!(EventReminders::default().popup_minutes(&defaults), vec![30]);

    let explicit = EventReminders {
        use_default: false,
        overrides: vec![
            EventReminderOverride {
                method: REMINDER_METHOD_POPUP.to_string(),
                minutes: 10,
            },
            EventReminderOverride {
                method: REMINDER_METHOD_POPUP.to_string(),
                minutes: 10,
            },
            EventReminderOverride {
                method: REMINDER_METHOD_EMAIL.to_string(),
                minutes: 5,
            },
        ],
    };
    assert_eq!(explicit.popup_minutes(&defaults), vec![10]);
    assert_eq!(
        EventReminders {
            use_default: false,
            overrides: Vec::new(),
        }
        .popup_minutes(&defaults),
        Vec::<u32>::new(),
        "explicitly no reminders resolves to nothing even with defaults"
    );
}

#[test]
fn a_mentioned_copy_reads_as_a_snapshot_an_invitation_or_an_event() {
    use CalendarMentionViewerCopy::{Event, Invitation, Snapshot};
    // (is_snapshot, inbox organizes, inbox attends)
    for (facts, expected) in [
        ((true, false, true), Snapshot),
        ((true, true, true), Snapshot),
        ((false, false, true), Invitation),
        ((false, true, true), Event),
        ((false, true, false), Event),
        ((false, false, false), Event),
    ] {
        assert_eq!(
            CalendarMentionViewerCopy::classify(facts.0, facts.1, facts.2),
            expected,
            "{facts:?}"
        );
    }
}

#[test]
fn a_calendar_listing_without_the_availability_setting_counts_it() {
    let calendar = VisibleCalendar {
        id: Uuid::from_u128(1),
        email_link_id: Uuid::from_u128(2),
        email_address: "host@example.com".into(),
        name: "Coworker".into(),
        color: None,
        custom_color: None,
        is_primary: false,
        is_writable: false,
        is_subscription: false,
        contributes_to_availability: false,
        sync_error: None,
        provider: CalendarProvider::Google,
        capabilities: CalendarCapabilities::google(),
        default_reminders: Vec::new(),
    };
    let mut listed = serde_json::to_value(&calendar).unwrap();
    listed
        .as_object_mut()
        .unwrap()
        .remove("contributesToAvailability");
    let read: VisibleCalendar = serde_json::from_value(listed).unwrap();
    assert!(read.contributes_to_availability);
}

/// The id suffix of a calendar a person creates in Google.
const GOOGLE_CREATED_CALENDAR_SUFFIX: &str = "@group.calendar.google.com";

#[test]
fn google_lists_its_system_calendars_and_calendars_added_by_url_as_subscriptions() {
    for subscription in [
        format!("en.usa#holiday{GOOGLE_SYSTEM_CALENDAR_SUFFIX}"),
        format!("addressbook#contacts{GOOGLE_SYSTEM_CALENDAR_SUFFIX}"),
        format!("8c1f0e4ab52d4b0b9d6fd1e5c3a7b210{GOOGLE_CALENDAR_ADDED_BY_URL_SUFFIX}"),
    ] {
        assert!(is_google_subscription(&subscription), "{subscription}");
    }
    for maintained in [
        "olivia@example.com".to_string(),
        "ada@example.com".to_string(),
        format!("c_1a2b3c4d5e6f{GOOGLE_CREATED_CALENDAR_SUFFIX}"),
        "AAMkAGI2TG93AAA=".to_string(),
    ] {
        assert!(!is_google_subscription(&maintained), "{maintained}");
    }
}

#[test]
fn occurrence_color_id_replaces_or_clears_series_color_across_copies() {
    let starts_at = Utc.with_ymd_and_hms(2026, 8, 10, 14, 0, 0).unwrap();
    let calendar_id = Uuid::now_v7();
    let mut event = CalendarEvent {
        id: Uuid::now_v7(),
        owner_id: "macro|user@example.com".to_string(),
        ical_uid: "series@example.com".to_string(),
        calendar_id: Some(calendar_id),
        sources: vec![CalendarEventSourceContent {
            calendar_id,
            title: "Routine".to_string(),
            description: None,
            location: None,
            event_type: EventType::Default,
            visibility: EventVisibility::Default,
            transparency: EventTransparency::Opaque,
            is_read_only: false,
            reminders: EventReminders::default(),
            creator_email: None,
            creator_name: None,
            color_id: Some("1".to_string()),
        }],
        title: "Routine".to_string(),
        description: None,
        location: None,
        status: EventStatus::Confirmed,
        visibility: EventVisibility::Default,
        transparency: EventTransparency::Opaque,
        event_type: EventType::Default,
        time: EventTime::Timed {
            starts_at,
            ends_at: starts_at + chrono::Duration::hours(1),
            time_zone: None,
        },
        recurrence_lines: vec!["RRULE:FREQ=DAILY".to_string()],
        organizer_email: None,
        organizer_name: None,
        creator_email: None,
        creator_name: None,
        color_id: Some("1".to_string()),
        conference_url: None,
        conference_provider: None,
        sequence: 0,
        is_read_only: false,
        attendees: Vec::new(),
        reminders: EventReminders::default(),
        guest_policy: GuestPolicy::default(),
        is_snapshot: false,
        viewer_can: ViewerCapabilities::NONE,
        created_at: starts_at,
        updated_at: starts_at,
    };

    let mut inherited = event.clone();
    inherited.apply_occurrence_content(OccurrenceContent::default());
    assert_eq!(inherited.color_id.as_deref(), Some("1"));
    assert_eq!(inherited.sources[0].color_id.as_deref(), Some("1"));

    let mut recolored = event.clone();
    recolored.apply_occurrence_content(OccurrenceContent {
        color_id: Some("11"),
        ..OccurrenceContent::default()
    });
    assert_eq!(recolored.color_id.as_deref(), Some("11"));
    assert_eq!(recolored.sources[0].color_id.as_deref(), Some("11"));

    event.apply_occurrence_content(OccurrenceContent {
        color_id: Some(""),
        ..OccurrenceContent::default()
    });
    assert_eq!(event.color_id, None);
    assert_eq!(event.sources[0].color_id, None);
}
