use super::*;

fn ids<const N: usize>() -> [Uuid; N] {
    std::array::from_fn(|_| Uuid::now_v7())
}

/// The stamp of a chain through `routines`, first to last, each hop a new run.
fn chain(routines: &[Uuid]) -> Cascade {
    let mut cascade = Cascade::root(Uuid::now_v7(), routines[0]);
    for routine in &routines[1..] {
        cascade = cascade.child(Uuid::now_v7(), *routine).unwrap();
    }
    cascade
}

#[test]
fn people_the_clock_and_unstamped_agents_start_new_chains() {
    let [routine] = ids();
    for cause in [
        EventCause::Root,
        EventCause::Automated { correlation: None },
        EventCause::Automated {
            correlation: Some(Uuid::now_v7()),
        },
        EventCause::LegacyRoutine(Uuid::now_v7()),
    ] {
        assert_eq!(
            judge(&cause, routine, &CascadeLimits::DEFAULT),
            CascadeVerdict::Root,
            "{cause:?}"
        );
    }
}

#[test]
fn a_run_never_restarts_its_own_routine_and_says_nothing() {
    let [a, b] = ids();
    let limits = CascadeLimits::DEFAULT;
    assert_eq!(
        judge(&EventCause::Run(chain(&[a])), a, &limits),
        CascadeVerdict::OwnWrite
    );
    assert_eq!(
        judge(&EventCause::Run(chain(&[b, a])), a, &limits),
        CascadeVerdict::OwnWrite
    );
    assert_eq!(
        judge(&EventCause::LegacyRoutine(a), a, &limits),
        CascadeVerdict::OwnWrite
    );
}

#[test]
fn a_to_b_to_a_is_a_cycle_at_the_repeat() {
    let [a, b] = ids();
    let limits = CascadeLimits::DEFAULT;
    // A's run starts B.
    let from_a = chain(&[a]);
    let CascadeVerdict::Continue(admission) = judge(&EventCause::Run(from_a), b, &limits) else {
        panic!("A's run starts B");
    };
    assert_eq!(admission.cascade_id, from_a.id);
    assert_eq!(admission.parent_run_id, from_a.run_id);
    assert_eq!(admission.parent_action_id, a);
    assert_eq!(admission.depth(), 1);
    let b_run = admission.child(Uuid::now_v7(), b).unwrap();
    // B's run would start A again.
    assert_eq!(
        judge(&EventCause::Run(b_run), a, &limits),
        CascadeVerdict::Block(BlockReason::Cycle)
    );
}

#[test]
fn a_longer_cycle_is_caught_at_its_repeat() {
    let [a, b, c] = ids();
    assert_eq!(
        judge(
            &EventCause::Run(chain(&[a, b, c])),
            a,
            &CascadeLimits::DEFAULT
        ),
        CascadeVerdict::Block(BlockReason::Cycle)
    );
}

#[test]
fn a_diamond_and_a_fan_out_are_not_cycles() {
    let [a, b, c] = ids();
    let limits = CascadeLimits::DEFAULT;
    // A -> B and A -> C -> B: B is not its own ancestor.
    assert!(matches!(
        judge(&EventCause::Run(chain(&[a])), b, &limits),
        CascadeVerdict::Continue(_)
    ));
    assert!(matches!(
        judge(&EventCause::Run(chain(&[a, c])), b, &limits),
        CascadeVerdict::Continue(_)
    ));
    // One run's three changes each start B: the same verdict each time.
    let from_a = EventCause::Run(chain(&[a]));
    let verdicts: Vec<_> = (0..3).map(|_| judge(&from_a, b, &limits)).collect();
    assert!(verdicts.iter().all(|verdict| *verdict == verdicts[0]));
}

#[test]
fn six_routines_run_in_a_line_and_the_seventh_is_too_deep() {
    let limits = CascadeLimits::DEFAULT;
    let routines: [Uuid; 7] = ids();
    let mut cascade = Cascade::root(Uuid::now_v7(), routines[0]);
    for routine in &routines[1..6] {
        let CascadeVerdict::Continue(admission) =
            judge(&EventCause::Run(cascade), *routine, &limits)
        else {
            panic!("depth {} runs", cascade.depth() + 1);
        };
        cascade = admission.child(Uuid::now_v7(), *routine).unwrap();
    }
    assert_eq!(cascade.depth(), 5);
    assert_eq!(
        judge(&EventCause::Run(cascade), routines[6], &limits),
        CascadeVerdict::Block(BlockReason::Depth)
    );
}

#[test]
fn a_full_stamp_is_too_deep_whatever_the_limit() {
    let limits = CascadeLimits {
        max_depth: u8::MAX,
        ..CascadeLimits::DEFAULT
    };
    let routines: [Uuid; agent_attribution::MAX_CASCADE_PATH] = ids();
    assert_eq!(
        judge(&EventCause::Run(chain(&routines)), Uuid::now_v7(), &limits),
        CascadeVerdict::Block(BlockReason::Depth)
    );
}

#[test]
fn a_smaller_depth_limit_stops_sooner() {
    let [a, b, c] = ids();
    let limits = CascadeLimits {
        max_depth: 1,
        ..CascadeLimits::DEFAULT
    };
    assert!(matches!(
        judge(&EventCause::Run(chain(&[a])), b, &limits),
        CascadeVerdict::Continue(_)
    ));
    assert_eq!(
        judge(&EventCause::Run(chain(&[a, b])), c, &limits),
        CascadeVerdict::Block(BlockReason::Depth)
    );
}

#[test]
fn a_run_launching_its_own_routine_is_a_cycle() {
    let [a, b] = ids();
    let limits = CascadeLimits::DEFAULT;
    assert_eq!(
        judge_launch(&chain(&[a]), a, &limits),
        CascadeVerdict::Block(BlockReason::Cycle)
    );
    assert_eq!(
        judge_launch(&chain(&[a, b]), a, &limits),
        CascadeVerdict::Block(BlockReason::Cycle)
    );
    assert!(matches!(
        judge_launch(&chain(&[a]), b, &limits),
        CascadeVerdict::Continue(_)
    ));
}

#[test]
fn fan_out_and_chain_size_are_counted_limits() {
    let limits = CascadeLimits::DEFAULT;
    assert_eq!(counted(0, 0, &limits), Ok(()));
    assert_eq!(counted(24, 50, &limits), Ok(()));
    assert_eq!(counted(25, 50, &limits), Err(BlockReason::FanOut));
    // 98 rows plus the first run is 99: the 100th may run.
    assert_eq!(counted(0, 98, &limits), Ok(()));
    assert_eq!(counted(0, 99, &limits), Err(BlockReason::CascadeSize));
    let tight = CascadeLimits {
        max_fan_out: 1,
        max_runs: 2,
        ..CascadeLimits::DEFAULT
    };
    assert_eq!(counted(0, 0, &tight), Ok(()));
    assert_eq!(counted(1, 0, &tight), Err(BlockReason::FanOut));
    assert_eq!(counted(0, 1, &tight), Err(BlockReason::CascadeSize));
}

#[test]
fn the_default_limits_are_the_designed_ones() {
    let limits = CascadeLimits::DEFAULT;
    assert_eq!(limits.max_depth, 5);
    assert_eq!(limits.max_fan_out, 25);
    assert_eq!(limits.max_runs, 100);
    assert_eq!(limits.automated.runs, 20);
    assert_eq!(limits.automated.window, chrono::Duration::hours(1));
}

#[test]
fn a_routine_sets_its_own_automated_budget_or_none() {
    let limits = CascadeLimits::DEFAULT;
    assert_eq!(
        limits.automated_for(None),
        Some(AutomatedRunBudget::DEFAULT)
    );
    assert_eq!(limits.automated_for(Some(AutomatedRuns::Never)), None);
    assert_eq!(
        limits.automated_for(Some(AutomatedRuns::PerHour {
            runs: RunsPerHour::new(5).unwrap()
        })),
        Some(AutomatedRunBudget {
            runs: 5,
            window: chrono::Duration::hours(1)
        })
    );
}

#[test]
fn the_automated_runs_setting_is_bounded_and_tagged() {
    assert_eq!(RunsPerHour::new(0), None);
    assert_eq!(RunsPerHour::new(121), None);
    assert!(RunsPerHour::new(1).is_some() && RunsPerHour::new(120).is_some());
    let per_hour: AutomatedRuns =
        serde_json::from_value(serde_json::json!({ "kind": "per_hour", "runs": 40 })).unwrap();
    assert_eq!(
        per_hour,
        AutomatedRuns::PerHour {
            runs: RunsPerHour::new(40).unwrap()
        }
    );
    let never: AutomatedRuns =
        serde_json::from_value(serde_json::json!({ "kind": "never" })).unwrap();
    assert_eq!(never, AutomatedRuns::Never);
    for runs in [0, 121] {
        assert!(
            serde_json::from_value::<AutomatedRuns>(
                serde_json::json!({ "kind": "per_hour", "runs": runs })
            )
            .is_err()
        );
    }
    assert_eq!(
        serde_json::to_value(per_hour).unwrap(),
        serde_json::json!({ "kind": "per_hour", "runs": 40 })
    );
}

#[test]
fn block_reasons_have_their_wire_names() {
    for (reason, name) in [
        (BlockReason::Cycle, "cycle"),
        (BlockReason::Depth, "depth"),
        (BlockReason::FanOut, "fan_out"),
        (BlockReason::CascadeSize, "cascade_size"),
        (BlockReason::AutomatedBudget, "automated_budget"),
    ] {
        assert_eq!(reason.to_string(), name);
        assert_eq!(
            serde_json::to_value(reason).unwrap(),
            serde_json::json!(name)
        );
        assert_eq!(name.parse::<BlockReason>().unwrap(), reason);
    }
}
