use super::reader_view;
use crate::cascade::{BlockReason, CascadeVia, CausedBy, ChainRoutine, ChainRun, RunChain};
use crate::models::CascadeRunOutcome;
use macro_uuid::Uuid;
use std::collections::HashMap;

struct Fixture {
    a: Uuid,
    b: Uuid,
    c: Uuid,
    a_run: Uuid,
    b_run: Uuid,
    c_run: Uuid,
    chain: RunChain,
    routines: HashMap<Uuid, ChainRoutine>,
}

fn run(
    caused_by: (Uuid, Uuid),
    action_id: Uuid,
    depth: u8,
    run_id: Option<Uuid>,
    blocked: Option<BlockReason>,
) -> ChainRun {
    ChainRun {
        id: Uuid::now_v7(),
        caused_by: CausedBy {
            routine_id: caused_by.0,
            run_id: caused_by.1,
        },
        action_id,
        depth,
        via: CascadeVia::Event,
        event_id: Some(Uuid::now_v7()),
        blocked,
        blocked_count: 0,
        run_id,
        created_at: chrono::Utc::now(),
    }
}

/// Alice's A posts where Bob's B listens; B edits a doc Bob shares with
/// Carol, whose C runs; B's post would start A again (refused: a cycle).
fn fixture() -> Fixture {
    let (a, b, c) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (a_run, b_run, c_run) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let routine = |owner: &str, name: &str| ChainRoutine {
        owner: owner.into(),
        name: name.into(),
    };
    Fixture {
        a,
        b,
        c,
        a_run,
        b_run,
        c_run,
        chain: RunChain {
            cascade_id: a_run,
            root_routine_id: a,
            runs: vec![
                run((a, a_run), b, 1, Some(b_run), None),
                run((b, b_run), c, 2, Some(c_run), None),
                run((b, b_run), a, 2, None, Some(BlockReason::Cycle)),
            ],
        },
        routines: HashMap::from([
            (a, routine("macro|alice@example.com", "Alice's A")),
            (b, routine("macro|bob@example.com", "Bob's B")),
            (c, routine("macro|carol@example.com", "Carol's C")),
        ]),
    }
}

#[test]
fn the_root_owner_sees_their_runs_and_their_neighbours_only() {
    let f = fixture();
    let view = reader_view(f.chain, &f.routines, "macro|alice@example.com");

    assert_eq!(view.root.routine_id, Some(f.a));
    assert_eq!(view.root.run_id, Some(f.a_run));
    // B (started by A) and A's refused repeat (Alice's own); C is two hops
    // from anything of Alice's and is only counted.
    assert_eq!(view.runs.len(), 2);
    assert_eq!(view.hidden_runs, 1);
    let b = &view.runs[0];
    assert!(b.routine.others);
    assert_eq!(b.routine.routine_id, None);
    assert_eq!(b.routine.routine_name, None);
    assert_eq!(b.routine.run_id, Some(f.b_run));
    assert_eq!(b.parent_run_id, Some(f.a_run));
    assert_eq!(b.parent_routine_id, Some(f.a));
    assert_eq!(b.event_id, None);
    let refused = &view.runs[1];
    assert_eq!(refused.routine.routine_id, Some(f.a));
    assert_eq!(refused.outcome, CascadeRunOutcome::Cycle);
    assert_eq!(refused.parent_run_id, Some(f.b_run));
    assert_eq!(refused.parent_routine_id, None);
}

#[test]
fn a_reader_downstream_never_learns_who_is_upstream() {
    let f = fixture();
    let view = reader_view(f.chain, &f.routines, "macro|carol@example.com");

    // The chain's start is someone else's and didn't start Carol's run.
    assert!(view.root.others);
    assert_eq!(view.root.run_id, None);
    assert_eq!(view.root.routine_id, None);
    // B started C, so it shows (opaque); B's own parent doesn't.
    assert_eq!(view.runs.len(), 2);
    assert_eq!(view.hidden_runs, 1);
    let b = &view.runs[0];
    assert!(b.routine.others);
    assert_eq!(b.parent_run_id, None);
    assert_eq!(b.parent_routine_id, None);
    let c = &view.runs[1];
    assert_eq!(c.routine.routine_id, Some(f.c));
    assert_eq!(c.routine.routine_name.as_deref(), Some("Carol's C"));
    assert_eq!(c.parent_run_id, Some(f.b_run));

    let json = serde_json::to_string(&view).unwrap();
    for leaked in ["alice", "bob", &f.a.to_string(), &f.b.to_string()] {
        assert!(!json.contains(leaked), "{leaked} in {json}");
    }
}

#[test]
fn a_deleted_routine_is_marked_and_not_named() {
    let mut f = fixture();
    f.routines.remove(&f.b);
    let view = reader_view(f.chain, &f.routines, "macro|alice@example.com");
    let b = &view.runs[0];
    assert!(b.routine.deleted);
    assert!(!b.routine.others);
    assert_eq!(b.routine.routine_id, None);
    let _ = f.c_run;
}
