use super::*;

mod all_day;
mod held_occurrences;
mod import;
mod points;
mod truncate;

#[test]
fn calendar_access_role_is_reflected_on_mapped_events() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-event",
        "iCalUID": "readonly@example.com",
        "summary": "Read-only calendar",
        "start": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T15:00:00Z", "timeZone": "UTC"},
        "created": "2026-07-20T14:00:00Z",
        "updated": "2026-07-21T14:00:00Z"
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-07-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
    };

    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("reader".to_owned()),
        owner_id: "macro|readonly@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: true,
        range,
    };
    let upsert = map_upsert(&target, master, Vec::new(), Vec::new()).unwrap();

    assert!(upsert.event.is_read_only);
    let source = upsert.source.details();
    assert_eq!(source.observed_access_role.as_deref(), Some("reader"));
    assert_eq!(source.account_id, target.account_id);
    assert_eq!(source.calendar_id, target.calendar_id);
    assert_eq!(source.email_link_id, target.email_link_id);
}

#[test]
fn guest_permissions_default_when_omitted_and_raw_payload_keeps_unmapped_fields() {
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|guest@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range: OccurrenceRange {
            starts_at: DateTime::parse_from_rfc3339("2026-10-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-11-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            start_date: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
        },
    };
    let event = |permissions: serde_json::Value| -> GoogleEvent {
        let mut value = serde_json::json!({
            "id": "provider-event",
            "iCalUID": "planning@example.com",
            "summary": "Planning",
            "start": {"dateTime": "2026-10-22T17:00:00Z"},
            "end": {"dateTime": "2026-10-22T18:00:00Z"},
            "htmlLink": "https://calendar.google.com/event?eid=abc",
            "attendeesOmitted": false
        });
        value
            .as_object_mut()
            .unwrap()
            .extend(permissions.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    };

    let defaults = map_upsert(
        &target,
        event(serde_json::json!({})),
        Vec::new(),
        Vec::new(),
    )
    .unwrap();
    let locked = map_upsert(
        &target,
        event(serde_json::json!({
            "guestsCanModify": true,
            "guestsCanInviteOthers": false,
            "guestsCanSeeOtherGuests": false
        })),
        Vec::new(),
        Vec::new(),
    )
    .unwrap();

    assert_eq!(
        defaults.event.guest_policy,
        GuestPolicy {
            can_modify: false,
            can_invite_others: true,
            can_see_other_guests: true,
        }
    );
    assert_eq!(
        locked.event.guest_policy,
        GuestPolicy {
            can_modify: true,
            can_invite_others: false,
            can_see_other_guests: false,
        }
    );
    let raw = &locked.source.details().raw_payload;
    assert_eq!(raw["htmlLink"], "https://calendar.google.com/event?eid=abc");
    assert_eq!(raw["attendeesOmitted"], false);
    assert_eq!(raw["guestsCanInviteOthers"], false);
    assert!(
        defaults
            .source
            .details()
            .raw_payload
            .get("guestsCanInviteOthers")
            .is_none(),
        "an omitted switch stays omitted in the raw payload"
    );
}

#[test]
fn event_type_is_mapped_with_an_unknown_fallback() {
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-09-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|office@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };
    let master = |event_type: Option<&str>| -> GoogleEvent {
        let mut value = serde_json::json!({
            "id": "provider-event",
            "iCalUID": "office@example.com",
            "summary": "Office",
            "start": {"date": "2026-08-26"},
            "end": {"date": "2026-08-27"},
            "created": "2026-08-01T00:00:00Z",
            "updated": "2026-08-01T00:00:00Z"
        });
        if let Some(event_type) = event_type {
            value["eventType"] = event_type.into();
        }
        serde_json::from_value(value).unwrap()
    };

    for (provider, expected) in [
        (None, EventType::Default),
        (Some("default"), EventType::Default),
        (Some("workingLocation"), EventType::WorkingLocation),
        (Some("outOfOffice"), EventType::OutOfOffice),
        (Some("focusTime"), EventType::FocusTime),
        (Some("birthday"), EventType::Birthday),
        (Some("fromGmail"), EventType::FromGmail),
        (Some("someFutureType"), EventType::Default),
    ] {
        let upsert = map_upsert(&target, master(provider), Vec::new(), Vec::new()).unwrap();
        assert_eq!(upsert.event.event_type, expected, "provider {provider:?}");
    }
}

#[test]
fn color_id_is_mapped_on_events_and_recurring_exceptions() {
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-09-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|colors@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "series-master",
        "iCalUID": "routine@example.com",
        "summary": "Routine",
        "colorId": "1",
        "recurrence": ["RRULE:FREQ=DAILY;COUNT=3"],
        "start": {"dateTime": "2026-08-10T13:00:00Z"},
        "end": {"dateTime": "2026-08-10T14:00:00Z"}
    }))
    .unwrap();
    let moved_same_color: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "series-master_20260810T130000Z",
        "recurringEventId": "series-master",
        "iCalUID": "routine@example.com",
        "summary": "Routine",
        "colorId": "1",
        "originalStartTime": {"dateTime": "2026-08-10T13:00:00Z"},
        "start": {"dateTime": "2026-08-10T13:30:00Z"},
        "end": {"dateTime": "2026-08-10T14:30:00Z"}
    }))
    .unwrap();
    let recolored: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "series-master_20260811T130000Z",
        "recurringEventId": "series-master",
        "iCalUID": "routine@example.com",
        "summary": "Follow-up",
        "colorId": "11",
        "originalStartTime": {"dateTime": "2026-08-11T13:00:00Z"},
        "start": {"dateTime": "2026-08-11T13:00:00Z"},
        "end": {"dateTime": "2026-08-11T14:00:00Z"}
    }))
    .unwrap();
    let cleared_to_calendar: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "series-master_20260812T130000Z",
        "recurringEventId": "series-master",
        "iCalUID": "routine@example.com",
        "summary": "Routine",
        "originalStartTime": {"dateTime": "2026-08-12T13:00:00Z"},
        "start": {"dateTime": "2026-08-12T13:00:00Z"},
        "end": {"dateTime": "2026-08-12T14:00:00Z"}
    }))
    .unwrap();

    let upsert = map_upsert(
        &target,
        master,
        vec![
            moved_same_color.clone(),
            recolored.clone(),
            cleared_to_calendar.clone(),
        ],
        vec![moved_same_color, recolored, cleared_to_calendar],
    )
    .unwrap();

    assert_eq!(upsert.event.color_id.as_deref(), Some("1"));
    assert_eq!(upsert.source.details().raw_payload["colorId"], "1");
    assert_eq!(
        upsert
            .overrides
            .iter()
            .map(|item| item.color_id.as_deref())
            .collect::<Vec<_>>(),
        vec![None, Some("11"), Some("")]
    );
}

#[test]
fn creator_is_mapped_separately_from_the_organizer() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-event",
        "iCalUID": "created@example.com",
        "summary": "On someone else's calendar",
        "start": {"dateTime": "2026-08-27T19:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-08-27T20:45:00Z", "timeZone": "UTC"},
        "organizer": {"email": "jackson@example.com", "displayName": "Jackson Kustec"},
        "creator": {"email": "teo@example.com", "displayName": "Teo Nys"},
        "created": "2026-08-27T01:00:00Z",
        "updated": "2026-08-27T01:00:00Z"
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-09-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|jackson@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };

    let upsert = map_upsert(&target, master, Vec::new(), Vec::new()).unwrap();

    assert_eq!(
        upsert.event.organizer_email.as_deref(),
        Some("jackson@example.com")
    );
    assert_eq!(
        upsert.event.organizer_name.as_deref(),
        Some("Jackson Kustec")
    );
    assert_eq!(
        upsert.event.creator_email.as_deref(),
        Some("teo@example.com")
    );
    assert_eq!(upsert.event.creator_name.as_deref(), Some("Teo Nys"));
}

#[test]
fn malformed_recurring_instance_does_not_overstate_snapshot_coverage() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master",
        "iCalUID": "recurring@example.com",
        "summary": "Recurring calendar event",
        "start": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T15:00:00Z", "timeZone": "UTC"},
        "recurrence": ["RRULE:FREQ=DAILY"],
        "created": "2026-07-20T14:00:00Z",
        "updated": "2026-07-21T14:00:00Z"
    }))
    .unwrap();
    let malformed_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-instance",
        "iCalUID": "recurring@example.com",
        "recurringEventId": "provider-master",
        "originalStartTime": {"dateTime": "2026-07-24T14:00:00Z"},
        "start": {"dateTime": "2026-07-24T14:00:00Z"}
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-07-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|recurring@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };

    assert!(
        map_upsert(
            &target,
            master.clone(),
            Vec::new(),
            vec![malformed_instance.clone()]
        )
        .is_err()
    );
    assert!(
        map_upsert(
            &target,
            master.clone(),
            vec![malformed_instance.clone()],
            Vec::new()
        )
        .is_err(),
        "an invalid exception cannot disappear from a complete snapshot"
    );

    let mut invalid_interval = malformed_instance.clone();
    invalid_interval.end = Some(GoogleEventDateTime {
        date_time: Some("2026-07-24T13:00:00Z".to_owned()),
        date: None,
        time_zone: None,
    });
    assert!(map_upsert(&target, master.clone(), Vec::new(), vec![invalid_interval]).is_err());

    let mut missing_identity = malformed_instance.clone();
    missing_identity.end = master.end.clone();
    missing_identity.original_start_time = None;
    assert!(map_upsert(&target, master.clone(), Vec::new(), vec![missing_identity]).is_err());

    let mut tombstone = malformed_instance;
    tombstone.status = Some("cancelled".to_owned());
    let upsert = map_upsert(&target, master, vec![tombstone.clone()], vec![tombstone]).unwrap();
    assert!(
        upsert.occurrences.is_empty(),
        "cancelled tombstones need no end time"
    );
}

/// Google's `instances` feed can return two entries that resolve to the same
/// occurrence key — a moved exception whose original start still lands on the
/// series slot, a pagination overlap, a DST boundary. Both would collide on
/// the `(event_id, occurrence_key)` primary key and wedge the whole backfill,
/// so the mapper collapses them and keeps the live instance over a cancelled
/// tombstone.
#[test]
fn duplicate_instances_collapse_to_one_live_occurrence() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master",
        "iCalUID": "recurring@example.com",
        "summary": "Recurring calendar event",
        "start": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T15:00:00Z", "timeZone": "UTC"},
        "recurrence": ["RRULE:FREQ=DAILY"],
        "created": "2026-07-20T14:00:00Z",
        "updated": "2026-07-21T14:00:00Z"
    }))
    .unwrap();
    let cancelled_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master_20260724T140000Z",
        "iCalUID": "recurring@example.com",
        "recurringEventId": "provider-master",
        "originalStartTime": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "start": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T15:00:00Z", "timeZone": "UTC"},
        "status": "cancelled"
    }))
    .unwrap();
    let moved_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master_20260724T140000Z",
        "iCalUID": "recurring@example.com",
        "recurringEventId": "provider-master",
        "originalStartTime": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "start": {"dateTime": "2026-07-24T16:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T17:00:00Z", "timeZone": "UTC"},
        "status": "confirmed"
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-07-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|recurring@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };

    // The tombstone is fed first so the live instance must win by replacement,
    // not merely by arriving first.
    let upsert = map_upsert(
        &target,
        master,
        Vec::new(),
        vec![cancelled_instance, moved_instance],
    )
    .unwrap();

    assert_eq!(upsert.occurrences.len(), 1);
    let occurrence = &upsert.occurrences[0];
    assert_eq!(occurrence.occurrence_key, "2026-07-24T14:00:00+00:00");
    assert!(
        !occurrence.is_cancelled,
        "the live instance must survive the collapse"
    );
    assert_eq!(
        occurrence.time,
        EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339("2026-07-24T16:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-07-24T17:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            time_zone: Some("UTC".to_string()),
        },
        "the surviving row keeps the live instance's own time"
    );
}

#[test]
fn malformed_master_rejects_snapshot_and_incremental_batch_until_repaired() {
    let valid: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "valid-provider-event",
        "iCalUID": "valid@example.com",
        "start": {"dateTime": "2026-07-24T14:00:00Z"},
        "end": {"dateTime": "2026-07-24T15:00:00Z"}
    }))
    .unwrap();
    let malformed: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "malformed-provider-event",
        "iCalUID": "malformed@example.com",
        "start": {"dateTime": "2026-07-24T14:00:00Z"}
    }))
    .unwrap();
    let starts_at = DateTime::parse_from_rfc3339("2026-07-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let ends_at = DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|quarantine@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range: OccurrenceRange {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        },
    };

    assert!(map_snapshot(&target, vec![valid.clone(), malformed.clone()], Vec::new()).is_err());
    let result = prepare_change_feed(&target, vec![valid.clone(), malformed.clone()]);
    assert!(matches!(result, Err(error) if error.kind() == CalendarProviderErrorKind::Transient));

    let mut repaired = malformed;
    repaired.end = valid.end.clone();
    let mapped = map_snapshot(&target, vec![valid.clone(), repaired.clone()], Vec::new()).unwrap();
    assert_eq!(mapped.upserts.len(), 2);

    let mut orphan = valid.clone();
    orphan.recurring_event_id = Some("unreturned-master".to_owned());
    orphan.original_start_time = orphan.start.clone();
    assert!(map_snapshot(&target, vec![orphan.clone()], Vec::new()).is_err());
    orphan.start.as_mut().unwrap().date_time =
        Some((target.range.ends_at + chrono::Duration::hours(1)).to_rfc3339());
    orphan.end.as_mut().unwrap().date_time =
        Some((target.range.ends_at + chrono::Duration::hours(2)).to_rfc3339());
    let outside = map_snapshot(&target, vec![orphan], Vec::new()).unwrap();
    assert!(
        outside.upserts.is_empty(),
        "an exception moved outside the window needs no in-window occurrence"
    );

    let applied = prepare_change_feed(&target, vec![valid, repaired]).unwrap();
    assert_eq!(applied.upserts.len(), 2);
}

#[test]
fn quota_forbidden_response_is_retryable() {
    let error = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::FORBIDDEN,
        r#"{"error":{"message":"Quota exceeded","errors":[{"reason":"userRateLimitExceeded"}]}}"#,
    );

    assert_eq!(error.kind(), CalendarProviderErrorKind::Transient);
}

#[test]
fn push_unsupported_watch_is_classified_apart_from_other_rejections() {
    let error = provider_response_error(
        GoogleRequestKind::Mutation,
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Push notifications are not supported by this resource.","errors":[{"domain":"global","reason":"pushNotSupportedForRequestedResource","message":"Push notifications are not supported by this resource."}]}}"#,
    );
    assert_eq!(error.kind(), CalendarProviderErrorKind::PushUnsupported);

    let other = provider_response_error(
        GoogleRequestKind::Mutation,
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Invalid channel","errors":[{"reason":"invalid"}]}}"#,
    );
    assert_eq!(other.kind(), CalendarProviderErrorKind::Permanent);
}

#[test]
fn insufficient_permissions_require_reauthorization() {
    let error = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::FORBIDDEN,
        r#"{"error":{"message":"Insufficient Permission","errors":[{"reason":"insufficientPermissions"}]}}"#,
    );

    assert_eq!(error.kind(), CalendarProviderErrorKind::ReauthRequired);
}

#[test]
fn expired_sync_token_requests_a_full_resync() {
    let error = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::GONE,
        r#"{"error":{"message":"Sync token is no longer valid","errors":[{"reason":"fullSyncRequired"}]}}"#,
    );

    assert_eq!(error.kind(), CalendarProviderErrorKind::SyncTokenExpired);
}

#[test]
fn rejected_access_token_is_retryable_with_a_fresh_token() {
    let error = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::UNAUTHORIZED,
        r#"{"error":{"message":"Invalid Credentials","errors":[{"reason":"authError"}]}}"#,
    );

    assert_eq!(error.kind(), CalendarProviderErrorKind::Transient);
}

#[test]
fn unrelated_forbidden_mutation_is_permanent() {
    let error = provider_response_error(
        GoogleRequestKind::Mutation,
        StatusCode::FORBIDDEN,
        r#"{"error":{"message":"Forbidden","errors":[{"reason":"forbidden"}]}}"#,
    );

    assert_eq!(error.kind(), CalendarProviderErrorKind::Permanent);
}

#[test]
fn undocumented_precondition_failure_is_retryable() {
    // We never send an If-Match, so a 412 is retryable for mutations too.
    for kind in [GoogleRequestKind::Read, GoogleRequestKind::Mutation] {
        let error = provider_response_error(
            kind,
            StatusCode::PRECONDITION_FAILED,
            r#"{"error":{"message":"Precondition check failed."}}"#,
        );

        assert_eq!(error.kind(), CalendarProviderErrorKind::Transient);
    }
}

#[test]
fn unknown_client_errors_are_retryable_on_reads_but_permanent_on_mutations() {
    let read = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::CONFLICT,
        r#"{"error":{"message":"Conflict"}}"#,
    );
    assert_eq!(read.kind(), CalendarProviderErrorKind::Transient);

    let mutation = provider_response_error(
        GoogleRequestKind::Mutation,
        StatusCode::CONFLICT,
        r#"{"error":{"message":"Conflict"}}"#,
    );
    assert_eq!(mutation.kind(), CalendarProviderErrorKind::Permanent);
}

/// The calendar list has no per-calendar isolation to bound a deterministic
/// failure, so an unknown 4xx there stays terminal like a mutation, while the
/// undocumented 412 is still retried at account scope.
#[test]
fn unknown_client_errors_on_the_account_read_stay_permanent() {
    let forbidden = provider_response_error(
        GoogleRequestKind::AccountRead,
        StatusCode::FORBIDDEN,
        r#"{"error":{"message":"Forbidden","errors":[{"reason":"forbidden"}]}}"#,
    );
    assert_eq!(forbidden.kind(), CalendarProviderErrorKind::Permanent);

    let precondition = provider_response_error(
        GoogleRequestKind::AccountRead,
        StatusCode::PRECONDITION_FAILED,
        r#"{"error":{"message":"Precondition check failed."}}"#,
    );
    assert_eq!(precondition.kind(), CalendarProviderErrorKind::Transient);
}

#[test]
fn provider_error_keeps_google_reason_strings() {
    let error = provider_response_error(
        GoogleRequestKind::Read,
        StatusCode::FORBIDDEN,
        r#"{"error":{"message":"Forbidden","errors":[{"reason":"variableTermLimitExceeded"}]}}"#,
    );

    let rendered = error.to_string();
    assert!(rendered.contains("Forbidden"), "{rendered}");
    assert!(rendered.contains("variableTermLimitExceeded"), "{rendered}");
}

#[test]
fn readback_failures_after_a_write_are_never_retryable() {
    // A retry of the outer mutation would re-apply the write (a duplicate
    // POST, re-notified guests), so a retryable readback failure is demoted.
    for kind in [
        CalendarProviderErrorKind::Transient,
        CalendarProviderErrorKind::SyncTokenExpired,
    ] {
        let demoted = non_retryable_after_write(CalendarProviderError::new(kind, "Conflict"));
        assert_eq!(demoted.kind(), CalendarProviderErrorKind::Permanent);
        assert!(
            demoted.message().contains("Conflict"),
            "{}",
            demoted.message()
        );
    }

    // Kinds a retry would not help pass through untouched.
    for kind in [
        CalendarProviderErrorKind::Permanent,
        CalendarProviderErrorKind::ReauthRequired,
    ] {
        let kept = non_retryable_after_write(CalendarProviderError::new(kind, "kept"));
        assert_eq!(kept.kind(), kind);
        assert_eq!(kept.message(), "kept");
    }
}

#[test]
fn cancelled_single_events_become_tombstones() {
    let cancelled: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "gone-event",
        "status": "cancelled"
    }))
    .unwrap();

    let classified = classify_changes(vec![cancelled]);

    assert!(
        classified
            .tombstoned_provider_event_ids
            .contains("gone-event")
    );
    assert!(classified.refresh_masters.is_empty());
    assert!(classified.single_upserts.is_empty());
}

#[test]
fn exception_changes_refresh_their_series() {
    let cancelled_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "master_20260724T140000Z",
        "status": "cancelled",
        "recurringEventId": "master",
        "originalStartTime": {"dateTime": "2026-07-24T14:00:00Z"}
    }))
    .unwrap();
    let modified_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "other_20260725T140000Z",
        "iCalUID": "other@example.com",
        "recurringEventId": "other",
        "originalStartTime": {"dateTime": "2026-07-25T14:00:00Z"},
        "start": {"dateTime": "2026-07-25T15:00:00Z"},
        "end": {"dateTime": "2026-07-25T16:00:00Z"}
    }))
    .unwrap();

    let classified = classify_changes(vec![cancelled_instance, modified_instance]);

    assert!(classified.tombstoned_provider_event_ids.is_empty());
    assert_eq!(classified.refresh_masters.len(), 2);
    assert!(matches!(
        classified.refresh_masters.get("master"),
        Some(SeriesLead {
            master: None,
            ical_uid: None,
            ..
        })
    ));
    assert!(matches!(
        classified.refresh_masters.get("other"),
        Some(SeriesLead {
            master: None,
            ical_uid: Some(uid),
            ..
        }) if uid == "other@example.com"
    ));
}

#[test]
fn feed_master_payload_survives_exception_placeholders_in_any_order() {
    let master = serde_json::json!({
        "id": "master",
        "iCalUID": "series@example.com",
        "recurrence": ["RRULE:FREQ=DAILY"],
        "start": {"dateTime": "2026-07-24T14:00:00Z"},
        "end": {"dateTime": "2026-07-24T15:00:00Z"}
    });
    let exception = serde_json::json!({
        "id": "master_20260724T140000Z",
        "status": "cancelled",
        "recurringEventId": "master"
    });

    for changes in [
        vec![master.clone(), exception.clone()],
        vec![exception, master],
    ] {
        let changes: Vec<GoogleEvent> = changes
            .into_iter()
            .map(|value| serde_json::from_value(value).unwrap())
            .collect();
        let classified = classify_changes(changes);
        assert!(matches!(
            classified.refresh_masters.get("master"),
            Some(SeriesLead {
                master: Some(payload),
                ..
            }) if payload.ical_uid == "series@example.com"
        ));
    }
}

#[test]
fn plain_changed_events_map_directly_from_the_feed() {
    let singleton: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "plain-event",
        "iCalUID": "plain@example.com",
        "summary": "Moved meeting",
        "start": {"dateTime": "2026-07-24T14:00:00Z"},
        "end": {"dateTime": "2026-07-24T15:00:00Z"}
    }))
    .unwrap();

    let classified = classify_changes(vec![singleton]);

    assert!(classified.tombstoned_provider_event_ids.is_empty());
    assert!(classified.refresh_masters.is_empty());
    assert_eq!(classified.single_upserts.len(), 1);
    assert_eq!(classified.single_upserts[0].id, "plain-event");
}

#[test]
fn tail_planning_skips_series_and_singles_the_feed_already_handled() {
    let refreshed_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "refreshed_20280801T140000Z",
        "recurringEventId": "refreshed",
        "start": {"dateTime": "2028-08-01T14:00:00Z"},
        "end": {"dateTime": "2028-08-01T15:00:00Z"}
    }))
    .unwrap();
    let new_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "fresh_20280801T090000Z",
        "recurringEventId": "fresh",
        "start": {"dateTime": "2028-08-01T09:00:00Z"},
        "end": {"dateTime": "2028-08-01T10:00:00Z"}
    }))
    .unwrap();
    let tombstoned_instance: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "gone_20280801T090000Z",
        "recurringEventId": "gone",
        "start": {"dateTime": "2028-08-01T09:00:00Z"},
        "end": {"dateTime": "2028-08-01T10:00:00Z"}
    }))
    .unwrap();
    let known_single: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "known-single",
        "start": {"dateTime": "2028-08-02T09:00:00Z"},
        "end": {"dateTime": "2028-08-02T10:00:00Z"}
    }))
    .unwrap();
    let new_single: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "new-single",
        "start": {"dateTime": "2028-08-03T09:00:00Z"},
        "end": {"dateTime": "2028-08-03T10:00:00Z"}
    }))
    .unwrap();

    let mut applied = AppliedChangeFeed::default();
    applied
        .series
        .insert("refreshed".to_string(), SeriesLead::default());
    applied.cancelled.insert("gone".to_string());
    applied.upserted_singles.insert("known-single".to_string());

    let (series, singles) = plan_tail_refreshes(
        vec![
            refreshed_instance,
            new_instance.clone(),
            new_instance,
            tombstoned_instance,
            known_single,
            new_single,
        ],
        &applied,
    );

    assert_eq!(series.into_keys().collect::<Vec<_>>(), vec!["fresh"]);
    assert_eq!(
        singles
            .iter()
            .map(|event| event.id.as_str())
            .collect::<Vec<_>>(),
        vec!["new-single"]
    );
}

#[test]
fn only_the_snapshot_plan_or_a_reset_token_forces_a_full_rebuild() {
    let tail = GoogleSyncPlan::ExtendTail {
        from: DateTime::parse_from_rfc3339("2028-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        from_date: NaiveDate::from_ymd_opt(2028, 8, 1).unwrap(),
    };

    assert!(needs_full_rebuild(
        &GoogleSyncPlan::FullSnapshot,
        true,
        false
    ));
    assert!(needs_full_rebuild(
        &GoogleSyncPlan::Incremental,
        false,
        false
    ));
    assert!(needs_full_rebuild(&GoogleSyncPlan::Incremental, true, true));
    assert!(!needs_full_rebuild(
        &GoogleSyncPlan::Incremental,
        true,
        false
    ));
    assert!(
        !needs_full_rebuild(&tail, true, false),
        "ExtendTail must reach the tail path, not the full rebuild"
    );
}

#[test]
fn truncation_rewrites_the_rrule_bound_and_keeps_other_lines() {
    let cutoff = EventStart::Timed(
        DateTime::parse_from_rfc3339("2026-08-12T09:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc),
    );
    assert_eq!(
        truncate_recurrence_lines(
            &[
                "RRULE:FREQ=WEEKLY;COUNT=10;BYDAY=MO,FR".to_string(),
                "EXDATE;TZID=UTC:20260810T090000".to_string(),
            ],
            &cutoff,
        ),
        vec![
            "RRULE:FREQ=WEEKLY;BYDAY=MO,FR;UNTIL=20260812T085959Z".to_string(),
            "EXDATE;TZID=UTC:20260810T090000".to_string(),
        ]
    );

    let all_day_cutoff = EventStart::AllDay(NaiveDate::from_ymd_opt(2026, 8, 12).unwrap());
    assert_eq!(
        truncate_recurrence_lines(
            &["RRULE:FREQ=DAILY;UNTIL=20270101".to_string()],
            &all_day_cutoff,
        ),
        vec!["RRULE:FREQ=DAILY;UNTIL=20260811".to_string()]
    );
}

#[test]
fn occurrence_keys_parse_back_to_starts() {
    assert_eq!(
        parse_occurrence_start("2026-08-12T09:00:00+00:00"),
        Some(EventStart::Timed(
            DateTime::parse_from_rfc3339("2026-08-12T09:00:00Z")
                .unwrap()
                .with_timezone(&Utc)
        ))
    );
    assert_eq!(
        parse_occurrence_start("2026-08-12"),
        Some(EventStart::AllDay(
            NaiveDate::from_ymd_opt(2026, 8, 12).unwrap()
        ))
    );
    assert_eq!(parse_occurrence_start("not-a-start"), None);

    let master = EventStart::Timed(
        DateTime::parse_from_rfc3339("2026-08-04T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
    );
    assert!(occurrence_is_after(
        &parse_occurrence_start("2026-08-05T09:00:00+00:00").unwrap(),
        &master
    ));
    assert!(!occurrence_is_after(
        &parse_occurrence_start("2026-08-04T09:00:00+00:00").unwrap(),
        &master
    ));
}

/// Google's out-of-office auto-decline leaves the master untouched and writes
/// the decline onto the exception instance, so the exception's attendee list
/// must survive mapping — it is the only record that the occurrence changed.
#[test]
fn exception_attendees_and_access_fields_are_carried_onto_the_override() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master",
        "iCalUID": "declined@example.com",
        "summary": "Prod Deploy",
        "start": {"dateTime": "2026-08-13T22:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-08-13T22:30:00Z", "timeZone": "UTC"},
        "recurrence": ["RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"],
        "attendees": [
            {"email": "self@example.com", "self": true, "responseStatus": "accepted"},
            {"email": "organizer@example.com", "organizer": true, "responseStatus": "accepted"}
        ],
        "created": "2026-05-18T22:00:00Z",
        "updated": "2026-05-18T22:00:00Z"
    }))
    .unwrap();
    let exception: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-master_20260814T220000Z",
        "iCalUID": "declined@example.com",
        "summary": "Prod Deploy",
        "recurringEventId": "provider-master",
        "originalStartTime": {"dateTime": "2026-08-14T22:00:00Z", "timeZone": "UTC"},
        "start": {"dateTime": "2026-08-14T22:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-08-14T22:30:00Z", "timeZone": "UTC"},
        "status": "confirmed",
        "visibility": "private",
        "transparency": "transparent",
        "attendees": [
            {
                "email": "self@example.com",
                "self": true,
                "responseStatus": "declined",
                "comment": "Declined because I am out of office"
            },
            {"email": "organizer@example.com", "organizer": true, "responseStatus": "accepted"}
        ],
        "created": "2026-05-18T22:00:00Z",
        "updated": "2026-08-10T14:48:00Z"
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-09-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|self@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };

    let upsert = map_upsert(&target, master, vec![exception], Vec::new()).unwrap();

    assert_eq!(
        upsert.overrides[0].visibility,
        Some(EventVisibility::Private)
    );
    assert_eq!(
        upsert.overrides[0].transparency,
        Some(EventTransparency::Transparent)
    );

    // The series answer is unchanged: only the one occurrence declined.
    let series_self = upsert
        .event
        .attendees
        .iter()
        .find(|attendee| attendee.is_self)
        .expect("the master carries a self attendee");
    assert_eq!(
        series_self.response_status,
        AttendeeResponseStatus::Accepted
    );

    let override_attendees = upsert.overrides[0]
        .attendees
        .as_ref()
        .expect("the exception carried an attendee list");
    let override_self = override_attendees
        .iter()
        .find(|attendee| attendee.is_self)
        .expect("the exception carries a self attendee");
    assert_eq!(
        override_self.response_status,
        AttendeeResponseStatus::Declined
    );
    assert_eq!(
        override_self.comment.as_deref(),
        Some("Declined because I am out of office")
    );
    // Every attendee survives, not just the one whose response changed.
    assert_eq!(override_attendees.len(), 2);
}

/// The RSVP patch must not replace the full attendee array: a concurrent
/// attendee change between our read and the patch would be silently undone.
/// `attendeesOmitted` marks the array partial so Google merges by email.
#[test]
fn rsvp_patch_updates_only_the_connected_attendee() {
    let self_attendee: GoogleAttendee = serde_json::from_value(serde_json::json!({
        "email": "self@example.com",
        "self": true,
        "responseStatus": "needsAction",
        "comment": "unrelated state that must survive"
    }))
    .unwrap();

    let body = rsvp_patch_body(&self_attendee, AttendeeResponseStatus::Declined);

    assert_eq!(body["attendeesOmitted"], serde_json::json!(true));
    let attendees = body["attendees"].as_array().unwrap();
    assert_eq!(attendees.len(), 1);
    assert_eq!(attendees[0]["email"], "self@example.com");
    assert_eq!(attendees[0]["responseStatus"], "declined");
    assert_eq!(attendees[0]["comment"], "unrelated state that must survive");
}

/// Google refuses new attendees in `attendeesOmitted` mode
/// (`omittedAttendeesSpecified`), so an invite writes the whole list and
/// must carry every existing attendee exactly as Google returned it.
#[test]
fn invite_body_keeps_every_attendee_as_google_returned_it_and_appends_the_guests() {
    let current: Vec<GoogleAttendee> = serde_json::from_value(serde_json::json!([
        {
            "email": "olivia@example.com",
            "organizer": true,
            "responseStatus": "accepted"
        },
        {
            "email": "jacob@example.com",
            "self": true,
            "responseStatus": "tentative",
            "comment": "running late",
            "additionalGuests": 1
        }
    ]))
    .unwrap();

    let body = invite_attendees_body(
        &current,
        &[CalendarAttendeeInput {
            email: "ada@example.com".to_string(),
            is_optional: true,
            response_status: None,
        }],
    );

    assert!(body.get("attendeesOmitted").is_none());
    let attendees = body["attendees"].as_array().unwrap();
    assert_eq!(attendees.len(), 3);
    assert_eq!(attendees[0]["responseStatus"], "accepted");
    assert_eq!(attendees[1]["responseStatus"], "tentative");
    assert_eq!(attendees[1]["comment"], "running late");
    assert_eq!(attendees[1]["additionalGuests"], 1);
    assert_eq!(attendees[2]["email"], "ada@example.com");
    assert_eq!(attendees[2]["optional"], true);
    assert!(attendees[2].get("responseStatus").is_none());
}

fn google_attendee(email: &str, is_self: bool) -> GoogleAttendee {
    serde_json::from_value(serde_json::json!({
        "email": email,
        "self": is_self,
        "responseStatus": "needsAction",
    }))
    .unwrap()
}

#[test]
fn rsvp_patches_the_actor_row_not_the_google_self_flag() {
    let attendees = vec![
        google_attendee("jacob@example.com", true),
        google_attendee("jackson@example.com", false),
    ];
    let actor = ActorInboxes::sole("jackson@example.com");
    let found = find_actor_attendee(&attendees, &actor);
    assert_eq!(
        found.and_then(|attendee| attendee.email.as_deref()),
        Some("jackson@example.com")
    );
}

#[test]
fn rsvp_does_not_patch_another_attendee_when_the_requester_is_absent() {
    let attendees = vec![google_attendee("jacob@example.com", true)];
    let actor = ActorInboxes::sole("jackson@example.com");
    assert!(find_actor_attendee(&attendees, &actor).is_none());
}

#[test]
fn google_attendees_write_an_explicit_response_status() {
    let body = google_attendees_body(&[
        CalendarAttendeeInput {
            email: "self@example.com".to_string(),
            is_optional: false,
            response_status: Some(AttendeeResponseStatus::Accepted),
        },
        CalendarAttendeeInput {
            email: "guest@example.com".to_string(),
            is_optional: true,
            response_status: None,
        },
    ]);

    assert_eq!(body[0]["email"], "self@example.com");
    assert_eq!(body[0]["responseStatus"], "accepted");
    assert_eq!(body[0]["optional"], false);
    assert_eq!(body[1]["email"], "guest@example.com");
    assert_eq!(body[1]["optional"], true);
    assert!(
        body[1].get("responseStatus").is_none(),
        "a guest without a status must keep Google's default"
    );
}

#[test]
fn reminders_round_trip_between_google_and_the_domain() {
    let master: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-event",
        "iCalUID": "alarms@example.com",
        "summary": "Alarmed",
        "start": {"dateTime": "2026-07-24T14:00:00Z", "timeZone": "UTC"},
        "end": {"dateTime": "2026-07-24T15:00:00Z", "timeZone": "UTC"},
        "reminders": {"useDefault": false, "overrides": [
            {"method": "popup", "minutes": 10},
            {"method": "email", "minutes": 60}
        ]},
        "created": "2026-07-20T14:00:00Z",
        "updated": "2026-07-21T14:00:00Z"
    }))
    .unwrap();
    let range = OccurrenceRange {
        starts_at: DateTime::parse_from_rfc3339("2026-07-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        ends_at: DateTime::parse_from_rfc3339("2026-08-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
        start_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
    };
    let target = ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: "macro|alarms@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only: false,
        range,
    };

    let upsert = map_upsert(&target, master.clone(), Vec::new(), Vec::new()).unwrap();
    assert_eq!(
        upsert.event.reminders,
        EventReminders {
            use_default: false,
            overrides: vec![
                EventReminderOverride {
                    method: "popup".to_string(),
                    minutes: 10,
                },
                EventReminderOverride {
                    method: "email".to_string(),
                    minutes: 60,
                },
            ],
        },
    );

    // The raw payload keeps the field, so nothing is lost at ingestion.
    let source = upsert.source.details();
    assert_eq!(
        source.raw_payload["reminders"]["overrides"][0]["minutes"],
        serde_json::json!(10),
    );

    // An event without the field follows its calendar's defaults.
    let mut bare = master;
    bare.reminders = None;
    let upsert = map_upsert(&target, bare, Vec::new(), Vec::new()).unwrap();
    assert_eq!(upsert.event.reminders, EventReminders::default());
}

#[test]
fn mutation_bodies_serialize_reminders_in_google_shape() {
    let reminders = EventReminders {
        use_default: false,
        overrides: vec![EventReminderOverride {
            method: "popup".to_string(),
            minutes: 15,
        }],
    };
    let expected = serde_json::json!({
        "useDefault": false,
        "overrides": [{"method": "popup", "minutes": 15}],
    });

    let draft = CalendarEventDraft {
        idempotency_key: None,
        title: "New".to_string(),
        description: None,
        location: None,
        time: EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339("2026-07-24T14:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-07-24T15:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            time_zone: None,
        },
        attendees: Vec::new(),
        recurrence_lines: Vec::new(),
        visibility: None,
        transparency: None,
        reminders: Some(reminders.clone()),
        conference: None,
        out_of_office: None,
        guest_policy: None,
    };
    assert_eq!(draft_body(&draft)["reminders"], expected);

    let patch = CalendarEventPatch {
        reminders: Some(reminders),
        ..CalendarEventPatch::default()
    };
    assert_eq!(patch_body(&patch)["reminders"], expected);
    assert_eq!(
        patch_body(&CalendarEventPatch::default())
            .as_object()
            .unwrap()
            .get("reminders"),
        None,
        "an untouched patch must not clobber provider reminders"
    );
}

/// The provider write for a patch must carry exactly the supplied fields:
/// a stray key overwrites provider state the user never asked to change —
/// a time-only patch that also wrote `recurrence` or `summary` would mangle
/// a recurring series' rules or revert its title.
#[test]
fn patch_bodies_carry_only_the_supplied_fields() {
    let time_only = patch_body(&CalendarEventPatch {
        time: Some(EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339("2026-08-18T20:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-08-18T22:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            time_zone: None,
        }),
        ..CalendarEventPatch::default()
    });
    let mut keys: Vec<_> = time_only.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["end", "start"]);

    let title_only = patch_body(&CalendarEventPatch {
        title: Some("Renamed".to_string()),
        ..CalendarEventPatch::default()
    });
    let keys: Vec<_> = title_only.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["summary"]);

    assert!(
        patch_body(&CalendarEventPatch::default())
            .as_object()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn attaching_a_meet_asks_google_to_generate_one() {
    let body = patch_body(&CalendarEventPatch {
        conference: Some(ConferenceChange::GoogleMeet),
        ..CalendarEventPatch::default()
    });

    let create_request = &body["conferenceData"]["createRequest"];
    assert_eq!(
        create_request["conferenceSolutionKey"]["type"],
        "hangoutsMeet"
    );
    // Google treats a repeated requestId as a duplicate and ignores the
    // request, so each attach must mint a fresh one.
    let other = patch_body(&CalendarEventPatch {
        conference: Some(ConferenceChange::GoogleMeet),
        ..CalendarEventPatch::default()
    });
    assert_ne!(
        create_request["requestId"],
        other["conferenceData"]["createRequest"]["requestId"]
    );
}

#[test]
fn detaching_a_conference_sends_an_explicit_null() {
    let body = patch_body(&CalendarEventPatch {
        conference: Some(ConferenceChange::Removed),
        ..CalendarEventPatch::default()
    });

    // A missing key would leave the conference in place; only JSON null
    // detaches it.
    assert!(body.get("conferenceData").is_some());
    assert!(body["conferenceData"].is_null());
}

#[test]
fn a_patch_that_leaves_conferencing_alone_omits_the_field_and_the_parameter() {
    let body = patch_body(&CalendarEventPatch {
        title: Some("Renamed".to_string()),
        ..CalendarEventPatch::default()
    });

    assert!(body.get("conferenceData").is_none());
    assert_eq!(conference_query(&body), None);
}

#[test]
fn conference_writes_declare_conference_support() {
    for change in [ConferenceChange::GoogleMeet, ConferenceChange::Removed] {
        let patch = patch_body(&CalendarEventPatch {
            conference: Some(change),
            ..CalendarEventPatch::default()
        });
        assert_eq!(conference_query(&patch), Some(CONFERENCE_DATA_VERSION));
    }
}

#[test]
fn drafts_carry_conference_requests_and_their_parameter() {
    let draft = CalendarEventDraft {
        idempotency_key: None,
        title: "Kickoff".to_string(),
        description: None,
        location: None,
        time: EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339("2026-07-24T14:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-07-24T15:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            time_zone: None,
        },
        attendees: Vec::new(),
        recurrence_lines: Vec::new(),
        visibility: None,
        transparency: None,
        reminders: None,
        conference: Some(ConferenceChange::GoogleMeet),
        out_of_office: None,
        guest_policy: None,
    };

    let body = draft_body(&draft);

    assert_eq!(
        body["conferenceData"]["createRequest"]["conferenceSolutionKey"]["type"],
        "hangoutsMeet"
    );
    assert_eq!(conference_query(&body), Some(CONFERENCE_DATA_VERSION));
}

fn timed_draft(out_of_office: Option<OutOfOfficeProperties>) -> CalendarEventDraft {
    CalendarEventDraft {
        idempotency_key: None,
        title: "Away".to_string(),
        description: None,
        location: None,
        time: EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339("2026-07-24T14:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339("2026-07-24T18:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            time_zone: None,
        },
        attendees: Vec::new(),
        recurrence_lines: Vec::new(),
        visibility: None,
        transparency: None,
        reminders: None,
        conference: None,
        out_of_office,
        guest_policy: None,
    }
}

#[test]
fn an_out_of_office_draft_declares_its_type_blocks_time_and_carries_its_properties() {
    let body = draft_body(&timed_draft(Some(OutOfOfficeProperties {
        auto_decline_mode:
            calendar_events_core::models::OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations,
        decline_message: Some("On vacation".to_string()),
    })));

    assert_eq!(body["eventType"], "outOfOffice");
    // Google rejects a transparent out-of-office event: it must block time.
    assert_eq!(body["transparency"], "opaque");
    assert_eq!(
        body["outOfOfficeProperties"]["autoDeclineMode"],
        "declineAllConflictingInvitations"
    );
    assert_eq!(
        body["outOfOfficeProperties"]["declineMessage"],
        "On vacation"
    );
}

#[test]
fn an_out_of_office_draft_without_a_message_omits_it_and_defaults_to_declining_nothing() {
    let body = draft_body(&timed_draft(Some(OutOfOfficeProperties::default())));

    assert_eq!(
        body["outOfOfficeProperties"]["autoDeclineMode"],
        "declineNone"
    );
    assert!(
        body["outOfOfficeProperties"]
            .as_object()
            .unwrap()
            .get("declineMessage")
            .is_none()
    );
}

#[test]
fn a_regular_draft_never_writes_an_event_type_or_out_of_office_block() {
    let body = draft_body(&timed_draft(None));

    assert!(body.as_object().unwrap().get("eventType").is_none());
    assert!(
        body.as_object()
            .unwrap()
            .get("outOfOfficeProperties")
            .is_none()
    );
}

#[test]
fn a_patch_can_replace_out_of_office_properties_without_touching_the_immutable_type() {
    let body = patch_body(&CalendarEventPatch {
        out_of_office: Some(OutOfOfficeProperties {
            auto_decline_mode:
                calendar_events_core::models::OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations,
            decline_message: None,
        }),
        ..CalendarEventPatch::default()
    });

    assert_eq!(
        body["outOfOfficeProperties"]["autoDeclineMode"],
        "declineOnlyNewConflictingInvitations"
    );
    // The event type is immutable, so a patch never restates it.
    assert!(body.as_object().unwrap().get("eventType").is_none());
}

#[test]
fn a_meet_conference_is_classified_as_google_meet() {
    let data: GoogleConferenceData = serde_json::from_value(serde_json::json!({
        "conferenceSolution": {"key": {"type": "hangoutsMeet"}},
        "entryPoints": [{"entryPointType": "video", "uri": "https://meet.google.com/abc-defg-hij"}]
    }))
    .unwrap();

    assert_eq!(
        conference_url(Some(&data)).as_deref(),
        Some("https://meet.google.com/abc-defg-hij")
    );
    assert_eq!(
        conference_provider(Some(&data), true),
        Some(ConferenceProvider::GoogleMeet)
    );
}

/// A third-party conference stays joinable but must never be reported as a
/// Meet: the product offers to detach only conferences Macro owns, so
/// misclassifying a Zoom link here is what would let an edit destroy it.
#[test]
fn a_third_party_conference_is_not_classified_as_google_meet() {
    let data: GoogleConferenceData = serde_json::from_value(serde_json::json!({
        "conferenceSolution": {"key": {"type": "addOn"}},
        "entryPoints": [{"entryPointType": "video", "uri": "https://example.zoom.us/j/123"}]
    }))
    .unwrap();

    assert_eq!(
        conference_provider(Some(&data), true),
        Some(ConferenceProvider::Other)
    );
}

#[test]
fn an_event_without_a_conference_has_no_provider() {
    assert_eq!(conference_provider(None, false), None);
}

/// A legacy classic Hangout arrives as a bare `hangoutLink` with no
/// conference data, and Macro cannot regenerate it.
#[test]
fn a_bare_hangout_link_is_not_classified_as_google_meet() {
    assert_eq!(
        conference_provider(None, true),
        Some(ConferenceProvider::Other)
    );
}

#[test]
fn a_conference_google_is_still_generating_is_pending() {
    let pending: GoogleConferenceData = serde_json::from_value(serde_json::json!({
        "createRequest": {"status": {"statusCode": "pending"}}
    }))
    .unwrap();
    let settled: GoogleConferenceData = serde_json::from_value(serde_json::json!({
        "conferenceSolution": {"key": {"type": "hangoutsMeet"}},
        "createRequest": {"status": {"statusCode": "success"}},
        "entryPoints": [{"entryPointType": "video", "uri": "https://meet.google.com/abc-defg-hij"}]
    }))
    .unwrap();

    assert!(conference_is_pending(Some(&pending)));
    assert!(!conference_is_pending(Some(&settled)));
    assert!(!conference_is_pending(None));
}

/// Mutations serialize the provider echo into `raw_payload`, so conference
/// fields must survive a deserialize/serialize round trip or a later sync
/// would read the event back without its conference.
#[test]
fn conference_data_survives_the_raw_payload_round_trip() {
    let event: GoogleEvent = serde_json::from_value(serde_json::json!({
        "id": "provider-event",
        "iCalUID": "meet@example.com",
        "hangoutLink": "https://meet.google.com/abc-defg-hij",
        "conferenceData": {
            "conferenceSolution": {"key": {"type": "hangoutsMeet"}},
            "entryPoints": [
                {"entryPointType": "video", "uri": "https://meet.google.com/abc-defg-hij"}
            ]
        }
    }))
    .unwrap();

    let round_tripped: GoogleEvent =
        serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();

    assert_eq!(
        conference_provider(round_tripped.conference_data.as_ref(), true),
        Some(ConferenceProvider::GoogleMeet)
    );
    assert_eq!(
        conference_url(round_tripped.conference_data.as_ref()).as_deref(),
        Some("https://meet.google.com/abc-defg-hij")
    );
}

#[tokio::test]
async fn keyed_create_recovers_lost_response_and_duplicate_conflict_without_second_insert() {
    use axum::{
        Json, Router,
        extract::State,
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post},
    };
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    #[derive(Clone)]
    struct Remote {
        event: Arc<Mutex<Option<serde_json::Value>>>,
        posts: Arc<AtomicUsize>,
        insert_status: StatusCode,
    }
    async fn read(State(s): State<Remote>) -> axum::response::Response {
        match s.event.lock().unwrap().clone() {
            Some(event) => Json(event).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }
    async fn insert(
        State(s): State<Remote>,
        Json(body): Json<serde_json::Value>,
    ) -> axum::response::Response {
        s.posts.fetch_add(1, Ordering::SeqCst);
        let mut event = body;
        event["iCalUID"] = serde_json::json!("stable@example.test");
        event["created"] = serde_json::json!("2026-07-20T14:00:00Z");
        event["updated"] = serde_json::json!("2026-07-20T14:00:00Z");
        *s.event.lock().unwrap() = Some(event);
        (
            s.insert_status,
            Json(serde_json::json!({"error":{"message":"injected uncertain result"}})),
        )
            .into_response()
    }
    for insert_status in [StatusCode::SERVICE_UNAVAILABLE, StatusCode::CONFLICT] {
        let remote = Remote {
            event: Default::default(),
            posts: Default::default(),
            insert_status,
        };
        let app = Router::new()
            .route("/calendars/primary/events", post(insert))
            .route("/calendars/primary/events/{id}", get(read))
            .with_state(remote.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = GoogleCalendarClient {
            client: Client::new(),
            gate: UnmeteredGate,
            api_base: endpoint,
        };
        let target = ProviderCalendarTarget {
            binding: None,
            provider: calendar_events_core::models::CalendarProvider::Google,
            observed_access_role: Some("owner".to_owned()),
            owner_id: "macro|test@example.test".into(),
            email_link_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            calendar_id: Uuid::now_v7(),
            provider_calendar_id: "primary".into(),
            is_read_only: false,
            range: OccurrenceRange::maintenance_horizon(Utc::now()),
        };
        let mut draft = timed_draft(None);
        draft.idempotency_key = Some(Uuid::now_v7());
        let first = client.create_event("test-token", &target, &draft).await;
        assert_eq!(first.is_ok(), insert_status == StatusCode::CONFLICT);
        client
            .create_event("test-token", &target, &draft)
            .await
            .unwrap();
        assert_eq!(remote.posts.load(Ordering::SeqCst), 1);
        let provider_id = remote.event.lock().unwrap().as_ref().unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            provider_id,
            calendar_events_core::models::creation_provider_id(
                draft.idempotency_key.unwrap(),
                &target.owner_id
            )
        );
        task.abort();
    }
}

#[test]
fn a_guest_policy_writes_all_three_switches() {
    let policy = GuestPolicy {
        can_modify: false,
        can_invite_others: false,
        can_see_other_guests: true,
    };
    let expected = serde_json::json!({
        "guestsCanModify": false,
        "guestsCanInviteOthers": false,
        "guestsCanSeeOtherGuests": true,
    });
    let switches = |body: serde_json::Value| {
        [
            "guestsCanModify",
            "guestsCanInviteOthers",
            "guestsCanSeeOtherGuests",
        ]
        .into_iter()
        .filter_map(|key| body.get(key).map(|value| (key.to_string(), value.clone())))
        .collect::<serde_json::Map<_, _>>()
    };

    let draft = CalendarEventDraft {
        guest_policy: Some(policy),
        ..timed_draft(None)
    };
    assert_eq!(
        serde_json::Value::Object(switches(draft_body(&draft))),
        expected
    );
    let patch = CalendarEventPatch {
        guest_policy: Some(policy),
        ..CalendarEventPatch::default()
    };
    assert_eq!(
        serde_json::Value::Object(switches(patch_body(&patch))),
        expected
    );
    assert!(
        switches(patch_body(&CalendarEventPatch::default())).is_empty(),
        "an untouched policy leaves Google's switches alone"
    );
}

/// An event imported from another calendar keeps that calendar's iCalendar
/// SEQUENCE, which Google returns signed. A negative one failed the whole
/// listing's decode, so its calendar never synced again.
#[test]
fn a_negative_or_oversized_sequence_does_not_fail_the_listing() {
    let listing: GoogleEventListResponse = serde_json::from_value(serde_json::json!({
        "items": [
            {"id": "negative", "sequence": -1_125_232_019},
            {"id": "oversized", "sequence": 5_000_000_000_i64},
            {"id": "usual", "sequence": 3}
        ]
    }))
    .unwrap();

    let mapped: Vec<u32> = listing
        .items
        .iter()
        .map(|event| event.sequence.map(google_sequence).unwrap())
        .collect();
    assert_eq!(mapped, [0, u32::MAX, 3]);
    // The raw payload keeps Google's value.
    assert_eq!(
        serde_json::to_value(&listing.items[0]).unwrap()["sequence"],
        -1_125_232_019
    );
}

#[cfg(feature = "postgres")]
impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    pub(crate) fn gated_fixture(api_base: String, gate: G) -> Self {
        Self {
            client: Client::new(),
            gate,
            api_base,
        }
    }
}
