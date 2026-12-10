//! Direct reads and deletes of documents in the `calendar_events` index, for
//! the repair job that removes documents whose `calendar_events` row is gone.

use crate::{
    Result,
    error::{OpensearchClientError, OpensearchOperation, write_refusal},
    upsert::REPORTED_ITEM_ERRORS,
};

#[cfg(test)]
mod test;

/// Outcome of deleting a batch of calendar-event documents.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CalendarEventDeleteResult {
    pub deleted: usize,
    /// Documents already absent, such as ones a live delete removed first.
    pub not_found: usize,
}

/// Up to `size` event ids of `index` whose `entity_id` sorts after
/// `after_event_id` (or from the first), in `entity_id` order. Calendar event
/// documents are flat (`_id` = `entity_id`), so paging on `entity_id` visits
/// each document once.
pub(crate) async fn calendar_events_after(
    client: &opensearch::OpenSearch,
    index: &str,
    after_event_id: Option<&str>,
    size: u16,
) -> Result<Vec<String>> {
    const OPERATION: OpensearchOperation = OpensearchOperation::ReadIndexedCalendarEvents;
    let mut body = serde_json::json!({
        "size": size,
        "_source": false,
        "track_total_hits": false,
        "query": { "match_all": {} },
        "sort": [{ "entity_id": "asc" }],
    });
    if let Some(after) = after_event_id {
        body["search_after"] = serde_json::json!([after]);
    }

    let response = client
        .search(opensearch::SearchParts::Index(&[index]))
        .body(body)
        .send()
        .await
        .map_err(|error| OpensearchClientError::request_failed(OPERATION, &error))?;
    let status = response.status_code();
    let body = response
        .text()
        .await
        .map_err(|error| OpensearchClientError::deserialization_failed(OPERATION, &error))?;
    if !status.is_success() {
        return Err(OpensearchClientError::Unknown {
            details: body,
            operation: OPERATION,
        });
    }

    parse_calendar_event_page(&body)
}

fn parse_calendar_event_page(body: &str) -> Result<Vec<String>> {
    const OPERATION: OpensearchOperation = OpensearchOperation::ReadIndexedCalendarEvents;
    let malformed = |details: String| OpensearchClientError::DeserializationFailed {
        details,
        operation: OPERATION,
    };
    let response: serde_json::Value =
        serde_json::from_str(body).map_err(|error| malformed(error.to_string()))?;
    let failed_shards = response["_shards"]["failed"].as_u64().unwrap_or_default();
    if failed_shards > 0 || response["timed_out"].as_bool() == Some(true) {
        return Err(OpensearchClientError::Unknown {
            details: format!(
                "{failed_shards} shards failed, timed out: {}: {}",
                response["timed_out"], response["_shards"]
            ),
            operation: OPERATION,
        });
    }
    let hits = response["hits"]["hits"]
        .as_array()
        .ok_or_else(|| malformed("search response has no hits array".to_owned()))?;

    hits.iter()
        .map(|hit| {
            let event_id = hit["sort"][0]
                .as_str()
                .ok_or_else(|| malformed(format!("hit has no entity_id sort key: {hit}")))?;
            if hit["_id"].as_str() != Some(event_id) {
                return Err(malformed(format!(
                    "hit _id does not match its entity_id sort key: {hit}"
                )));
            }
            Ok(event_id.to_owned())
        })
        .collect()
}

/// Delete `event_ids` from `index` in one `_bulk` request. A refused request
/// fails with [`OpensearchClientError::WritesRefused`]; any failed item other
/// than an already-absent document fails with
/// [`OpensearchClientError::BulkItemsFailed`].
pub(crate) async fn delete_calendar_events(
    client: &opensearch::OpenSearch,
    index: &str,
    event_ids: &[String],
) -> Result<CalendarEventDeleteResult> {
    const OPERATION: OpensearchOperation = OpensearchOperation::BulkDeleteCalendarEvents;
    if event_ids.is_empty() {
        return Ok(CalendarEventDeleteResult::default());
    }

    let body: Vec<String> = event_ids
        .iter()
        .map(|event_id| serde_json::json!({ "delete": { "_id": event_id } }).to_string())
        .collect();
    let response = client
        .bulk(opensearch::BulkParts::Index(index))
        .body(body)
        .send()
        .await
        .map_err(|error| OpensearchClientError::request_failed(OPERATION, &error))?;
    let status = response.status_code().as_u16();
    let body = response
        .text()
        .await
        .map_err(|error| OpensearchClientError::deserialization_failed(OPERATION, &error))?;

    classify_delete_response(status, &body)
}

fn classify_delete_response(status: u16, body: &str) -> Result<CalendarEventDeleteResult> {
    const OPERATION: OpensearchOperation = OpensearchOperation::BulkDeleteCalendarEvents;
    let parsed = serde_json::from_str::<serde_json::Value>(body);

    if !(200..300).contains(&status) {
        let error = parsed
            .map(|value| value["error"].clone())
            .unwrap_or_default();
        if let Some(cause) = write_refusal(status, &error) {
            return Err(OpensearchClientError::WritesRefused {
                details: body.to_owned(),
                cause,
                operation: OPERATION,
            });
        }
        return Err(OpensearchClientError::Unknown {
            details: body.to_owned(),
            operation: OPERATION,
        });
    }

    let response = parsed.map_err(|error| OpensearchClientError::DeserializationFailed {
        details: error.to_string(),
        operation: OPERATION,
    })?;
    let items = response["items"].as_array().ok_or_else(|| {
        OpensearchClientError::DeserializationFailed {
            details: "bulk response has no items array".to_owned(),
            operation: OPERATION,
        }
    })?;
    let mut result = CalendarEventDeleteResult::default();
    let mut failed = 0;
    let mut refusal = None;
    let mut errors: Vec<String> = Vec::new();
    for item in items {
        let delete = &item["delete"];
        let item_status = delete["status"]
            .as_u64()
            .and_then(|status| u16::try_from(status).ok())
            .unwrap_or_default();
        if (200..300).contains(&item_status) {
            result.deleted += 1;
            continue;
        }
        if item_status == 404 && delete["result"].as_str() == Some("not_found") {
            result.not_found += 1;
            continue;
        }

        failed += 1;
        let error = &delete["error"];
        refusal = refusal.or(write_refusal(item_status, error));
        let described = format!(
            "{}: {}",
            error["type"].as_str().unwrap_or("unknown"),
            error["reason"].as_str().unwrap_or_default()
        );
        if errors.len() < REPORTED_ITEM_ERRORS && !errors.contains(&described) {
            errors.push(described);
        }
    }

    if failed > 0 {
        return Err(OpensearchClientError::BulkItemsFailed {
            failed,
            total: items.len(),
            refusal,
            errors,
            operation: OPERATION,
        });
    }
    Ok(result)
}
