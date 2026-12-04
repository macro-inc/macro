//! What the real Google Calendar adapter records in its spans and logs,
//! captured with an isolated subscriber. A test binary of its own: tests
//! running in parallel without the subscriber would register the adapter's
//! callsites as uninteresting and hide its spans from the capture.

use std::sync::{Arc, Mutex};

use calendar_events_core::models::CalendarEventPatch;
use calendar_events_outbound::google::GoogleCalendarClient;
use chrono::{DateTime, Utc};
use gmail_emulator::{GmailEmulator, NewEvent, Seed, SeedCalendar, SeedMailbox};
use serde_json::json;
use tracing::instrument::WithSubscriber;
use tracing_subscriber::fmt::format::FmtSpan;
use uuid::Uuid;
use {
    calendar_events_core::models::CalendarEventDraft,
    calendar_events_core::models::CalendarProvider, calendar_events_core::models::EventTime,
    calendar_events_core::models::GoogleSyncPlan, calendar_events_core::models::GoogleWatchConfig,
    calendar_events_core::models::OccurrenceRange,
    calendar_events_core::models::ProviderCalendarTarget,
};
use {
    calendar_events_core::ports::CalendarMutationProvider,
    calendar_events_core::ports::GoogleCalendarProvider,
    calendar_events_core::ports::GoogleEventSyncContext,
};

const ADA: &str = "ada@example.com";

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

fn instant(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value).unwrap().to_utc()
}

/// Ada's primary calendar, whose Google id is her address, as sync and
/// mutations address it.
fn primary_calendar() -> ProviderCalendarTarget {
    let starts_at = instant("2026-11-01T00:00:00Z");
    let ends_at = instant("2026-12-01T00:00:00Z");
    ProviderCalendarTarget {
        binding: None,
        provider: CalendarProvider::Google,
        owner_id: "macro|ada@example.com".to_string(),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: ADA.to_string(),
        observed_access_role: Some("owner".to_string()),
        is_read_only: false,
        range: OccurrenceRange {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        },
    }
}

fn planning() -> CalendarEventDraft {
    CalendarEventDraft {
        idempotency_key: None,
        title: "Planning".to_string(),
        description: None,
        location: None,
        time: EventTime::Timed {
            starts_at: instant("2026-11-10T15:00:00Z"),
            ends_at: instant("2026-11-10T16:00:00Z"),
            time_zone: None,
        },
        attendees: Vec::new(),
        recurrence_lines: Vec::new(),
        visibility: None,
        transparency: None,
        reminders: None,
        conference: None,
        out_of_office: None,
        guest_policy: None,
    }
}

/// A primary calendar's Google id is its owner's address, so the adapter's
/// spans and logs name the calendar by Macro's id. Fails while a sync, a
/// watch or a write records the provider id.
#[tokio::test]
async fn google_calendar_spans_name_a_primary_calendar_by_macros_id() {
    let emulator = GmailEmulator::start(Seed {
        mailboxes: vec![SeedMailbox {
            calendars: vec![SeedCalendar {
                events: vec![NewEvent::from_json(json!({
                    "id": "design1",
                    "summary": "Design review",
                    "start": { "dateTime": "2026-11-05T15:00:00Z" },
                    "end": { "dateTime": "2026-11-05T16:00:00Z" },
                }))],
                ..SeedCalendar::default()
            }],
            ..SeedMailbox::new(ADA)
        }],
        ..Seed::default()
    })
    .await
    .unwrap();
    let client =
        GoogleCalendarClient::new_with_url(reqwest::Client::new(), emulator.calendar_url());
    let token = emulator.access_token(ADA).unwrap();
    let target = primary_calendar();
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_span_events(FmtSpan::CLOSE)
        .with_env_filter("calendar_events=trace")
        .with_writer(captured.clone())
        .finish();

    async {
        client
            .sync_events(
                &token,
                GoogleEventSyncContext {
                    target: target.clone(),
                    sync_token: None,
                    plan: GoogleSyncPlan::FullSnapshot,
                },
            )
            .await
            .unwrap();
        client
            .create_event(&token, &target, &planning())
            .await
            .unwrap();
        // No one listens at the address; the watch itself is what is traced.
        let config = GoogleWatchConfig {
            address: "http://127.0.0.1:9/calendar/watch/notifications".to_string(),
            token: "channel-token".to_string(),
        };
        client
            .watch_calendar(
                &token,
                target.email_link_id,
                target.calendar_id,
                &target.provider_calendar_id,
                Uuid::now_v7(),
                &config,
            )
            .await
            .unwrap();
        // A request that never reaches Google fails with the URL it was for.
        let unreachable =
            GoogleCalendarClient::new_with_url(reqwest::Client::new(), "http://127.0.0.1:9".into());
        unreachable
            .create_event(&token, &target, &planning())
            .await
            .unwrap_err();
    }
    .with_subscriber(subscriber)
    .await;

    let output = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    for span in ["sync_events", "create_event", "watch_calendar"] {
        assert!(output.contains(span), "{span} was not traced:\n{output}");
    }
    assert!(
        output.contains(&format!("calendar_id={}", target.calendar_id)),
        "{output}"
    );
    // Google's shared calendars stay distinguishable without their ids.
    assert!(output.contains("system_calendar=false"), "{output}");
    assert!(
        output.contains("error"),
        "the failed request was not traced:\n{output}"
    );
    // The address as it appears in a request URL.
    let encoded = ADA.replace('@', "%40");
    assert!(
        !output.contains(ADA) && !output.contains(&encoded),
        "{output}"
    );
}

/// The values `field` held when `span` itself closed, leaving out the close
/// of any span inside it, whose line repeats its parents' fields.
fn closed_span_field(output: &str, span: &str, field: &str) -> Vec<String> {
    let opening = format!("{span}{{");
    let key = format!("{field}=\"");
    output
        .lines()
        .filter_map(|line| {
            let (context, event) = line.split_once(": calendar_events")?;
            if !(event.ends_with(": close") || event.contains(": close ")) {
                return None;
            }
            let own = context
                .rsplit("}:")
                .next()?
                .trim_start_matches(|c: char| c.is_ascii_uppercase() || c == ' ');
            let value = own.strip_prefix(&opening)?.split(&key).nth(1)?;
            value.split('"').next().map(str::to_string)
        })
        .collect()
}

fn timed(starts_at: &str, ends_at: &str) -> EventTime {
    EventTime::Timed {
        starts_at: instant(starts_at),
        ends_at: instant(ends_at),
        time_zone: None,
    }
}

/// A write to one occurrence records how the adapter found it at Google: near
/// its original start, moved away from it, or nowhere.
#[tokio::test]
async fn an_occurrence_write_records_how_its_occurrence_was_found() {
    // Seeded rather than created through the adapter: a call outside a
    // captured subscriber would hide the adapter's spans from the other test.
    let series_id = "series01".to_string();
    let emulator = GmailEmulator::start(Seed {
        mailboxes: vec![SeedMailbox {
            calendars: vec![SeedCalendar {
                events: vec![NewEvent::from_json(json!({
                    "id": series_id,
                    "summary": "Planning",
                    "start": { "dateTime": "2026-11-06T18:00:00Z" },
                    "end": { "dateTime": "2026-11-06T19:00:00Z" },
                    "recurrence": ["RRULE:FREQ=WEEKLY;COUNT=4"],
                }))],
                ..SeedCalendar::default()
            }],
            ..SeedMailbox::new(ADA)
        }],
        ..Seed::default()
    })
    .await
    .unwrap();
    let client =
        GoogleCalendarClient::new_with_url(reqwest::Client::new(), emulator.calendar_url());
    let token = emulator.access_token(ADA).unwrap();
    let target = primary_calendar();
    let lookups = |patch: CalendarEventPatch, recurrence_id: &'static str| {
        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_span_events(FmtSpan::CLOSE)
            .with_env_filter("calendar_events=trace")
            .with_writer(captured.clone())
            .finish();
        let (client, token, target, series_id) = (&client, &token, &target, &series_id);
        async move {
            client
                .update_event_instance(token, target, series_id, recurrence_id, &patch)
                .with_subscriber(subscriber)
                .await
                .unwrap();
            let output = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
            closed_span_field(&output, "update_event_instance", "instance_lookup")
        }
    };
    let monday = CalendarEventPatch {
        time: Some(timed("2026-11-16T14:00:00Z", "2026-11-16T16:00:00Z")),
        ..CalendarEventPatch::default()
    };
    let renamed = CalendarEventPatch {
        title: Some("Planning (Monday)".to_string()),
        ..CalendarEventPatch::default()
    };

    assert_eq!(
        lookups(monday, "2026-11-13T18:00:00+00:00").await,
        vec!["near"]
    );
    assert_eq!(
        lookups(renamed.clone(), "2026-11-13T18:00:00+00:00").await,
        vec!["moved"]
    );
    assert_eq!(
        lookups(renamed, "2026-11-14T18:00:00+00:00").await,
        vec!["none"]
    );
}
