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
    Arc::new(vec![
        SearchableTool {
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
        },
        SearchableTool {
            name: "mcp__analytics__ping".to_owned(),
            description: "Ping analytics.".to_owned(),
            schema: serde_json::from_value(json!({
                "type": "object",
                "properties": {},
            }))
            .unwrap(),
        },
    ])
}

async fn call_with(
    catalog: Arc<Vec<SearchableTool>>,
    loaded: HashSet<String>,
    toolset: &Arc<Recording>,
    arguments: Value,
) -> Result<Value, String> {
    let request_context =
        RequestContext::new(MacroUserIdStr::try_from_email("user@example.com").unwrap());
    let handle = rig_agent::tool::server::ToolServer::new()
        .dynamic_tool(tool(
            catalog,
            Arc::new(Mutex::new(loaded)),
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

async fn call(toolset: &Arc<Recording>, arguments: Value) -> Result<Value, String> {
    let loaded = HashSet::from([
        "mcp__analytics__query_insight".to_owned(),
        "mcp__analytics__ping".to_owned(),
    ]);
    call_with(catalog(), loaded, toolset, arguments).await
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
        None
    );
    assert_eq!(
        unwrap(
            CALL_LOADED_TOOL,
            &json!({"name": "mcp__a__b", "arguments": [1, 2]})
        ),
        None
    );
    assert_eq!(
        unwrap(
            CALL_LOADED_TOOL,
            &json!({"name": "mcp__a__b", "arguments": "not-json"})
        ),
        None
    );
    assert_eq!(
        unwrap(
            CALL_LOADED_TOOL,
            &json!({"name": "mcp__a__b", "arguments": r#"{"x":1}"#})
        ),
        Some(("mcp__a__b".to_owned(), json!({"x": 1})))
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

#[tokio::test]
async fn an_unloaded_catalog_tool_is_rejected_until_loaded() {
    let toolset = Arc::new(Recording::default());
    let args = json!({"name": "mcp__analytics__query_insight", "arguments": {"insight_id": "a1"}});

    let err = call_with(catalog(), HashSet::new(), &toolset, args.clone())
        .await
        .unwrap_err();
    assert!(err.contains("has not been loaded yet"), "{err}");
    assert!(err.contains(LOAD_TOOLS), "{err}");
    assert!(toolset.calls.lock().unwrap().is_empty());

    let loaded = HashSet::from(["mcp__analytics__query_insight".to_owned()]);
    let ok = call_with(catalog(), loaded, &toolset, args).await;
    assert_eq!(ok, Ok(json!({"ran": "mcp__analytics__query_insight"})));
}

#[tokio::test]
async fn missing_or_null_arguments_are_rejected_even_for_zero_arg_tools() {
    let toolset = Arc::new(Recording::default());

    for invalid in [
        json!({"name": "mcp__analytics__ping"}),
        json!({"name": "mcp__analytics__ping", "arguments": null}),
    ] {
        let err = call(&toolset, invalid).await.unwrap_err();
        assert!(err.contains("`arguments` is required"), "{err}");
    }
    assert!(toolset.calls.lock().unwrap().is_empty());

    let ok = call(
        &toolset,
        json!({"name": "mcp__analytics__ping", "arguments": {}}),
    )
    .await;
    assert_eq!(ok, Ok(json!({"ran": "mcp__analytics__ping"})));
}

#[tokio::test]
async fn invalid_schema_fails_closed_without_dispatch() {
    let toolset = Arc::new(Recording::default());
    let broken_catalog = Arc::new(vec![SearchableTool {
        name: "mcp__broken__tool".to_owned(),
        description: "Broken schema.".to_owned(),
        schema: serde_json::from_value(json!({
            "$ref": "https://example.com/unresolvable.json",
        }))
        .unwrap(),
    }]);
    let loaded = HashSet::from(["mcp__broken__tool".to_owned()]);

    let err = call_with(
        broken_catalog,
        loaded,
        &toolset,
        json!({"name": "mcp__broken__tool", "arguments": {}}),
    )
    .await
    .unwrap_err();
    assert!(
        err.contains("Refusing to run unvalidated arguments"),
        "{err}"
    );
    assert!(toolset.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn oversized_schema_validation_error_is_bounded() {
    let toolset = Arc::new(Recording::default());
    let long_desc = "x".repeat(MAX_SCHEMA_ERROR_CHARS * 3);
    let huge_catalog = Arc::new(vec![SearchableTool {
        name: "mcp__huge__tool".to_owned(),
        description: "Huge schema.".to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {"id": {"type": "string", "description": long_desc}},
            "required": ["id"],
        }))
        .unwrap(),
    }]);
    let loaded = HashSet::from(["mcp__huge__tool".to_owned()]);

    let err = call_with(
        huge_catalog,
        loaded,
        &toolset,
        json!({"name": "mcp__huge__tool", "arguments": {}}),
    )
    .await
    .unwrap_err();
    assert!(err.contains("do not match its parameters"), "{err}");
    assert!(
        err.chars().count() < MAX_SCHEMA_ERROR_CHARS + 1_000,
        "error should stay bounded, got {} chars",
        err.chars().count()
    );
}

#[tokio::test]
async fn execute_tool_span_is_attributed_to_target_tool() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::Instrument as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let layer = tracing_opentelemetry::layer().with_tracer(provider.tracer("test"));
    let _guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
    tracing::callsite::rebuild_interest_cache();

    let toolset = Arc::new(Recording::default());
    let loaded = HashSet::from(["mcp__analytics__query_insight".to_owned()]);
    let request_context =
        RequestContext::new(MacroUserIdStr::try_from_email("user@example.com").unwrap());
    let rig_tools = rig_agent::tool::ToolSet::from_dynamic_tools(vec![tool(
        catalog(),
        Arc::new(Mutex::new(loaded)),
        toolset.clone(),
        Arc::new(()),
        Arc::new(RwLock::new(request_context)),
    )]);

    // An unloaded catalog tool is rejected before target span attribution.
    let unloaded_span = tracing::info_span!(
        "execute_tool",
        gen_ai.operation.name = "execute_tool",
        gen_ai.tool.type = "function",
        gen_ai.tool.name = tracing::field::Empty,
    );
    unloaded_span.record("gen_ai.tool.name", CALL_LOADED_TOOL);
    let unloaded_args = json!({"name": "mcp__analytics__ping", "arguments": {}}).to_string();
    let rejected = rig_tools
        .execute(
            CALL_LOADED_TOOL,
            &unloaded_args,
            &mut rig_agent::tool::ToolContext::new(),
        )
        .instrument(unloaded_span)
        .await;
    assert!(!rejected.is_success());

    // An admitted (catalog + loaded) tool re-attributes the execute_tool span.
    let outer = tracing::info_span!(
        "execute_tool",
        gen_ai.operation.name = "execute_tool",
        gen_ai.tool.type = "function",
        gen_ai.tool.name = tracing::field::Empty,
    );
    outer.record("gen_ai.tool.name", CALL_LOADED_TOOL);
    let args = json!({"name": "mcp__analytics__query_insight", "arguments": {"insight_id": "a1"}})
        .to_string();
    let result = rig_tools
        .execute(
            CALL_LOADED_TOOL,
            &args,
            &mut rig_agent::tool::ToolContext::new(),
        )
        .instrument(outer)
        .await;
    assert!(result.is_success(), "{}", result.output().render());
    provider.force_flush().unwrap();

    let spans: Vec<_> = exporter
        .get_finished_spans()
        .unwrap()
        .into_iter()
        .filter(|span| {
            span.attributes.iter().any(|kv| {
                kv.key.as_str() == "gen_ai.operation.name" && kv.value.as_str() == "execute_tool"
            })
        })
        .collect();
    assert_eq!(spans.len(), 2);

    let rejected_tool = spans[0]
        .attributes
        .iter()
        .rfind(|kv| kv.key.as_str() == attr::TOOL_NAME)
        .map(|kv| kv.value.as_str().into_owned());
    let rejected_target = spans[0]
        .attributes
        .iter()
        .find(|kv| kv.key.as_str() == attr::MACRO_TOOL_TARGET);
    assert_eq!(rejected_tool.as_deref(), Some(CALL_LOADED_TOOL));
    assert!(rejected_target.is_none());

    let tool_name = spans[1]
        .attributes
        .iter()
        .rfind(|kv| kv.key.as_str() == attr::TOOL_NAME)
        .map(|kv| kv.value.as_str().into_owned());
    let target = spans[1]
        .attributes
        .iter()
        .find(|kv| kv.key.as_str() == attr::MACRO_TOOL_TARGET)
        .map(|kv| kv.value.as_str().into_owned());
    assert_eq!(tool_name.as_deref(), Some("mcp__analytics__query_insight"));
    assert_eq!(target.as_deref(), Some("mcp__analytics__query_insight"));
}

#[test]
fn dispatch_and_review_normalization_agree_when_const_string_validates_raw() {
    let tool = SearchableTool {
        name: "mcp__analytics__mode".to_owned(),
        description: "Set mode.".to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {
                "mode": {"anyOf": [{"const": "50"}, {"type": "integer"}]},
                "limit": {"type": "integer"},
            },
            "required": ["mode"],
        }))
        .unwrap(),
    };
    let catalog = [tool.clone()];

    // Raw string "50" already validates against `const: "50"` — neither
    // dispatcher nor review hook coerces it into integer 50.
    let raw_valid = json!({"mode": "50", "limit": 10});
    let dispatched = check_arguments(&tool, raw_valid.clone()).unwrap();
    let (_, hook_args) = unwrap_for_dispatch(
        &catalog,
        CALL_LOADED_TOOL,
        &json!({"name": "mcp__analytics__mode", "arguments": raw_valid}),
    )
    .unwrap();
    assert_eq!(dispatched, json!({"mode": "50", "limit": 10}));
    assert_eq!(hook_args, dispatched);

    // When `limit` fails raw validation as `"10"`, both coerce only `limit`
    // while keeping `mode` as `"50"`.
    let needs_coercion = json!({"mode": "50", "limit": "10"});
    let dispatched = check_arguments(&tool, needs_coercion.clone()).unwrap();
    let (_, hook_args) = unwrap_for_dispatch(
        &catalog,
        CALL_LOADED_TOOL,
        &json!({"name": "mcp__analytics__mode", "arguments": needs_coercion}),
    )
    .unwrap();
    assert_eq!(dispatched, json!({"mode": "50", "limit": 10}));
    assert_eq!(hook_args, dispatched);
}
