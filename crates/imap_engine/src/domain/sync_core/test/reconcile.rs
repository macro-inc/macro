use super::*;
use crate::domain::ids::{MessageId, test_uid, test_uids};
use proptest::prelude::*;
use std::collections::BTreeMap;

fn row(uid: u32, flags: &[&str]) -> ServerRow {
    ServerRow {
        uid: Uid::new(uid).unwrap(),
        flags: Some(flags.iter().map(|f| (*f).to_owned()).collect()),
        modseq: None,
        labels: None,
        internal_date: None,
        size: None,
        native: NativeIds::default(),
    }
}

fn stored(uid: u32, flags: &[&str]) -> StoredRow {
    StoredRow {
        uid: Uid::new(uid).unwrap(),
        message_id: Some(MessageId::from(format!("m:{uid}").as_str())),
        flags: flags.iter().map(|f| (*f).to_owned()).collect(),
        modseq: None,
        labels: None,
        needs_refresh: false,
    }
}

fn page(rows: Vec<ServerRow>) -> ServerPage {
    ServerPage {
        rows,
        unidentified: 0,
    }
}

const RANGE: UidRange = UidRange {
    first: Uid::new(1).unwrap(),
    last: Uid::new(10).unwrap(),
};

#[test]
fn unknown_uids_are_fresh_and_missing_stored_uids_vanished() {
    let diff = reconcile_page(
        &page(vec![row(2, &[]), row(5, &[])]),
        &[stored(1, &[]), stored(2, &[]), stored(3, &[])],
        RANGE,
        true,
    );
    assert_eq!(
        diff.fresh.iter().map(|r| r.uid.get()).collect::<Vec<_>>(),
        [5]
    );
    assert_eq!(
        diff.vanished
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert!(diff.changed.is_empty());
}

#[test]
fn trailing_stored_rows_after_the_last_server_row_vanish_in_a_complete_window() {
    // expungeTrailing: every stored row past the last returned UID inside the window.
    let diff = reconcile_page(
        &page(vec![row(1, &[])]),
        &[stored(1, &[]), stored(9, &[]), stored(10, &[])],
        RANGE,
        true,
    );
    assert_eq!(
        diff.vanished
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [9, 10]
    );
    let empty = reconcile_page(&page(Vec::new()), &[stored(4, &[])], RANGE, true);
    assert_eq!(
        empty
            .vanished
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [4]
    );
}

#[test]
fn an_incomplete_fetch_never_infers_a_deletion() {
    let diff = reconcile_page(
        &page(vec![row(2, &[])]),
        &[stored(1, &[]), stored(2, &[])],
        RANGE,
        false,
    );
    assert!(diff.vanished.is_empty());
}

#[test]
fn a_row_without_uid_keeps_every_stored_row_of_the_window() {
    // gapDeletions with unseen != 0: the unknown row could be any of them.
    let mut server = page(vec![row(2, &[])]);
    server.unidentified = 1;
    let diff = reconcile_page(
        &server,
        &[stored(1, &[]), stored(2, &[]), stored(3, &[])],
        RANGE,
        true,
    );
    assert!(diff.vanished.is_empty());
}

#[test]
fn a_partial_row_is_present_but_not_compared() {
    let mut partial = row(2, &[]);
    partial.flags = None;
    let diff = reconcile_page(&page(vec![partial]), &[stored(2, &["\\Seen"])], RANGE, true);
    assert!(diff.vanished.is_empty());
    assert!(diff.changed.is_empty());
    assert_eq!(diff.stale, test_uids(&[2]));
}

#[test]
fn a_partial_unknown_row_is_still_fresh_because_its_headers_are_fetched_anyway() {
    let mut partial = row(4, &[]);
    partial.flags = None;
    let diff = reconcile_page(&page(vec![partial]), &[], RANGE, true);
    assert_eq!(
        diff.fresh.iter().map(|r| r.uid.get()).collect::<Vec<_>>(),
        [4]
    );
}

#[test]
fn rows_outside_the_range_are_ignored() {
    // A mid-pass arrival at or above SELECT's UIDNEXT, or an unsolicited FETCH.
    let diff = reconcile_page(
        &page(vec![row(11, &[]), row(2, &[])]),
        &[stored(2, &[])],
        RANGE,
        true,
    );
    assert!(diff.fresh.is_empty());
    assert_eq!(diff.ignored, 1);
}

#[test]
fn flag_changes_ignore_recent_and_order() {
    let diff = reconcile_page(
        &page(vec![
            row(1, &["\\Recent", "\\Seen", "\\Answered"]),
            row(2, &["\\Flagged"]),
        ]),
        &[stored(1, &["\\Answered", "\\Seen"]), stored(2, &[])],
        RANGE,
        true,
    );
    assert_eq!(diff.changed.len(), 1);
    assert_eq!(diff.changed[0].stored.uid, Uid::new(2).unwrap());
    assert_eq!(diff.changed[0].flags, ["\\Flagged"]);
    assert!(diff.changed[0].visible);
}

#[test]
fn a_modseq_only_change_is_recorded_but_not_visible() {
    let mut server = row(1, &[]);
    server.modseq = Some(ModSeq::new(9).unwrap());
    let mut old = stored(1, &[]);
    old.modseq = Some(ModSeq::new(4).unwrap());
    let diff = reconcile_page(&page(vec![server]), &[old], RANGE, true);
    assert_eq!(diff.changed.len(), 1);
    assert!(!diff.changed[0].visible);
    assert_eq!(diff.changed[0].modseq, ModSeq::new(9));
}

#[test]
fn gmail_label_changes_are_visible() {
    let mut server = row(1, &[]);
    server.labels = Some(vec!["\\Inbox".into(), "Work".into()]);
    let mut old = stored(1, &[]);
    old.labels = Some(vec!["\\Inbox".into()]);
    let diff = reconcile_page(&page(vec![server]), &[old], RANGE, true);
    assert!(diff.changed[0].visible);
}

#[test]
fn an_unreadable_location_is_retried_as_fresh() {
    let mut unreadable = stored(3, &[]);
    unreadable.message_id = None;
    let diff = reconcile_page(&page(vec![row(3, &[])]), &[unreadable], RANGE, true);
    assert_eq!(
        diff.fresh.iter().map(|r| r.uid.get()).collect::<Vec<_>>(),
        [3]
    );
    assert!(diff.vanished.is_empty());
}

#[test]
fn repeated_and_unordered_rows_are_compared_once() {
    let diff = reconcile_page(
        &page(vec![
            row(5, &[]),
            row(3, &["\\Seen"]),
            row(5, &[]),
            row(3, &["\\Seen"]),
        ]),
        &[stored(3, &[]), stored(4, &[])],
        RANGE,
        true,
    );
    assert_eq!(
        diff.fresh.iter().map(|r| r.uid.get()).collect::<Vec<_>>(),
        [5]
    );
    assert_eq!(diff.changed.len(), 1);
    assert_eq!(
        diff.vanished
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [4]
    );
}

/// A folder model: UID -> flags.
type Folder = BTreeMap<u32, Vec<String>>;

#[derive(Debug, Clone)]
enum Mutation {
    Expunge(prop::sample::Index),
    Arrive,
    Flag(prop::sample::Index, bool),
}

fn mutation() -> impl Strategy<Value = Mutation> {
    prop_oneof![
        any::<prop::sample::Index>().prop_map(Mutation::Expunge),
        Just(Mutation::Arrive),
        (any::<prop::sample::Index>(), any::<bool>()).prop_map(|(i, s)| Mutation::Flag(i, s)),
    ]
}

fn mutate(server: &mut Folder, next_uid: &mut u32, mutation: &Mutation) {
    match mutation {
        Mutation::Expunge(index) if !server.is_empty() => {
            let uid = *index.get(&server.keys().copied().collect::<Vec<_>>());
            server.remove(&uid);
        }
        Mutation::Flag(index, seen) if !server.is_empty() => {
            let uid = *index.get(&server.keys().copied().collect::<Vec<_>>());
            server.insert(
                uid,
                if *seen {
                    vec!["\\Seen".into()]
                } else {
                    Vec::new()
                },
            );
        }
        Mutation::Arrive => {
            server.insert(*next_uid, Vec::new());
            *next_uid += 1;
        }
        _ => {}
    }
}

/// One full-scan pass the way the driver runs it. Mutations land between windows.
/// Returns the deletions it recorded for UIDs the server still had at that page.
fn pass(
    server: &mut Folder,
    index: &mut Folder,
    next_uid: &mut u32,
    mutations: &mut Vec<Mutation>,
) -> Vec<u32> {
    let end = *next_uid - 1;
    let mut cursor = ScanCursor {
        after: 0,
        end,
        remaining_messages: u32::try_from(server.len()).unwrap(),
    };
    let mut wrong = Vec::new();
    loop {
        let index_end = index
            .range(cursor.after + 1..)
            .nth(FETCH_BATCH_SIZE as usize - 1)
            .map(|(uid, _)| test_uid(*uid));
        let Some(range) = get_fetch_range(cursor, index_end) else {
            break;
        };
        let rows = server
            .range(range.first.get()..=range.last.get())
            .map(|(uid, flags)| ServerRow {
                flags: Some(flags.clone()),
                ..row(*uid, &[])
            })
            .collect::<Vec<_>>();
        let stored_rows = index
            .range(range.first.get()..=range.last.get())
            .map(|(uid, flags)| StoredRow {
                flags: flags.clone(),
                ..stored(*uid, &[])
            })
            .collect::<Vec<_>>();
        let returned = u32::try_from(rows.len()).unwrap();
        let diff = reconcile_page(&page(rows), &stored_rows, range, true);
        for gone in &diff.vanished {
            if server.contains_key(&gone.uid.get()) {
                wrong.push(gone.uid.get());
            }
            index.remove(&gone.uid.get());
        }
        for fresh in diff.fresh {
            index.insert(fresh.uid.get(), fresh.flags.unwrap_or_default());
        }
        for changed in diff.changed {
            index.insert(changed.stored.uid.get(), changed.flags);
        }
        cursor = ScanCursor {
            after: range.last.get(),
            end,
            remaining_messages: cursor.remaining_messages.saturating_sub(returned),
        };
        if let Some(mutation) = mutations.pop() {
            mutate(server, next_uid, &mutation);
        }
    }
    wrong
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn full_scans_converge_and_never_delete_a_present_uid(
        uids in prop::collection::btree_set(1u32..20_000, 0..3_000),
        seen in prop::collection::vec(any::<bool>(), 3_000),
        stale in prop::collection::btree_set(1u32..20_000, 0..200),
        mut mutations in prop::collection::vec(mutation(), 0..40),
    ) {
        let mut server: Folder = uids.iter().zip(&seen).map(|(uid, s)| (*uid, if *s { vec!["\\Seen".to_owned()] } else { Vec::new() })).collect();
        // The index starts as an older view: some rows gone, some unknown, flags reset.
        let mut index: Folder = server.keys().filter(|uid| *uid % 3 != 0).map(|uid| (*uid, Vec::new())).collect();
        index.extend(stale.iter().filter(|uid| !server.contains_key(uid)).map(|uid| (*uid, Vec::new())));
        let mut next_uid = 20_000;
        prop_assert!(pass(&mut server, &mut index, &mut next_uid, &mut mutations).is_empty());
        // A quiet second pass converges exactly, arrivals included.
        prop_assert!(pass(&mut server, &mut index, &mut next_uid, &mut Vec::new()).is_empty());
        prop_assert_eq!(&index, &server);
    }
}

#[test]
fn a_missing_label_set_compares_as_empty_like_compare_existing() {
    // Both missing or one empty: no change (`tools.js:1082`).
    let mut empty = row(1, &[]);
    empty.labels = Some(Vec::new());
    let diff = reconcile_page(&page(vec![empty]), &[stored(1, &[])], RANGE, true);
    assert!(diff.changed.is_empty(), "{diff:?}");
    // Stored labels, reply without them: every label was removed.
    let mut labelled = stored(1, &[]);
    labelled.labels = Some(vec!["Work".into()]);
    let diff = reconcile_page(&page(vec![row(1, &[])]), &[labelled], RANGE, true);
    assert_eq!(diff.changed.len(), 1);
    assert!(diff.changed[0].visible);
}

#[test]
fn a_modseq_only_change_is_written_without_a_visible_change() {
    let mut moved = row(1, &["\\Seen"]);
    moved.modseq = Some(ModSeq::new(9).unwrap());
    let mut known = stored(1, &["\\Seen"]);
    known.modseq = Some(ModSeq::new(5).unwrap());
    let diff = reconcile_page(&page(vec![moved]), &[known], RANGE, true);
    assert_eq!(diff.changed.len(), 1);
    assert!(
        !diff.changed[0].visible,
        "stored for the next comparison, not journaled"
    );
    assert_eq!(diff.changed[0].modseq, ModSeq::new(9));
}

#[test]
fn an_unknown_uid_without_flags_in_a_full_scan_window_is_still_fetched_as_new() {
    let mut partial = row(3, &[]);
    partial.flags = None;
    let diff = reconcile_page(&page(vec![partial]), &[], RANGE, true);
    assert_eq!(diff.fresh.len(), 1);
    assert_eq!(diff.fresh[0].flags, None);
}
