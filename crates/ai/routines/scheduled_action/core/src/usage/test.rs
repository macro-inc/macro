use chrono::TimeZone;

use super::*;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn spent(cost_micros: i64) -> UsageTotals {
    UsageTotals {
        calls: 1,
        cost_micros,
        counted_cost_micros: cost_micros,
        ..UsageTotals::default()
    }
}

fn row(
    run: Uuid,
    source: UsageSource,
    step: Option<u16>,
    cost: i64,
    follow_up: bool,
) -> RunUsageRow {
    RunUsageRow {
        run_id: run,
        source,
        feature: "routine_code".into(),
        model: "model".into(),
        step,
        follow_up,
        totals: spent(cost),
    }
}

#[test]
fn runs_come_back_in_the_order_asked_with_follow_up_chat_apart() {
    let (first, second, idle) = (id(1), id(2), id(3));
    let usage = group_runs(
        &[second, idle, first],
        vec![
            row(first, UsageSource::Code, Some(2), 10, false),
            row(first, UsageSource::AskAi, None, 30, false),
            row(first, UsageSource::AskAi, None, 500, true),
            row(second, UsageSource::Condition, None, 1, false),
            row(id(9), UsageSource::Code, None, 7, false),
        ],
        RUN_CALL_BUDGET,
    );

    let runs: Vec<Uuid> = usage.iter().map(|run| run.run_id).collect();
    assert_eq!(runs, vec![second, idle, first]);
    assert_eq!(usage[1].total, UsageTotals::default());
    assert!(usage[1].parts.is_empty());
    let first = &usage[2];
    assert_eq!(first.total.cost_micros, 40);
    assert_eq!(first.total.calls, 2);
    assert_eq!(first.follow_up.cost_micros, 500);
    let parts: Vec<(UsageSource, i64)> = first
        .parts
        .iter()
        .map(|part| (part.source, part.totals.cost_micros))
        .collect();
    assert_eq!(
        parts,
        vec![(UsageSource::AskAi, 30), (UsageSource::Code, 10)]
    );
    assert!(usage.iter().all(|run| !run.partial));
}

#[test]
fn a_run_read_past_its_budget_on_either_path_is_partial() {
    let (session, stamped, within, chatty) = (id(1), id(2), id(3), id(4));
    let many = |run, source, follow_up| RunUsageRow {
        totals: UsageTotals {
            calls: 3,
            ..spent(1)
        },
        ..row(run, source, None, 1, follow_up)
    };
    let usage = group_runs(
        &[session, stamped, within, chatty],
        vec![
            many(session, UsageSource::AskAi, false),
            many(stamped, UsageSource::Code, false),
            row(within, UsageSource::AskAi, None, 1, false),
            row(within, UsageSource::AskAi, None, 1, true),
            row(within, UsageSource::Code, None, 1, false),
            row(within, UsageSource::Condition, None, 1, false),
            // Read in time order: the run's own turn, then follow-up chat
            // past the budget, so the run's total is whole.
            row(chatty, UsageSource::AskAi, None, 1, false),
            many(chatty, UsageSource::AskAi, true),
        ],
        2,
    );
    let partial: Vec<bool> = usage.iter().map(|run| run.partial).collect();
    assert_eq!(partial, vec![true, true, false, false]);
}

#[test]
fn a_summary_totals_its_routines_and_caps_its_runs() {
    let window = UsageWindow {
        from: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
        to: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
    };
    let runs: Vec<RunTotal> = (0..=MAX_SUMMARY_RUNS)
        .map(|n| RunTotal {
            run_id: id(n as u128),
            totals: spent(1),
        })
        .collect();
    let summary = RoutineUsageSummary::new(
        window,
        RoutineUsageRows {
            routines: vec![
                RoutineUsageTotal {
                    routine_id: id(1),
                    totals: spent(70),
                },
                RoutineUsageTotal {
                    routine_id: id(2),
                    totals: spent(5),
                },
            ],
            runs,
            ..RoutineUsageRows::default()
        },
    );

    assert_eq!(summary.total.cost_micros, 75);
    assert_eq!(summary.total.calls, 2);
    assert_eq!(summary.runs.len(), MAX_SUMMARY_RUNS);
    assert!(summary.runs_truncated);
    assert_eq!((summary.from, summary.to), (window.from, window.to));
    assert!(!summary.shortened);
}

#[test]
fn a_summary_read_from_later_than_its_window_is_shortened() {
    let window = UsageWindow {
        from: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
        to: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
    };
    let later = Utc.with_ymd_and_hms(2026, 11, 20, 0, 0, 0).unwrap();
    let summary = RoutineUsageSummary::new(
        window,
        RoutineUsageRows {
            from: Some(later),
            ..RoutineUsageRows::default()
        },
    );
    assert_eq!(summary.from, later);
    assert!(summary.shortened);

    let summary = RoutineUsageSummary::new(
        window,
        RoutineUsageRows {
            from: Some(window.from),
            ..RoutineUsageRows::default()
        },
    );
    assert_eq!(summary.from, window.from);
    assert!(!summary.shortened);
}

#[test]
fn repeated_ids_are_read_once() {
    assert_eq!(
        distinct(vec![id(2), id(1), id(2), id(3), id(1)]),
        vec![id(2), id(1), id(3)]
    );
}

#[test]
fn sources_have_stable_names() {
    for (source, name) in [
        (UsageSource::AskAi, "ask_ai"),
        (UsageSource::Code, "code"),
        (UsageSource::Condition, "condition"),
        (UsageSource::SdkUpgrade, "sdk_upgrade"),
    ] {
        assert_eq!(source.as_ref(), name);
        assert_eq!(serde_json::to_value(source).unwrap(), name);
        assert_eq!(name.parse::<UsageSource>().unwrap(), source);
    }
}
