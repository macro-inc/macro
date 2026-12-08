use opensearch_types::SearchIndex;

use crate::{
    Result,
    error::{OpensearchClientError, OpensearchOperation},
};

/// Deletes all document nodes with the specified document_id
#[tracing::instrument(skip(client))]
pub async fn delete_document_by_id(
    client: &opensearch::OpenSearch,
    document_id: &str,
    index_override: Option<&str>,
) -> Result<()> {
    delete_document_nodes(
        client,
        document_id,
        serde_json::json!({ "term": { "entity_id": document_id } }),
        OpensearchOperation::DeleteDocumentById,
        index_override,
    )
    .await
}

/// Deletes the chunks of `document_id` other than the ones keyed by
/// `node_ids`, the chunks a reindex just wrote; the parent stays.
#[tracing::instrument(skip_all, fields(
    document_id = %document_id, kept = node_ids.len(), routing = "document_id", refresh = tracing::field::Empty,
    elapsed_ms = tracing::field::Empty, status = tracing::field::Empty,
    outcome = tracing::field::Empty, failure_type = tracing::field::Empty,
    took = tracing::field::Empty,
    total = tracing::field::Empty, deleted = tracing::field::Empty,
    batches = tracing::field::Empty, version_conflicts = tracing::field::Empty,
    timed_out = tracing::field::Empty, retries.search = tracing::field::Empty,
    retries.bulk = tracing::field::Empty, throttled_millis = tracing::field::Empty,
))]
pub async fn delete_document_chunks_except(
    client: &opensearch::OpenSearch,
    document_id: &str,
    node_ids: &[&str],
    index_override: Option<&str>,
) -> Result<()> {
    let kept: Vec<String> = std::iter::once(document_id.to_owned())
        .chain(
            node_ids
                .iter()
                .map(|node_id| format!("{document_id}:{node_id}")),
        )
        .collect();
    // Cleanup sees only refreshed chunks. A chunk added then removed within
    // one refresh interval can survive until the next reindex. Deletions become
    // searchable at the next scheduled refresh, as with email cleanup.
    let started = std::time::Instant::now();
    let span = tracing::Span::current();
    span.record("refresh", false);
    let operation = OpensearchOperation::DeleteStaleDocumentChunks;
    let result = async {
        let index = index_override.unwrap_or(SearchIndex::Documents.as_ref());
        let response = client
            .delete_by_query(opensearch::DeleteByQueryParts::Index(&[index]))
            .routing(&[document_id])
            .body(serde_json::json!({ "query": { "bool": {
                "filter": [{ "term": { "entity_id": document_id } }],
                "must_not": [{ "ids": { "values": kept } }]
            } } }))
            .send()
            .await
            .map_err(|err| OpensearchClientError::request_failed(operation, &err))?;
        let status = response.status_code();
        span.record("status", status.as_u16());
        let body = response
            .text()
            .await
            .map_err(|err| OpensearchClientError::deserialization_failed(operation, &err))?;
        let value = serde_json::from_str::<serde_json::Value>(&body).ok();
        if let Some(value) = &value {
            let failure_type = if status.is_success() {
                &value["failures"][0]["cause"]["type"]
            } else {
                &value["error"]["type"]
            };
            if let Some(failure_type) = failure_type.as_str() {
                span.record("failure_type", failure_type);
            }
            for field in [
                "took",
                "total",
                "deleted",
                "batches",
                "version_conflicts",
                "throttled_millis",
            ] {
                if let Some(count) = value[field].as_u64() {
                    span.record(field, count);
                }
            }
            if let Some(timed_out) = value["timed_out"].as_bool() {
                span.record("timed_out", timed_out);
            }
            if let Some(count) = value["retries"]["search"].as_u64() {
                span.record("retries.search", count);
            }
            if let Some(count) = value["retries"]["bulk"].as_u64() {
                span.record("retries.bulk", count);
            }
        }
        if !status.is_success() {
            return Err(cleanup_error(
                OpensearchClientError::Unknown {
                    details: body,
                    operation,
                },
                Some(status.as_u16()),
            ));
        }
        super::email::parse_deleted_by_query(&body, operation)
            .map_err(|error| cleanup_error(error, None))?;
        if value.is_some_and(|value| value["timed_out"].as_bool() == Some(true)) {
            return Err(OpensearchClientError::Unknown {
                details: "stale chunk cleanup timed out".into(),
                operation,
            });
        }
        Ok(())
    }
    .await;
    span.record("elapsed_ms", started.elapsed().as_secs_f64() * 1000.0);
    span.record(
        "outcome",
        if result.is_ok() { "success" } else { "failure" },
    );
    result
}

// Keep refusal classification for caller backoff, but never propagate server
// reasons or failed document payloads into the public method's error span.
fn cleanup_error(error: OpensearchClientError, status: Option<u16>) -> OpensearchClientError {
    let operation = OpensearchOperation::DeleteStaleDocumentChunks;
    if let Some(cause) = error.refusal().or_else(|| {
        status.and_then(|status| crate::error::write_refusal(status, &serde_json::Value::Null))
    }) {
        return OpensearchClientError::WritesRefused {
            details: "stale chunk cleanup refused".into(),
            cause,
            operation,
        };
    }
    if matches!(error, OpensearchClientError::DeserializationFailed { .. }) {
        return OpensearchClientError::DeserializationFailed {
            details: "invalid stale chunk cleanup response".into(),
            operation,
        };
    }
    OpensearchClientError::Unknown {
        details: status.map_or_else(
            || "stale chunk cleanup partially failed".into(),
            |status| format!("stale chunk cleanup HTTP {status}"),
        ),
        operation,
    }
}

async fn delete_document_nodes(
    client: &opensearch::OpenSearch,
    document_id: &str,
    query: serde_json::Value,
    operation: OpensearchOperation,
    index_override: Option<&str>,
) -> Result<()> {
    let index = index_override.unwrap_or(SearchIndex::Documents.as_ref());
    let response = client
        .delete_by_query(opensearch::DeleteByQueryParts::Index(&[index]))
        .body(serde_json::json!({ "query": query }))
        // Ensure the index reflects changes immediately
        .refresh(true)
        .send()
        .await
        .map_err(|err| OpensearchClientError::request_failed(operation, &err))?;

    let status_code = response.status_code();
    let body = response
        .text()
        .await
        .map_err(|err| OpensearchClientError::deserialization_failed(operation, &err))?;

    if status_code.is_success() {
        // A partial delete reads as an error: per-document failures or a
        // timeout leave some of what matched in place.
        super::email::parse_deleted_by_query(&body, operation)?;
        if serde_json::from_str::<serde_json::Value>(&body)
            .is_ok_and(|answer| answer["timed_out"].as_bool() == Some(true))
        {
            return Err(OpensearchClientError::Unknown {
                details: body,
                operation,
            });
        }
    } else {
        tracing::error!(
            status_code = ?status_code,
            body = ?body,
            document_id = %document_id,
            "error deleting documents by id"
        );

        return Err(OpensearchClientError::Unknown {
            details: body,
            operation,
        });
    }

    Ok(())
}

/// Deletes every document owned by `owner_id`.
///
/// Only parent docs carry `owner_id`, so the query matches those parents
/// directly and their child chunks via `has_parent`.
#[tracing::instrument(skip(client))]
pub async fn delete_document_by_owner_id(
    client: &opensearch::OpenSearch,
    owner_id: &str,
) -> Result<()> {
    let query = serde_json::json!({
        "query": {
            "bool": {
                "minimum_should_match": 1,
                "should": [
                    { "term": { "owner_id": owner_id } },
                    {
                        "has_parent": {
                            "parent_type": "document",
                            "query": { "term": { "owner_id": owner_id } }
                        }
                    }
                ]
            }
        }
    });

    let response = client
        .delete_by_query(opensearch::DeleteByQueryParts::Index(&[
            SearchIndex::Documents.as_ref(),
        ]))
        .body(query)
        .refresh(true) // Ensure the index reflects changes immediately
        .send()
        .await
        .map_err(|err| {
            OpensearchClientError::request_failed(
                OpensearchOperation::DeleteDocumentByOwnerId,
                &err,
            )
        })?;

    let status_code = response.status_code();

    if !status_code.is_success() {
        let body = response.text().await.map_err(|err| {
            OpensearchClientError::deserialization_failed(
                OpensearchOperation::DeleteDocumentByOwnerId,
                &err,
            )
        })?;

        tracing::error!(
            status_code = ?status_code,
            body = ?body,
            owner_id = %owner_id,
            "error deleting documents by owner id"
        );

        return Err(OpensearchClientError::Unknown {
            details: body,
            operation: OpensearchOperation::DeleteDocumentByOwnerId,
        });
    }

    Ok(())
}
