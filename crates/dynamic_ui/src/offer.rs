//! Which widgets a model is told about. Generative UI's widgets (and the
//! chart's new kinds and fields) decode in every view, but only a model
//! offered [`Offer::GenerativeUi`] reads about them: everyone else reads the
//! schema as it was before them, word for word.

use crate::View;
use schemars::JsonSchema;
use serde_json::Value;
use std::borrow::Cow;

/// The `enable-generative-ui` feature flag, the same key on web and
/// backend. Hosts read it for the person a model works for to pick an
/// [`Offer`].
pub const GENERATIVE_UI_FLAG: &str = "enable-generative-ui";

/// Which widgets a model is told about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The widgets every person's views have held: no table, stats,
    /// comparison, choices, callout or steps, and bar and line charts only.
    Views,
    /// Those and generative UI's widgets, for people with
    /// [`GENERATIVE_UI_FLAG`].
    GenerativeUi,
}

/// The widget types every model is told about, in the order serde listed
/// them before generative UI: the problem a widget only generative UI offers
/// gets under [`Offer::Views`].
pub(crate) const CLASSIC_WIDGETS: [&str; 11] = [
    "md",
    "timeline",
    "list",
    "channelMessage",
    "events",
    "cards",
    "tags",
    "agentUpdates",
    "botCredential",
    "chart",
    "container",
];

/// The widget types only [`Offer::GenerativeUi`] tells a model about.
pub(crate) const GENERATIVE_WIDGETS: [&str; 6] = [
    "table",
    "stats",
    "comparison",
    "choices",
    "callout",
    "steps",
];

/// The chart kinds only [`Offer::GenerativeUi`] tells a model about.
pub(crate) const GENERATIVE_CHART_KINDS: [&str; 2] = ["area", "donut"];

/// The chart fields only [`Offer::GenerativeUi`] tells a model about.
const GENERATIVE_CHART_FIELDS: [&str; 6] = [
    "subtitle",
    "stacked",
    "horizontal",
    "format",
    "goal",
    "summary",
];

/// The definitions only generative UI's widgets and chart fields use.
const GENERATIVE_DEFINITIONS: [&str; 15] = [
    "NumberFormat",
    "NumberStyle",
    "TableColumn",
    "ColumnAlign",
    "TableValue",
    "StatItem",
    "StatValue",
    "StatDelta",
    "Better",
    "ComparisonOption",
    "ComparisonFact",
    "ChoiceOption",
    "CalloutTone",
    "Step",
    "StepStatus",
];

/// The chart widget's guidance before generative UI, word for word: what a
/// model without it reads.
const CLASSIC_CHART: &str = "A bar or line chart of numbers you worked out, such as a count per day\nor a total per person, drawn in the conversation: each series gives\none value per label. Chart a Macro database's rows with a saved query\ninstead, which stays live.";

/// The chart fields' guidance before generative UI, word for word.
const CLASSIC_CHART_FIELDS: [(&str, &str); 3] = [
    (
        "kind",
        "\"bar\" compares amounts, a few dozen at most; \"line\" shows a trend\nover time and suits a longer series.",
    ),
    (
        "labels",
        "The points along the axis in order, one per value: calendar days as\nISO dates (\"2026-11-20\") read as dates in calendar order, on a time\naxis for a line; any other text is one category each.",
    ),
    (
        "series",
        "Each series is one set of bars or one line; several get a legend.",
    ),
];

/// A [`View`]'s schema without generative UI: what a model reads when its
/// person does not have [`GENERATIVE_UI_FLAG`]. Use it for a view field with
/// `#[schemars(with = "dynamic_ui::ViewWithoutGenerativeUi")]`, only in a
/// generator of its own (a tool's input schema): it prunes the generator's
/// shared `Widget` definition.
pub struct ViewWithoutGenerativeUi;

impl JsonSchema for ViewWithoutGenerativeUi {
    fn schema_name() -> Cow<'static, str> {
        View::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        "dynamic_ui::ViewWithoutGenerativeUi".into()
    }

    fn inline_schema() -> bool {
        View::inline_schema()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        // A generator that inlines subschemas puts the widgets in the view's
        // own schema, and one that does not in its definitions: prune both.
        let mut schema = View::json_schema(generator).to_value();
        without_generative_ui(&mut schema);
        let definitions = generator.definitions_mut();
        without_generative_definitions(definitions);
        for definition in definitions.values_mut() {
            without_generative_ui(definition);
        }
        schemars::Schema::try_from(schema).unwrap_or_default()
    }
}

/// A whole schema's definitions without generative UI.
pub(crate) fn without_generative_definitions(definitions: &mut serde_json::Map<String, Value>) {
    // `retain` keeps what is left in order, where `remove` may not.
    definitions.retain(|name, _| !GENERATIVE_DEFINITIONS.contains(&name.as_str()));
    if let Some(Value::Array(kinds)) = definitions
        .get_mut("ChartKind")
        .and_then(|kind| kind.get_mut("enum"))
    {
        kinds.retain(|kind| !is_one_of(kind, &GENERATIVE_CHART_KINDS));
    }
}

/// Drop every widget alternative only generative UI offers, and put the
/// chart back as it read before, wherever the schema holds them.
pub(crate) fn without_generative_ui(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            for key in ["oneOf", "anyOf"] {
                if let Some(Value::Array(variants)) = fields.get_mut(key) {
                    variants.retain(|variant| !is_one_of(tag(variant), &GENERATIVE_WIDGETS));
                    for variant in variants.iter_mut() {
                        if tag(variant).as_str() == Some("chart") {
                            classic_chart(variant);
                        }
                    }
                }
            }
            for value in fields.values_mut() {
                without_generative_ui(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(without_generative_ui),
        _ => {}
    }
}

fn tag(variant: &Value) -> &Value {
    &variant["properties"]["type"]["const"]
}

fn is_one_of(value: &Value, names: &[&str]) -> bool {
    value.as_str().is_some_and(|name| names.contains(&name))
}

/// The chart variant as it read before generative UI.
fn classic_chart(chart: &mut Value) {
    let Some(fields) = chart.as_object_mut() else {
        return;
    };
    fields.insert("description".to_owned(), CLASSIC_CHART.into());
    let Some(Value::Object(properties)) = fields.get_mut("properties") else {
        return;
    };
    properties.retain(|field, _| !GENERATIVE_CHART_FIELDS.contains(&field.as_str()));
    for (field, description) in CLASSIC_CHART_FIELDS {
        if let Some(Value::Object(property)) = properties.get_mut(field) {
            property.insert("description".to_owned(), description.into());
        }
    }
    // An inlined kind carries its own values.
    if let Some(Value::Array(kinds)) = properties
        .get_mut("kind")
        .and_then(|kind| kind.get_mut("enum"))
    {
        kinds.retain(|kind| !is_one_of(kind, &GENERATIVE_CHART_KINDS));
    }
}
