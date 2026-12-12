//! Which documents the documents index holds a parent for, so a repair can
//! find the live documents that never reached search.

use std::collections::HashSet;

use crate::{
    Result,
    error::{OpensearchClientError, OpensearchOperation},
};

#[cfg(test)]
mod test;

const OPERATION: OpensearchOperation = OpensearchOperation::ReadIndexedDocuments;

/// The ids among `document_ids` whose parent `index` holds. A parent's id is
/// its document id, and every chunk sits under one, so the parent alone says
/// whether search can find the document.
pub(crate) async fn indexed_document_ids(
    client: &opensearch::OpenSearch,
    index: &str,
    document_ids: &[String],
) -> Result<HashSet<String>> {
    if document_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let body = serde_json::json!({
        "size": document_ids.len(),
        "_source": false,
        "track_total_hits": false,
        "query": {
            "bool": {
                "filter": [
                    { "ids": { "values": document_ids } },
                    { "term": { "document_relation": "document" } },
                ],
            },
        },
    });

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

    parse_indexed_ids(&body)
}

fn parse_indexed_ids(body: &str) -> Result<HashSet<String>> {
    let malformed = |details: String| OpensearchClientError::DeserializationFailed {
        details,
        operation: OPERATION,
    };
    let response: serde_json::Value =
        serde_json::from_str(body).map_err(|error| malformed(error.to_string()))?;
    // A document on a shard that did not answer would read as missing, and a
    // repair would index it again for nothing.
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
            hit["_id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| malformed(format!("hit has no id: {hit}")))
        })
        .collect()
}
