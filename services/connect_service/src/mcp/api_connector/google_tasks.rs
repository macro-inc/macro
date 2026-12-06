//! The `google_tasks` connector's tools, over Google's Tasks REST API.

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::outbound::google_rest::GoogleRestApi;

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_task_lists"
            | "list_tasks"
            | "get_task"
            | "create_task"
            | "update_task"
            | "complete_task"
            | "uncomplete_task"
            | "delete_task"
            | "create_task_list"
    )
}

fn tool(
    name: &str,
    title: &str,
    description: &str,
    input: Value,
    read: bool,
    destructive: bool,
    idempotent: bool,
) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": read,
            "destructiveHint": destructive,
            "idempotentHint": idempotent,
            "openWorldHint": true,
        },
    })
}

fn page_schema() -> Value {
    json!({
        "pageSize": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Results per page (default 100)."},
        "pageToken": {"type": "string", "description": "Token for the next page."},
    })
}

fn task_list_id_schema() -> Value {
    json!({"type": "string", "description": "Task list ID; @default selects the default list."})
}

fn task_id_schema() -> Value {
    json!({"type": "string", "description": "Task ID."})
}

fn timestamp_schema() -> Value {
    json!({"type": "string", "format": "date-time", "description": "RFC 3339 timestamp."})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "list_task_lists",
            "List task lists",
            "List the user's task lists.",
            json!({"type": "object", "properties": page_schema()}),
            true,
            false,
            true,
        ),
        tool(
            "list_tasks",
            "List tasks",
            "List tasks in a task list.",
            json!({"type": "object", "required": ["taskListId"], "properties": {
                "taskListId": task_list_id_schema(),
                "showCompleted": {"type": "boolean", "description": "Include completed tasks (default true)."},
                "showHidden": {"type": "boolean"},
                "dueMin": timestamp_schema(), "dueMax": timestamp_schema(), "updatedMin": timestamp_schema(),
                "pageSize": page_schema()["pageSize"], "pageToken": page_schema()["pageToken"],
            }}),
            true,
            false,
            true,
        ),
        tool(
            "get_task",
            "Get task",
            "Get one task.",
            json!({"type": "object", "required": ["taskListId", "taskId"], "properties": {
                "taskListId": task_list_id_schema(), "taskId": task_id_schema(),
            }}),
            true,
            false,
            true,
        ),
        tool(
            "create_task",
            "Create task",
            "Create a task, optionally positioned under a parent or after another task. Google retains only the date of due.",
            json!({"type": "object", "required": ["taskListId", "title"], "properties": {
                "taskListId": task_list_id_schema(), "title": {"type": "string"}, "notes": {"type": "string"},
                "due": timestamp_schema(), "parent": task_id_schema(), "previous": task_id_schema(),
            }}),
            false,
            false,
            false,
        ),
        tool(
            "update_task",
            "Update task",
            "Update only the supplied task fields.",
            json!({"type": "object", "required": ["taskListId", "taskId"], "properties": {
                "taskListId": task_list_id_schema(), "taskId": task_id_schema(), "title": {"type": "string"},
                "notes": {"type": "string"}, "due": timestamp_schema(),
                "status": {"type": "string", "enum": ["needsAction", "completed"]},
            }}),
            false,
            false,
            true,
        ),
        tool(
            "complete_task",
            "Complete task",
            "Mark a task completed.",
            json!({"type": "object", "required": ["taskListId", "taskId"], "properties": {
                "taskListId": task_list_id_schema(), "taskId": task_id_schema(),
            }}),
            false,
            false,
            true,
        ),
        tool(
            "uncomplete_task",
            "Uncomplete task",
            "Mark a task as needing action and clear its completion time.",
            json!({"type": "object", "required": ["taskListId", "taskId"], "properties": {
                "taskListId": task_list_id_schema(), "taskId": task_id_schema(),
            }}),
            false,
            false,
            true,
        ),
        tool(
            "delete_task",
            "Delete task",
            "Permanently delete a task.",
            json!({"type": "object", "required": ["taskListId", "taskId"], "properties": {
                "taskListId": task_list_id_schema(), "taskId": task_id_schema(),
            }}),
            false,
            true,
            true,
        ),
        tool(
            "create_task_list",
            "Create task list",
            "Create a task list.",
            json!({"type": "object", "required": ["title"], "properties": {
                "title": {"type": "string"},
            }}),
            false,
            false,
            false,
        ),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageArgs {
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListTasksArgs {
    task_list_id: String,
    show_completed: Option<bool>,
    show_hidden: Option<bool>,
    due_min: Option<String>,
    due_max: Option<String>,
    updated_min: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskArgs {
    task_list_id: String,
    task_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateTaskArgs {
    task_list_id: String,
    title: String,
    notes: Option<String>,
    due: Option<String>,
    parent: Option<String>,
    previous: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateTaskArgs {
    task_list_id: String,
    task_id: String,
    title: Option<String>,
    notes: Option<String>,
    due: Option<String>,
    status: Option<String>,
}

#[derive(Deserialize)]
struct TitleArgs {
    title: String,
}

fn arguments<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn required<'a>(name: &str, value: &'a str) -> Result<&'a str, ToolError> {
    if value.trim().is_empty() {
        Err(ToolError::Failed(format!("{name} is required")))
    } else {
        Ok(value)
    }
}

fn timestamp(name: &str, value: Option<&str>) -> Result<(), ToolError> {
    if let Some(value) = value {
        DateTime::parse_from_rfc3339(value)
            .map_err(|_| ToolError::Failed(format!("{name} must be RFC 3339")))?;
    }
    Ok(())
}

fn page_size(value: Option<u32>) -> Result<String, ToolError> {
    let value = value.unwrap_or(100);
    if !(1..=100).contains(&value) {
        return Err(ToolError::Failed(
            "pageSize must be between 1 and 100".to_owned(),
        ));
    }
    Ok(value.to_string())
}

fn fields(raw: &Value, names: &[&str]) -> Value {
    let mut output = serde_json::Map::new();
    for name in names {
        if let Some(value) = raw.get(*name) {
            output.insert((*name).to_owned(), value.clone());
        }
    }
    Value::Object(output)
}

const TASK_FIELDS: &[&str] = &[
    "id",
    "title",
    "notes",
    "status",
    "due",
    "completed",
    "parent",
    "position",
    "updated",
    "webViewLink",
];
const LIST_FIELDS: &[&str] = &["id", "title", "updated"];

fn task(raw: &Value) -> Value {
    fields(raw, TASK_FIELDS)
}

fn task_list(raw: &Value) -> Value {
    fields(raw, LIST_FIELDS)
}

fn page(raw: &Value, item_name: &str, fields: fn(&Value) -> Value) -> Value {
    let items = raw["items"]
        .as_array()
        .map(|items| items.iter().map(fields).collect::<Vec<_>>())
        .unwrap_or_default();
    let mut output = serde_json::Map::new();
    output.insert(item_name.to_owned(), json!(items));
    if let Some(token) = raw.get("nextPageToken") {
        output.insert("nextPageToken".to_owned(), token.clone());
    }
    Value::Object(output)
}

pub async fn call(
    api: &GoogleRestApi,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    match name {
        "list_task_lists" => {
            let args: PageArgs = arguments(arguments_value)?;
            let size = page_size(args.page_size)?;
            let mut query = vec![("maxResults", size.as_str())];
            if let Some(page_token) = args.page_token.as_deref() {
                query.push(("pageToken", page_token));
            }
            let raw = api
                .get_json(token, &["users", "@me", "lists"], &query)
                .await?;
            Ok(page(&raw, "taskLists", task_list))
        }
        "list_tasks" => {
            let args: ListTasksArgs = arguments(arguments_value)?;
            required("taskListId", &args.task_list_id)?;
            timestamp("dueMin", args.due_min.as_deref())?;
            timestamp("dueMax", args.due_max.as_deref())?;
            timestamp("updatedMin", args.updated_min.as_deref())?;
            let size = page_size(args.page_size)?;
            let completed = args.show_completed.unwrap_or(true).to_string();
            let hidden = args.show_hidden.map(|value| value.to_string());
            let mut query = vec![
                ("maxResults", size.as_str()),
                ("showCompleted", completed.as_str()),
            ];
            if let Some(value) = hidden.as_deref() {
                query.push(("showHidden", value));
            }
            if let Some(value) = args.due_min.as_deref() {
                query.push(("dueMin", value));
            }
            if let Some(value) = args.due_max.as_deref() {
                query.push(("dueMax", value));
            }
            if let Some(value) = args.updated_min.as_deref() {
                query.push(("updatedMin", value));
            }
            if let Some(value) = args.page_token.as_deref() {
                query.push(("pageToken", value));
            }
            let raw = api
                .get_json(token, &["lists", &args.task_list_id, "tasks"], &query)
                .await?;
            Ok(page(&raw, "tasks", task))
        }
        "get_task" | "complete_task" | "uncomplete_task" | "delete_task" => {
            let args: TaskArgs = arguments(arguments_value)?;
            required("taskListId", &args.task_list_id)?;
            required("taskId", &args.task_id)?;
            let path = &[
                "lists",
                args.task_list_id.as_str(),
                "tasks",
                args.task_id.as_str(),
            ];
            match name {
                "get_task" => Ok(task(&api.get_json(token, path, &[]).await?)),
                "complete_task" => Ok(task(
                    &api.patch_json(token, path, &[], &json!({"status": "completed"}))
                        .await?,
                )),
                "uncomplete_task" => Ok(task(
                    &api.patch_json(
                        token,
                        path,
                        &[],
                        &json!({"status": "needsAction", "completed": null}),
                    )
                    .await?,
                )),
                "delete_task" => {
                    api.delete(token, path).await?;
                    Ok(json!({"deleted": true, "taskId": args.task_id}))
                }
                _ => unreachable!(),
            }
        }
        "create_task" => {
            let args: CreateTaskArgs = arguments(arguments_value)?;
            required("taskListId", &args.task_list_id)?;
            required("title", &args.title)?;
            timestamp("due", args.due.as_deref())?;
            let mut query = Vec::new();
            if let Some(value) = args.parent.as_deref() {
                query.push(("parent", value));
            }
            if let Some(value) = args.previous.as_deref() {
                query.push(("previous", value));
            }
            let mut body = json!({"title": args.title});
            if let Some(value) = args.notes {
                body["notes"] = json!(value);
            }
            if let Some(value) = args.due {
                body["due"] = json!(value);
            }
            Ok(task(
                &api.post_json(
                    token,
                    &["lists", &args.task_list_id, "tasks"],
                    &query,
                    &body,
                )
                .await?,
            ))
        }
        "update_task" => {
            let args: UpdateTaskArgs = arguments(arguments_value)?;
            required("taskListId", &args.task_list_id)?;
            required("taskId", &args.task_id)?;
            timestamp("due", args.due.as_deref())?;
            if let Some(status) = args.status.as_deref()
                && !matches!(status, "needsAction" | "completed")
            {
                return Err(ToolError::Failed(
                    "status must be needsAction or completed".to_owned(),
                ));
            }
            let mut body = serde_json::Map::new();
            if let Some(value) = args.title {
                body.insert("title".to_owned(), json!(value));
            }
            if let Some(value) = args.notes {
                body.insert("notes".to_owned(), json!(value));
            }
            if let Some(value) = args.due {
                body.insert("due".to_owned(), json!(value));
            }
            if let Some(value) = args.status {
                body.insert("status".to_owned(), json!(value));
            }
            if body.is_empty() {
                return Err(ToolError::Failed(
                    "At least one of title, notes, due, status is required".to_owned(),
                ));
            }
            Ok(task(
                &api.patch_json(
                    token,
                    &["lists", &args.task_list_id, "tasks", &args.task_id],
                    &[],
                    &Value::Object(body),
                )
                .await?,
            ))
        }
        "create_task_list" => {
            let args: TitleArgs = arguments(arguments_value)?;
            required("title", &args.title)?;
            Ok(task_list(
                &api.post_json(
                    token,
                    &["users", "@me", "lists"],
                    &[],
                    &json!({"title": args.title}),
                )
                .await?,
            ))
        }
        _ => Err(ToolError::Failed("Unknown tool".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::json;
    use url::Url;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_json, method, path, query_param},
    };

    use super::{call, has_tool, tools};
    use crate::{
        mcp::api_connector::ToolError,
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
        let result = call(&api(&server), "token", "list_tasks", &json!({
            "taskListId": "@default", "pageSize": 25, "pageToken": "page2", "showCompleted": false,
            "showHidden": true, "dueMin": "2026-01-01T00:00:00Z", "dueMax": "2026-02-01T00:00:00Z",
            "updatedMin": "2026-01-02T00:00:00Z"
        })).await.unwrap_or_else(|_| panic!("unexpected error"));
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
                ResponseTemplate::new(200).set_body_json(
                    json!({"id": "l2", "title": "New list", "kind": "tasks#taskList"}),
                ),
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
                ResponseTemplate::new(200)
                    .set_body_json(json!({"id": "t", "status": "needsAction"})),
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
        let backend_error = || {
            ResponseTemplate::new(503).set_body_json(json!({"error": {"message": "Backend Error"}}))
        };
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
}
