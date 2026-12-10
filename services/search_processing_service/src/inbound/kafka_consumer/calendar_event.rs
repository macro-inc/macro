//! Maps calendar event changes to search-index reconciliations and processes them.

use macro_event_broker_core::MacroEvent as _;
use sqs_client::search::calendar_event::UpsertCalendarEvent;
use uuid::Uuid;
use {
    calendar_events_core::events::CalendarMacroEvent,
    calendar_events_core::events::CalendarTopicEvent,
};

use super::{Attempted, Attempts, KafkaProcessingContext};
use crate::process::calendar_event::{remove_calendar_event, upsert_calendar_event};

/// What one topic event asks the index to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CalendarIndexAction {
    /// Re-read the row and write the resulting document.
    Reindex,
    /// Drop the document. The row is already gone, so there is nothing to
    /// read — reindexing would spend a query to learn that.
    Remove,
    /// Drop every stale calendar document of a disconnected link in the
    /// background.
    RemoveLink { link_id: Uuid },
}

pub(super) fn index_action(event: &CalendarTopicEvent) -> (CalendarIndexAction, &'static str) {
    match event {
        CalendarTopicEvent::Created(_) => (CalendarIndexAction::Reindex, "calendar_event.created"),
        CalendarTopicEvent::Updated(_) => (CalendarIndexAction::Reindex, "calendar_event.updated"),
        CalendarTopicEvent::Deleted(_) => (CalendarIndexAction::Remove, "calendar_event.deleted"),
        CalendarTopicEvent::LinkDisconnected(metadata) => (
            CalendarIndexAction::RemoveLink {
                link_id: metadata.email_link_id,
            },
            "calendar.link_disconnected",
        ),
    }
}

/// Reconcile one event's search document, or start a link-wide removal.
pub(super) async fn process_calendar_event(
    context: &KafkaProcessingContext,
    event: &CalendarMacroEvent,
    partition: i32,
    offset: i64,
    attempts: &Attempts,
) -> Attempted {
    let opensearch_client = context.opensearch_client.as_ref();
    let entity_key = event.key().to_string();
    let (action, event_type) = index_action(&event.event().event);
    attempts
        .run(|attempt| {
            let entity_key = entity_key.clone();
            async move {
                tracing::trace!(
                    entity_key = entity_key,
                    event_type,
                    partition,
                    offset,
                    attempt,
                    "processing calendar search-index event"
                );
                match action {
                    CalendarIndexAction::Reindex => {
                        upsert_calendar_event(
                            opensearch_client,
                            &context.db,
                            &UpsertCalendarEvent {
                                event_id: entity_key.clone(),
                                index_override: None,
                            },
                        )
                        .await
                    }
                    CalendarIndexAction::Remove => {
                        remove_calendar_event(opensearch_client, &entity_key, None).await
                    }
                    CalendarIndexAction::RemoveLink { link_id } => {
                        context.calendar_link_deletes.start(link_id).await
                    }
                }
            }
        })
        .await
}
