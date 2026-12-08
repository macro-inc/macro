use super::*;

fn routines(n: usize) -> Vec<Uuid> {
    (0..n).map(|_| Uuid::now_v7()).collect()
}

#[test]
fn a_root_stamp_is_its_own_chain_at_depth_zero() {
    let (run, routine) = (Uuid::now_v7(), Uuid::now_v7());
    let root = Cascade::root(run, routine);
    assert_eq!(root.id, run);
    assert_eq!(root.run_id, run);
    assert_eq!(root.routine_id(), routine);
    assert_eq!(root.depth(), 0);
    assert!(root.contains(routine));
}

#[test]
fn a_child_keeps_the_chain_and_adds_one_hop() {
    let [a, b] = [Uuid::now_v7(), Uuid::now_v7()];
    let first_run = Uuid::now_v7();
    let root = Cascade::root(first_run, a);
    let child_run = Uuid::now_v7();
    let child = root.child(child_run, b).unwrap();
    assert_eq!(child.id, first_run);
    assert_eq!(child.run_id, child_run);
    assert_eq!(child.routine_id(), b);
    assert_eq!(child.depth(), 1);
    assert_eq!(child.path.as_slice(), &[a, b]);
    assert!(child.contains(a) && child.contains(b));
    assert!(!root.contains(b));
}

#[test]
fn a_full_path_has_no_child() {
    let path = CascadePath::new(&routines(MAX_CASCADE_PATH)).unwrap();
    let full = Cascade {
        id: Uuid::now_v7(),
        run_id: Uuid::now_v7(),
        path,
    };
    assert_eq!(usize::from(full.depth()), MAX_CASCADE_PATH - 1);
    assert_eq!(full.child(Uuid::now_v7(), Uuid::now_v7()), None);
}

#[test]
fn paths_hold_one_to_eight_routines() {
    assert_eq!(CascadePath::new(&[]), Err(InvalidCascadePath(0)));
    assert_eq!(
        CascadePath::new(&routines(MAX_CASCADE_PATH + 1)),
        Err(InvalidCascadePath(MAX_CASCADE_PATH + 1))
    );
    assert!(CascadePath::new(&routines(1)).is_ok());
}

#[test]
fn the_stamp_serializes_its_path_as_an_array() {
    let [a, b] = [Uuid::now_v7(), Uuid::now_v7()];
    let cascade = Cascade::root(Uuid::now_v7(), a)
        .child(Uuid::now_v7(), b)
        .unwrap();
    let json = serde_json::to_value(cascade).unwrap();
    assert_eq!(json["path"], serde_json::json!([a, b]));
    assert_eq!(json["id"], serde_json::json!(cascade.id));
    assert_eq!(json["run_id"], serde_json::json!(cascade.run_id));
    let back: Cascade = serde_json::from_value(json).unwrap();
    assert_eq!(back, cascade);
}

#[test]
fn an_empty_or_over_long_path_does_not_decode() {
    let id = Uuid::now_v7();
    for path in [vec![], routines(MAX_CASCADE_PATH + 1)] {
        let json = serde_json::json!({ "id": id, "run_id": id, "path": path });
        assert!(serde_json::from_value::<Cascade>(json).is_err());
    }
}

#[test]
fn the_internal_header_round_trips_and_refuses_garbage() {
    let cascade = Cascade::root(Uuid::now_v7(), Uuid::now_v7());
    assert_eq!(
        Cascade::from_header(&cascade.to_header().unwrap()),
        Some(cascade)
    );
    assert_eq!(Cascade::from_header("not json"), None);
    assert_eq!(
        Cascade::from_header(
            r#"{"id":"00000000-0000-0000-0000-000000000000","run_id":"00000000-0000-0000-0000-000000000000","path":[]}"#
        ),
        None
    );
}
