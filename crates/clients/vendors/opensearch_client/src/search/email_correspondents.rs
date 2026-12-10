//! Aggregations over `emails` doc values for Mail search `from:` and `to:`
//! correspondent autocomplete.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::Duration;

use opensearch_types::SearchIndex;
use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentBucket, EmailCorrespondentRole,
    has_min_correspondent_query_length, noreply_spelling_variant,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Result;
use crate::error::{OpensearchClientError, OpensearchOperation, TransportFailure};
use crate::search::model::Shards;

#[cfg(test)]
mod test;

const OPERATION: OpensearchOperation = OpensearchOperation::SuggestEmailCorrespondents;

/// Collector-phase OpenSearch timeout returning partial buckets before task
/// cancellation fires.
const AGGREGATION_TIMEOUT: &str = "1500ms";

/// Coordinating-task cancellation interval that aborts parent and shard tasks
/// on OpenSearch before `search_service` gives up.
const CANCEL_AFTER_TIME_INTERVAL: &str = "2s";
const CANCEL_AFTER_MILLIS: i32 = 2_000;

/// Per-request HTTP deadline on the OpenSearch socket (`> CANCEL_AFTER_TIME_INTERVAL`
/// and `< search_service`'s `3s` outer budget).
const CLIENT_REQUEST_TIMEOUT: Duration = Duration::from_millis(2_500);

/// Per-shard document scan cap for `from:` (`1` aggregated `sender` field).
const FROM_TERMINATE_AFTER: usize = 5_000;

/// Per-shard document scan cap for `to:` (`3` aggregated `recipients`/`cc`/`bcc` fields).
const TO_TERMINATE_AFTER: usize = 2_500;

/// Shortest trailing word expanded via `match_bool_prefix` on analyzed `.parts`
/// and display-name fields; shorter trailing words after an earlier `>= 3`-char
/// word use bounded `match_phrase_prefix`.
const MIN_ANALYZED_PREFIX_LEN: usize = 3;

/// Maximum shard term expansions when a multi-token query ends in a 1-2 char word.
const MATCH_PHRASE_PREFIX_MAX_EXPANSIONS: usize = 50;

/// Hard upper bound on per-field `terms` bucket count requested from OpenSearch.
const MAX_BUCKET_SIZE: usize = 100;

fn role_fields(
    role: EmailCorrespondentRole,
) -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
) {
    match role {
        EmailCorrespondentRole::From => (&["sender"], &["sender.parts"], &["sender_name"]),
        EmailCorrespondentRole::To => (
            &["recipients", "cc", "bcc"],
            &["recipients.parts", "cc.parts", "bcc.parts"],
            &["recipient_names", "cc_names", "bcc_names"],
        ),
    }
}

fn terminate_after_for_role(role: EmailCorrespondentRole) -> usize {
    match role {
        EmailCorrespondentRole::From => FROM_TERMINATE_AFTER,
        EmailCorrespondentRole::To => TO_TERMINATE_AFTER,
    }
}

fn analyzed_field_clause(field: &str, query: &str) -> Value {
    let Some(last) = query.chars().last() else {
        return json!({
            "match": {
                field: {
                    "query": query,
                    "operator": "and",
                }
            }
        });
    };
    if !last.is_alphanumeric() {
        return json!({
            "match": {
                field: {
                    "query": query,
                    "operator": "and",
                }
            }
        });
    }
    let trailing_word_len = query
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric())
        .count();
    if trailing_word_len >= MIN_ANALYZED_PREFIX_LEN {
        json!({
            "match_bool_prefix": {
                field: {
                    "query": query,
                    "operator": "and",
                }
            }
        })
    } else {
        json!({
            "match_phrase_prefix": {
                field: {
                    "query": query,
                    "max_expansions": MATCH_PHRASE_PREFIX_MAX_EXPANSIONS,
                }
            }
        })
    }
}

fn keyword_prefix_clause(field: &str, value: &str) -> Value {
    json!({
        "prefix": {
            field: {
                "value": value,
            }
        }
    })
}

fn build_match_filter(
    lower_query: &str,
    address_fields: &[&str],
    part_fields: &[&str],
    name_fields: &[&str],
) -> Option<Value> {
    if !has_min_correspondent_query_length(lower_query) {
        return None;
    }

    let mut should = Vec::new();
    let has_whitespace = lower_query.chars().any(char::is_whitespace);

    if lower_query.starts_with('@') {
        let domain = lower_query.trim_start_matches('@').trim();
        for field in part_fields {
            should.push(analyzed_field_clause(field, domain));
        }
    } else if lower_query.contains('@') && !has_whitespace {
        for field in address_fields {
            should.push(keyword_prefix_clause(field, lower_query));
        }
    } else {
        if !has_whitespace {
            let alternate = noreply_spelling_variant(lower_query);
            for field in address_fields {
                should.push(keyword_prefix_clause(field, lower_query));
                if let Some(variant) = &alternate {
                    should.push(keyword_prefix_clause(field, variant));
                }
            }
        }
        for field in part_fields {
            should.push(analyzed_field_clause(field, lower_query));
        }
        for field in name_fields {
            should.push(analyzed_field_clause(field, lower_query));
        }
    }

    Some(if should.len() == 1 {
        should.pop().unwrap_or(Value::Null)
    } else {
        json!({
            "bool": {
                "minimum_should_match": 1,
                "should": should,
            }
        })
    })
}

/// Builds the OpenSearch `_search` request body for correspondent suggestions,
/// or `None` when the arguments are empty or shorter than the 3-character minimum.
pub(crate) fn build_correspondent_aggregation_body(
    args: &EmailCorrespondentAggregationArgs,
) -> Option<Value> {
    if args.link_ids.is_empty() || args.bucket_size == 0 {
        return None;
    }
    let lower_query = args.query.trim().to_lowercase();
    let (address_fields, part_fields, name_fields) = role_fields(args.role);
    let match_filter = build_match_filter(&lower_query, address_fields, part_fields, name_fields)?;
    let size = args.bucket_size.clamp(1, MAX_BUCKET_SIZE);

    let mut aggs = Map::with_capacity(address_fields.len());
    for field in address_fields {
        aggs.insert(
            (*field).to_string(),
            json!({
                "terms": {
                    "field": field,
                    "size": size,
                    "execution_hint": "map",
                    "exclude": [""],
                },
                "aggs": {
                    "latest": {
                        "max": {
                            "field": "sent_at_millis",
                        }
                    }
                }
            }),
        );
    }

    Some(json!({
        "size": 0,
        "track_total_hits": false,
        "terminate_after": terminate_after_for_role(args.role),
        "timeout": AGGREGATION_TIMEOUT,
        "query": {
            "bool": {
                "filter": [
                    {
                        "terms": {
                            "link_id": args.link_ids,
                        }
                    },
                    match_filter,
                ]
            }
        },
        "aggs": aggs,
    }))
}

#[derive(Debug, Deserialize)]
struct CorrespondentAggregationResponse {
    took: i32,
    timed_out: bool,
    _shards: Shards,
    #[serde(default)]
    aggregations: HashMap<String, TermsBuckets>,
}

#[derive(Debug, Deserialize)]
struct TermsBuckets {
    #[serde(default)]
    buckets: Vec<RawBucket>,
}

#[derive(Debug, Deserialize)]
struct RawBucket {
    key: String,
    doc_count: u64,
    #[serde(default)]
    latest: Option<MaxMillis>,
}

#[derive(Debug, Deserialize)]
struct MaxMillis {
    value: Option<f64>,
}

pub(crate) fn parse_correspondent_aggregation_response(
    text: &str,
    role: EmailCorrespondentRole,
) -> Result<(Vec<EmailCorrespondentBucket>, i32, bool)> {
    let parsed: CorrespondentAggregationResponse = serde_json::from_str(text).map_err(|error| {
        OpensearchClientError::DeserializationFailed {
            // Omit raw body so email addresses in buckets never enter error logs.
            details: error.to_string(),
            operation: OPERATION,
        }
    })?;

    if parsed._shards.failed > 0 {
        tracing::warn!(
            operation = %OPERATION,
            failed = parsed._shards.failed,
            total = parsed._shards.total,
            "opensearch correspondent aggregation returned partial shard results"
        );
    }

    let (address_fields, _, _) = role_fields(role);
    let mut merged: HashMap<String, (u64, Option<i64>)> = HashMap::new();
    for field in address_fields {
        let Some(terms) = parsed.aggregations.get(*field) else {
            continue;
        };
        for bucket in &terms.buckets {
            let email = bucket.key.trim().to_lowercase();
            if email.is_empty() {
                continue;
            }
            let latest = bucket
                .latest
                .as_ref()
                .and_then(|agg| agg.value)
                .filter(|value| value.is_finite())
                .map(|value| value as i64);
            let entry = merged.entry(email).or_insert((0, None));
            entry.0 = entry.0.saturating_add(bucket.doc_count);
            entry.1 = match (entry.1, latest) {
                (Some(existing), Some(next)) => Some(existing.max(next)),
                (Some(existing), None) => Some(existing),
                (None, next) => next,
            };
        }
    }

    let mut buckets: Vec<EmailCorrespondentBucket> = merged
        .into_iter()
        .map(
            |(email, (doc_count, latest_sent_at_millis))| EmailCorrespondentBucket {
                email,
                doc_count,
                latest_sent_at_millis,
            },
        )
        .collect();
    buckets.sort_by(|a, b| {
        (
            Reverse(a.latest_sent_at_millis),
            Reverse(a.doc_count),
            &a.email,
        )
            .cmp(&(
                Reverse(b.latest_sent_at_millis),
                Reverse(b.doc_count),
                &b.email,
            ))
    });

    Ok((buckets, parsed.took, parsed.timed_out))
}

pub(crate) fn is_task_cancelled_body(body: &str) -> bool {
    let Ok(parsed) = serde_json::from_str::<Value>(body) else {
        return false;
    };
    let error = &parsed["error"];
    error["type"].as_str() == Some("task_cancelled_exception")
        || error["caused_by"]["type"].as_str() == Some("task_cancelled_exception")
        || error["root_cause"].as_array().is_some_and(|causes| {
            causes
                .iter()
                .any(|cause| cause["type"].as_str() == Some("task_cancelled_exception"))
        })
}

pub(crate) async fn suggest_email_correspondents(
    client: &opensearch::OpenSearch,
    args: &EmailCorrespondentAggregationArgs,
    index_override: Option<&str>,
) -> Result<(Vec<EmailCorrespondentBucket>, i32, bool)> {
    let Some(body) = build_correspondent_aggregation_body(args) else {
        return Ok((Vec::new(), 0, false));
    };
    let index = index_override.unwrap_or(SearchIndex::Emails.as_ref());
    let path = format!("/{index}/_search");
    let query_params = [
        ("ignore_unavailable", "true"),
        ("cancel_after_time_interval", CANCEL_AFTER_TIME_INTERVAL),
    ];

    let (status, text) = match tokio::time::timeout(CLIENT_REQUEST_TIMEOUT, async {
        let response = client
            .send(
                opensearch::http::Method::Post,
                &path,
                opensearch::http::headers::HeaderMap::new(),
                Some(&query_params),
                Some(opensearch::http::request::JsonBody::new(body)),
                None,
            )
            .await
            .map_err(|error| OpensearchClientError::request_failed(OPERATION, &error))?;
        let status = response.status_code();
        let text = response
            .text()
            .await
            .map_err(|error| OpensearchClientError::deserialization_failed(OPERATION, &error))?;
        Ok::<_, OpensearchClientError>((status, text))
    })
    .await
    {
        Ok(Ok(pair)) => pair,
        Ok(Err(OpensearchClientError::RequestFailed {
            cause: TransportFailure::Timeout,
            ..
        }))
        | Err(_) => {
            let timeout_ms = i32::try_from(CLIENT_REQUEST_TIMEOUT.as_millis()).unwrap_or(i32::MAX);
            return Ok((Vec::new(), timeout_ms, true));
        }
        Ok(Err(error)) => return Err(error),
    };

    if !status.is_success() {
        if is_task_cancelled_body(&text) {
            return Ok((Vec::new(), CANCEL_AFTER_MILLIS, true));
        }
        return Err(OpensearchClientError::NetworkError {
            status_code: status.as_u16(),
            message: text,
        });
    }

    parse_correspondent_aggregation_response(&text, args.role)
}
