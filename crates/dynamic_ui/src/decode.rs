//! Decoding a view is checking it. A problem names where it is and what
//! belongs there, never what the view holds, since it is logged with the
//! failed call.

use crate::chart::{ChartKind, ChartParts, ChartProblem, chart_problem};
use crate::format::{NumberFormat, format_problem};
use crate::offer::{CLASSIC_WIDGETS, GENERATIVE_CHART_KINDS, GENERATIVE_WIDGETS};
use crate::widgets::{
    choices_problem, comparison_problem, stats_problem, steps_problem, summary_problem,
    table_problem,
};
use crate::{Offer, View, Widget};
use lazy_regex::{regex_captures, regex_is_match};
use serde_json::Value;

/// The view, or what the renderer would reject in it, with its place in the
/// view, for a model told only about [`Offer::Views`]: generative UI's
/// widgets and chart kinds are refused as before them, and its chart fields
/// ignored.
pub fn decode_view(view: &Value) -> Result<View, String> {
    decode_offered_view(view, Offer::Views)
}

/// [`decode_view`] for a model told about the widgets `offer` names: only
/// those decode, and a problem suggests only those. A view already decoded
/// and stored (a transcript, an activity card) reads back through serde,
/// which takes every widget.
pub fn decode_offered_view(view: &Value, offer: Offer) -> Result<View, String> {
    if view.is_string() {
        return Err(
            "view should be the view object itself, not a JSON string: pass the object, without JSON.stringify"
                .to_owned(),
        );
    }
    if is_wrapped(view) {
        return Err(
            "view should be the view itself, { title?, widgets }, not wrapped as { view: ... }"
                .to_owned(),
        );
    }
    let decoded: View = serde_path_to_error::deserialize(view).map_err(|error| {
        let place = match error.path().to_string().as_str() {
            "." => "view".to_owned(),
            path => format!("view.{path}"),
        };
        format!(
            "{place} {}",
            without_content(&error.into_inner().to_string(), offer)
        )
    })?;
    if offer == Offer::Views
        && let Some(problem) = not_offered(&decoded.widgets, "view.widgets")
    {
        return Err(problem);
    }
    widgets_problem(&decoded.widgets, "view.widgets", offer).map_or(Ok(decoded), Err)
}

/// A widget or chart kind only generative UI offers, refused with the
/// problem serde gave before generative UI.
fn not_offered(widgets: &[Widget], place: &str) -> Option<String> {
    widgets.iter().enumerate().find_map(|(index, widget)| {
        let place = format!("{place}[{index}]");
        match widget {
            Widget::Container { children, .. } => {
                not_offered(children, &format!("{place}.children"))
            }
            Widget::Chart {
                kind: ChartKind::Area | ChartKind::Donut,
                ..
            } => Some(format!("{place} should be `bar` or `line`")),
            Widget::Table { .. }
            | Widget::Stats { .. }
            | Widget::Comparison { .. }
            | Widget::Choices { .. }
            | Widget::Callout { .. }
            | Widget::Steps { .. } => Some(format!(
                "{place}.type should be one of {}",
                CLASSIC_WIDGETS
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => None,
        }
    })
}

/// Whether a view came wrapped as `{ view: { widgets } }`, the arguments'
/// shape rather than the view's.
fn is_wrapped(view: &Value) -> bool {
    view.get("widgets").is_none() && view.get("view").is_some_and(Value::is_object)
}

/// What the renderer would reject in widgets whose parts each decode: a
/// chart's labels and series checked against each other and its kind, a
/// table's rows against its columns, counts the schema bounds, and formats.
fn widgets_problem(widgets: &[Widget], place: &str, offer: Offer) -> Option<String> {
    widgets.iter().enumerate().find_map(|(index, widget)| {
        let place = format!("{place}[{index}]");
        if let Widget::Container { children, .. } = widget {
            return widgets_problem(children, &format!("{place}.children"), offer);
        }
        widget_problem(widget, offer).map(|problem| format!("{place} {problem}"))
    })
}

/// What the renderer would reject in one widget, after its place. A model
/// offered only [`Offer::Views`] never read about the chart's newer fields,
/// so they are not checked for it, and its problems read as before them.
fn widget_problem(widget: &Widget, offer: Offer) -> Option<String> {
    let generative = offer == Offer::GenerativeUi;
    let problem = match widget {
        Widget::Chart {
            kind,
            labels,
            series,
            stacked,
            horizontal,
            goal,
            ..
        } => chart_problem(&ChartParts {
            kind: *kind,
            labels,
            series,
            stacked: generative && *stacked == Some(true),
            horizontal: generative && *horizontal == Some(true),
            goal: generative && goal.is_some(),
        })
        .map(|problem| match problem {
            ChartProblem::SeriesName { .. } if !generative => {
                "should give every series its own name".to_owned()
            }
            problem => problem.to_string(),
        }),
        Widget::Table { columns, rows, .. } => {
            table_problem(columns, rows).map(|problem| problem.to_string())
        }
        Widget::Stats { items, .. } => stats_problem(items).map(|problem| problem.to_string()),
        Widget::Comparison { options, .. } => {
            comparison_problem(options).map(|problem| problem.to_string())
        }
        Widget::Choices { options, .. } => {
            choices_problem(options).map(|problem| problem.to_string())
        }
        Widget::Steps { items, .. } => steps_problem(items).map(|problem| problem.to_string()),
        _ => None,
    };
    if !generative {
        return problem;
    }
    problem
        .or_else(|| summary_problem(summary(widget)).map(|problem| problem.to_string()))
        .or_else(|| {
            formats(widget)
                .into_iter()
                .find_map(format_problem)
                .map(|problem| problem.to_string())
        })
}

/// A widget's summary, on the widgets that take one.
fn summary(widget: &Widget) -> Option<&String> {
    match widget {
        Widget::Chart { summary, .. }
        | Widget::Table { summary, .. }
        | Widget::Stats { summary, .. }
        | Widget::Comparison { summary, .. }
        | Widget::Choices { summary, .. }
        | Widget::Callout { summary, .. }
        | Widget::Steps { summary, .. } => summary.as_ref(),
        _ => None,
    }
}

/// Every number format a widget holds.
fn formats(widget: &Widget) -> Vec<&NumberFormat> {
    match widget {
        Widget::Chart { format, .. } => format.iter().collect(),
        Widget::Table { columns, .. } => columns
            .iter()
            .filter_map(|column| column.format.as_ref())
            .collect(),
        Widget::Stats { items, .. } => items
            .iter()
            .flat_map(|item| {
                item.format
                    .iter()
                    .chain(item.delta.iter().filter_map(|delta| delta.format.as_ref()))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// What serde says is wrong, with the value it found left out. Serde quotes
/// what it found before `, expected`; a message in no known shape is dropped.
fn without_content(message: &str, offer: Offer) -> String {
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
        return match offer {
            Offer::Views => format!("should be {}", without_generative_names(expected)),
            Offer::GenerativeUi => format!("should be {expected}"),
        };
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

/// Serde's list of variants without generative UI's widgets and chart kinds:
/// a problem reaches models that were never offered them, so it must not
/// suggest them. What is left reads as serde writes a list that long.
fn without_generative_names(expected: &str) -> String {
    let Some(list) = expected.strip_prefix("one of ") else {
        return expected.to_owned();
    };
    let names: Vec<&str> = list
        .split(", ")
        .filter(|name| {
            let bare = name.trim_matches('`');
            !GENERATIVE_WIDGETS.contains(&bare) && !GENERATIVE_CHART_KINDS.contains(&bare)
        })
        .collect();
    match names.as_slice() {
        [only] => (*only).to_owned(),
        [first, second] => format!("{first} or {second}"),
        _ => format!("one of {}", names.join(", ")),
    }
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

/// [`deserialize_view`] for a model offered generative UI: its problems
/// name every widget.
pub fn deserialize_generative_view<'de, D>(deserializer: D) -> Result<View, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Value as serde::Deserialize>::deserialize(deserializer)?;
    decode_offered_view(&value, Offer::GenerativeUi).map_err(serde::de::Error::custom)
}
