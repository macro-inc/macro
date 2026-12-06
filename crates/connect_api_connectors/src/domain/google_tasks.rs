//! The `google_tasks` connector's tools, over Google's Tasks REST API.

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::domain::ports::GoogleRest;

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
    api: &dyn GoogleRest,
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
                _ => Err(ToolError::Failed("Unknown tool".to_owned())),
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
mod test;
