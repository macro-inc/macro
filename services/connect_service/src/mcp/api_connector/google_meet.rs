//! The `google_meet` connector's read-only tools, over the Meet REST API v2.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ToolError;
use crate::outbound::google_rest::GoogleRestApi;

const RECORD_FIELDS: &[&str] = &["name", "startTime", "endTime", "expireTime", "space"];
const PARTICIPANT_FIELDS: &[&str] = &["name", "earliestStartTime", "latestEndTime"];
const MEDIA_FIELDS: &[&str] = &["name", "state", "startTime", "endTime"];
const ENTRY_FIELDS: &[&str] = &[
    "participant",
    "text",
    "languageCode",
    "startTime",
    "endTime",
];

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_conference_records"
            | "get_conference_record"
            | "list_participants"
            | "list_recordings"
            | "list_transcripts"
            | "list_transcript_entries"
            | "get_space"
    )
}

fn tool(name: &str, title: &str, description: &str, input: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": true,
        },
    })
}

fn page_size_schema() -> Value {
    json!({"type": "integer", "minimum": 1, "maximum": 100,
        "description": "Results per page, from 1 to 100."})
}

fn page_token_schema() -> Value {
    json!({"type": "string", "description": "nextPageToken from the previous page."})
}

pub fn tools() -> Vec<Value> {
    let record = json!({"type": "string", "description": "A conference record name (conferenceRecords/ID) or its bare ID."});
    let space = json!({"type": "string", "description": "A space name (spaces/ID), bare ID, or meeting code."});
    vec![
        tool(
            "list_conference_records",
            "List conference records",
            "List past conferences. Filter uses Meet syntax, such as space.meeting_code = \"abc-mnop-xyz\" or start_time>=\"2024-01-01T00:00:00Z\".",
            json!({"type": "object", "properties": {
                "filter": {"type": "string", "description": "Meet conference record filter."},
                "pageSize": page_size_schema(), "pageToken": page_token_schema(),
            }}),
        ),
        tool(
            "get_conference_record",
            "Get conference record",
            "Get one conference record by name or ID.",
            json!({"type": "object", "required": ["conferenceRecord"], "properties": {"conferenceRecord": record}}),
        ),
        tool(
            "list_participants",
            "List participants",
            "List participants in a conference record.",
            json!({"type": "object", "required": ["conferenceRecord"], "properties": {
                "conferenceRecord": record, "pageSize": page_size_schema(), "pageToken": page_token_schema(),
            }}),
        ),
        tool(
            "list_recordings",
            "List recordings",
            "List recordings for a conference record, including Drive destinations.",
            json!({"type": "object", "required": ["conferenceRecord"], "properties": {"conferenceRecord": record}}),
        ),
        tool(
            "list_transcripts",
            "List transcripts",
            "List transcripts for a conference record, including Docs destinations.",
            json!({"type": "object", "required": ["conferenceRecord"], "properties": {"conferenceRecord": record}}),
        ),
        tool(
            "list_transcript_entries",
            "List transcript entries",
            "List the spoken text entries in a transcript.",
            json!({"type": "object", "required": ["transcript"], "properties": {
                "transcript": {"type": "string", "description": "Full transcript name: conferenceRecords/ID/transcripts/ID."},
                "pageSize": page_size_schema(), "pageToken": page_token_schema(),
            }}),
        ),
        tool(
            "get_space",
            "Get meeting space",
            "Get a Meet space by name, ID, or meeting code.",
            json!({"type": "object", "required": ["space"], "properties": {"space": space}}),
        ),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageArgs {
    page_size: Option<u32>,
    page_token: Option<String>,
    filter: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordArgs {
    conference_record: String,
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptArgs {
    transcript: String,
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
struct SpaceArgs {
    space: String,
}

fn arguments<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn resource_id<'a>(name: &'a str, prefix: &str, argument: &str) -> Result<&'a str, ToolError> {
    let id = name.strip_prefix(prefix).unwrap_or(name);
    if id.is_empty()
        || id.contains('/')
        || id.contains("..")
        || id.contains('?')
        || id.contains('#')
    {
        return Err(ToolError::Failed(format!("Invalid {argument}")));
    }
    Ok(id)
}

fn transcript_ids(name: &str) -> Result<(&str, &str), ToolError> {
    let Some(rest) = name.strip_prefix("conferenceRecords/") else {
        return Err(ToolError::Failed("Invalid transcript".to_owned()));
    };
    let Some((record, transcript)) = rest.split_once("/transcripts/") else {
        return Err(ToolError::Failed("Invalid transcript".to_owned()));
    };
    resource_id(record, "", "transcript")?;
    resource_id(transcript, "", "transcript")?;
    Ok((record, transcript))
}

fn page_size(size: Option<u32>, default: u32) -> Result<String, ToolError> {
    let size = size.unwrap_or(default);
    if !(1..=100).contains(&size) {
        return Err(ToolError::Failed(
            "pageSize must be from 1 to 100".to_owned(),
        ));
    }
    Ok(size.to_string())
}

fn pick(raw: &Value, fields: &[&str]) -> Value {
    let mut result = Map::new();
    for field in fields {
        if let Some(value) = raw.get(*field) {
            result.insert((*field).to_owned(), value.clone());
        }
    }
    Value::Object(result)
}

fn nested(mut item: Value, raw: &Value, field: &str, fields: &[&str]) -> Value {
    if let Some(value) = raw.get(field) {
        item[field] = pick(value, fields);
    }
    item
}

fn page(raw: &Value, field: &str, shape: impl Fn(&Value) -> Value) -> Value {
    let items = raw[field]
        .as_array()
        .map(|items| items.iter().map(shape).collect::<Vec<_>>())
        .unwrap_or_default();
    let mut result = Map::new();
    result.insert(field.to_owned(), json!(items));
    if let Some(next) = raw.get("nextPageToken") {
        result.insert("nextPageToken".to_owned(), next.clone());
    }
    Value::Object(result)
}

fn participant(raw: &Value) -> Value {
    let mut item = pick(raw, PARTICIPANT_FIELDS);
    for (field, fields) in [
        ("signedinUser", &["user", "displayName"][..]),
        ("anonymousUser", &["displayName"][..]),
        ("phoneUser", &["displayName"][..]),
    ] {
        item = nested(item, raw, field, fields);
    }
    item
}

pub async fn call(
    api: &GoogleRestApi,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    match name {
        "list_conference_records" => {
            let args: PageArgs = arguments(arguments_value)?;
            let size = page_size(args.page_size, 25)?;
            let mut query = vec![("pageSize", size.as_str())];
            if let Some(filter) = args.filter.as_deref() {
                query.push(("filter", filter));
            }
            if let Some(next) = args.page_token.as_deref() {
                query.push(("pageToken", next));
            }
            let raw = api.get_json(token, &["conferenceRecords"], &query).await?;
            Ok(page(&raw, "conferenceRecords", |item| {
                pick(item, RECORD_FIELDS)
            }))
        }
        "get_conference_record" => {
            let args: RecordArgs = arguments(arguments_value)?;
            let id = resource_id(
                &args.conference_record,
                "conferenceRecords/",
                "conferenceRecord",
            )?;
            let raw = api.get_json(token, &["conferenceRecords", id], &[]).await?;
            Ok(pick(&raw, RECORD_FIELDS))
        }
        "list_participants" | "list_recordings" | "list_transcripts" => {
            let args: RecordArgs = arguments(arguments_value)?;
            let id = resource_id(
                &args.conference_record,
                "conferenceRecords/",
                "conferenceRecord",
            )?;
            let collection = match name {
                "list_participants" => "participants",
                "list_recordings" => "recordings",
                _ => "transcripts",
            };
            let size = if name == "list_participants" {
                Some(page_size(args.page_size, 25)?)
            } else {
                None
            };
            let mut query = Vec::new();
            if let Some(size) = size.as_deref() {
                query.push(("pageSize", size));
            }
            if name == "list_participants"
                && let Some(next) = args.page_token.as_deref()
            {
                query.push(("pageToken", next));
            }
            let raw = api
                .get_json(token, &["conferenceRecords", id, collection], &query)
                .await?;
            Ok(match name {
                "list_participants" => page(&raw, collection, participant),
                "list_recordings" => page(&raw, collection, |item| {
                    nested(
                        pick(item, MEDIA_FIELDS),
                        item,
                        "driveDestination",
                        &["file", "exportUri"],
                    )
                }),
                _ => page(&raw, collection, |item| {
                    nested(
                        pick(item, MEDIA_FIELDS),
                        item,
                        "docsDestination",
                        &["document", "exportUri"],
                    )
                }),
            })
        }
        "list_transcript_entries" => {
            let args: TranscriptArgs = arguments(arguments_value)?;
            let (record, transcript) = transcript_ids(&args.transcript)?;
            let size = page_size(args.page_size, 100)?;
            let mut query = vec![("pageSize", size.as_str())];
            if let Some(next) = args.page_token.as_deref() {
                query.push(("pageToken", next));
            }
            let raw = api
                .get_json(
                    token,
                    &[
                        "conferenceRecords",
                        record,
                        "transcripts",
                        transcript,
                        "entries",
                    ],
                    &query,
                )
                .await?;
            Ok(page(&raw, "transcriptEntries", |item| {
                pick(item, ENTRY_FIELDS)
            }))
        }
        "get_space" => {
            let args: SpaceArgs = arguments(arguments_value)?;
            let id = resource_id(&args.space, "spaces/", "space")?;
            let raw = api.get_json(token, &["spaces", id], &[]).await?;
            Ok(pick(&raw, &["name", "meetingUri", "meetingCode", "config"]))
        }
        _ => Err(ToolError::Failed(format!("Unknown tool {name}"))),
    }
}

#[cfg(test)]
mod tests {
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
            .and(query_param("filter", "space.meeting_code = \"abc-mnop-xyz\""))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "conferenceRecords": [{"name": "conferenceRecords/r1", "startTime": "start",
                    "endTime": "end", "expireTime": "expire", "space": "spaces/s1", "extra": "drop"}],
                "nextPageToken": "more",
            })))
            .expect(1).mount(&server).await;
        let result = invoke(&server, "list_conference_records", json!({
            "filter": "space.meeting_code = \"abc-mnop-xyz\"", "pageSize": 10, "pageToken": "next",
        })).await.ok().unwrap();
        assert_eq!(
            result,
            json!({"conferenceRecords": [{"name": "conferenceRecords/r1",
            "startTime": "start", "endTime": "end", "expireTime": "expire", "space": "spaces/s1"}],
            "nextPageToken": "more"})
        );

        Mock::given(method("GET")).and(path("/v2/conferenceRecords/r1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "name": "conferenceRecords/r1", "startTime": "start", "space": "spaces/s1", "extra": 1,
            }))).expect(2).mount(&server).await;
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
        Mock::given(method("GET")).and(path("/v2/conferenceRecords/r1/recordings"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "recordings": [{"name": "conferenceRecords/r1/recordings/o1", "state": "FILE_GENERATED",
                    "startTime": "a", "endTime": "b", "driveDestination": {
                        "file": "drive/f1", "exportUri": "https://example.test/f1", "extra": 1}}],
            }))).expect(1).mount(&server).await;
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
}
