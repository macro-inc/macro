//! Maps property lifecycle events to search-index actions and processes them.

use macro_event_broker_core::MacroEvent as _;
use opensearch_client::OpensearchClient;
use properties_types::EntityType;
use sqlx::PgPool;
use {properties_core::events::PropertyMacroEvent, properties_core::events::PropertyTopicEvent};

use super::{
    Attempted, Attempts, Handled,
    attempts::{AttemptError, Diagnosis},
};
use crate::{
    EmailIndexer,
    domain::{
        email_index::{LeasePool, ThreadResume},
        missing_document_repair::FullIndexQueue,
    },
    process::{
        document::{RepairTrigger, queue_missing_document},
        properties::{PropertyRefresh, PropertyRefreshError, process_entity_property_update},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PropertyIndexAction<'a> {
    Reindex {
        entity_id: &'a str,
        entity_type: EntityType,
    },
    Ignore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PropertyEventDescription<'a> {
    pub(super) action: PropertyIndexAction<'a>,
    pub(super) event_type: &'static str,
}

pub(super) fn describe_property_event(event: &PropertyTopicEvent) -> PropertyEventDescription<'_> {
    match event {
        PropertyTopicEvent::Created(_) => PropertyEventDescription {
            action: PropertyIndexAction::Ignore,
            event_type: "property.created",
        },
        PropertyTopicEvent::Deleted(_) => PropertyEventDescription {
            action: PropertyIndexAction::Ignore,
            event_type: "property.deleted",
        },
        PropertyTopicEvent::OptionCreated(_) => PropertyEventDescription {
            action: PropertyIndexAction::Ignore,
            event_type: "property_option.created",
        },
        PropertyTopicEvent::OptionUpdated(_) => PropertyEventDescription {
            action: PropertyIndexAction::Ignore,
            event_type: "property_option.updated",
        },
        PropertyTopicEvent::OptionDeleted(_) => PropertyEventDescription {
            action: PropertyIndexAction::Ignore,
            event_type: "property_option.deleted",
        },
        PropertyTopicEvent::EntityPropertyUpdated(metadata) => PropertyEventDescription {
            action: PropertyIndexAction::Reindex {
                entity_id: &metadata.entity_id,
                entity_type: metadata.entity_type,
            },
            event_type: "entity_property.updated",
        },
        PropertyTopicEvent::EntityPropertyDeleted(metadata) => PropertyEventDescription {
            action: PropertyIndexAction::Reindex {
                entity_id: &metadata.entity_id,
                entity_type: metadata.entity_type,
            },
            event_type: "entity_property.deleted",
        },
        PropertyTopicEvent::EntityPropertiesCleared(metadata) => PropertyEventDescription {
            action: PropertyIndexAction::Reindex {
                entity_id: &metadata.entity_id,
                entity_type: metadata.entity_type,
            },
            event_type: "entity_properties.cleared",
        },
    }
}

impl AttemptError for PropertyRefreshError {
    fn diagnose(&self) -> Diagnosis {
        match self {
            Self::EmailThread(report) => report.diagnose(),
            Self::Other(error) => error.diagnose(),
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "each writer the handler needs is passed apart, so a test can pass its fakes"
)]
pub(super) async fn process_property_event(
    db: &PgPool,
    opensearch_client: &OpensearchClient,
    email_indexer: &EmailIndexer,
    full_index: &impl FullIndexQueue,
    event: &PropertyMacroEvent,
    partition: i32,
    offset: i64,
    attempts: &Attempts,
) -> Attempted {
    let description = describe_property_event(&event.event().event);
    let PropertyIndexAction::Reindex {
        entity_id,
        entity_type,
    } = description.action
    else {
        tracing::trace!(
            event_type = description.event_type,
            partition,
            offset,
            "ignoring property event without a search-index action"
        );
        return Ok((Handled::Ignored, 0));
    };

    // An email thread's later attempts go on from the last page an earlier one
    // wrote in full.
    let resume = &ThreadResume::default();
    attempts
        .run_handled(|attempt| async move {
            tracing::trace!(
                entity_id,
                entity_type = %entity_type,
                event_type = description.event_type,
                partition,
                offset,
                attempt,
                "processing property search-index event"
            );
            let refresh = process_entity_property_update(
                opensearch_client,
                email_indexer,
                db,
                entity_id,
                entity_type,
                LeasePool::Live,
                resume,
            )
            .await?;
            // A document's properties ride on its parent: one the index lacks
            // is indexed whole, properties included.
            if refresh == PropertyRefresh::NotIndexed
                && matches!(entity_type, EntityType::Document | EntityType::Task)
            {
                queue_missing_document(full_index, entity_id, RepairTrigger::PropertyEdit).await;
            }
            Ok::<_, PropertyRefreshError>(match refresh {
                PropertyRefresh::Written => Handled::Indexed,
                PropertyRefresh::NotIndexed => Handled::NoIndexChange,
                PropertyRefresh::UnindexedType => Handled::Ignored,
                PropertyRefresh::RefusedStale => Handled::RefusedStale,
            })
        })
        .await
}
