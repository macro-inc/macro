use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentBucket, EmailCorrespondentRole,
};
use serde_json::json;

use super::{
    build_correspondent_aggregation_body, is_task_cancelled_body,
    parse_correspondent_aggregation_response,
};

#[test]
fn builds_from_aggregation_with_map_hint_terminate_after_and_clauses() {
    let body = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "  Stripe ".to_string(),
        bucket_size: 50,
    })
    .expect("query body");

    assert_eq!(
        body,
        json!({
            "size": 0,
            "track_total_hits": false,
            "terminate_after": 5000,
            "timeout": "1500ms",
            "query": {
                "bool": {
                    "filter": [
                        { "terms": { "link_id": ["link-1"] } },
                        {
                            "bool": {
                                "minimum_should_match": 1,
                                "should": [
                                    { "prefix": { "sender": { "value": "stripe" } } },
                                    {
                                        "match_bool_prefix": {
                                            "sender.parts": {
                                                "query": "stripe",
                                                "operator": "and",
                                            }
                                        }
                                    },
                                    {
                                        "match_bool_prefix": {
                                            "sender_name": {
                                                "query": "stripe",
                                                "operator": "and",
                                            }
                                        }
                                    },
                                ],
                            }
                        },
                    ]
                }
            },
            "aggs": {
                "sender": {
                    "terms": {
                        "field": "sender",
                        "size": 50,
                        "execution_hint": "map",
                        "exclude": [""],
                    },
                    "aggs": {
                        "latest": {
                            "max": { "field": "sent_at_millis" }
                        }
                    }
                }
            }
        })
    );
}

#[test]
fn skips_sub_3_char_queries_and_caps_multi_token_short_trailing_words() {
    for too_short in [
        "", "s", "st", "@a", "@co", "a@", "a@b", "a b", "a b c", "co uk",
    ] {
        assert!(
            build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
                link_ids: vec!["link-1".to_string()],
                role: EmailCorrespondentRole::From,
                query: too_short.to_string(),
                bucket_size: 50,
            })
            .is_none(),
            "expected {too_short:?} to stay below the 3-character OpenSearch gate"
        );
    }

    let multi_token = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "Acme B".to_string(),
        bucket_size: 50,
    })
    .expect("multi-token body");
    assert_eq!(
        multi_token["query"]["bool"]["filter"][1],
        json!({
            "bool": {
                "minimum_should_match": 1,
                "should": [
                    {
                        "match_phrase_prefix": {
                            "sender.parts": {
                                "query": "acme b",
                                "max_expansions": 50,
                            }
                        }
                    },
                    {
                        "match_phrase_prefix": {
                            "sender_name": {
                                "query": "acme b",
                                "max_expansions": 50,
                            }
                        }
                    },
                ],
            }
        })
    );
}

#[test]
fn address_and_domain_queries_target_keyword_prefix_or_parts() {
    let address_prefix = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "Receipts@Str".to_string(),
        bucket_size: 50,
    })
    .expect("address prefix");
    assert_eq!(
        address_prefix["query"]["bool"]["filter"][1],
        json!({ "prefix": { "sender": { "value": "receipts@str" } } })
    );

    let short_anchored_local =
        build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
            link_ids: vec!["link-1".to_string()],
            role: EmailCorrespondentRole::From,
            query: "hr@".to_string(),
            bucket_size: 50,
        })
        .expect("hr@ anchored prefix");
    assert_eq!(
        short_anchored_local["query"]["bool"]["filter"][1],
        json!({ "prefix": { "sender": { "value": "hr@" } } })
    );

    let domain_prefix = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "@stripe.com".to_string(),
        bucket_size: 50,
    })
    .expect("domain prefix");
    assert_eq!(
        domain_prefix["query"]["bool"]["filter"][1],
        json!({
            "match_bool_prefix": {
                "sender.parts": {
                    "query": "stripe.com",
                    "operator": "and",
                }
            }
        })
    );
}

#[test]
fn to_aggregation_queries_all_recipient_headers_and_merges_buckets() {
    let body = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string(), "link-2".to_string()],
        role: EmailCorrespondentRole::To,
        query: "support".to_string(),
        bucket_size: 250,
    })
    .expect("to body");

    // Bucket size is clamped to MAX_BUCKET_SIZE (100), every terms agg uses
    // execution_hint: "map", and `to:` uses its tighter 2,500 per-shard cap.
    assert_eq!(body["terminate_after"], json!(2500));
    assert_eq!(body["aggs"]["recipients"]["terms"]["size"], json!(100));
    assert_eq!(
        body["aggs"]["recipients"]["terms"]["execution_hint"],
        json!("map")
    );
    assert_eq!(body["aggs"]["cc"]["terms"]["size"], json!(100));
    assert_eq!(body["aggs"]["cc"]["terms"]["execution_hint"], json!("map"));
    assert_eq!(body["aggs"]["bcc"]["terms"]["size"], json!(100));
    assert_eq!(body["aggs"]["bcc"]["terms"]["execution_hint"], json!("map"));

    let raw = json!({
        "took": 5,
        "timed_out": false,
        "_shards": { "total": 5, "successful": 5, "skipped": 0, "failed": 0 },
        "aggregations": {
            "recipients": {
                "buckets": [
                    { "key": "support@example.com", "doc_count": 3, "latest": { "value": 1000.0 } },
                    { "key": "updates@example.com", "doc_count": 2, "latest": { "value": 3000.0 } },
                ]
            },
            "cc": {
                "buckets": [
                    { "key": "support@example.com", "doc_count": 4, "latest": { "value": 5000.0 } },
                ]
            },
            "bcc": {
                "buckets": [
                    { "key": "receipts@example.com", "doc_count": 1, "latest": { "value": null } },
                ]
            }
        }
    })
    .to_string();

    let (buckets, took, timed_out) =
        parse_correspondent_aggregation_response(&raw, EmailCorrespondentRole::To)
            .expect("parsed response");
    assert_eq!(took, 5);
    assert!(!timed_out);
    assert_eq!(
        buckets,
        vec![
            EmailCorrespondentBucket {
                email: "support@example.com".to_string(),
                doc_count: 7,
                latest_sent_at_millis: Some(5000),
            },
            EmailCorrespondentBucket {
                email: "updates@example.com".to_string(),
                doc_count: 2,
                latest_sent_at_millis: Some(3000),
            },
            EmailCorrespondentBucket {
                email: "receipts@example.com".to_string(),
                doc_count: 1,
                latest_sent_at_millis: None,
            },
        ]
    );
}

#[test]
fn empty_links_or_punctuation_only_queries_skip_opensearch() {
    assert!(
        build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
            link_ids: Vec::new(),
            role: EmailCorrespondentRole::From,
            query: "stripe".to_string(),
            bucket_size: 50,
        })
        .is_none()
    );
    assert!(
        build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
            link_ids: vec!["link-1".to_string()],
            role: EmailCorrespondentRole::From,
            query: "@...".to_string(),
            bucket_size: 50,
        })
        .is_none()
    );
}

#[test]
fn noreply_queries_match_both_hyphenated_and_unhyphenated_local_parts() {
    let body = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "noreply".to_string(),
        bucket_size: 50,
    })
    .expect("noreply body");

    let should = body["query"]["bool"]["filter"][1]["bool"]["should"]
        .as_array()
        .expect("should clauses");
    assert!(should.contains(&json!({ "prefix": { "sender": { "value": "noreply" } } })));
    assert!(should.contains(&json!({ "prefix": { "sender": { "value": "no-reply" } } })));

    let hyphen_short = build_correspondent_aggregation_body(&EmailCorrespondentAggregationArgs {
        link_ids: vec!["link-1".to_string()],
        role: EmailCorrespondentRole::From,
        query: "no-r".to_string(),
        bucket_size: 50,
    })
    .expect("no-r body");
    let hyphen_should = hyphen_short["query"]["bool"]["filter"][1]["bool"]["should"]
        .as_array()
        .expect("no-r should clauses");
    assert!(hyphen_should.contains(&json!({ "prefix": { "sender": { "value": "no-r" } } })));
    assert!(hyphen_should.contains(&json!({ "prefix": { "sender": { "value": "nor" } } })));
}

#[test]
fn detects_opensearch_task_cancellation_payloads() {
    let cancelled = json!({
        "error": {
            "root_cause": [
                {
                    "type": "task_cancelled_exception",
                    "reason": "Cancellation timeout of 2s is expired",
                }
            ],
            "type": "search_phase_execution_exception",
            "reason": "all shards failed",
            "caused_by": {
                "type": "task_cancelled_exception",
                "reason": "Cancellation timeout of 2s is expired",
            },
        },
        "status": 500,
    })
    .to_string();
    assert!(is_task_cancelled_body(&cancelled));

    let other_error = json!({
        "error": {
            "type": "search_phase_execution_exception",
            "reason": "all shards failed",
        },
        "status": 500,
    })
    .to_string();
    assert!(!is_task_cancelled_body(&other_error));
    assert!(!is_task_cancelled_body("not json"));
}
