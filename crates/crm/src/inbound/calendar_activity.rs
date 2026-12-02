//! Calendar topic delivery and bounded durable CRM activity retry loop.

use std::{future::Future, time::Duration};

use calendar_events::domain::events::{CalendarMacroEvent, CalendarTopicEvent};
use kafka_util::{GroupName, KafkaEventConsumer};
use macro_event_broker::{KafkaConsumerAdapter, MacroEvent as _, MacroEventConsumerService};
use rdkafka::consumer::CommitMode;
use rootcause::prelude::{Report, ResultExt as _};
use tracing::Instrument;

use crate::domain::calendar_activity::CalendarActivityStore;

mod source {
    use super::CalendarMacroEvent;
    macro_event_broker::declare_topics!(CalendarSourceEvent: CalendarMacroEvent);
}
use source::CalendarSourceEvent;

struct CrmCalendarActivityGroup;
impl GroupName for CrmCalendarActivityGroup {
    const GROUP_NAME: &'static str = "crm-calendar-activity";
    const PREFETCH: kafka_util::Prefetch = kafka_util::Prefetch::Bounded {
        records: 1_000,
        partition_bytes: 1_048_576,
    };
}

/// Durable calendar activity listener. Topic offsets advance only after a
/// pending receipt is stored, not after a temporarily unready source is read.
pub struct CalendarActivityConsumer<S> {
    store: S,
}

impl<S: CalendarActivityStore> CalendarActivityConsumer<S> {
    /// Compose the topic listener over its CRM storage adapter.
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// Receive topic changes and retry the oldest due source-certification job.
    pub async fn run(
        &self,
        brokers: &str,
        shutdown: impl Future<Output = ()> + Send,
    ) -> Result<(), Report> {
        let consumer = KafkaEventConsumer::<CrmCalendarActivityGroup>::from_env(brokers)?;
        let consumer = KafkaConsumerAdapter::<CrmCalendarActivityGroup, ()>::new(consumer)
            .subscribe::<CalendarSourceEvent>()
            .context("failed to subscribe to calendar topic")?;
        let consumer = MacroEventConsumerService::<CalendarSourceEvent, _>::new(consumer);
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        let mut shutdown = std::pin::pin!(shutdown);
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                _ = ticker.tick() => {
                    // Four jobs per tick bounds transaction and source fan-out.
                    for _ in 0..4 {
                        let result = tokio::select! {
                            _ = &mut shutdown => return Ok(()),
                            result = self.store.process_next() => result,
                        };
                        match result {
                            Ok(true) => {},
                            Ok(false) => break,
                            Err(error) => { tracing::warn!(error = ?error, "CRM calendar activity claim failed"); break; },
                        }
                    }
                }
                result = consumer.recv() => {
                    let message = match result {
                        Ok(message) => message,
                        Err(error) => { tracing::warn!(error = ?error, "CRM calendar topic receive failed"); continue; },
                    };
                    let raw = message.inner();
                    let span = kafka_util::consumer_span(raw, CrmCalendarActivityGroup::GROUP_NAME);
                    let handled = async {
                    let decoded = message.decode_payload();
                    if let Ok(CalendarSourceEvent::CalendarMacroEvent(event)) = decoded {
                        match &event.event().event {
                            CalendarTopicEvent::Created(metadata) | CalendarTopicEvent::Updated(metadata) => {
                                tracing::Span::current().record("macro.event.id", tracing::field::display(metadata.event_id));
                                // A failed receipt never advances the partition offset.
                                let mut stored = false;
                                for attempt in 0..4 {
                                    match tokio::time::timeout(
                                        Duration::from_secs(5),
                                        self.store.enqueue(metadata.event_id, &metadata.owner_id),
                                    ).await {
                                        Ok(Ok(())) => { stored = true; break; },
                                        error => tracing::warn!(?error, attempt, "CRM calendar activity receipt failed"),
                                    }
                                    tokio::select! {
                                        _ = &mut shutdown => return Ok(()),
                                        _ = tokio::time::sleep(Duration::from_secs(1 << attempt)) => {}
                                    }
                                }
                                if !stored {
                                    let error = rootcause::report!("CRM calendar activity receipt failed after four attempts");
                                    kafka_util::record_span_error(&tracing::Span::current(), &error);
                                    return Err(error);
                                }
                            }
                            CalendarTopicEvent::Deleted(_) => {},
                        }
                    } else {
                        tracing::warn!("invalid CRM calendar topic payload; skipping poison record");
                    }
                    if let Err(error) = consumer.inner().commit_message(raw, CommitMode::Async) {
                        tracing::warn!(error = ?error, "CRM calendar offset commit failed");
                    }
                    Ok(())
                    }.instrument(span).await;
                    handled?;
                }
            }
        }
        Ok(())
    }
}
