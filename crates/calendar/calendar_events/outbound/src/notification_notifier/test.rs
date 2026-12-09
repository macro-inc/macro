use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use notification_core::models::Notification;
use notification_core::models::SendNotificationRequest;
use notification_core::models::request::NotificationResult;
use notification_core::service::SendNotificationError;
use serde::Serialize;
use uuid::Uuid;

use calendar_events_core::models::{CalendarReminderFiring, EventTime};
use calendar_events_core::time_zone::ReminderTimeZones;

use super::*;

#[derive(Default)]
struct CapturingIngress(Mutex<Vec<serde_json::Value>>);

impl NotificationIngress for CapturingIngress {
    async fn send_notification<
        'a,
        T: Notification + Clone + 'static,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        self.0
            .lock()
            .unwrap()
            .push(serde_json::to_value(&req).expect("request serializes"));
        Ok(None)
    }
}

/// A 5:00–5:30 PM New York meeting that a guest on Pacific time booked, so
/// the event carries the guest's zone, for an owner whose primary calendar
/// is in New York.
fn booked_by_a_pacific_guest(method: ReminderDeliveryMethod) -> DueCalendarReminder {
    let starts_at = Utc.with_ymd_and_hms(2026, 12, 7, 22, 0, 0).unwrap();
    DueCalendarReminder {
        email_address: "calendar-owner@example.com".to_string(),
        firing: CalendarReminderFiring {
            method,
            event_id: Uuid::nil(),
            occurrence_key: starts_at.to_rfc3339(),
            minutes_before: 10,
            fire_at: starts_at - chrono::Duration::minutes(10),
        },
        owner_id: "macro|calendar-owner@example.com".to_string(),
        title: "Intro call".to_string(),
        time: EventTime::Timed {
            starts_at,
            ends_at: starts_at + chrono::Duration::minutes(30),
            time_zone: Some("America/Los_Angeles".to_string()),
        },
        time_zones: ReminderTimeZones {
            recipient_setting: None,
            recipient_primary_calendar: Some("America/New_York".to_string()),
            event: Some("America/Los_Angeles".to_string()),
            calendar: Some("America/Los_Angeles".to_string()),
        },
        declined: false,
    }
}

/// The request the notifier hands the ingress, as JSON text.
async fn sent(due: &DueCalendarReminder) -> String {
    let notifier = NotificationCalendarReminderNotifier::new(CapturingIngress::default());
    notifier.notify(due).await.unwrap();
    let sent = notifier.ingress.0.lock().unwrap();
    assert_eq!(sent.len(), 1);
    sent[0].to_string()
}

#[tokio::test]
async fn a_push_reminder_shows_the_owners_clock_not_the_guests() {
    let request = sent(&booked_by_a_pacific_guest(ReminderDeliveryMethod::Popup)).await;

    assert!(
        request.contains(r#""timeZone":"America/New_York""#),
        "{request}"
    );
    assert!(request.contains("5:00 PM – 5:30 PM"), "{request}");
    assert!(!request.contains("2:00 PM"), "{request}");
}

#[tokio::test]
async fn an_email_reminder_shows_the_owners_clock_not_the_guests() {
    let request = sent(&booked_by_a_pacific_guest(ReminderDeliveryMethod::Email)).await;

    assert!(request.contains("5:00 PM – 5:30 PM"), "{request}");
    assert!(!request.contains("2:00 PM"), "{request}");
}
