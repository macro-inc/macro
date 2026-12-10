use super::*;
use crate::{OpensearchClient, error::WriteRefusal, test_support::serve_once};

#[tokio::test]
async fn a_page_reads_calendar_event_ids_in_entity_id_order() {
    let (url, server) = serve_once(
        "200 OK",
        r#"{"_shards":{"total":3,"successful":3,"failed":0},"hits":{"hits":[
            {"_index":"calendar_events_v1","_id":"event-a","sort":["event-a"]},
            {"_index":"calendar_events_v1","_id":"event-b","sort":["event-b"]}
        ]}}"#,
    );
    let client = OpensearchClient::new(url, String::new(), String::new()).unwrap();

    let page = calendar_events_after(&client.inner, "calendar_events", Some("event-0"), 2)
        .await
        .unwrap();

    let (request_line, body) = server.join().unwrap();
    assert!(
        request_line.starts_with("POST /calendar_events/_search"),
        "{request_line}"
    );
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "size": 2,
            "_source": false,
            "track_total_hits": false,
            "query": { "match_all": {} },
            "sort": [{ "entity_id": "asc" }],
            "search_after": ["event-0"],
        })
    );
    assert_eq!(page, ["event-a", "event-b"]);
}

#[test]
fn partial_or_mismatched_calendar_event_pages_are_rejected() {
    assert!(
        parse_calendar_event_page(
            r#"{"_shards":{"total":3,"successful":2,"failed":1},"hits":{"hits":[]}}"#
        )
        .is_err()
    );
    assert!(
        parse_calendar_event_page(
            r#"{"timed_out":true,"_shards":{"failed":0},"hits":{"hits":[{"_id":"ev-a","sort":["ev-a"]}]}}"#
        )
        .is_err()
    );
    assert!(
        parse_calendar_event_page(
            r#"{"_shards":{"failed":0},"hits":{"hits":[{"_id":"ev-a","sort":["ev-b"]}]}}"#
        )
        .is_err()
    );
}

#[tokio::test]
async fn bulk_delete_counts_deleted_and_not_found_and_classifies_refusals() {
    let (url, server) = serve_once(
        "200 OK",
        r#"{"errors":false,"items":[
            {"delete":{"_id":"event-a","status":200,"result":"deleted"}},
            {"delete":{"_id":"event-b","status":404,"result":"not_found"}}
        ]}"#,
    );
    let client = OpensearchClient::new(url, String::new(), String::new()).unwrap();

    let result = delete_calendar_events(
        &client.inner,
        "calendar_events",
        &["event-a".to_owned(), "event-b".to_owned()],
    )
    .await
    .unwrap();

    let (request_line, body) = server.join().unwrap();
    assert!(
        request_line.starts_with("POST /calendar_events/_bulk"),
        "{request_line}"
    );
    assert!(body.contains(r#"{"delete":{"_id":"event-a"}}"#), "{body}");
    assert!(body.contains(r#"{"delete":{"_id":"event-b"}}"#), "{body}");
    assert_eq!(
        result,
        CalendarEventDeleteResult {
            deleted: 1,
            not_found: 1,
        }
    );

    let err = classify_delete_response(
        429,
        r#"{"error":{"type":"es_rejected_execution_exception","reason":"queue full"}}"#,
    )
    .unwrap_err();
    assert_eq!(err.refusal(), Some(WriteRefusal::TooManyRequests));
}
