//! Outbound adapters for [`crate::domain::calendar_event_repair`]: paged reads
//! and `_bulk` deletes on the `calendar_events` OpenSearch index, and primary
//! key batch lookups on Postgres `calendar_events`.

use std::{collections::HashSet, sync::Arc};

use opensearch_client::{OpensearchClient, error::OpensearchClientError};
use rootcause::Report;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    calendar_event_repair::{
        CalendarEventDelete, CalendarEventIndex, CalendarEventIndexError, CalendarEventRows,
    },
    email_attachment_status::PageSize,
};

#[cfg(test)]
mod test;

pub struct OpenSearchCalendarEvents(pub Arc<OpensearchClient>);

impl CalendarEventIndex for OpenSearchCalendarEvents {
    async fn page_after(
        &self,
        after_event_id: Option<&str>,
        limit: PageSize,
    ) -> Result<Vec<String>, CalendarEventIndexError> {
        self.0
            .calendar_events_after(after_event_id, limit.get())
            .await
            .map_err(|error| {
                if error.refusal().is_some() {
                    CalendarEventIndexError::Refused(error.to_string())
                } else {
                    CalendarEventIndexError::Internal(Report::new(error).into_dynamic())
                }
            })
    }

    async fn delete(
        &self,
        event_ids: &[String],
    ) -> Result<CalendarEventDelete, CalendarEventIndexError> {
        let result = self
            .0
            .delete_indexed_calendar_events(event_ids)
            .await
            .map_err(|error| {
                if error.refusal().is_some() {
                    CalendarEventIndexError::Refused(error.to_string())
                } else if let OpensearchClientError::BulkItemsFailed { .. } = error {
                    CalendarEventIndexError::ItemsFailed(error.to_string())
                } else {
                    CalendarEventIndexError::Internal(Report::new(error).into_dynamic())
                }
            })?;

        Ok(CalendarEventDelete {
            deleted: result.deleted,
            not_found: result.not_found,
        })
    }
}

/// Primary-key batch lookups on `calendar_events`, one statement per page.
pub struct PgCalendarEventRows {
    db: PgPool,
}

impl PgCalendarEventRows {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

impl CalendarEventRows for PgCalendarEventRows {
    #[tracing::instrument(skip_all, fields(event_count = event_ids.len()), err(Debug))]
    async fn existing_events(&self, event_ids: &[Uuid]) -> Result<HashSet<Uuid>, Report> {
        if event_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let mut transaction = self.db.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;
        let ids = sqlx::query_scalar!(
            "SELECT id FROM calendar_events WHERE id = ANY($1)",
            event_ids,
        )
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(ids.into_iter().collect())
    }
}
