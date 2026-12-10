use opensearch_types::SearchIndex;

use crate::{
    OpensearchClient, Result,
    calendar_event_repair::{self, CalendarEventDeleteResult},
    delete,
    error::{OpensearchClientError, OpensearchOperation},
    retry::resend_on_lost_connection,
    upsert::{
        self,
        calendar_event::UpsertCalendarEventArgs,
        properties::{IndexedProperty, PropertyUpdate},
    },
};

impl OpensearchClient {
    /// Upserts a calendar event series master into the opensearch
    /// calendar_events index
    #[tracing::instrument(skip(self, args), fields(event_id=%args.event_id), err)]
    pub async fn upsert_calendar_event(
        &self,
        args: &UpsertCalendarEventArgs,
        index_override: Option<&str>,
    ) -> Result<()> {
        resend_on_lost_connection(|| {
            upsert::calendar_event::upsert_calendar_event(&self.inner, args, index_override)
        })
        .await
    }

    /// Deletes a calendar event from the opensearch calendar_events index
    #[tracing::instrument(skip(self), err)]
    pub async fn delete_calendar_event(
        &self,
        event_id: &str,
        index_override: Option<&str>,
    ) -> Result<()> {
        resend_on_lost_connection(|| {
            delete::calendar_event::delete_calendar_event_by_id(
                &self.inner,
                event_id,
                index_override,
            )
        })
        .await
    }

    /// Updates only the denormalized `properties` on an indexed calendar event
    #[tracing::instrument(skip(self, properties), err)]
    pub async fn update_calendar_event_properties(
        &self,
        event_id: &str,
        properties: &[IndexedProperty],
    ) -> Result<PropertyUpdate> {
        resend_on_lost_connection(|| {
            upsert::calendar_event::update_calendar_event_properties(
                &self.inner,
                event_id,
                properties,
                None,
            )
        })
        .await
    }

    /// Starts deleting every stale calendar-event document of `link_id`
    /// (excluding `excluded_event_ids`) as a throttled background OpenSearch
    /// task and returns its id without waiting, or adopts the delete already
    /// running for that link.
    #[tracing::instrument(
        skip(self, excluded_event_ids),
        fields(
            excluded = excluded_event_ids.len(),
            start = tracing::field::Empty,
        ),
        err
    )]
    pub async fn start_calendar_link_delete(
        &self,
        link_id: &str,
        excluded_event_ids: &[String],
        docs_per_second: i64,
    ) -> Result<delete::calendar_event::CalendarLinkDeleteStart> {
        use delete::calendar_event::CalendarLinkDeleteStart;
        let span = tracing::Span::current();
        if let Some(running) = self.running_calendar_link_delete(link_id).await? {
            span.record("start", "adopted");
            return Ok(CalendarLinkDeleteStart::AdoptedPreexisting(running));
        }
        match delete::calendar_event::start_calendar_link_delete(
            &self.inner,
            link_id,
            excluded_event_ids,
            docs_per_second,
        )
        .await
        {
            Err(error @ OpensearchClientError::RequestFailed { .. }) => {
                match self.running_calendar_link_delete(link_id).await {
                    Ok(Some(running)) => {
                        span.record("start", "adopted_after_lost_connection");
                        Ok(CalendarLinkDeleteStart::Started(running))
                    }
                    Ok(None) => Err(error),
                    Err(listing_error) => {
                        tracing::warn!(
                            error = ?listing_error,
                            "could not list running calendar link deletes after a lost start"
                        );
                        Err(error)
                    }
                }
            }
            Ok(started) => {
                span.record("start", "started");
                Ok(CalendarLinkDeleteStart::Started(started))
            }
            Err(error) => Err(error),
        }
    }

    /// Refreshes the calendar_events index, so a following search or
    /// delete-by-query sees every write so far.
    #[tracing::instrument(skip(self), err)]
    pub async fn refresh_calendar_events_index(&self) -> Result<()> {
        resend_on_lost_connection(|| {
            delete::email::refresh_index_for(
                &self.inner,
                SearchIndex::CalendarEvents.as_ref(),
                OpensearchOperation::RefreshCalendarEventsIndex,
            )
        })
        .await
    }

    /// The calendar link delete task OpenSearch is currently running for
    /// `link_id`, if any.
    #[tracing::instrument(skip(self), err)]
    pub async fn running_calendar_link_delete(
        &self,
        link_id: &str,
    ) -> Result<Option<delete::email::EmailDeleteTaskId>> {
        resend_on_lost_connection(|| {
            delete::calendar_event::running_calendar_link_delete(&self.inner, link_id)
        })
        .await
    }

    /// Reads a background calendar delete task's progress, or `None` when
    /// OpenSearch knows no task by that id.
    #[tracing::instrument(skip(self), err)]
    pub async fn calendar_delete_task(
        &self,
        task_id: &delete::email::EmailDeleteTaskId,
    ) -> Result<Option<delete::email::EmailDeleteTask>> {
        resend_on_lost_connection(|| {
            delete::calendar_event::calendar_delete_task(&self.inner, task_id)
        })
        .await
    }

    /// Deletes every calendar event document owned by `owner_id`.
    #[tracing::instrument(skip(self, owner_id), err)]
    pub async fn delete_calendar_events_by_owner_id(&self, owner_id: &str) -> Result<()> {
        resend_on_lost_connection(|| {
            delete::calendar_event::delete_calendar_events_by_owner_id(&self.inner, owner_id)
        })
        .await
    }

    /// Up to `size` event ids of the calendar_events index whose `entity_id`
    /// sorts after `after_event_id`, in `entity_id` order.
    #[tracing::instrument(skip(self), err)]
    pub async fn calendar_events_after(
        &self,
        after_event_id: Option<&str>,
        size: u16,
    ) -> Result<Vec<String>> {
        resend_on_lost_connection(|| {
            calendar_event_repair::calendar_events_after(
                &self.inner,
                SearchIndex::CalendarEvents.as_ref(),
                after_event_id,
                size,
            )
        })
        .await
    }

    /// Delete these calendar event documents from the calendar_events index in
    /// one `_bulk` request.
    #[tracing::instrument(skip(self, event_ids), fields(event_count = event_ids.len()), err)]
    pub async fn delete_indexed_calendar_events(
        &self,
        event_ids: &[String],
    ) -> Result<CalendarEventDeleteResult> {
        resend_on_lost_connection(|| {
            calendar_event_repair::delete_calendar_events(
                &self.inner,
                SearchIndex::CalendarEvents.as_ref(),
                event_ids,
            )
        })
        .await
    }
}
