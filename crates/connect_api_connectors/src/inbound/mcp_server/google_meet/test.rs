use std::collections::HashSet;

use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param},
};

use super::{ToolError, call, has_tool, tools};
use crate::outbound::google_rest::GoogleApis;

async fn invoke(server: &MockServer, name: &str, args: Value) -> Result<Value, ToolError> {
    let apis = GoogleApis::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
    call(&apis.meet, "test-token", name, &args).await
}

fn failed(result: Result<Value, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        _ => panic!("expected failed tool call"),
    }
}

#[test]
fn definitions_are_unique_and_read_only() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 7);
    assert_eq!(names.len(), definitions.len());
    for definition in &definitions {
        assert!(has_tool(definition["name"].as_str().unwrap()));
        assert!(definition["inputSchema"].is_object());
        assert!(definition["title"].is_string());
        assert_eq!(definition["annotations"]["readOnlyHint"], true);
        assert_eq!(definition["annotations"]["destructiveHint"], false);
        assert_eq!(definition["annotations"]["idempotentHint"], true);
    }
    assert!(!has_tool("delete_conference_record"));
}

#[tokio::test]
async fn conference_records_list_and_get() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/conferenceRecords"))
        .and(query_param("pageSize", "10"))
        .and(query_param("pageToken", "next"))
        .and(query_param(
            "filter",
            "space.meeting_code = \"abc-mnop-xyz\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "conferenceRecords": [{"name": "conferenceRecords/r1", "startTime": "start",
                "endTime": "end", "expireTime": "expire", "space": "spaces/s1", "extra": "drop"}],
            "nextPageToken": "more",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let result = invoke(
        &server,
        "list_conference_records",
        json!({
            "filter": "space.meeting_code = \"abc-mnop-xyz\"", "pageSize": 10, "pageToken": "next",
        }),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        result,
        json!({"conferenceRecords": [{"name": "conferenceRecords/r1",
        "startTime": "start", "endTime": "end", "expireTime": "expire", "space": "spaces/s1"}],
        "nextPageToken": "more"})
    );

    Mock::given(method("GET"))
        .and(path("/v2/conferenceRecords/r1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "name": "conferenceRecords/r1", "startTime": "start", "space": "spaces/s1", "extra": 1,
        })))
        .expect(2)
        .mount(&server)
        .await;
    for name in ["r1", "conferenceRecords/r1"] {
        assert_eq!(
            invoke(
                &server,
                "get_conference_record",
                json!({"conferenceRecord": name})
            )
            .await
            .ok()
            .unwrap(),
            json!({"name": "conferenceRecords/r1", "startTime": "start", "space": "spaces/s1"})
        );
    }
}

#[tokio::test]
async fn participants_include_each_user_kind() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/conferenceRecords/r1/participants"))
        .and(query_param("pageSize", "25"))
        .and(query_param("pageToken", "next"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "participants": [
                {"name": "conferenceRecords/r1/participants/p1", "earliestStartTime": "a",
                    "latestEndTime": "b", "signedinUser": {"user": "users/u1", "displayName": "A", "extra": 1}},
                {"anonymousUser": {"displayName": "Guest"}},
                {"phoneUser": {"displayName": "Caller"}},
            ], "nextPageToken": "more",
        }))).expect(1).mount(&server).await;
    let result = invoke(
        &server,
        "list_participants",
        json!({
            "conferenceRecord": "conferenceRecords/r1", "pageToken": "next",
        }),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        result,
        json!({"participants": [
        {"name": "conferenceRecords/r1/participants/p1", "earliestStartTime": "a",
            "latestEndTime": "b", "signedinUser": {"user": "users/u1", "displayName": "A"}},
        {"anonymousUser": {"displayName": "Guest"}},
        {"phoneUser": {"displayName": "Caller"}},
    ], "nextPageToken": "more"})
    );
}

#[tokio::test]
async fn recordings_and_transcripts_include_destinations() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/conferenceRecords/r1/recordings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "recordings": [{"name": "conferenceRecords/r1/recordings/o1", "state": "FILE_GENERATED",
                "startTime": "a", "endTime": "b", "driveDestination": {
                    "file": "drive/f1", "exportUri": "https://example.test/f1", "extra": 1}}],
        })))
        .expect(1)
        .mount(&server)
        .await;
    let recordings = invoke(
        &server,
        "list_recordings",
        json!({"conferenceRecord": "r1"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        recordings,
        json!({"recordings": [{"name": "conferenceRecords/r1/recordings/o1",
        "state": "FILE_GENERATED", "startTime": "a", "endTime": "b",
        "driveDestination": {"file": "drive/f1", "exportUri": "https://example.test/f1"}}]})
    );

    Mock::given(method("GET")).and(path("/v2/conferenceRecords/r1/transcripts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "transcripts": [{"name": "conferenceRecords/r1/transcripts/t1", "state": "FILE_GENERATED",
                "startTime": "a", "endTime": "b", "docsDestination": {
                    "document": "docs/d1", "exportUri": "https://example.test/d1", "extra": 1}}],
        }))).expect(1).mount(&server).await;
    let transcripts = invoke(
        &server,
        "list_transcripts",
        json!({"conferenceRecord": "r1"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        transcripts,
        json!({"transcripts": [{"name": "conferenceRecords/r1/transcripts/t1",
        "state": "FILE_GENERATED", "startTime": "a", "endTime": "b",
        "docsDestination": {"document": "docs/d1", "exportUri": "https://example.test/d1"}}]})
    );
}

#[tokio::test]
async fn transcript_entries_and_space() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v2/conferenceRecords/r1/transcripts/t1/entries"))
        .and(query_param("pageSize", "100")).and(query_param("pageToken", "next"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "transcriptEntries": [{"participant": "conferenceRecords/r1/participants/p1",
                "text": "Hello", "languageCode": "en", "startTime": "a", "endTime": "b", "extra": 1}],
            "nextPageToken": "more",
        }))).expect(1).mount(&server).await;
    let entries = invoke(
        &server,
        "list_transcript_entries",
        json!({
            "transcript": "conferenceRecords/r1/transcripts/t1", "pageToken": "next",
        }),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        entries,
        json!({"transcriptEntries": [{
        "participant": "conferenceRecords/r1/participants/p1", "text": "Hello",
        "languageCode": "en", "startTime": "a", "endTime": "b",
    }], "nextPageToken": "more"})
    );

    Mock::given(method("GET"))
        .and(path("/v2/spaces/abc-mnop-xyz"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "name": "spaces/s1", "meetingUri": "https://meet.example.test/abc-mnop-xyz",
            "meetingCode": "abc-mnop-xyz", "config": {"accessType": "OPEN"}, "extra": 1,
        })))
        .expect(2)
        .mount(&server)
        .await;
    for space in ["abc-mnop-xyz", "spaces/abc-mnop-xyz"] {
        assert_eq!(
            invoke(&server, "get_space", json!({"space": space}))
                .await
                .ok()
                .unwrap(),
            json!({"name": "spaces/s1", "meetingUri": "https://meet.example.test/abc-mnop-xyz",
                "meetingCode": "abc-mnop-xyz", "config": {"accessType": "OPEN"}})
        );
    }
}

#[tokio::test]
async fn vendor_errors_map_to_tool_errors() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/spaces/unauthorized"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        invoke(&server, "get_space", json!({"space": "unauthorized"})).await,
        Err(ToolError::Unauthorized)
    ));

    Mock::given(method("GET"))
        .and(path("/v2/spaces/forbidden"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "error": {"message": "Meet access denied"},
        })))
        .expect(1)
        .mount(&server)
        .await;
    let message = failed(invoke(&server, "get_space", json!({"space": "forbidden"})).await);
    assert!(message.contains("Meet access denied"));
}

#[tokio::test]
async fn invalid_arguments_fail_without_request() {
    let server = MockServer::start().await;
    for (name, args, argument) in [
        ("get_conference_record", json!({}), "conferenceRecord"),
        ("get_space", json!({}), "space"),
        ("list_transcript_entries", json!({}), "transcript"),
        ("get_space", json!({"space": "spaces/a/b"}), "space"),
        ("get_space", json!({"space": "../bad"}), "space"),
        (
            "get_conference_record",
            json!({"conferenceRecord": "conferenceRecords/a?b"}),
            "conferenceRecord",
        ),
        (
            "list_transcript_entries",
            json!({"transcript": "conferenceRecords/r1/transcripts/t1/entries"}),
            "transcript",
        ),
        (
            "list_participants",
            json!({"conferenceRecord": "r1", "pageSize": 0}),
            "pageSize",
        ),
        (
            "list_conference_records",
            json!({"pageSize": 101}),
            "pageSize",
        ),
    ] {
        assert!(failed(invoke(&server, name, args).await).contains(argument));
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}
