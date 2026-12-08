use super::*;
use ai_toolset::{ToolResult, ToolSetError};
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

/// Records each call and answers it with its arguments.
#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<(String, Value)>>,
}

impl AiToolSet<()> for Recording {
    fn dispatch_tool_call<'a>(
        &'a self,
        _: (),
        _: RequestContext,
        tool_name: &'a str,
        json: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ToolResult<Value>, ToolSetError>> + 'a + Send>> {
        self.calls
            .lock()
            .unwrap()
            .push((tool_name.to_owned(), json.clone()));
        Box::pin(async move { Ok(Ok(json!({ "ran": tool_name }))) })
    }

    fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
        None
    }
}

fn catalog() -> Arc<Vec<SearchableTool>> {
    Arc::new(vec![SearchableTool {
        name: "mcp__analytics__query_insight".to_owned(),
        description: "Run an insight.".to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {
                "insight_id": {"type": "string"},
                "limit": {"type": "integer"},
                "offset": {"anyOf": [{"type": "integer"}, {"type": "null"}]},
                "labels": {"type": "array", "items": {"type": "string"}},
            },
            "required": ["insight_id"],
            "additionalProperties": false,
        }))
        .unwrap(),
    }])
}

async fn call(toolset: &Arc<Recording>, arguments: Value) -> Result<Value, String> {
    let request_context =
        RequestContext::new(MacroUserIdStr::try_from_email("test@macro.com").unwrap());
    let handle = rig_agent::tool::server::ToolServer::new()
        .dynamic_tool(tool(
            catalog(),
            toolset.clone(),
            Arc::new(()),
            Arc::new(RwLock::new(request_context)),
        ))
        .run();
    let result = handle
        .execute(
            CALL_LOADED_TOOL,
            &arguments.to_string(),
            &mut rig_agent::tool::ToolContext::new(),
        )
        .await;
    let rendered = result.output().render();
    if result.is_success() {
        Ok(serde_json::from_str(&rendered).unwrap())
    } else {
        Err(rendered)
    }
}

#[test]
fn a_call_is_written_name_first_and_read_back() {
    let wrapped = wrap("mcp__a__b", &json!({"x": 1}));
    assert_eq!(
        wrapped.to_string(),
        r#"{"name":"mcp__a__b","arguments":{"x":1}}"#
    );
    assert_eq!(
        unwrap(CALL_LOADED_TOOL, &wrapped),
        Some(("mcp__a__b".to_owned(), json!({"x": 1})))
    );
    assert_eq!(unwrap("mcp__a__b", &wrapped), None);
    assert_eq!(unwrap(CALL_LOADED_TOOL, &json!({"arguments": {}})), None);
    assert_eq!(
        unwrap(CALL_LOADED_TOOL, &json!({"name": "mcp__a__b"})),
        Some(("mcp__a__b".to_owned(), json!({})))
    );
}

#[tokio::test]
async fn runs_the_named_catalog_tool_with_its_arguments() {
    let toolset = Arc::new(Recording::default());
    let answer = call(
        &toolset,
        json!({"name": "mcp__analytics__query_insight", "arguments": {"insight_id": "a1"}}),
    )
    .await;

    assert_eq!(answer, Ok(json!({"ran": "mcp__analytics__query_insight"})));
    assert_eq!(
        *toolset.calls.lock().unwrap(),
        [(
            "mcp__analytics__query_insight".to_owned(),
            json!({"insight_id": "a1"})
        )]
    );
}

#[tokio::test]
async fn arguments_that_miss_the_schema_are_answered_with_it() {
    let toolset = Arc::new(Recording::default());
    let answer = call(
        &toolset,
        json!({"name": "mcp__analytics__query_insight", "arguments": {"limit": "ten"}}),
    )
    .await
    .unwrap_err();

    assert!(answer.contains("do not match its parameters"), "{answer}");
    assert!(answer.contains("insight_id"), "{answer}");
    assert!(answer.contains("/limit"), "{answer}");
    assert!(toolset.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_tool_outside_the_catalog_is_not_run() {
    let toolset = Arc::new(Recording::default());
    let answer = call(
        &toolset,
        json!({"name": "mcp__gone__tool", "arguments": {}}),
    )
    .await
    .unwrap_err();

    assert!(answer.contains("No tool `mcp__gone__tool`"), "{answer}");
    assert!(toolset.calls.lock().unwrap().is_empty());
}

/// Some models write a number or list nested in `arguments` as a JSON string;
/// it runs as the value it encodes, and a string parameter keeps its text.
#[tokio::test]
async fn a_json_encoded_number_or_list_runs_as_the_value_it_encodes() {
    let toolset = Arc::new(Recording::default());
    let answer = call(
        &toolset,
        json!({"name": "mcp__analytics__query_insight", "arguments": {
            "insight_id": "50",
            "limit": "50",
            "labels": "[\"bug\",\"auth\"]",
        }}),
    )
    .await;

    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(
        toolset.calls.lock().unwrap()[0].1,
        json!({"insight_id": "50", "limit": 50, "labels": ["bug", "auth"]})
    );
}

#[tokio::test]
async fn decodes_json_object_arguments_and_anyof_nullable_numbers() {
    let toolset = Arc::new(Recording::default());
    let answer = call(
        &toolset,
        json!({
            "name": "mcp__analytics__query_insight",
            "arguments": r#"{"insight_id":"a1","offset":"10"}"#,
        }),
    )
    .await;

    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(
        toolset.calls.lock().unwrap()[0].1,
        json!({"insight_id": "a1", "offset": 10})
    );
}

#[tokio::test]
async fn rejects_missing_name_non_object_arguments_and_unknown_properties() {
    let toolset = Arc::new(Recording::default());

    let missing_name = call(&toolset, json!({"name": "", "arguments": {}}))
        .await
        .unwrap_err();
    assert!(missing_name.contains("`name`"), "{missing_name}");

    let bad_args = call(
        &toolset,
        json!({"name": "mcp__analytics__query_insight", "arguments": [1, 2]}),
    )
    .await
    .unwrap_err();
    assert!(bad_args.contains("JSON object"), "{bad_args}");

    let extra = call(
        &toolset,
        json!({
            "name": "mcp__analytics__query_insight",
            "arguments": {"insight_id": "a1", "bogus": true},
        }),
    )
    .await
    .unwrap_err();
    assert!(extra.contains("do not match its parameters"), "{extra}");
    assert!(extra.contains("bogus"), "{extra}");
    assert!(toolset.calls.lock().unwrap().is_empty());
}
