//! Permission-checked entity history for local activity diagnostics.

use std::{num::NonZeroU32, sync::Arc};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessReceipt, ViewAccessLevel};
use uuid::Uuid;

use super::ports::{ActivityFeedPage, ActivityPayloadVisibility, EntityActivityReads};
use crate::EntityType;

/// Why an entity history inspection failed.
#[derive(Debug, thiserror::Error)]
pub enum ActivityInspectionError {
    /// Diagnostics require a human viewer for payload authorization.
    #[error("activity inspection requires a user")]
    MissingViewer,
    /// The inspector accepts only the supported entity types.
    #[error("unsupported activity entity type")]
    UnsupportedEntityType,
    /// Each request scans at most 100 stored rows.
    #[error("activity limit must not exceed 100")]
    InvalidLimit,
    /// Storage or current payload authorization failed.
    #[error("activity inspection is unavailable")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Entity history with the same current payload visibility as ordinary reads.
pub struct ActivityInspector<R> {
    reads: R,
    payloads: Arc<dyn ActivityPayloadVisibility>,
}

impl<R: EntityActivityReads> ActivityInspector<R> {
    /// Compose the activity reader with primary-backed payload authorization.
    pub fn new(reads: R, payloads: Arc<dyn ActivityPayloadVisibility>) -> Self {
        Self { reads, payloads }
    }

    /// Inspect an authorized entity without changing the underlying raw-row cursor.
    #[tracing::instrument(name = "activity.inspect", skip_all, fields(entity_id = %receipt.entity().entity_id), err)]
    pub async fn read(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: NonZeroU32,
    ) -> Result<ActivityFeedPage, ActivityInspectionError> {
        let viewer = receipt
            .acting_user_id()
            .cloned()
            .ok_or(ActivityInspectionError::MissingViewer)?;
        let entity = receipt.entity();
        if !matches!(
            entity.entity_type,
            EntityType::CrmCompany
                | EntityType::CrmContact
                | EntityType::CrmPipeline
                | EntityType::Document
        ) {
            return Err(ActivityInspectionError::UnsupportedEntityType);
        }
        if limit.get() > 100 {
            return Err(ActivityInspectionError::InvalidLimit);
        }

        let mut page = self
            .reads
            .entity_feed(entity.entity_type, &entity.entity_id, cursor, limit)
            .await
            .map_err(|error| ActivityInspectionError::Unavailable(Box::new(error)))?;
        page.records = self
            .payloads
            .filter_payloads(Some(viewer), page.records)
            .await
            .map_err(ActivityInspectionError::Unavailable)?;
        Ok(page)
    }
}
