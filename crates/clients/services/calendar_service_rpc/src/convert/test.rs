use std::collections::BTreeMap;

use chrono::{NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use pretty_assertions::assert_eq;
use uuid::Uuid;

use super::*;
use crate::api::{
    AttendeeResponseStatus, Booking, BookingAttendance, BookingChange, BookingEventType,
    BookingInsights, BookingStatus, CalendarAttendee, CalendarAttendeeInput, CalendarCapabilities,
    CalendarColor, CalendarDeletionScope, CalendarEvent, CalendarEventDraft, CalendarEventPatch,
    CalendarEventSourceContent, CalendarJoinRequest, CalendarJoinRequestStatus, CalendarProvider,
    CalendarRsvpScope, CalendarUpdateScope, ConferenceChange, ConferenceProvider,
    CreateEventParams, DateOverride, DeleteEventParams, EventReminderOverride, EventReminders,
    EventStatus, EventTime, EventTransparency, EventType, EventVisibility, GuestPolicy,
    InsightCounts, InsightPeriod, InsightQuery, InviteGuestsParams, MacroUserIdStr,
    OutOfOfficeAutoDeclineMode, OutOfOfficeProperties, Profile, Question, RespondToEventParams,
    Schedule, SchedulingMode, Slot, TimeWindow, UpdateEventParams, ViewerCapabilities,
    VisibleCalendar, WeeklyDay,
};
use crate::generated as proto;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|user@example.com".to_owned()).unwrap()
}

fn sample_time_timed() -> EventTime {
    EventTime::Timed {
        starts_at: Utc.with_ymd_and_hms(2026, 5, 1, 14, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 5, 1, 15, 0, 0).unwrap(),
        time_zone: Some("America/New_York".to_owned()),
    }
}

fn sample_time_all_day() -> EventTime {
    EventTime::AllDay {
        start_date: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
        end_date: NaiveDate::from_ymd_opt(2026, 5, 2).unwrap(),
    }
}

fn sample_event() -> CalendarEvent {
    let cal_id = Uuid::now_v7();
    CalendarEvent {
        id: Uuid::now_v7(),
        owner_id: "user@example.com".to_owned(),
        ical_uid: "uid-123@example.com".to_owned(),
        calendar_id: Some(cal_id),
        sources: vec![CalendarEventSourceContent {
            calendar_id: cal_id,
            title: "Design review".to_owned(),
            description: Some("Walk through RFC".to_owned()),
            location: Some("Room 4".to_owned()),
            event_type: EventType::Default,
            visibility: EventVisibility::Private,
            transparency: EventTransparency::Opaque,
            is_read_only: false,
            reminders: EventReminders {
                use_default: false,
                overrides: vec![EventReminderOverride {
                    method: "popup".to_owned(),
                    minutes: 10,
                }],
            },
            creator_email: Some("creator@example.com".to_owned()),
            creator_name: Some("Creator".to_owned()),
        }],
        title: "Design review".to_owned(),
        description: Some("Walk through RFC".to_owned()),
        location: Some("Room 4".to_owned()),
        status: EventStatus::Confirmed,
        visibility: EventVisibility::Private,
        transparency: EventTransparency::Opaque,
        event_type: EventType::OutOfOffice,
        time: sample_time_timed(),
        recurrence_lines: vec!["RRULE:FREQ=WEEKLY;COUNT=4".to_owned()],
        organizer_email: Some("org@example.com".to_owned()),
        organizer_name: Some("Org".to_owned()),
        creator_email: Some("creator@example.com".to_owned()),
        creator_name: Some("Creator".to_owned()),
        conference_url: Some("https://meet.example.com/abc".to_owned()),
        conference_provider: Some(ConferenceProvider::GoogleMeet),
        sequence: 3,
        is_read_only: false,
        attendees: vec![CalendarAttendee {
            email: "guest@example.com".to_owned(),
            display_name: Some("Guest".to_owned()),
            response_status: AttendeeResponseStatus::Tentative,
            is_organizer: false,
            is_optional: true,
            is_self: false,
            comment: Some("May join late".to_owned()),
        }],
        reminders: EventReminders {
            use_default: true,
            overrides: vec![],
        },
        guest_policy: GuestPolicy {
            can_modify: true,
            can_invite_others: true,
            can_see_other_guests: false,
        },
        is_snapshot: false,
        viewer_can: ViewerCapabilities {
            edit_details: true,
            invite_guests: true,
            remove_guests: false,
            set_guest_policy: true,
            rsvp: true,
            organize: true,
        },
        created_at: Utc.with_ymd_and_hms(2026, 4, 1, 9, 0, 0).unwrap(),
        updated_at: Utc.with_ymd_and_hms(2026, 4, 2, 10, 30, 0).unwrap(),
    }
}

#[test]
fn calendar_mutation_requests_and_models_round_trip() {
    let acting = user();
    let draft = CalendarEventDraft {
        idempotency_key: Some(Uuid::now_v7()),
        title: "Standup".to_owned(),
        description: Some("Daily sync".to_owned()),
        location: None,
        time: sample_time_all_day(),
        attendees: vec![CalendarAttendeeInput {
            email: "guest@example.com".to_owned(),
            is_optional: true,
            response_status: Some(AttendeeResponseStatus::Accepted),
        }],
        recurrence_lines: vec!["RRULE:FREQ=DAILY".to_owned()],
        visibility: Some(EventVisibility::Public),
        transparency: Some(EventTransparency::Transparent),
        reminders: Some(EventReminders {
            use_default: false,
            overrides: vec![EventReminderOverride {
                method: "email".to_owned(),
                minutes: 30,
            }],
        }),
        conference: Some(ConferenceChange::GoogleMeet),
        out_of_office: Some(OutOfOfficeProperties {
            auto_decline_mode: OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations,
            decline_message: Some("Out".to_owned()),
        }),
        guest_policy: Some(GuestPolicy {
            can_modify: false,
            can_invite_others: false,
            can_see_other_guests: true,
        }),
    };
    let create_params = CreateEventParams {
        email_link_id: Some(Uuid::now_v7()),
        calendar_id: Some(Uuid::now_v7()),
        draft,
        macro_call: true,
    };
    let wire = create_event_request(&acting, create_params.clone());
    assert_eq!(
        parse_create_event_request(wire).unwrap(),
        (acting.clone(), create_params)
    );

    // Patch distinguishes None vs Some(vec![]) for attendees & recurrence_lines.
    let clearing_patch = CalendarEventPatch {
        attendees: Some(vec![]),
        recurrence_lines: Some(vec![]),
        conference: Some(ConferenceChange::Removed),
        ..Default::default()
    };
    let update_params = UpdateEventParams {
        event_id: Uuid::now_v7(),
        calendar_id: None,
        patch: clearing_patch,
        scope: CalendarUpdateScope::ThisEvent {
            recurrence_id: "2026-05-01T14:00:00Z".to_owned(),
        },
        macro_call: false,
    };
    let wire = update_event_request(&acting, update_params.clone());
    assert_eq!(
        parse_update_event_request(wire).unwrap(),
        (acting.clone(), update_params)
    );

    let empty_patch = CalendarEventPatch::default();
    let wire_empty = proto::CalendarEventPatch::from(empty_patch.clone());
    assert_eq!(
        CalendarEventPatch::try_from(wire_empty).unwrap(),
        empty_patch
    );

    let delete_params = DeleteEventParams {
        event_id: Uuid::now_v7(),
        calendar_id: Some(Uuid::now_v7()),
        scope: CalendarDeletionScope::ThisAndFollowing {
            recurrence_id: "2026-05-01".to_owned(),
        },
    };
    let wire = delete_event_request(&acting, delete_params.clone());
    assert_eq!(
        parse_delete_event_request(wire).unwrap(),
        (acting.clone(), delete_params)
    );

    let rsvp_params = RespondToEventParams {
        event_id: Uuid::now_v7(),
        calendar_id: None,
        response: AttendeeResponseStatus::Declined,
        scope: CalendarRsvpScope::ThisEvent {
            recurrence_id: "2026-05-01".to_owned(),
        },
        responding_email: Some("user@example.com".to_owned()),
    };
    let wire = respond_to_event_request(&acting, rsvp_params.clone());
    assert_eq!(
        parse_respond_to_event_request(wire).unwrap(),
        (acting.clone(), rsvp_params)
    );

    let invite_params = InviteGuestsParams {
        event_id: Uuid::now_v7(),
        calendar_id: None,
        guests: vec![CalendarAttendeeInput {
            email: "new@example.com".to_owned(),
            is_optional: false,
            response_status: None,
        }],
        scope: CalendarUpdateScope::All,
    };
    let wire = invite_guests_request(&acting, invite_params.clone());
    assert_eq!(
        parse_invite_guests_request(wire).unwrap(),
        (acting.clone(), invite_params)
    );

    let cal_id = Uuid::now_v7();
    let color = Some(CalendarColor::parse("#AABBCC").unwrap());
    let wire = set_calendar_color_request(&acting, cal_id, color.clone());
    assert_eq!(
        parse_set_calendar_color_request(wire).unwrap(),
        (acting.clone(), cal_id, color)
    );

    let event = sample_event();
    assert_eq!(
        CalendarEvent::try_from(proto::CalendarEvent::from(event.clone())).unwrap(),
        event
    );

    let visible = VisibleCalendar {
        provider: CalendarProvider::Outlook,
        capabilities: CalendarCapabilities {
            conference_provider: Some(ConferenceProvider::MicrosoftTeams),
            remove_conference: false,
            auto_decline: true,
            email_reminders: true,
            custom_recurrence: false,
            reset_rsvp: false,
            guest_policy: false,
        },
        id: Uuid::now_v7(),
        email_link_id: Uuid::now_v7(),
        email_address: "user@example.com".to_owned(),
        name: "Work".to_owned(),
        color: Some("#123456".to_owned()),
        custom_color: Some("#abcdef".to_owned()),
        is_primary: true,
        is_writable: true,
        is_subscription: false,
        contributes_to_availability: true,
        sync_error: None,
        default_reminders: vec![EventReminderOverride {
            method: "popup".to_owned(),
            minutes: 15,
        }],
    };
    assert_eq!(
        VisibleCalendar::try_from(proto::VisibleCalendar::from(visible.clone())).unwrap(),
        visible
    );

    let join = CalendarJoinRequest {
        id: Uuid::now_v7(),
        event_id: Uuid::now_v7(),
        requester_id: "guest@example.com".to_owned(),
        requester_email: "guest@example.com".to_owned(),
        status: CalendarJoinRequestStatus::Accepted,
        created_at: Utc.with_ymd_and_hms(2026, 5, 1, 10, 0, 0).unwrap(),
    };
    assert_eq!(
        CalendarJoinRequest::try_from(proto::CalendarJoinRequest::from(join.clone())).unwrap(),
        join
    );
}

#[test]
fn scheduling_requests_and_models_round_trip() {
    let acting = user();
    let schedule_id = Uuid::now_v7();
    let question_id = Uuid::now_v7();
    let event_type_id = Uuid::now_v7();
    let profile = Profile {
        id: Uuid::now_v7(),
        name: "Team".to_owned(),
        description: "Office hours".to_owned(),
        schedules: vec![Schedule {
            id: schedule_id,
            name: "Business".to_owned(),
            time_zone: Tz::America__New_York,
            weekly: vec![WeeklyDay {
                day: 1,
                windows: vec![TimeWindow {
                    start: "09:00".to_owned(),
                    end: "17:00".to_owned(),
                }],
            }],
            overrides: vec![DateOverride {
                date: NaiveDate::from_ymd_opt(2026, 7, 4).unwrap(),
                windows: vec![],
            }],
        }],
        default_schedule_id: Some(schedule_id),
        event_types: vec![BookingEventType {
            id: event_type_id,
            title: "30 min".to_owned(),
            slug: "30m".to_owned(),
            description: "Quick chat".to_owned(),
            duration_minutes: 30,
            location: "Macro".to_owned(),
            macro_call: true,
            google_meet: false,
            email_link_id: Some(Uuid::now_v7()),
            enabled: true,
            schedule_id,
            mode: SchedulingMode::RoundRobin,
            hosts: vec!["user@example.com".to_owned()],
            before_minutes: 5,
            after_minutes: 5,
            notice_minutes: 60,
            horizon_days: 30,
            interval_minutes: 15,
            daily_limit: Some(8),
            requires_confirmation: false,
            questions: vec![Question {
                id: question_id,
                label: "Topic".to_owned(),
                required: true,
            }],
        }],
        revision: 4,
    };
    let team_id = Some(Uuid::now_v7());
    let wire = save_settings_request(&acting, team_id, profile.clone());
    assert_eq!(
        parse_save_settings_request(wire).unwrap(),
        (acting.clone(), team_id, profile)
    );

    let booking = Booking {
        id: Uuid::now_v7(),
        event_type_id,
        title: "30 min".to_owned(),
        name: "Guest".to_owned(),
        email: "guest@example.com".to_owned(),
        starts_at: Utc.with_ymd_and_hms(2026, 6, 1, 14, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 6, 1, 14, 30, 0).unwrap(),
        time_zone: Tz::UTC,
        hosts: vec!["user@example.com".to_owned()],
        status: BookingStatus::Confirmed,
        attendance: BookingAttendance::Attended,
        reschedule_count: 1,
        rescheduled_at: Some(Utc.with_ymd_and_hms(2026, 5, 30, 12, 0, 0).unwrap()),
        abandoned_at: None,
        location: "https://macro.com/call/123".to_owned(),
        answers: BTreeMap::from([(question_id, "Roadmap".to_owned())]),
        question_labels: BTreeMap::from([(question_id, "Topic".to_owned())]),
    };
    assert_eq!(
        Booking::try_from(proto::Booking::from(booking.clone())).unwrap(),
        booking
    );

    let query = InsightQuery {
        from: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
        to: NaiveDate::from_ymd_opt(2026, 5, 31).unwrap(),
        time_zone: Tz::Europe__London,
        event_type_id: Some(event_type_id),
        host_id: Some("user@example.com".to_owned()),
    };
    let wire = get_booking_insights_request(&acting, team_id, query.clone());
    assert_eq!(
        parse_get_booking_insights_request(wire).unwrap(),
        (acting.clone(), team_id, query)
    );

    let counts = InsightCounts {
        total: 5,
        completed: 3,
        rescheduled: 1,
        cancelled: 1,
        guest_no_show: 0,
        host_no_show: 1,
    };
    let period = InsightPeriod {
        counts,
        meeting_minutes: 90.0,
        average_minutes: 30.0,
        days: BTreeMap::from([(NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(), counts)]),
        hours: vec![0; 24],
        event_counts: BTreeMap::from([(event_type_id, 5)]),
        host_counts: BTreeMap::from([("user@example.com".to_owned(), 5)]),
    };
    let insights = BookingInsights {
        as_of: Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
        previous_from: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
        previous_to: NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
        current: period.clone(),
        previous: period,
    };
    assert_eq!(
        BookingInsights::try_from(proto::BookingInsights::from(insights.clone())).unwrap(),
        insights
    );

    for change in [
        BookingChange::Approve,
        BookingChange::Cancel,
        BookingChange::Attendance {
            attendance: BookingAttendance::GuestNoShow,
        },
        BookingChange::Reschedule {
            starts_at: Utc.with_ymd_and_hms(2026, 6, 2, 16, 0, 0).unwrap(),
        },
    ] {
        let booking_id = Uuid::now_v7();
        let wire = change_booking_request(&acting, booking_id, change);
        assert_eq!(
            parse_change_booking_request(wire).unwrap(),
            (acting.clone(), booking_id, change)
        );
    }

    let slot = Slot {
        starts_at: Utc.with_ymd_and_hms(2026, 6, 2, 16, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 6, 2, 16, 30, 0).unwrap(),
    };
    assert_eq!(Slot::try_from(proto::Slot::from(slot)).unwrap(), slot);
}

#[test]
fn invalid_wire_inputs_are_refused_without_leaking_user_id() {
    // Missing acting_user.
    assert_eq!(
        parse_list_visible_calendars_request(proto::ListVisibleCalendarsRequest {
            acting_user: String::new(),
        })
        .unwrap_err(),
        ConversionError::Missing {
            field: "acting_user"
        }
    );

    // Invalid acting_user never echoes the raw value.
    let err = parse_list_visible_calendars_request(proto::ListVisibleCalendarsRequest {
        acting_user: "not an email with spaces".to_owned(),
    })
    .unwrap_err()
    .to_string();
    assert!(err.contains("acting_user"));
    assert!(!err.contains("not an email"));

    // Invalid color.
    let err = parse_set_calendar_color_request(proto::SetCalendarColorRequest {
        acting_user: "macro|user@example.com".to_owned(),
        calendar_id: Uuid::now_v7().to_string(),
        color: Some("red".to_owned()),
    })
    .unwrap_err();
    assert!(matches!(
        err,
        ConversionError::Invalid { field: "color", .. }
    ));

    // Empty recurrence_id on ThisEvent scope.
    let err = CalendarUpdateScope::try_from(proto::CalendarUpdateScope {
        scope: Some(proto::calendar_update_scope::Scope::ThisEvent(
            proto::ThisEventScope {
                recurrence_id: String::new(),
            },
        )),
    })
    .unwrap_err();
    assert_eq!(
        err,
        ConversionError::Missing {
            field: "recurrence_id"
        }
    );

    // Invalid ISO dates and non-canonical width, plus signed-year round-trip
    // (e.g. GetBookingInsights comparison period for 0000-01-01).
    assert!(naive_date("2026-02-30", "date").is_err());
    assert!(naive_date("2026-5-1", "date").is_err());
    assert!(naive_date("+2026-05-01", "date").is_err());
    let zero_year = NaiveDate::from_ymd_opt(0, 1, 1).unwrap();
    let negative_year = zero_year.pred_opt().unwrap();
    assert_eq!(format_naive_date(negative_year), "-0001-12-31");
    assert_eq!(
        naive_date(&format_naive_date(negative_year), "previous_from").unwrap(),
        negative_year
    );

    // Invalid IANA time zone.
    assert!(matches!(
        time_zone("Mars/Olympus", "time_zone"),
        Err(ConversionError::Invalid {
            field: "time_zone",
            ..
        })
    ));

    // Non-finite floats in insights.
    assert!(finite_f64(f64::NAN, "meeting_minutes").is_err());
    assert!(finite_f64(f64::INFINITY, "average_minutes").is_err());

    // Unspecified enum.
    let err = parse_respond_to_event_request(proto::RespondToEventRequest {
        acting_user: "macro|user@example.com".to_owned(),
        event_id: Uuid::now_v7().to_string(),
        calendar_id: None,
        response: proto::AttendeeResponseStatus::Unspecified.into(),
        scope: Some(CalendarRsvpScope::All.into()),
        responding_email: None,
    })
    .unwrap_err();
    assert_eq!(err, ConversionError::Missing { field: "response" });
}
