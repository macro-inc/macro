use std::sync::Mutex;

use chrono::{DateTime, Utc};
use macro_uuid::{Uuid, generate_uuid_v7};
use model_owner::Owner;
use rootcause::Report;
use task_date_firings::domain::models::{TaskDateFiring, TaskDateKind};
use task_date_firings::domain::ports::FiringHandler;

use super::RoutineTaskDates;
use scheduled_action_core::event_runs::{EventIngestion, EventIngestionResult};
use scheduled_action_core::event_trigger::{EventEntityType, EventName, IncomingEvent};

#[derive(Default)]
struct Recorded(Mutex<Vec<IncomingEvent>>);

impl EventIngestion for Recorded {
    async fn ingest(&self, event: &IncomingEvent) -> Result<EventIngestionResult, Report> {
        self.0.lock().unwrap().push(event.clone());
        Ok(EventIngestionResult::Admitted { inserted: 1 })
    }
}

fn firing(kind: TaskDateKind, fire_at: DateTime<Utc>) -> TaskDateFiring {
    TaskDateFiring {
        task_id: Uuid::from_u128(0x7a5c),
        kind,
        minutes_before: 0,
        fire_at,
        owner: Owner::Team(generate_uuid_v7()),
    }
}

#[tokio::test]
async fn a_firing_enters_admission_as_its_tasks_date_event_published_at_its_moment() {
    let handler = RoutineTaskDates::new(Recorded::default());
    let fire_at: DateTime<Utc> = "2026-12-05T14:00:00Z".parse().unwrap();
    let due = firing(TaskDateKind::Due, fire_at);
    let start = firing(TaskDateKind::Start, fire_at);

    handler.fired(&due).await.unwrap();
    handler.fired(&start).await.unwrap();
    handler.fired(&due).await.unwrap();

    let events = handler.ingestion.0.lock().unwrap().clone();
    let normalized: Vec<_> = events
        .iter()
        .map(|event| event.normalize().unwrap())
        .collect();
    assert_eq!(normalized[0].event_name(), EventName::TaskDue);
    assert_eq!(normalized[1].event_name(), EventName::TaskStarting);
    assert_eq!(normalized[0].entity_type(), EventEntityType::Document);
    assert_eq!(normalized[0].entity_id(), Some(Uuid::from_u128(0x7a5c)));
    assert_eq!(normalized[0].published_at(), fire_at);
    // A repeat is the same event, which admission keeps once per routine.
    assert_eq!(events[0].event_id, due.id());
    assert_eq!(events[2].event_id, events[0].event_id);
    assert_ne!(events[1].event_id, events[0].event_id);
}
