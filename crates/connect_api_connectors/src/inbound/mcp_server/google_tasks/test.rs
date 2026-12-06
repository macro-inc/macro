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

fn api(server: &MockServer) -> GoogleRestApi {
    GoogleApis::with_base_url(Url::parse(&server.uri()).unwrap())
        .unwrap()
        .tasks
}

#[test]
fn tool_names_are_unique_and_dispatch_agrees() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 9);
    assert_eq!(names.len(), definitions.len());
    for name in names {
        assert!(has_tool(name));
    }
    assert!(!has_tool("missing"));
    for tool in definitions {
        assert!(tool["annotations"]["readOnlyHint"].is_boolean());
        assert!(tool["annotations"]["destructiveHint"].is_boolean());
        assert!(tool["annotations"]["idempotentHint"].is_boolean());
    }
}

#[tokio::test]
async fn missing_required_arguments_fail_before_http() {
    let client = GoogleApis::new().unwrap().tasks;
    for (name, args, argument) in [
        ("get_task", json!({"taskListId": "l"}), "taskId"),
        ("create_task", json!({"taskListId": "l"}), "title"),
        ("list_tasks", json!({}), "taskListId"),
    ] {
        match call(&client, "token", name, &args).await {
            Err(ToolError::Failed(message)) => assert!(message.contains(argument), "{message}"),
            _ => panic!("expected invalid argument for {name}"),
        }
    }
}

#[tokio::test]
async fn list_tools_use_google_paths_queries_and_shape_pages() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tasks/v1/users/@me/lists"))
        .and(query_param("maxResults", "10"))
        .and(query_param("pageToken", "next"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"id": "l", "title": "Work", "updated": "2026-01-01T00:00:00Z", "kind": "tasks#taskList"}],
            "nextPageToken": "later"
        })))
        .expect(1).mount(&server).await;
    let result = call(
        &api(&server),
        "token",
        "list_task_lists",
        &json!({"pageSize": 10, "pageToken": "next"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(
        result,
        json!({"taskLists": [{"id": "l", "title": "Work", "updated": "2026-01-01T00:00:00Z"}], "nextPageToken": "later"})
    );

    Mock::given(method("GET"))
        .and(path("/tasks/v1/lists/@default/tasks"))
        .and(query_param("maxResults", "25"))
        .and(query_param("showCompleted", "false"))
        .and(query_param("showHidden", "true"))
        .and(query_param("dueMin", "2026-01-01T00:00:00Z"))
        .and(query_param("dueMax", "2026-02-01T00:00:00Z"))
        .and(query_param("updatedMin", "2026-01-02T00:00:00Z"))
        .and(query_param("pageToken", "page2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"id": "a", "title": "Call", "status": "needsAction", "webViewLink": "https://example.test/a", "kind": "tasks#task"}],
            "nextPageToken": "page3"
        })))
        .expect(1).mount(&server).await;
    let result = call(
        &api(&server),
        "token",
        "list_tasks",
        &json!({
            "taskListId": "@default", "pageSize": 25, "pageToken": "page2", "showCompleted": false,
            "showHidden": true, "dueMin": "2026-01-01T00:00:00Z", "dueMax": "2026-02-01T00:00:00Z",
            "updatedMin": "2026-01-02T00:00:00Z"
        }),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(
        result,
        json!({"tasks": [{"id": "a", "title": "Call", "status": "needsAction", "webViewLink": "https://example.test/a"}], "nextPageToken": "page3"})
    );
    server.verify().await;
}

#[tokio::test]
async fn get_and_create_tools_use_google_paths_queries_bodies_and_shape_results() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tasks/v1/lists/l/tasks/t"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"id": "t", "title": "Read", "notes": "memo", "kind": "tasks#task"}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "get_task",
        &json!({"taskListId": "l", "taskId": "t"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"id": "t", "title": "Read", "notes": "memo"}));

    Mock::given(method("POST")).and(path("/tasks/v1/lists/l/tasks"))
        .and(query_param("parent", "p")).and(query_param("previous", "prev"))
        .and(body_json(json!({"title": "Write", "notes": "memo", "due": "2026-01-01T00:00:00Z"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "new", "title": "Write", "due": "2026-01-01T00:00:00.000Z", "kind": "tasks#task"})))
        .expect(1).mount(&server).await;
    let result = call(&api(&server), "token", "create_task", &json!({"taskListId": "l", "title": "Write", "notes": "memo", "due": "2026-01-01T00:00:00Z", "parent": "p", "previous": "prev"})).await.unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(
        result,
        json!({"id": "new", "title": "Write", "due": "2026-01-01T00:00:00.000Z"})
    );

    Mock::given(method("POST"))
        .and(path("/tasks/v1/users/@me/lists"))
        .and(body_json(json!({"title": "New list"})))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "l2", "title": "New list", "kind": "tasks#taskList"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "create_task_list",
        &json!({"title": "New list"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"id": "l2", "title": "New list"}));
    server.verify().await;
}

#[tokio::test]
async fn update_complete_uncomplete_and_delete_use_exact_bodies() {
    let server = MockServer::start().await;
    let path_value = "/tasks/v1/lists/l/tasks/t";
    Mock::given(method("PATCH"))
        .and(path(path_value))
        .and(body_json(json!({"notes": "changed"})))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"id": "t", "notes": "changed"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "update_task",
        &json!({"taskListId": "l", "taskId": "t", "notes": "changed"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"id": "t", "notes": "changed"}));

    Mock::given(method("PATCH"))
        .and(path(path_value))
        .and(body_json(json!({"status": "completed"})))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"id": "t", "status": "completed"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "complete_task",
        &json!({"taskListId": "l", "taskId": "t"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"id": "t", "status": "completed"}));

    Mock::given(method("PATCH"))
        .and(path(path_value))
        .and(body_json(
            json!({"status": "needsAction", "completed": null}),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"id": "t", "status": "needsAction"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "uncomplete_task",
        &json!({"taskListId": "l", "taskId": "t"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"id": "t", "status": "needsAction"}));

    Mock::given(method("DELETE"))
        .and(path(path_value))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &api(&server),
        "token",
        "delete_task",
        &json!({"taskListId": "l", "taskId": "t"}),
    )
    .await
    .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result, json!({"deleted": true, "taskId": "t"}));
    server.verify().await;
}

#[tokio::test]
async fn a_read_google_fails_is_sent_again_and_a_write_once() {
    let server = MockServer::start().await;
    let path_value = "/tasks/v1/lists/l/tasks/t";
    let backend_error =
        || ResponseTemplate::new(503).set_body_json(json!({"error": {"message": "Backend Error"}}));
    Mock::given(method("GET"))
        .and(path(path_value))
        .respond_with(backend_error())
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(path_value))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "t"})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(path_value))
        .respond_with(backend_error())
        .expect(1)
        .mount(&server)
        .await;
    let args = json!({"taskListId": "l", "taskId": "t"});
    let result = call(&api(&server), "token", "get_task", &args)
        .await
        .unwrap_or_else(|_| panic!("unexpected error"));
    assert_eq!(result["id"], "t");
    match call(&api(&server), "token", "delete_task", &args).await {
        Err(ToolError::Failed(message)) => assert_eq!(
            message,
            "Google Tasks API returned 503: Backend Error; try again"
        ),
        _ => panic!("expected Google's error"),
    }
    server.verify().await;
}

#[tokio::test]
async fn errors_and_invalid_arguments_do_not_leak_or_send_requests() {
    let server = MockServer::start().await;
    let client = api(&server);
    for (name, args, argument) in [
        ("get_task", json!({"taskListId": "l"}), "taskId"),
        ("create_task", json!({"taskListId": "l"}), "title"),
        ("list_tasks", json!({}), "taskListId"),
        (
            "update_task",
            json!({"taskListId": "l", "taskId": "t"}),
            "title",
        ),
        ("list_task_lists", json!({"pageSize": 101}), "pageSize"),
        (
            "create_task",
            json!({"taskListId": "l", "title": "a", "due": "tomorrow"}),
            "due",
        ),
    ] {
        match call(&client, "token", name, &args).await {
            Err(ToolError::Failed(message)) => assert!(message.contains(argument), "{message}"),
            _ => panic!("expected invalid argument for {name}"),
        }
    }
    assert!(
        server
            .received_requests()
            .await
            .unwrap_or_else(|| panic!("unexpected error"))
            .is_empty()
    );

    Mock::given(method("GET"))
        .and(path("/tasks/v1/lists/l/tasks/t"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        call(
            &client,
            "token",
            "get_task",
            &json!({"taskListId": "l", "taskId": "t"})
        )
        .await,
        Err(ToolError::Unauthorized)
    ));

    Mock::given(method("GET"))
        .and(path("/tasks/v1/users/@me/lists"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"error": {"message": "Bad page token"}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    match call(&client, "token", "list_task_lists", &json!({})).await {
        Err(ToolError::Failed(message)) => {
            assert_eq!(message, "Google Tasks API returned 400: Bad page token");
        }
        _ => panic!("expected Google's error"),
    }
    server.verify().await;
}
