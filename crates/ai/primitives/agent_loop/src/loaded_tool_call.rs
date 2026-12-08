//! `CallLoadedTool`: the one fixed tool a model calls loaded catalog tools
//! through, so loading a tool never changes the request's `tools`.
//!
//! Providers cache a request as a byte prefix that starts with `tools`. A tool
//! added to `tools` mid-session rewrites the whole cached conversation, which
//! is what loading a catalog tool did. Instead its definition reaches the model
//! inside the `SearchTools` / `LoadTools` result that loaded it (appended to the
//! conversation, so the prefix holds), and the model calls it through this
//! tool. The call is checked against the loaded tool's schema and dispatched
//! through the session's toolset by name.
//!
//! Only what the model reads changes. The stream reports such a call under the
//! loaded tool's own name and arguments, so it is persisted, shown and replayed
//! like any other call; [`crate::model::fixed_tools`] writes it back as a
//! `CallLoadedTool` call on every request, live and replayed alike.

use crate::tool_adapter::call_toolset;
use ai_toolset::tool_search::{CALL_LOADED_TOOL, LOAD_TOOLS};
use ai_toolset::{RequestContext, SearchableTool, ToolSet as AiToolSet};
use genai_telemetry::{GenAiSpanExt as _, attr, current_span_is_named, truncate_chars};
use rig_agent::tool::{DynamicTool, ToolExecutionError};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, RwLock};

#[cfg(test)]
mod test;

/// Maximum characters rendered for each schema validation error item.
const MAX_PROBLEM_CHARS: usize = 300;
/// Maximum characters of the target tool's schema echoed in a validation error.
const MAX_SCHEMA_ERROR_CHARS: usize = 4_000;

pub(crate) const DESCRIPTION: &str = "Call a tool that `SearchTools` or `LoadTools` loaded and that is not \
                           in your tool list. `name` is its exact name; `arguments` must match \
                           the `parameters` the loading result gave for it.";

/// The tool's input schema.
pub(crate) fn parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": {
                "type": "string",
                "description": "The loaded tool's exact name.",
            },
            "arguments": {
                "type": "object",
                "description": "The loaded tool's arguments, matching its parameters.",
            },
        },
        "required": ["name", "arguments"],
    })
}

/// A `CallLoadedTool` call's arguments: `name` and `arguments`, in this order.
/// Every request writes a call to a loaded tool this way, so the live and the
/// replayed request say it in the same bytes.
pub(crate) fn wrap(name: &str, arguments: &Value) -> Value {
    json!({ "name": name, "arguments": arguments })
}

/// The loaded tool a `CallLoadedTool` call names, and the object arguments it
/// passes that tool; `None` for any other call, or one whose `name` or
/// `arguments` is missing or malformed (so malformed calls keep their original
/// `CallLoadedTool` payload when recorded and replayed).
pub(crate) fn unwrap(tool_name: &str, arguments: &Value) -> Option<(String, Value)> {
    if tool_name != CALL_LOADED_TOOL {
        return None;
    }
    let name = arguments
        .get("name")?
        .as_str()
        .filter(|name| !name.is_empty())?
        .to_owned();
    let arguments = match arguments.get("arguments") {
        Some(Value::Object(_)) => arguments["arguments"].clone(),
        Some(Value::String(text)) => serde_json::from_str::<Value>(text)
            .ok()
            .filter(Value::is_object)?,
        _ => return None,
    };
    Some((name, arguments))
}

/// Like [`unwrap`], also applying the exact same validation-gated
/// normalization as [`check_arguments`] (coercing stringified values only when
/// full schema validation fails) so dispatch-facing review hooks agree with
/// what [`tool`] dispatches, while wire replay keeps the raw arguments.
pub(crate) fn unwrap_for_dispatch(
    catalog: &[SearchableTool],
    tool_name: &str,
    arguments: &Value,
) -> Option<(String, Value)> {
    let (name, inner) = unwrap(tool_name, arguments)?;
    let normalized = catalog
        .iter()
        .find(|tool| tool.name == name)
        .and_then(|tool| check_arguments(tool, inner.clone()).ok())
        .unwrap_or(inner);
    Some((name, normalized))
}

/// The `CallLoadedTool` tool of a session whose on-demand tools are
/// `catalog` and whose loaded tool names are `loaded_names`. A call runs a
/// catalog tool through `toolset` only after it has been loaded and its
/// arguments match the tool's schema; anything else answers the model with
/// what to fix.
pub(crate) fn tool<Context>(
    catalog: Arc<Vec<SearchableTool>>,
    loaded_names: Arc<Mutex<HashSet<String>>>,
    toolset: Arc<dyn AiToolSet<Context> + Send + Sync>,
    context: Arc<Context>,
    request_context: Arc<RwLock<RequestContext>>,
) -> DynamicTool
where
    Context: Clone + Send + Sync + 'static,
{
    DynamicTool::new(
        CALL_LOADED_TOOL,
        DESCRIPTION,
        parameters(),
        move |_tool_ctx, arguments: Value| {
            let catalog = catalog.clone();
            let loaded_names = loaded_names.clone();
            let toolset = toolset.clone();
            let context = context.clone();
            let request_context = request_context.clone();
            Box::pin(async move {
                let Some(name) = arguments
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                else {
                    return Err(ToolExecutionError::invalid_args(
                        "`name` must name the loaded tool to call",
                    ));
                };
                let inner_args = match arguments.get("arguments") {
                    Some(Value::Object(_)) => arguments["arguments"].clone(),
                    Some(Value::String(text)) => serde_json::from_str::<Value>(text)
                        .ok()
                        .filter(Value::is_object)
                        .ok_or_else(|| {
                            ToolExecutionError::invalid_args(
                                "`arguments` is required and must be a JSON object matching the \
                                 loaded tool's parameters (pass `{}` if the tool takes no \
                                 arguments)",
                            )
                        })?,
                    None | Some(_) => {
                        return Err(ToolExecutionError::invalid_args(
                            "`arguments` is required and must be a JSON object matching the \
                             loaded tool's parameters (pass `{}` if the tool takes no arguments)",
                        ));
                    }
                };
                let tool = catalog
                    .iter()
                    .find(|tool| tool.name == name)
                    .ok_or_else(|| ToolExecutionError::other(not_loadable(name)))?;
                if !loaded_names
                    .lock()
                    .expect("loaded_names poisoned")
                    .contains(name)
                {
                    return Err(ToolExecutionError::other(not_loaded(name)));
                }
                // Attribute the runtime's `execute_tool` span to the target
                // tool only after catalog and loaded-state admission pass.
                attribute_execute_tool_span(name);
                let arguments = check_arguments(tool, inner_args)?;
                call_toolset(&toolset, &context, &request_context, name, &arguments).await
            })
        },
    )
}

/// Attributes the active `execute_tool` span opened by the runtime to the
/// target loaded tool instead of `CallLoadedTool`.
fn attribute_execute_tool_span(name: &str) {
    if !current_span_is_named(attr::span_name::EXECUTE_TOOL) {
        return;
    }
    let span = tracing::Span::current();
    span.record(attr::TOOL_NAME, name);
    span.set_str(attr::TOOL_NAME, name);
    span.set_str(attr::MACRO_TOOL_TARGET, name);
}

fn not_loadable(name: &str) -> String {
    format!(
        "No tool `{name}` can be loaded in this session: if it is already in your tool list, \
         call it directly; otherwise its integration may be disconnected or unavailable right \
         now. Use `SearchTools` to find the tools you can call."
    )
}

fn not_loaded(name: &str) -> String {
    format!(
        "The tool `{name}` has not been loaded yet. Call `{LOAD_TOOLS}` with `names: [\"{name}\"]` \
         first to load its parameters, then call it through `{CALL_LOADED_TOOL}`."
    )
}

/// Checks `arguments` against `tool`'s schema, so a wrong call is answered
/// with what is wrong and the schema to call it by, as a provider would reject
/// it for a tool in its list. Fails closed when the schema cannot be compiled.
/// Returns the arguments to run the tool with.
///
/// A provider holds a tool in its list to its schema; nested in
/// `arguments` the model writes free JSON, and some models then write a
/// number, list or object as a JSON-encoded string. Such a string is read as
/// the value it encodes when that is what its parameter takes.
fn check_arguments(tool: &SearchableTool, arguments: Value) -> Result<Value, ToolExecutionError> {
    let schema = serde_json::to_value(&tool.schema).map_err(|error| {
        ToolExecutionError::other(format!(
            "Cannot validate arguments for `{}` because its parameter schema could not be read \
             ({error}). Refusing to run unvalidated arguments.",
            tool.name
        ))
    })?;
    let validator = jsonschema::options()
        .offline()
        .build(&schema)
        .map_err(|error| {
            let error_text = error.to_string();
            let reason = truncate_chars(&error_text, MAX_PROBLEM_CHARS);
            ToolExecutionError::other(format!(
                "Cannot validate arguments for `{}` because its parameter schema is invalid or \
                 unsupported ({reason}). Refusing to run unvalidated arguments.",
                tool.name
            ))
        })?;
    if validator.is_valid(&arguments) {
        return Ok(arguments);
    }
    let mut decoded = arguments;
    decode_strings(&schema, &mut decoded);
    if validator.is_valid(&decoded) {
        return Ok(decoded);
    }
    let problems: Vec<String> = validator
        .iter_errors(&decoded)
        .take(5)
        .map(|error| {
            let at = error.instance_path().to_string();
            let raw = if at.is_empty() {
                error.to_string()
            } else {
                format!("{at}: {error}")
            };
            truncate_chars(&raw, MAX_PROBLEM_CHARS).into_owned()
        })
        .collect();
    let schema_text = schema.to_string();
    let bounded_schema = truncate_chars(&schema_text, MAX_SCHEMA_ERROR_CHARS);
    Err(ToolExecutionError::invalid_args(format!(
        "The arguments for `{}` do not match its parameters: {}. Its parameters: {bounded_schema}",
        tool.name,
        problems.join("; ")
    )))
}

/// Reads each string in `value` whose `schema` takes a number, boolean, list
/// or object as the JSON it encodes, when it encodes one of those.
fn decode_strings(schema: &Value, value: &mut Value) {
    if let Value::String(text) = value
        && !schema_admits(schema, "string")
        && let Ok(decoded) = serde_json::from_str::<Value>(text)
        && schema_admits(schema, json_type(&decoded))
    {
        *value = decoded;
    }
    match value {
        Value::Object(fields) => {
            if let Some(properties) = object_properties(schema) {
                for (name, field) in fields.iter_mut() {
                    if let Some(field_schema) = properties.get(name) {
                        decode_strings(field_schema, field);
                    }
                }
            }
        }
        Value::Array(items) => {
            if let Some(item_schema) = array_items(schema) {
                for item in items {
                    decode_strings(item_schema, item);
                }
            }
        }
        _ => {}
    }
}

/// Whether `schema` (via `type`, `const`, `enum`, `anyOf`, or `oneOf`) admits `name`.
fn schema_admits(schema: &Value, name: &str) -> bool {
    if let Some(types) = schema.get("type") {
        return takes(types, name);
    }
    if let Some(constant) = schema.get("const") {
        return json_type(constant) == name
            || (name == "number" && json_type(constant) == "integer");
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .any(|v| json_type(v) == name || (name == "number" && json_type(v) == "integer"));
    }
    branches(schema).any(|branch| schema_admits(branch, name))
}

fn object_properties(schema: &Value) -> Option<&serde_json::Map<String, Value>> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .or_else(|| branches(schema).find_map(object_properties))
}

fn array_items(schema: &Value) -> Option<&Value> {
    schema
        .get("items")
        .or_else(|| branches(schema).find_map(array_items))
}

fn branches(schema: &Value) -> impl Iterator<Item = &Value> {
    schema
        .get("anyOf")
        .or_else(|| schema.get("oneOf"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// Whether a schema `type` (one name or a list) admits `name`.
fn takes(types: &Value, name: &str) -> bool {
    let admits = |declared: &str| declared == name || (declared == "number" && name == "integer");
    match types {
        Value::String(declared) => admits(declared),
        Value::Array(declared) => declared.iter().filter_map(Value::as_str).any(admits),
        _ => false,
    }
}

/// The JSON schema type name of `value`.
fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
