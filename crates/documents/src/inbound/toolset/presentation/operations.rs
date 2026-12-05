//! How EditPresentation's operations are shown to the model: the common ones
//! in full, the rest by name with their fields passed as a JSON string, and
//! DescribeEditOperations to read those fields on demand. Every turn resends
//! the tool definitions, and the full schema of all ~80 operations is most of
//! each request.

use super::PresentationToolHost;
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolCallError,
    ToolResult,
};
use async_trait::async_trait;
use pptx_engine::EditOp;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[cfg(test)]
mod test;

/// Operations whose fields the EditPresentation schema shows in full: the
/// text, layout, slide, chart and theme edits most requests need.
pub const CORE_OPERATIONS: &[&str] = &[
    "setText",
    "insertText",
    "deleteText",
    "formatText",
    "formatParagraphs",
    "formatBody",
    "setTransform",
    "setFill",
    "addShape",
    "deleteShape",
    "setCellText",
    "addSlide",
    "duplicateSlide",
    "deleteSlide",
    "moveSlide",
    "setNotes",
    "setChartData",
    "setChartType",
    "replaceText",
    "setSlideLayout",
    "setThemeColors",
    "setThemeFonts",
    "setHeaderFooter",
];

/// The field a named-only operation carries its other fields in.
const FIELDS: &str = "fields";

/// The op name of one operation schema (`properties.op.const`).
fn op_name(variant: &Value) -> Option<&str> {
    let op = variant.get("properties")?.get("op")?;
    op.get("const")
        .and_then(Value::as_str)
        .or_else(|| op.get("enum")?.as_array()?.first()?.as_str())
}

/// The operation schemas of an inlined `Vec<EditOp>` schema.
fn variants(operations: &Value) -> Option<&Vec<Value>> {
    let items = operations.get("items")?;
    items
        .get("anyOf")
        .or_else(|| items.get("oneOf"))?
        .as_array()
}

/// `schemars(schema_with)` for EditPresentation's `operations`: the core
/// operations in full and one entry for the rest, named, whose fields go in
/// `fields`. A generator that does not inline (frontend typegen) gets the
/// plain operation list.
pub fn operations_schema(generator: &mut SchemaGenerator) -> Schema {
    let full = generator.subschema_for::<Vec<EditOp>>();
    let Some(all) = variants(full.as_value()) else {
        return full;
    };
    let mut shown = Vec::new();
    let mut named = Vec::new();
    for variant in all {
        match op_name(variant) {
            Some(name) if CORE_OPERATIONS.contains(&name) => shown.push(variant.clone()),
            Some(name) => named.push(name.to_owned()),
            None => shown.push(variant.clone()),
        }
    }
    shown.push(json!({
        "description": "Any other operation, by name. Call DescribeEditOperations first for its fields, and pass them as a JSON object in a string.",
        "type": "object",
        "properties": {
            "op": {"description": "The operation.", "type": "string", "enum": named},
            FIELDS: {"description": "The operation's other fields as a JSON object, e.g. \"{\\\"slide\\\": 256, \\\"shape\\\": 3}\".", "type": "string"}
        },
        "required": ["op", FIELDS],
        "additionalProperties": false
    }));
    let mut schema = full.as_value().clone();
    if let Some(items) = schema.get_mut("items").and_then(Value::as_object_mut) {
        items.remove("oneOf");
        items.insert("anyOf".to_owned(), Value::Array(shown));
    }
    Schema::try_from(schema).unwrap_or(full)
}

/// `serde(deserialize_with)` for EditPresentation's `operations`: an
/// operation sent as `{op, fields: "<json>"}` is read as `op` plus those
/// fields; every other operation is read as it is.
pub fn deserialize_operations<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<EditOp>, D::Error> {
    let raw: Vec<Value> = Vec::deserialize(d)?;
    raw.into_iter()
        .map(|value| {
            let value = expand(value).map_err(serde::de::Error::custom)?;
            serde_json::from_value(value).map_err(serde::de::Error::custom)
        })
        .collect()
}

/// Merges a string `fields` into the operation object.
fn expand(value: Value) -> Result<Value, String> {
    let Value::Object(mut op) = value else {
        return Ok(value);
    };
    let Some(Value::String(fields)) = op.remove(FIELDS) else {
        return Ok(Value::Object(op));
    };
    let name = op
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or("operation")
        .to_owned();
    let parsed: Map<String, Value> = serde_json::from_str(&fields)
        .map_err(|e| format!("{name}: `fields` must be a JSON object ({e})"))?;
    for (key, field) in parsed {
        if key != "op" {
            op.insert(key, field);
        }
    }
    Ok(Value::Object(op))
}

/// Every operation's full schema, by name, transformed as tool schemas are.
static OPERATION_SCHEMAS: LazyLock<BTreeMap<String, Value>> = LazyLock::new(|| {
    #[derive(JsonSchema)]
    #[schemars(title = "Operations", description = "Every operation.")]
    #[expect(dead_code, reason = "only its schema is read")]
    struct Operations {
        operations: Vec<EditOp>,
    }
    let Ok(schema) = ai_toolset::schema::generate_validated_input_schema::<Operations>() else {
        return BTreeMap::new();
    };
    let operations = schema
        .schema
        .as_value()
        .get("properties")
        .and_then(|p| p.get("operations"))
        .cloned()
        .unwrap_or(Value::Null);
    variants(&operations)
        .into_iter()
        .flatten()
        .filter_map(|v| Some((op_name(v)?.to_owned(), v.clone())))
        .collect()
});

/// The DescribeEditOperations tool: the fields of operations EditPresentation
/// names without showing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "DescribeEditOperations",
    description = "Get the fields of EditPresentation operations that its schema lists only by name (such as cropPicture, setTransition, setAnimations, editSmartArt, mergeCells, setShapeEffects, addComment, setSlideSize). Returns each operation's JSON schema; pass those fields to EditPresentation as a JSON object string in `fields`."
)]
pub struct DescribeEditOperations {
    /// Operation names, as EditPresentation lists them.
    pub operations: Vec<String>,
}

/// Operation schemas, by name.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DescribeEditOperationsResponse {
    /// Each requested operation's JSON schema.
    pub operations: BTreeMap<String, Value>,
    /// Names that are not operations.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
}

impl ToolAnnotated for DescribeEditOperations {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Describe edit operations");
}

/// The schemas of `names`, and the names that are not operations.
pub fn describe(names: &[String]) -> DescribeEditOperationsResponse {
    let mut operations = BTreeMap::new();
    let mut unknown = Vec::new();
    for name in names {
        match OPERATION_SCHEMAS.get(name.trim()) {
            Some(schema) => {
                operations.insert(name.trim().to_owned(), schema.clone());
            }
            None => unknown.push(name.clone()),
        }
    }
    DescribeEditOperationsResponse {
        operations,
        unknown,
    }
}

#[async_trait]
impl<H: PresentationToolHost> AsyncTool<H> for DescribeEditOperations {
    type Output = DescribeEditOperationsResponse;

    #[tracing::instrument(skip_all, fields(operations = self.operations.len()), err)]
    async fn call(
        &self,
        _ctx: ServiceContext<H>,
        _req: RequestContext,
    ) -> ToolResult<Self::Output> {
        let described = describe(&self.operations);
        if described.operations.is_empty() {
            let message = format!(
                "no such operations: {}; use the names EditPresentation lists",
                described.unknown.join(", ")
            );
            return Err(ToolCallError {
                description: message.clone(),
                internal_error: anyhow::anyhow!(message),
            });
        }
        Ok(described)
    }
}
