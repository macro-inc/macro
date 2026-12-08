//! Routines' "Task is due" and "Task starts" triggers: each task date the
//! timer fires enters event admission as a `task.due` or `task.starting` event
//! about its task, so routines match it as they match any other event.

use rootcause::Report;
use task_date_firings_core::models::TaskDateFiring;
use task_date_firings_core::ports::FiringHandler;

use scheduled_action_core::event_runs::{EventIngestion, EventIngestionResult};
use scheduled_action_core::event_trigger::{EventPayload, IncomingEvent, TaskDateArrived};

#[cfg(test)]
mod test;

/// Hands task date firings to event admission.
pub struct RoutineTaskDates<I> {
    ingestion: I,
}

impl<I> RoutineTaskDates<I> {
    /// Firings admitted through `ingestion`.
    pub fn new(ingestion: I) -> Self {
        Self { ingestion }
    }
}

impl<I: EventIngestion> FiringHandler for RoutineTaskDates<I> {
    async fn fired(&self, firing: &TaskDateFiring) -> Result<(), Report> {
        // The firing's id is the event's, so admitting it again after a
        // retry adds no run, and its moment is the event's publication, so
        // only routines turned on by then take it.
        let event = IncomingEvent {
            event_id: firing.id(),
            schema_version: 1,
            routine_id: None,
            cascade: None,
            agent_correlation_id: None,
            payload: EventPayload::TaskDate(TaskDateArrived {
                task_id: firing.task_id,
                kind: firing.kind,
            }),
        };
        match self.ingestion.ingest(&event).await? {
            EventIngestionResult::Admitted { .. } => Ok(()),
            EventIngestionResult::Rejected(reason) => {
                tracing::warn!(%reason, "task date event rejected by admission");
                Ok(())
            }
        }
    }
}
