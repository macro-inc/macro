//! The parts of the table, stats, comparison, choices, callout and steps
//! widgets, and what each can show.

use crate::chart::ChartValue;
use crate::format::NumberFormat;
use nutype::nutype;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

/// Most columns a table shows: more do not fit a conversation's width.
pub const MAX_TABLE_COLUMNS: usize = 8;
/// Most rows a table shows.
pub const MAX_TABLE_ROWS: usize = 100;
/// Most headline numbers one stats widget shows.
pub const MAX_STATS: usize = 6;
/// Fewest and most points a stat's sparkline draws.
pub const MIN_TREND: usize = 2;
pub const MAX_TREND: usize = 60;
/// Fewest and most options a comparison weighs.
pub const MIN_COMPARISON_OPTIONS: usize = 2;
pub const MAX_COMPARISON_OPTIONS: usize = 4;
/// Most facts, pros or cons one option lists.
pub const MAX_OPTION_FACTS: usize = 8;
pub const MAX_OPTION_POINTS: usize = 5;
/// Fewest and most buttons a choices widget offers.
pub const MIN_CHOICES: usize = 2;
pub const MAX_CHOICES: usize = 6;
/// Most steps a plan lists.
pub const MAX_STEPS: usize = 30;
/// Longest reply a choice sends, in characters: a sentence or two.
pub const MAX_REPLY_CHARS: usize = 300;
/// Longest summary a widget carries, in characters: one short sentence.
pub const MAX_SUMMARY_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct TableColumn {
    pub label: String,
    /// "end" for numbers, so their digits line up; "start" for text, the
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = ColumnAlign)]
    pub align: Option<ColumnAlign>,
    /// How the column's numbers read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = NumberFormat)]
    pub format: Option<NumberFormat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum ColumnAlign {
    Start,
    End,
}

/// A cell's value: a number, read with its column's format, or text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(untagged)]
pub enum TableValue {
    Number(
        #[schemars(with = "f64")]
        #[specta(type = f64)]
        ChartValue,
    ),
    Text(String),
}

/// One headline number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct StatItem {
    /// What the number counts, in a few words.
    pub label: String,
    /// The number, or short text such as "Q3" when the headline is not a
    /// number.
    pub value: StatValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = NumberFormat)]
    pub format: Option<NumberFormat>,
    /// The change since an earlier period, such as +12% week over week.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = StatDelta)]
    pub delta: Option<StatDelta>,
    /// Context under the number, such as "vs. last week" or "of 40 seats".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub caption: Option<String>,
    /// Two to 60 recent values, oldest first, drawn as a sparkline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<f64>>", length(min = MIN_TREND, max = MAX_TREND))]
    #[specta(optional, type = Vec<f64>)]
    pub trend: Option<Vec<ChartValue>>,
    /// Progress toward a target, from 0 to 1, drawn as a bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<f64>", range(min = 0.0, max = 1.0))]
    #[specta(optional, type = f64)]
    pub progress: Option<Fraction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(untagged)]
pub enum StatValue {
    Number(
        #[schemars(with = "f64")]
        #[specta(type = f64)]
        ChartValue,
    ),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct StatDelta {
    /// The change, negative for a fall, read with the delta's format: 0.12
    /// with style "percent" reads +12%.
    #[schemars(with = "f64")]
    #[specta(type = f64)]
    pub value: ChartValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = NumberFormat)]
    pub format: Option<NumberFormat>,
    /// Which way is good: "up", the default, shows a rise as good; "down"
    /// shows a fall as good, as for costs or response times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = Better)]
    pub better: Option<Better>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum Better {
    Up,
    Down,
}

/// A share of a whole, from 0 to 1.
#[nutype(
    validate(finite, greater_or_equal = 0.0, less_or_equal = 1.0),
    derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)
)]
pub struct Fraction(f64);

/// One option a comparison weighs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct ComparisonOption {
    pub name: String,
    /// One line on what the option is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub summary: Option<String>,
    /// A short tag such as "Cheapest" or "Current".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub badge: Option<String>,
    /// true on the one option you recommend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = bool)]
    pub recommended: Option<bool>,
    /// Facts lined up across the options, such as price or setup time:
    /// give every option the same labels, in the same order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = MAX_OPTION_FACTS))]
    #[specta(optional, type = Vec<ComparisonFact>)]
    pub facts: Option<Vec<ComparisonFact>>,
    /// Strengths, a few words each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = MAX_OPTION_POINTS))]
    #[specta(optional, type = Vec<String>)]
    pub pros: Option<Vec<String>>,
    /// Weaknesses, a few words each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = MAX_OPTION_POINTS))]
    #[specta(optional, type = Vec<String>)]
    pub cons: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct ComparisonFact {
    pub label: String,
    pub value: String,
}

/// One button of a choices widget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct ChoiceOption {
    /// The button's text, a few words.
    pub label: String,
    /// One line on what picking it means.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub description: Option<String>,
    /// The message sent as the user's reply when they pick it, in their
    /// voice, such as "Go with the annual plan": one line, shown on the
    /// button, and different for every option.
    #[schemars(length(min = 1, max = MAX_REPLY_CHARS))]
    pub reply: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum CalloutTone {
    Info,
    Success,
    Warning,
    Danger,
    Tip,
}

/// One step of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct Step {
    pub title: String,
    /// One line of extra detail; never the status again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub description: Option<String>,
    pub status: StepStatus,
    /// Who does it, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub owner: Option<String>,
    /// When it is due: an ISO date ("2026-12-15") or a phrase such as
    /// "Friday".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub due: Option<String>,
}

/// "active" is the step under way now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Done,
    Active,
    Todo,
    Blocked,
}

/// What a widget of these parts cannot show. Each reads after the widget's
/// place and names no label or value.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum WidgetProblem {
    #[error("should have one to {MAX_TABLE_COLUMNS} columns")]
    Columns,
    #[error("should have one to {MAX_TABLE_ROWS} rows")]
    Rows,
    #[error("should give rows[{row}] {columns} cells, one per column")]
    Cells { row: usize, columns: usize },
    #[error("should have one to {MAX_STATS} items")]
    Stats,
    #[error("should give items[{item}] a trend of {MIN_TREND} to {MAX_TREND} values, or none")]
    Trend { item: usize },
    #[error("should weigh {MIN_COMPARISON_OPTIONS} to {MAX_COMPARISON_OPTIONS} options")]
    ComparisonOptions,
    #[error("should give every option its own name")]
    OptionName,
    #[error("should recommend at most one option")]
    Recommended,
    #[error(
        "should give options[{option}] at most {MAX_OPTION_FACTS} facts and {MAX_OPTION_POINTS} pros and cons"
    )]
    OptionPoints { option: usize },
    #[error("should offer {MIN_CHOICES} to {MAX_CHOICES} options")]
    Choices,
    #[error("should give every option its own label")]
    ChoiceLabel,
    #[error("should give options[{option}] a reply")]
    Reply { option: usize },
    #[error(
        "should give options[{option}] a reply of one line, at most {MAX_REPLY_CHARS} characters"
    )]
    ReplyShape { option: usize },
    #[error("should give every option its own reply")]
    RepeatedReply,
    #[error("should keep its summary to one sentence of at most {MAX_SUMMARY_CHARS} characters")]
    Summary,
    #[error("should have one to {MAX_STEPS} items")]
    Steps,
}

/// Why a table of these columns and rows cannot be drawn, if it cannot.
pub(crate) fn table_problem(
    columns: &[TableColumn],
    rows: &[Vec<Option<TableValue>>],
) -> Option<WidgetProblem> {
    if columns.is_empty() || columns.len() > MAX_TABLE_COLUMNS {
        return Some(WidgetProblem::Columns);
    }
    if rows.is_empty() || rows.len() > MAX_TABLE_ROWS {
        return Some(WidgetProblem::Rows);
    }
    rows.iter()
        .position(|row| row.len() != columns.len())
        .map(|row| WidgetProblem::Cells {
            row,
            columns: columns.len(),
        })
}

/// Why these headline numbers cannot be drawn, if they cannot.
pub(crate) fn stats_problem(items: &[StatItem]) -> Option<WidgetProblem> {
    if items.is_empty() || items.len() > MAX_STATS {
        return Some(WidgetProblem::Stats);
    }
    items
        .iter()
        .position(|item| {
            item.trend
                .as_ref()
                .is_some_and(|trend| !(MIN_TREND..=MAX_TREND).contains(&trend.len()))
        })
        .map(|item| WidgetProblem::Trend { item })
}

/// Why these options cannot be compared, if they cannot.
pub(crate) fn comparison_problem(options: &[ComparisonOption]) -> Option<WidgetProblem> {
    if !(MIN_COMPARISON_OPTIONS..=MAX_COMPARISON_OPTIONS).contains(&options.len()) {
        return Some(WidgetProblem::ComparisonOptions);
    }
    if !distinct(options.iter().map(|option| option.name.as_str())) {
        return Some(WidgetProblem::OptionName);
    }
    if options
        .iter()
        .filter(|option| option.recommended == Some(true))
        .count()
        > 1
    {
        return Some(WidgetProblem::Recommended);
    }
    options
        .iter()
        .position(|option| {
            option.facts.as_ref().map_or(0, Vec::len) > MAX_OPTION_FACTS
                || option.pros.as_ref().map_or(0, Vec::len) > MAX_OPTION_POINTS
                || option.cons.as_ref().map_or(0, Vec::len) > MAX_OPTION_POINTS
        })
        .map(|option| WidgetProblem::OptionPoints { option })
}

/// Why these buttons cannot be offered, if they cannot.
pub(crate) fn choices_problem(options: &[ChoiceOption]) -> Option<WidgetProblem> {
    if !(MIN_CHOICES..=MAX_CHOICES).contains(&options.len()) {
        return Some(WidgetProblem::Choices);
    }
    if !distinct(options.iter().map(|option| option.label.as_str())) {
        return Some(WidgetProblem::ChoiceLabel);
    }
    if let Some(option) = options
        .iter()
        .position(|option| option.reply.trim().is_empty())
    {
        return Some(WidgetProblem::Reply { option });
    }
    // A reply is sent as the user's own message and shown on its button: one
    // line each, and never two options that send the same words.
    if let Some(option) = options.iter().position(|option| {
        option.reply.contains(['\n', '\r']) || option.reply.chars().count() > MAX_REPLY_CHARS
    }) {
        return Some(WidgetProblem::ReplyShape { option });
    }
    (!distinct(options.iter().map(|option| option.reply.as_str())))
        .then_some(WidgetProblem::RepeatedReply)
}

/// Why a widget's summary cannot be used, if it cannot.
pub(crate) fn summary_problem(summary: Option<&String>) -> Option<WidgetProblem> {
    summary
        .is_some_and(|summary| {
            summary.contains(['\n', '\r']) || summary.chars().count() > MAX_SUMMARY_CHARS
        })
        .then_some(WidgetProblem::Summary)
}

/// Why this plan cannot be drawn, if it cannot.
pub(crate) fn steps_problem(items: &[Step]) -> Option<WidgetProblem> {
    (items.is_empty() || items.len() > MAX_STEPS).then_some(WidgetProblem::Steps)
}

/// Whether every name is set and none repeats, ignoring surrounding space.
pub(crate) fn distinct<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> bool {
    let count = names.len();
    let names: HashSet<&str> = names.map(str::trim).collect();
    names.len() == count && !names.contains("")
}
