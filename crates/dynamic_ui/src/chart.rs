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
/// Fewest and most slices a donut draws: past eight, slices are too thin to
/// read.
pub const MIN_DONUT_SLICES: usize = 2;
pub const MAX_DONUT_SLICES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    Line,
    Area,
    Donut,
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
    #[error(
        "should give series[{series}] a name of its own, neither blank nor another series' name"
    )]
    SeriesName { series: usize },
    #[error("should give series[{series}] {labels} values, one per label")]
    Values { series: usize, labels: usize },
    #[error("should give a donut exactly one series")]
    DonutSeries,
    #[error("should give a donut {MIN_DONUT_SLICES} to {MAX_DONUT_SLICES} labels, one per slice")]
    DonutSlices,
    #[error("should give a donut no negative values")]
    DonutNegative,
    #[error("should stack only a bar or area chart of two or more series")]
    Stacked,
    #[error("should lay only a bar chart horizontally")]
    Horizontal,
    #[error("should not give a donut a goal")]
    DonutGoal,
}

/// What one chart holds, for checking its parts against each other.
pub(crate) struct ChartParts<'a> {
    pub kind: ChartKind,
    pub labels: &'a [String],
    pub series: &'a [ChartSeries],
    pub stacked: bool,
    pub horizontal: bool,
    pub goal: bool,
}

/// Why a chart of these labels and series cannot be drawn, if it cannot.
/// Its parts decode on their own; this checks them against each other.
pub(crate) fn chart_problem(chart: &ChartParts<'_>) -> Option<ChartProblem> {
    let ChartParts { labels, series, .. } = *chart;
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
    let mut names = HashSet::new();
    if let Some(index) = series.iter().position(|series| {
        let name = series.name.trim();
        name.is_empty() || !names.insert(name)
    }) {
        return Some(ChartProblem::SeriesName { series: index });
    }
    if let Some(index) = series
        .iter()
        .position(|series| series.values.len() != labels.len())
    {
        return Some(ChartProblem::Values {
            series: index,
            labels: labels.len(),
        });
    }
    kind_problem(chart)
}

/// What the chart's kind cannot draw of what it holds.
fn kind_problem(chart: &ChartParts<'_>) -> Option<ChartProblem> {
    let donut = chart.kind == ChartKind::Donut;
    if donut && chart.series.len() != 1 {
        return Some(ChartProblem::DonutSeries);
    }
    if donut && !(MIN_DONUT_SLICES..=MAX_DONUT_SLICES).contains(&chart.labels.len()) {
        return Some(ChartProblem::DonutSlices);
    }
    if donut
        && chart
            .series
            .iter()
            .flat_map(|series| &series.values)
            .any(|value| value.into_inner() < 0.0)
    {
        return Some(ChartProblem::DonutNegative);
    }
    if donut && chart.goal {
        return Some(ChartProblem::DonutGoal);
    }
    let stackable = matches!(chart.kind, ChartKind::Bar | ChartKind::Area);
    if chart.stacked && (!stackable || chart.series.len() < 2) {
        return Some(ChartProblem::Stacked);
    }
    if chart.horizontal && chart.kind != ChartKind::Bar {
        return Some(ChartProblem::Horizontal);
    }
    None
}
