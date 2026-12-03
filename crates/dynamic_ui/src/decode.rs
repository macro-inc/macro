//! Decoding a view is checking it. A problem names where it is and what
//! belongs there, never what the view holds, since it is logged with the
//! failed call.

use crate::chart::chart_problem;
use crate::{EntityRef, ListSource, View, Widget};
use lazy_regex::{regex_captures, regex_is_match};
use serde_json::Value;

/// The view, or what the renderer would reject in it, with its place in the
/// view.
pub fn decode_view(view: &Value) -> Result<View, String> {
    let decoded: View = serde_path_to_error::deserialize(view).map_err(|error| {
        let place = match error.path().to_string().as_str() {
            "." => "view".to_owned(),
            path => format!("view.{path}"),
        };
        format!(
            "{place} {}",
            without_content(&error.into_inner().to_string())
        )
    })?;
    widgets_problem(&decoded.widgets, "view.widgets").map_or(Ok(decoded), Err)
}

/// What the renderer would reject in widgets whose parts each decode: a
/// chart's labels and series checked against each other, and a channel
/// message or thread named without its channel.
fn widgets_problem(widgets: &[Widget], place: &str) -> Option<String> {
    widgets
        .iter()
        .enumerate()
        .find_map(|(index, widget)| match widget {
            Widget::Chart { labels, series, .. } => {
                chart_problem(labels, series).map(|problem| format!("{place}[{index}] {problem}"))
            }
            Widget::Container { children, .. } => {
                widgets_problem(children, &format!("{place}[{index}].children"))
            }
            Widget::Timeline { events, .. } => {
                events.iter().enumerate().find_map(|(event, value)| {
                    value.entity.as_ref().and_then(|entity| {
                        entity_problem(entity, &format!("{place}[{index}].events[{event}].entity"))
                    })
                })
            }
            Widget::List {
                source: ListSource::Items { entities },
                ..
            } => entities.iter().enumerate().find_map(|(position, entity)| {
                entity_problem(
                    entity,
                    &format!("{place}[{index}].source.entities[{position}]"),
                )
            }),
            _ => None,
        })
}

/// A channel message or thread loads only through its channel, so a reference
/// to one without it would show as an item the person cannot open.
fn entity_problem(entity: &EntityRef, place: &str) -> Option<String> {
    entity
        .needs_channel()
        .then(|| format!("{place} is missing \"channelId\": the channel the message is in"))
}

/// What serde says is wrong, with the value it found left out. Serde quotes
/// what it found before `, expected`; a message in no known shape is dropped.
fn without_content(message: &str) -> String {
    if let Some((_, field)) = regex_captures!(r"^missing field `([^`]*)`$", message) {
        return format!("is missing \"{field}\"");
    }
    if let Some((_, kind, expected)) = regex_captures!(
        r"^invalid type: (\w+(?: point| value)?).*, expected (.*)$",
        message
    ) {
        return format!(
            "should be {}, not {}",
            expected_name(expected),
            kind_name(kind)
        );
    }
    if let Some((_, expected)) = regex_captures!(r"^unknown variant .*, expected (.*)$", message) {
        return format!("should be {expected}");
    }
    if let Some((_, expected)) = regex_captures!(r"^invalid value: .*, expected (.*)$", message) {
        return format!("should be {}", expected_name(expected));
    }
    // A nutype bound: "Gap is too big. The value must be less or equal to 8."
    if let Some((_, bound)) = regex_captures!(r"The value must be ([^.]+)\.", message) {
        return format!("should be {bound}");
    }
    if let Some((_, name)) = regex_captures!(
        r"^data did not match any variant of untagged enum (\w+)$",
        message
    ) {
        return format!("matches no shape of {name}");
    }
    "is not valid".to_owned()
}

/// What serde expected, as a phrase: a struct or tagged enum is an object.
fn expected_name(expected: &str) -> &str {
    if regex_is_match!(r"^(struct|internally tagged enum|enum|map) ", expected) {
        return "an object";
    }
    match expected {
        "a sequence" => "an array",
        "u8" | "u16" | "u32" | "u64" | "usize" => "a whole number",
        "f64" => "a number",
        "a boolean" => "true or false",
        other => other,
    }
}

/// Serde's word for what it found, as a phrase.
fn kind_name(kind: &str) -> &str {
    match kind {
        "string" => "a string",
        "integer" | "floating point" => "a number",
        "boolean" => "a boolean",
        "map" => "an object",
        "sequence" => "an array",
        "unit value" | "null" => "null",
        other => other,
    }
}

/// Deserialize a field holding a view, with [`decode_view`]'s problems as the
/// error, for a struct whose field is a view: `#[serde(deserialize_with =
/// "dynamic_ui::deserialize_view")]`.
pub fn deserialize_view<'de, D>(deserializer: D) -> Result<View, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Value as serde::Deserialize>::deserialize(deserializer)?;
    decode_view(&value).map_err(serde::de::Error::custom)
}
