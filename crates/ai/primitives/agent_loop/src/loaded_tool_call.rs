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
use ai_toolset::tool_search::CALL_LOADED_TOOL;
use ai_toolset::{RequestContext, SearchableTool, ToolSet as AiToolSet};
use rig_agent::tool::{DynamicTool, ToolExecutionError};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};

#[cfg(test)]
mod test;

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

/// The loaded tool a `CallLoadedTool` call names, and the arguments it passes
/// that tool; `None` for any other call, or one that names no tool.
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
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({})),
        _ => json!({}),
    };
    Some((name, arguments))
}

/// The `CallLoadedTool` tool of a session whose on-demand tools are
/// `catalog`. A call runs a catalog tool through `toolset` once its arguments
/// match the tool's schema; anything else answers the model with what to fix.
pub(crate) fn tool<Context>(
    catalog: Arc<Vec<SearchableTool>>,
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
                    None | Some(Value::Null) => json!({}),
                    Some(Value::Object(_)) => arguments["arguments"].clone(),
                    Some(Value::String(text)) => serde_json::from_str::<Value>(text)
                        .ok()
                        .filter(Value::is_object)
                        .ok_or_else(|| {
                            ToolExecutionError::invalid_args(
                                "`arguments` must be a JSON object matching the loaded tool's \
                                 parameters",
                            )
                        })?,
                    Some(_) => {
                        return Err(ToolExecutionError::invalid_args(
                            "`arguments` must be a JSON object matching the loaded tool's \
                             parameters",
                        ));
                    }
                };
                let tool = catalog
                    .iter()
                    .find(|tool| tool.name == name)
                    .ok_or_else(|| ToolExecutionError::other(not_loadable(name)))?;
                let arguments = check_arguments(tool, inner_args)?;
                call_toolset(&toolset, &context, &request_context, name, &arguments).await
            })
        },
    )
}

fn not_loadable(name: &str) -> String {
    format!(
        "No tool `{name}` can be loaded in this session: if it is already in your tool list, \
         call it directly; otherwise its integration may be disconnected or unavailable right \
         now. Use `SearchTools` to find the tools you can call."
    )
}

/// Checks `arguments` against `tool`'s schema, so a wrong call is answered
/// with what is wrong and the schema to call it by, as a provider would reject
/// it for a tool in its list. Returns the arguments to run the tool with.
///
/// A provider holds a tool in its list to its schema; nested in
/// `arguments` the model writes free JSON, and some models then write a
/// number, list or object as a JSON-encoded string. Such a string is read as
/// the value it encodes when that is what its parameter takes.
fn check_arguments(tool: &SearchableTool, arguments: Value) -> Result<Value, ToolExecutionError> {
    let schema = serde_json::to_value(&tool.schema).unwrap_or(Value::Bool(true));
    // A schema the validator cannot read checks nothing; the tool still
    // rejects arguments it cannot take.
    let Ok(validator) = jsonschema::options().offline().build(&schema) else {
        return Ok(arguments);
    };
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
            if at.is_empty() {
                error.to_string()
            } else {
                format!("{at}: {error}")
            }
        })
        .collect();
    Err(ToolExecutionError::invalid_args(format!(
        "The arguments for `{}` do not match its parameters: {}. Its parameters: {schema}",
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

/// Whether `schema` (via `type`, `anyOf`, or `oneOf`) admits `name`.
fn schema_admits(schema: &Value, name: &str) -> bool {
    if let Some(types) = schema.get("type") {
        return takes(types, name);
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
