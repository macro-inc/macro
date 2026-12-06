//! The spreadsheet chart engine's cases (`chart-statistics.test.ts`), so the
//! two engines agree.

use super::*;

fn plain(v: f64) -> String {
    format!("{v}")
}

fn bin(low: f64, high: f64, count: usize) -> HistogramBin {
    HistogramBin {
        low,
        high,
        count,
        edge: None,
    }
}

fn counts(bins: &[HistogramBin]) -> Vec<usize> {
    bins.iter().map(|b| b.count).collect()
}

const SEVEN: [f64; 7] = [1.0, 2.0, 5.0, 6.0, 10.0, 11.0, 20.0];

#[test]
fn bins_of_a_width_hold_their_upper_edge() {
    let b = Binning {
        size: Some(5.0),
        ..Binning::default()
    };
    let bins = histogram_bins(&SEVEN, &b);
    assert_eq!(
        bins,
        vec![
            bin(1.0, 6.0, 4),
            bin(6.0, 11.0, 2),
            bin(11.0, 16.0, 0),
            bin(16.0, 21.0, 1)
        ]
    );
    assert_eq!(
        bin_labels(&bins, false, &plain),
        ["[1, 6]", "(6, 11]", "(11, 16]", "(16, 21]"]
    );
}

#[test]
fn bins_closed_on_the_left_hold_their_lower_edge() {
    let b = Binning {
        size: Some(5.0),
        closed_left: true,
        ..Binning::default()
    };
    let bins = histogram_bins(&SEVEN, &b);
    assert_eq!(counts(&bins), [3, 2, 1, 1]);
    assert_eq!(
        bin_labels(&bins, true, &plain),
        ["[1, 6)", "[6, 11)", "[11, 16)", "[16, 21]"]
    );
}

#[test]
fn a_bin_count_splits_the_range_and_the_last_ends_at_the_largest_value() {
    let b = Binning {
        count: Some(3),
        ..Binning::default()
    };
    let bins = histogram_bins(&[0.0, 0.1, 0.2, 0.3, 0.6, 0.9], &b);
    // 0.3 is an edge: it belongs to the first bin, (0, 0.3].
    assert_eq!(counts(&bins), [4, 1, 1]);
    assert!((bins[2].high - 0.9).abs() < 1e-9);
}

#[test]
fn underflow_and_overflow_gather_the_values_past_their_edges() {
    let b = Binning {
        size: Some(2.0),
        underflow: Some(3.0),
        overflow: Some(9.0),
        ..Binning::default()
    };
    let bins = histogram_bins(&[1.0, 3.0, 4.0, 5.0, 7.0, 9.0, 12.0, 30.0], &b);
    let edge = |low, high, count, edge| HistogramBin {
        low,
        high,
        count,
        edge: Some(edge),
    };
    assert_eq!(
        bins,
        vec![
            edge(3.0, 3.0, 2, BinEdge::Under),
            bin(3.0, 5.0, 2),
            bin(5.0, 7.0, 1),
            bin(7.0, 9.0, 1),
            edge(9.0, 9.0, 2, BinEdge::Over),
        ]
    );
    assert_eq!(
        bin_labels(&bins, false, &plain),
        ["≤3", "(3, 5]", "(5, 7]", "(7, 9]", ">9"]
    );
    let left = Binning {
        size: Some(3.0),
        underflow: Some(3.0),
        overflow: Some(9.0),
        closed_left: true,
        ..Binning::default()
    };
    assert_eq!(
        bin_labels(&histogram_bins(&[1.0, 3.0, 9.0, 12.0], &left), true, &plain),
        ["<3", "[3, 6)", "[6, 9)", "≥9"]
    );
}

#[test]
fn automatic_bins_follow_scotts_rule() {
    // Sample standard deviation 2.138, so 3.5 × 2.138 / ∛8 = 3.742.
    let bins = histogram_bins(
        &[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0],
        &Binning::default(),
    );
    assert_eq!(bins[0].low, 2.0);
    assert!((bins[0].high - bins[0].low - 3.7417).abs() < 1e-3);
    assert_eq!(counts(&bins), [6, 2]);
}

#[test]
fn too_many_bins_widen_to_cover_every_value() {
    let b = Binning {
        size: Some(1.0),
        ..Binning::default()
    };
    let bins = histogram_bins(&[0.0, 500_000.0, 1_000_000.0], &b);
    assert_eq!(bins.len(), 1_000);
    assert!((bins[999].high - 1_000_000.0).abs() < 1e-6);
    let nonzero: Vec<usize> = counts(&bins).into_iter().filter(|&c| c > 0).collect();
    assert_eq!(nonzero, [1, 1, 1]);
}

#[test]
fn equal_values_share_one_bin_and_no_values_draw_nothing() {
    assert_eq!(
        histogram_bins(&[4.0, 4.0, 4.0], &Binning::default()),
        vec![bin(4.0, 4.0, 3)]
    );
    assert!(histogram_bins(&[], &Binning::default()).is_empty());
}

#[test]
fn values_sum_by_category_in_first_appearance_order() {
    let cats: Vec<String> = ["B", "A", "B", "C", "A"].map(String::from).to_vec();
    let values = [Some(1.0), Some(2.0), Some(3.0), None, Some(4.0)];
    assert_eq!(
        sum_by_category(&cats, &values),
        [
            ("B".to_owned(), 4.0),
            ("A".to_owned(), 6.0),
            ("C".to_owned(), 0.0)
        ]
    );
}

#[test]
fn pareto_sorts_largest_first_and_accumulates_to_one() {
    let (order, cumulative) = pareto_order(&[10.0, 40.0, 30.0, 20.0]);
    assert_eq!(order, [1, 2, 3, 0]);
    for (got, want) in cumulative.iter().zip([0.4, 0.7, 0.9, 1.0]) {
        assert!((got - want).abs() < 1e-12);
    }
}

#[test]
fn quartiles_match_quartile_exc_and_quartile_inc() {
    let sorted = [
        6.0, 7.0, 15.0, 36.0, 39.0, 40.0, 41.0, 42.0, 43.0, 47.0, 49.0,
    ];
    let q = |s: &[f64], share, m| quartile(s, share, m).unwrap();
    assert_eq!(q(&sorted, 0.25, QuartileMethod::Exclusive), 15.0);
    assert_eq!(q(&sorted, 0.75, QuartileMethod::Exclusive), 43.0);
    assert_eq!(q(&sorted, 0.25, QuartileMethod::Inclusive), 25.5);
    assert_eq!(q(&sorted, 0.75, QuartileMethod::Inclusive), 42.5);
    assert_eq!(
        q(&[1.0, 2.0, 3.0, 4.0], 0.25, QuartileMethod::Exclusive),
        1.25
    );
    assert_eq!(
        q(&[1.0, 2.0, 3.0, 4.0], 0.5, QuartileMethod::Exclusive),
        2.5
    );
    assert_eq!(quartile(&[], 0.5, QuartileMethod::Inclusive), None);
}

#[test]
fn whiskers_end_within_one_and_a_half_boxes_and_the_rest_are_outliers() {
    let values: Vec<f64> = (1..=11).map(f64::from).collect();
    let mut all = values.clone();
    all.extend([40.0, -30.0]);
    let b = box_statistics(&all, QuartileMethod::Exclusive).unwrap();
    assert_eq!((b.median, b.q1, b.q3), (6.0, 2.5, 9.5));
    assert_eq!((b.low, b.high), (1.0, 11.0));
    assert_eq!(b.outliers, [-30.0, 40.0]);
    assert_eq!(b.inner, values);
    assert!((b.mean - 76.0 / 13.0).abs() < 1e-12);
}

#[test]
fn waterfall_changes_float_and_totals_stand_on_zero() {
    let step = |from, to, kind| Some(WaterfallStep { from, to, kind });
    assert_eq!(
        waterfall_steps(
            &[
                Some(100.0),
                Some(30.0),
                Some(-50.0),
                Some(80.0),
                None,
                Some(20.0)
            ],
            &[3]
        ),
        [
            step(0.0, 100.0, StepKind::Increase),
            step(100.0, 130.0, StepKind::Increase),
            step(130.0, 80.0, StepKind::Decrease),
            step(0.0, 80.0, StepKind::Total),
            None,
            step(80.0, 100.0, StepKind::Increase),
        ]
    );
}

fn paths(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| r.iter().map(|s| (*s).to_owned()).collect())
        .collect()
}

fn node(
    name: &str,
    value: f64,
    children: Vec<HierarchyNode>,
    point: Option<usize>,
) -> HierarchyNode {
    HierarchyNode {
        name: name.to_owned(),
        value,
        children,
        point,
    }
}

#[test]
fn paths_nest_blank_parents_continue_and_blank_leaves_end() {
    let tree = hierarchy(
        &paths(&[
            &["Fruit", "Apple"],
            &["", "Pear"],
            &["Veg", "Leek"],
            &["Nuts", ""],
        ]),
        &[Some(3.0), Some(5.0), Some(2.0), Some(4.0)],
    );
    assert_eq!(
        tree,
        vec![
            node(
                "Fruit",
                8.0,
                vec![
                    node("Pear", 5.0, vec![], Some(1)),
                    node("Apple", 3.0, vec![], Some(0))
                ],
                None
            ),
            node("Nuts", 4.0, vec![], Some(3)),
            node("Veg", 2.0, vec![node("Leek", 2.0, vec![], Some(2))], None),
        ]
    );
}

#[test]
fn points_without_a_positive_size_are_left_out() {
    let tree = hierarchy(
        &paths(&[&["A"], &["B"], &["C"]]),
        &[Some(0.0), Some(-1.0), None],
    );
    assert!(tree.is_empty());
}

#[test]
fn squarified_areas_are_in_proportion_and_never_slivers() {
    let values = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
    let rects = squarify(
        &values,
        Area {
            x: 0.0,
            y: 0.0,
            w: 6.0,
            h: 4.0,
        },
    );
    for (r, v) in rects.iter().zip(values) {
        assert!((r.w * r.h - v).abs() < 1e-9);
        assert!(r.x >= 0.0 && r.y >= 0.0);
        assert!(r.x + r.w <= 6.0 + 1e-9 && r.y + r.h <= 4.0 + 1e-9);
        assert!((r.w / r.h).max(r.h / r.w) < 3.0);
    }
}

#[test]
fn sunburst_rings_divide_by_value_clockwise_from_twelve() {
    let tree = hierarchy(
        &paths(&[&["A", "x"], &["A", "y"], &["B", ""]]),
        &[Some(1.0), Some(1.0), Some(2.0)],
    );
    let arcs: Vec<(&str, usize, f64, f64)> = sunburst(&tree)
        .iter()
        .map(|a| (a.node.name.as_str(), a.depth, a.start, a.end))
        .collect();
    use std::f64::consts::PI;
    assert_eq!(
        arcs,
        [
            ("A", 0, 0.0, PI),
            ("x", 1, 0.0, PI / 2.0),
            ("y", 1, PI / 2.0, PI),
            ("B", 0, PI, 2.0 * PI)
        ]
    );
}

#[test]
fn pie_of_pie_moves_points_by_position_value_percent_or_choice() {
    let values = [40.0, 30.0, 12.0, 8.0, 6.0, 4.0].map(Some);
    assert_eq!(of_pie_second(&values, &OfPieSplit::Auto), [4, 5]);
    assert_eq!(of_pie_second(&values, &OfPieSplit::Position(3)), [3, 4, 5]);
    assert_eq!(of_pie_second(&values, &OfPieSplit::Value(10.0)), [3, 4, 5]);
    assert_eq!(of_pie_second(&values, &OfPieSplit::Percent(7.0)), [4, 5]);
    assert_eq!(of_pie_second(&values, &OfPieSplit::Custom(vec![0, 9])), [0]);
}
