//! The chart widget's parts, and what one chart can draw.

use nutype::nutype;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

/// Most points along a chart's axis, as many as a saved query's chart draws.
pub const MAX_CHART_LABELS: usize = 300;
/// Most series one chart draws, as many as a saved query's chart draws.
pub const MAX_CHART_SERIES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    Line,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct ChartSeries {
    pub name: String,
    /// One number per label, in the labels' order, rounded to the digits a
    /// reader needs.
    #[schemars(with = "Vec<f64>")]
    #[specta(type = Vec<f64>)]
    pub values: Vec<ChartValue>,
}

/// A number a chart draws. JSON holds only finite numbers, so this never
/// turns one back; it lets a chart compare equal.
#[nutype(
    validate(finite),
    derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)
)]
pub struct ChartValue(f64);

/// What a chart cannot draw. Each reads after the widget's place and names
/// no label or value.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum ChartProblem {
    #[error("should have at least one label")]
    NoLabels,
    #[error(
        "should have at most {MAX_CHART_LABELS} labels; group the points into fewer, wider buckets"
    )]
    TooManyLabels,
    #[error("should have distinct labels")]
    RepeatedLabel,
    #[error("should have one to {MAX_CHART_SERIES} series")]
    Series,
    #[error("should give every series its own name")]
    SeriesName,
    #[error("should give series[{series}] {labels} values, one per label")]
    Values { series: usize, labels: usize },
}

/// Why a chart of these labels and series cannot be drawn, if it cannot.
/// Its parts decode on their own; this checks them against each other.
pub(crate) fn chart_problem(labels: &[String], series: &[ChartSeries]) -> Option<ChartProblem> {
    if labels.is_empty() {
        return Some(ChartProblem::NoLabels);
    }
    if labels.len() > MAX_CHART_LABELS {
        return Some(ChartProblem::TooManyLabels);
    }
    if labels.iter().collect::<HashSet<_>>().len() != labels.len() {
        return Some(ChartProblem::RepeatedLabel);
    }
    if series.is_empty() || series.len() > MAX_CHART_SERIES {
        return Some(ChartProblem::Series);
    }
    let names: HashSet<_> = series.iter().map(|series| series.name.trim()).collect();
    if names.len() != series.len() || names.contains("") {
        return Some(ChartProblem::SeriesName);
    }
    series
        .iter()
        .position(|series| series.values.len() != labels.len())
        .map(|index| ChartProblem::Values {
            series: index,
            labels: labels.len(),
        })
}
