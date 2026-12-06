use std::collections::HashSet;

use serde_json::json;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, method, path, query_param},
};

use super::{call, has_tool, tools};
use crate::{
    inbound::mcp_server::ToolError,
    outbound::google_rest::{GoogleApis, GoogleRestApi},
};

fn apis(server: &MockServer) -> (GoogleRestApi, GoogleRestApi) {
    let apis = GoogleApis::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
    (apis.forms, apis.drive)
}

async fn run(server: &MockServer, name: &str, args: serde_json::Value) -> serde_json::Value {
    let (forms, drive) = apis(server);
    call(&forms, &drive, "token", name, &args)
        .await
        .unwrap_or_else(|_| panic!("{name} failed"))
}

#[test]
fn tool_names_are_unique_and_dispatch_agrees() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 7);
    assert_eq!(names.len(), definitions.len());
    for name in names {
        assert!(has_tool(name));
    }
    assert!(!has_tool("delete_form"));
}

#[tokio::test]
async fn list_forms_asks_drive_for_forms_by_name_with_quotes_escaped() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files"))
        .and(query_param(
            "q",
            "mimeType = 'application/vnd.google-apps.form' and trashed = false and name contains 'Bob\\'s'",
        ))
        .and(query_param("pageSize", "10"))
        .and(query_param("orderBy", "modifiedTime desc"))
        .and(query_param("pageToken", "next"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "files": [{"id": "f1", "name": "Bob's survey", "modifiedTime": "2026-11-11T00:00:00Z",
                "createdTime": "2026-11-10T00:00:00Z", "webViewLink": "https://docs.google.com/forms/d/f1/edit"}],
            "nextPageToken": "later",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let result = run(
        &server,
        "list_forms",
        json!({"query": "Bob's", "pageSize": 10, "pageToken": "next"}),
    )
    .await;
    assert_eq!(
        result,
        json!({"forms": [{"formId": "f1", "name": "Bob's survey", "modifiedTime": "2026-11-11T00:00:00Z",
            "createdTime": "2026-11-10T00:00:00Z", "webViewLink": "https://docs.google.com/forms/d/f1/edit"}],
            "nextPageToken": "later"})
    );
    server.verify().await;
}

#[tokio::test]
async fn reads_use_forms_paths_and_filters() {
    let server = MockServer::start().await;
    let form = json!({"formId": "f1", "info": {"title": "Survey"}, "items": []});
    Mock::given(method("GET"))
        .and(path("/v1/forms/f1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(form.clone()))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "get_form", json!({"formId": "f1"})).await,
        form
    );

    Mock::given(method("GET"))
        .and(path("/v1/forms/f1/responses"))
        .and(query_param("pageSize", "100"))
        .and(query_param("filter", "timestamp > 2026-11-01T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "responses": [{"responseId": "r1", "answers": {}}], "nextPageToken": "p2",
        })))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(
            &server,
            "list_responses",
            json!({"formId": "f1", "submittedAfter": "2026-11-01T00:00:00Z"})
        )
        .await,
        json!({"responses": [{"responseId": "r1", "answers": {}}], "nextPageToken": "p2"})
    );

    Mock::given(method("GET"))
        .and(path("/v1/forms/f2/responses"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "list_responses", json!({"formId": "f2"})).await,
        json!({"responses": []})
    );

    Mock::given(method("GET"))
        .and(path("/v1/forms/f1/responses/r1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"responseId": "r1"})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(
            &server,
            "get_response",
            json!({"formId": "f1", "responseId": "r1"})
        )
        .await,
        json!({"responseId": "r1"})
    );
    server.verify().await;
}

#[tokio::test]
async fn writes_send_google_bodies() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/forms"))
        .and(body_json(
            json!({"info": {"title": "Survey", "documentTitle": "survey file"}}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"formId": "f1"})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(
            &server,
            "create_form",
            json!({"title": "Survey", "documentTitle": "survey file"})
        )
        .await,
        json!({"formId": "f1"})
    );

    let request =
        json!({"updateFormInfo": {"info": {"description": "d"}, "updateMask": "description"}});
    Mock::given(method("POST"))
        .and(path("/v1/forms/f1:batchUpdate"))
        .and(body_json(json!({
            "requests": [request], "includeFormInResponse": true,
            "writeControl": {"requiredRevisionId": "rev"},
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "form": {"formId": "f1"}, "replies": [{}], "writeControl": {},
        })))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(
            &server,
            "batch_update_form",
            json!({"formId": "f1", "requests": [request], "requiredRevisionId": "rev"})
        )
        .await,
        json!({"form": {"formId": "f1"}, "replies": [{}]})
    );

    Mock::given(method("POST"))
        .and(path("/v1/forms/f1:setPublishSettings"))
        .and(body_json(json!({
            "publishSettings": {"publishState": {"isPublished": true, "isAcceptingResponses": true}},
            "updateMask": "publishState",
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"formId": "f1"})))
        .expect(1)
        .mount(&server)
        .await;
    run(
        &server,
        "set_publish_settings",
        json!({"formId": "f1", "isPublished": true}),
    )
    .await;
    server.verify().await;
}

#[tokio::test]
async fn bad_arguments_fail_before_http_and_google_errors_pass_through() {
    let server = MockServer::start().await;
    let (forms, drive) = apis(&server);
    for (name, args, argument) in [
        ("get_form", json!({"formId": " "}), "formId"),
        ("get_response", json!({"formId": "f"}), "responseId"),
        ("create_form", json!({}), "title"),
        (
            "batch_update_form",
            json!({"formId": "f", "requests": []}),
            "requests",
        ),
        ("list_forms", json!({"pageSize": 101}), "pageSize"),
        (
            "list_responses",
            json!({"formId": "f", "submittedAfter": "today"}),
            "submittedAfter",
        ),
        (
            "set_publish_settings",
            json!({"formId": "f", "isPublished": false, "isAcceptingResponses": true}),
            "unpublished",
        ),
    ] {
        match call(&forms, &drive, "token", name, &args).await {
            Err(ToolError::Failed(message)) => assert!(message.contains(argument), "{message}"),
            _ => panic!("expected invalid argument for {name}"),
        }
    }
    assert!(server.received_requests().await.unwrap().is_empty());

    Mock::given(method("GET"))
        .and(path("/v1/forms/f"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        call(&forms, &drive, "token", "get_form", &json!({"formId": "f"})).await,
        Err(ToolError::Unauthorized)
    ));

    Mock::given(method("GET"))
        .and(path("/v1/forms/gone"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"error": {"message": "Requested entity was not found."}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    match call(
        &forms,
        &drive,
        "token",
        "get_form",
        &json!({"formId": "gone"}),
    )
    .await
    {
        Err(ToolError::Failed(message)) => assert!(message.contains("not found"), "{message}"),
        _ => panic!("expected Google's error"),
    }
    server.verify().await;
}
