use opensearch_types::SearchIndex;

use crate::{
    Result,
    delete::email::{
        EmailDeleteTask, EmailDeleteTaskId, delete_task_for, parse_started_task_for,
        running_link_delete_for,
    },
    error::{OpensearchClientError, OpensearchOperation},
};

#[cfg(test)]
mod test;

/// Deletes a calendar event doc by id. The calendar events index is flat with
/// `_id` = event id, so this is a direct delete. A missing-doc 404 is a no-op
/// — the event was never indexed or is already gone. A missing-index 404
/// (`index_not_found_exception`) is a real outage and must propagate.
#[tracing::instrument(skip(client))]
pub async fn delete_calendar_event_by_id(
    client: &opensearch::OpenSearch,
    event_id: &str,
    index_override: Option<&str>,
) -> Result<()> {
    let index = index_override.unwrap_or(SearchIndex::CalendarEvents.as_ref());
    let response = client
        .delete(opensearch::DeleteParts::IndexId(index, event_id))
        .send()
        .await
        .map_err(|err| {
            OpensearchClientError::request_failed(
                OpensearchOperation::DeleteCalendarEventById,
                &err,
            )
        })?;

    let status_code = response.status_code();
    if status_code.is_success() {
        return Ok(());
    }

    let body = response.text().await.map_err(|err| {
        OpensearchClientError::deserialization_failed(
            OpensearchOperation::DeleteCalendarEventById,
            &err,
        )
    })?;

    if status_code.as_u16() == 404 {
        let result = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| value["result"].as_str().map(str::to_owned));
        if result.as_deref() == Some("not_found") {
            tracing::debug!(event_id=%event_id, "calendar event not indexed; nothing to delete");
            return Ok(());
        }
    }

    tracing::error!(
        status_code = ?status_code,
        body = ?body,
        "error deleting calendar event by id"
    );

    Err(OpensearchClientError::Unknown {
        details: body,
        operation: OpensearchOperation::DeleteCalendarEventById,
    })
}

/// The `X-Opaque-Id` a calendar link's delete task carries, so a retry or a
/// second disconnect signal can adopt the running task instead of starting a
/// duplicate.
pub(crate) fn calendar_link_delete_opaque_id(link_id: &str) -> String {
    format!("calendar-link-delete:{link_id}")
}

/// Builds the `_delete_by_query` body for a disconnected calendar link. When
/// `excluded_event_ids` is non-empty (e.g. a calendar reconnected on the same
/// `email_link_id` before a delayed or replayed disconnect event ran), live
/// event IDs currently in Postgres are preserved while pre-disconnect orphans
/// are deleted.
pub(crate) fn calendar_link_delete_query(
    link_id: &str,
    excluded_event_ids: &[String],
) -> serde_json::Value {
    if excluded_event_ids.is_empty() {
        serde_json::json!({
            "query": {
                "term": {
                    "source_link_id": link_id
                }
            }
        })
    } else {
        serde_json::json!({
            "query": {
                "bool": {
                    "filter": [{ "term": { "source_link_id": link_id } }],
                    "must_not": [{ "ids": { "values": excluded_event_ids } }]
                }
            }
        })
    }
}

/// How [`crate::OpensearchClient::start_calendar_link_delete`] obtained its task id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarLinkDeleteStart {
    /// OpenSearch started a new background delete-by-query task for this call.
    Started(EmailDeleteTaskId),
    /// OpenSearch was already running a background delete-by-query task for
    /// this link before this call sent a request.
    AdoptedPreexisting(EmailDeleteTaskId),
}

impl CalendarLinkDeleteStart {
    pub fn into_parts(self) -> (EmailDeleteTaskId, bool) {
        match self {
            Self::Started(id) => (id, false),
            Self::AdoptedPreexisting(id) => (id, true),
        }
    }

    pub fn task_id(&self) -> &EmailDeleteTaskId {
        match self {
            Self::Started(id) | Self::AdoptedPreexisting(id) => id,
        }
    }
}

/// Starts deleting every stale calendar-event document of `link_id` (excluding
/// `excluded_event_ids`) as a throttled background OpenSearch task and returns
/// its task id without waiting.
pub(crate) async fn start_calendar_link_delete(
    client: &opensearch::OpenSearch,
    link_id: &str,
    excluded_event_ids: &[String],
    docs_per_second: i64,
) -> Result<EmailDeleteTaskId> {
    const OPERATION: OpensearchOperation = OpensearchOperation::StartCalendarLinkDelete;
    let response = client
        .delete_by_query(opensearch::DeleteByQueryParts::Index(&[
            SearchIndex::CalendarEvents.as_ref(),
        ]))
        .body(calendar_link_delete_query(link_id, excluded_event_ids))
        .wait_for_completion(false)
        .conflicts(opensearch::params::Conflicts::Proceed)
        .slices(opensearch::params::Slices::Auto)
        .requests_per_second(docs_per_second)
        .header(
            opensearch::http::headers::HeaderName::from_static("x-opaque-id"),
            opensearch::http::headers::HeaderValue::from_str(&calendar_link_delete_opaque_id(
                link_id,
            ))
            .map_err(|err| OpensearchClientError::SerializationFailed {
                details: err.to_string(),
                operation: OPERATION,
            })?,
        )
        .send()
        .await
        .map_err(|err| OpensearchClientError::request_failed(OPERATION, &err))?;

    let status_code = response.status_code();
    let body = response
        .text()
        .await
        .map_err(|err| OpensearchClientError::deserialization_failed(OPERATION, &err))?;
    if !status_code.is_success() {
        tracing::error!(
            status_code = ?status_code,
            body = ?body,
            "error starting a calendar link delete"
        );
        return Err(OpensearchClientError::Unknown {
            details: body,
            operation: OPERATION,
        });
    }
    parse_started_task_for(&body, OPERATION)
}

/// The calendar link delete task OpenSearch is running for `link_id`, if any.
pub(crate) async fn running_calendar_link_delete(
    client: &opensearch::OpenSearch,
    link_id: &str,
) -> Result<Option<EmailDeleteTaskId>> {
    running_link_delete_for(
        client,
        &calendar_link_delete_opaque_id(link_id),
        OpensearchOperation::RunningCalendarLinkDeletes,
    )
    .await
}

/// Reads a background calendar delete task's progress, or `None` when
/// OpenSearch knows no task by that id.
pub(crate) async fn calendar_delete_task(
    client: &opensearch::OpenSearch,
    task_id: &EmailDeleteTaskId,
) -> Result<Option<EmailDeleteTask>> {
    delete_task_for(client, task_id, OpensearchOperation::CalendarDeleteTask).await
}

/// Deletes every calendar event document owned by `owner_id`.
pub(crate) async fn delete_calendar_events_by_owner_id(
    client: &opensearch::OpenSearch,
    owner_id: &str,
) -> Result<()> {
    super::by_query::delete_matching(
        client,
        SearchIndex::CalendarEvents.as_ref(),
        serde_json::json!({ "term": { "owner_id": owner_id } }),
        OpensearchOperation::DeleteCalendarEventsByOwnerId,
    )
    .await
}
