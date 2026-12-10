use super::*;
use crate::test_support::{Reply, serve_script};

#[test]
fn link_delete_query_omits_must_not_when_no_live_events_exist() {
    assert_eq!(
        calendar_link_delete_query("link-1", &[]),
        serde_json::json!({
            "query": {
                "term": {
                    "source_link_id": "link-1"
                }
            }
        })
    );
}

#[test]
fn link_delete_query_excludes_reconnected_live_event_ids() {
    assert_eq!(
        calendar_link_delete_query("link-1", &["ev-1".to_owned(), "ev-2".to_owned()]),
        serde_json::json!({
            "query": {
                "bool": {
                    "filter": [{ "term": { "source_link_id": "link-1" } }],
                    "must_not": [{ "ids": { "values": ["ev-1", "ev-2"] } }]
                }
            }
        })
    );
}

#[tokio::test]
async fn start_calendar_link_delete_starts_background_task_when_none_is_running() {
    let (url, server) = serve_script(vec![
        Reply::Respond("200 OK", r#"{"tasks":[]}"#),
        Reply::Respond("200 OK", r#"{"task":"nodeA:42"}"#),
    ]);
    let client = crate::OpensearchClient::new(url, String::new(), String::new()).unwrap();

    let start = client
        .start_calendar_link_delete("link-1", &["live-1".to_owned()], 1_000)
        .await
        .unwrap();

    assert_eq!(
        start,
        CalendarLinkDeleteStart::Started(
            EmailDeleteTaskId::try_from("nodeA:42".to_owned()).unwrap()
        )
    );
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1]
            .0
            .starts_with("POST /calendar_events/_delete_by_query?"),
        "{}",
        requests[1].0
    );
    assert!(
        requests[1].0.contains("wait_for_completion=false"),
        "{}",
        requests[1].0
    );
    let body: serde_json::Value = serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(
        body,
        calendar_link_delete_query("link-1", &["live-1".to_owned()])
    );
}

#[tokio::test]
async fn start_calendar_link_delete_adopts_already_running_task_for_same_link() {
    let (url, server) = serve_script(vec![Reply::Respond(
        "200 OK",
        r#"{"tasks":[
            {"node":"nodeB","id":99,"headers":{"X-Opaque-Id":"calendar-link-delete:link-1"}}
        ]}"#,
    )]);
    let client = crate::OpensearchClient::new(url, String::new(), String::new()).unwrap();

    let start = client
        .start_calendar_link_delete("link-1", &[], 1_000)
        .await
        .unwrap();

    assert_eq!(
        start,
        CalendarLinkDeleteStart::AdoptedPreexisting(
            EmailDeleteTaskId::try_from("nodeB:99".to_owned()).unwrap()
        )
    );
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn delete_calendar_events_by_owner_id_refreshes_and_deletes_matching_owner() {
    let (url, server) = serve_script(vec![
        Reply::Respond("200 OK", r#"{"_shards":{"failed":0}}"#),
        Reply::Respond("200 OK", r#"{"deleted":3,"failures":[]}"#),
    ]);
    let client = crate::OpensearchClient::new(url, String::new(), String::new()).unwrap();

    client
        .delete_calendar_events_by_owner_id("macro|user@example.com")
        .await
        .unwrap();

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[0].0.starts_with("GET /calendar_events/_refresh"),
        "{}",
        requests[0].0
    );
    assert!(
        requests[1]
            .0
            .starts_with("POST /calendar_events/_delete_by_query?refresh=true"),
        "{}",
        requests[1].0
    );
    let body: serde_json::Value = serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "query": {
                "term": {
                    "owner_id": "macro|user@example.com"
                }
            }
        })
    );
}
