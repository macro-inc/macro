//! Notification-service implementations of the calendar reminder and join
//! request notifier ports.

use std::collections::HashSet;

use entity_kind::EntityType;
use macro_user_id::user_id::MacroUserIdStr;
use model_notifications::{CalendarEventJoinRequestMetadata, CalendarEventReminderMetadata};
use notification_core::models::SendNotificationRequestBuilder;
use notification_core::service::NotificationIngress;
use rootcause::Report;

use calendar_events_core::join_requests::CalendarJoinRequest;
use calendar_events_core::models::{DueCalendarReminder, EventTime, ReminderDeliveryMethod};
use calendar_events_core::ports::{CalendarJoinRequestNotifier, CalendarReminderNotifier};

#[cfg(test)]
mod test;

/// Delivers due calendar reminders by handing them to the notification
/// ingress, which owns everything downstream: recipient filtering,
/// persistence, websocket, and push.
#[derive(Debug, Clone)]
pub struct NotificationCalendarReminderNotifier<I> {
    ingress: I,
}

impl<I> NotificationCalendarReminderNotifier<I> {
    /// Wrap a notification ingress.
    pub fn new(ingress: I) -> Self {
        Self { ingress }
    }
}

impl<I: NotificationIngress> CalendarReminderNotifier for NotificationCalendarReminderNotifier<I> {
    #[tracing::instrument(err, skip_all, fields(event_id = %due.firing.event_id))]
    async fn notify(&self, due: &DueCalendarReminder) -> Result<(), Report> {
        let owner_id = MacroUserIdStr::parse_from_str(&due.owner_id).map_err(|error| {
            rootcause::report!("calendar reminder owner is not a macro user id: {error}")
                .into_dynamic()
        })?;
        let (starts_at, ends_at, start_date) = match due.time {
            EventTime::Timed {
                starts_at, ends_at, ..
            } => (Some(starts_at), Some(ends_at), None),
            EventTime::AllDay { start_date, .. } => (None, None, Some(start_date)),
        };
        let request = SendNotificationRequestBuilder {
            notification_entity: EntityType::CalendarEvent
                .with_entity_string(due.firing.event_id.to_string()),
            secondary_notification_entity: None,
            notification: CalendarEventReminderMetadata {
                event_id: due.firing.event_id,
                occurrence_key: due.firing.occurrence_key.clone(),
                title: due.title.clone(),
                starts_at,
                ends_at,
                start_date,
                time_zone: due
                    .time_zones
                    .resolve()
                    .map(|zone| zone.time_zone.name().to_owned()),
                minutes_before: due.firing.minutes_before,
            },
            // Must stay None. A recipient who is also the sender is filtered
            // out of their own notification, and a calendar reminder's only
            // recipient is the event's owner.
            sender_id: None,
            recipient_ids: HashSet::from([owner_id.clone()]),
        }
        .into_request();

        let result = match due.firing.method {
            ReminderDeliveryMethod::Popup => {
                self.ingress
                    .send_notification(request.with_apns().with_conn_gateway())
                    .await
            }
            ReminderDeliveryMethod::Email => {
                let destination = MacroUserIdStr::try_from_email(&due.email_address)
                    .map_err(|error| rootcause::report!(error).into_dynamic())?;
                self.ingress
                    .send_notification(request.with_email_destination(&owner_id, destination)?)
                    .await
            }
        };
        result.map_err(|error| {
            tracing::error!(
                error = ?error,
                event_id = %due.firing.event_id,
                "calendar reminder notification rejected"
            );
            rootcause::report!("failed to send calendar reminder notification").into_dynamic()
        })?;

        Ok(())
    }
}

/// Tells the person who shared an event about a request to join it, through
/// the notification ingress. The requester is the sender, so the sharer sees
/// who asked.
#[derive(Debug, Clone)]
pub struct NotificationCalendarJoinRequestNotifier<I> {
    ingress: I,
}

impl<I> NotificationCalendarJoinRequestNotifier<I> {
    /// Wrap a notification ingress.
    pub fn new(ingress: I) -> Self {
        Self { ingress }
    }
}

impl<I: NotificationIngress> CalendarJoinRequestNotifier
    for NotificationCalendarJoinRequestNotifier<I>
{
    #[tracing::instrument(skip_all, fields(event_id = %request.event_id, request_id = %request.id))]
    async fn notify_join_request(
        &self,
        sharer_id: &str,
        request: &CalendarJoinRequest,
        event_title: &str,
    ) {
        let (Ok(sharer), Ok(requester)) = (
            MacroUserIdStr::parse_from_str(sharer_id),
            MacroUserIdStr::parse_from_str(&request.requester_id),
        ) else {
            tracing::error!("calendar join request parties are not macro user ids");
            return;
        };
        let notification = SendNotificationRequestBuilder {
            notification_entity: EntityType::CalendarEvent
                .with_entity_string(request.event_id.to_string()),
            secondary_notification_entity: None,
            notification: CalendarEventJoinRequestMetadata {
                request_id: request.id,
                event_id: request.event_id,
                title: event_title.to_string(),
            },
            sender_id: Some(requester),
            recipient_ids: HashSet::from([sharer]),
        }
        .into_request()
        .with_apns()
        .with_conn_gateway();
        if let Err(error) = self.ingress.send_notification(notification).await {
            tracing::error!(error = ?error, "calendar join request notification rejected");
        }
    }
}
