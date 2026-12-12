use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned, de::Error as _};
use serde_json::{Map, Value};

use super::LiteralTree;

/// A date comparison literal used within entity-specific filter AST nodes.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum DateLiteral {
    /// Matches entities whose date column is strictly after this timestamp.
    #[serde(rename = "gt")]
    GreaterThan(DateTime<Utc>),
    /// Matches entities whose date column is strictly before this timestamp.
    #[serde(rename = "lt")]
    LessThan(DateTime<Utc>),
    /// Matches entities whose date column is at or after this timestamp.
    #[serde(rename = "gte")]
    GreaterThanOrEqual(DateTime<Utc>),
    /// Matches entities whose date column is at or before this timestamp.
    #[serde(rename = "lte")]
    LessThanOrEqual(DateTime<Utc>),
}

/// The serialized names of the [`DateLiteral`] comparators.
const DATE_COMPARATORS: [&str; 4] = ["gt", "lt", "gte", "lte"];

/// Deserializes a [`LiteralTree`] that may write a date range as one map,
/// e.g. `{"l":{"ua":{"gte":"<start>","lt":"<end>"}}}`, by expanding each such
/// literal into an AND of single-comparator literals before parsing. Use it
/// with `#[serde(default, deserialize_with = ...)]` on input that models
/// write; every other tree parses exactly as without it.
pub fn deserialize_date_range_tree<'de, D, L>(deserializer: D) -> Result<LiteralTree<L>, D::Error>
where
    D: Deserializer<'de>,
    L: DeserializeOwned,
{
    let Some(mut value) = Option::<Value>::deserialize(deserializer)? else {
        return Ok(None);
    };
    split_date_ranges(&mut value);
    serde_json::from_value(value)
        .map(|expr| Some(Arc::new(expr)))
        .map_err(D::Error::custom)
}

/// Rewrites, in place, every literal node of a serialized expression tree
/// whose single field holds two or more date comparators into a right-nested
/// AND of literals with one comparator each.
pub fn split_date_ranges(node: &mut Value) {
    let Some(map) = node.as_object_mut() else {
        return;
    };
    if map.len() != 1 {
        return;
    }
    let Some((operator, operand)) = map.iter_mut().next() else {
        return;
    };
    match operator.as_str() {
        "&" | "|" => {
            if let Some(children) = operand.as_array_mut() {
                children.iter_mut().for_each(split_date_ranges);
            }
        }
        "!" => split_date_ranges(operand),
        "l" => {
            if let Some(expanded) = expand_date_range_literal(operand) {
                *node = expanded;
            }
        }
        _ => {}
    }
}

/// The AND of single-comparator literals for a `{"<field>":{"gte":..,"lt":..}}`
/// literal, or `None` when the literal is not a multi-comparator date range.
fn expand_date_range_literal(literal: &Value) -> Option<Value> {
    let fields = literal.as_object()?;
    if fields.len() != 1 {
        return None;
    }
    let (field, range) = fields.iter().next()?;
    let range = range.as_object()?;
    if range.len() < 2 || !range.keys().all(|k| DATE_COMPARATORS.contains(&k.as_str())) {
        return None;
    }
    range
        .iter()
        .map(|(comparator, at)| {
            let bound = Map::from_iter([(comparator.clone(), at.clone())]);
            let literal = Map::from_iter([(field.clone(), Value::Object(bound))]);
            Value::Object(Map::from_iter([("l".to_owned(), Value::Object(literal))]))
        })
        .rev()
        .reduce(|rest, single| {
            Value::Object(Map::from_iter([(
                "&".to_owned(),
                Value::Array(vec![single, rest]),
            )]))
        })
}
