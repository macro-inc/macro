use loro::{ExportMode, LoroDoc};

use super::*;

const DOCUMENT_ID: &str = "test-document";

fn peer(id: u64) -> LoroDoc {
    let doc = LoroDoc::new();
    doc.set_peer_id(id).unwrap();
    doc
}

fn edit(doc: &LoroDoc, step: usize) {
    doc.get_text("content")
        .insert(0, &format!("{step} "))
        .unwrap();
    doc.commit();
}

fn sync(from: &LoroDoc, to: &LoroDoc) {
    to.import(&from.export(ExportMode::updates(&to.oplog_vv())).unwrap())
        .unwrap();
}

/// Overwrite one map value many times with text that does not compress, so a
/// full snapshot carries a few MiB of history the current state no longer
/// holds.
fn overwrite_large_values(doc: &LoroDoc) {
    let map = doc.get_map("attachments");
    let mut seed: u32 = 1;
    for _ in 0..20 {
        let value: String = (0..128 * 1024)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                char::from(b'a' + u8::try_from((seed >> 16) % 26).unwrap())
            })
            .collect();
        map.insert("file", value).unwrap();
        doc.commit();
    }
}

/// Two peers that took turns editing `rounds` times, then each made one edit
/// the other has not seen: the shape of a document whose last two editors
/// left at the same time.
fn turns_then_concurrent_edits(rounds: usize) -> LoroDoc {
    let left = peer(1);
    let right = peer(2);
    for round in 0..rounds {
        edit(&left, round);
        sync(&left, &right);
        edit(&right, round);
        sync(&right, &left);
    }
    edit(&left, rounds);
    edit(&right, rounds);
    sync(&right, &left);
    left
}

/// Fresh peers that each edit a document with a long shared history once.
fn concurrent_edits_on_shared_history(heads: u64) -> LoroDoc {
    let base = peer(100);
    for step in 0..2_000 {
        edit(&base, step);
    }
    branches_on(&base, heads, 1)
}

/// `heads` fresh peers that each make `edits` edits on `base` without seeing
/// each other's, merged into one document.
fn branches_on(base: &LoroDoc, heads: u64, edits: usize) -> LoroDoc {
    let snapshot = base.export(ExportMode::Snapshot).unwrap();
    let merged = LoroDoc::from_snapshot(&snapshot).unwrap();
    for id in 1..=heads {
        let branch = LoroDoc::from_snapshot(&snapshot).unwrap();
        branch.set_peer_id(id).unwrap();
        for step in 0..edits {
            edit(&branch, step);
        }
        sync(&branch, &merged);
    }
    merged
}

/// Peers that never saw each other's edits, so no single version precedes
/// both.
fn independent_histories(edits: usize) -> LoroDoc {
    let left = peer(1);
    let right = peer(2);
    for step in 0..edits {
        edit(&left, step);
        edit(&right, step);
    }
    sync(&right, &left);
    left
}

/// The history Loro's own shallow export of `doc` keeps.
fn loro_shallow_history(doc: &LoroDoc) -> u64 {
    let shallow = doc
        .export(ExportMode::shallow_snapshot_owned(doc.state_frontiers()))
        .unwrap();
    history_len(&LoroDoc::from_snapshot(&shallow).unwrap())
}

fn walk(doc: &LoroDoc, budget: u32) -> Search {
    retained_ops_above_root(doc, &doc.state_frontiers(), &doc.oplog_frontiers(), budget).unwrap()
}

fn assert_same_document(snapshot: &[u8], doc: &LoroDoc) -> LoroDoc {
    let restored = LoroDoc::from_snapshot(snapshot).unwrap();
    assert_eq!(restored.get_deep_value(), doc.get_deep_value());
    assert_eq!(restored.oplog_vv(), doc.oplog_vv());
    assert_eq!(restored.state_frontiers(), doc.state_frontiers());
    restored
}

#[test]
fn a_single_head_exports_a_shallow_snapshot_of_its_last_change() {
    let solo = peer(1);
    for step in 0..2_000 {
        edit(&solo, step);
    }
    let taken_turns = turns_then_concurrent_edits(600);
    edit(&taken_turns, 0);
    for doc in [solo, taken_turns] {
        assert_eq!(doc.oplog_frontiers().len(), 1);
        let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
        assert_eq!(choice, CompactExport::Shallow { retained_ops: 0 });
        let restored = assert_same_document(&snapshot, &doc);
        assert!(restored.is_shallow());
        assert_eq!(history_len(&restored), 1);
    }
}

#[test]
fn concurrent_heads_over_turn_taking_history_export_shallow() {
    let doc = turns_then_concurrent_edits(600);
    assert_eq!(doc.oplog_frontiers().len(), 2);
    // Only the two concurrent edits follow the last version both peers saw.
    let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
    assert!(
        matches!(choice, CompactExport::Shallow { retained_ops } if retained_ops < 10),
        "{choice:?}"
    );
    let restored = assert_same_document(&snapshot, &doc);
    assert!(restored.is_shallow());
}

#[test]
fn long_concurrent_branches_export_a_full_snapshot() {
    let base = peer(100);
    for step in 0..100 {
        edit(&base, step);
    }
    let doc = branches_on(&base, 2, 600);
    assert_eq!(doc.oplog_frontiers().len(), 2);
    // A shallow export keeps both branches back to where they split.
    assert!(loro_shallow_history(&doc) > u64::from(MAX_SHALLOW_RETAINED_OPS));
    assert_eq!(walk(&doc, MAX_SHALLOW_RETAINED_OPS), Search::OverBudget);

    let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Full);
    let restored = assert_same_document(&snapshot, &doc);
    assert!(!restored.is_shallow());
}

#[test]
fn concurrent_heads_on_shared_history_still_export_shallow() {
    for heads in [2, 3, 9] {
        let doc = concurrent_edits_on_shared_history(heads);
        let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
        assert!(
            matches!(choice, CompactExport::Shallow { retained_ops } if retained_ops < 50),
            "{heads} heads: {choice:?}"
        );
        let restored = assert_same_document(&snapshot, &doc);
        assert!(restored.is_shallow());
    }
}

#[test]
fn the_walk_counts_the_history_loro_keeps() {
    let mut docs = vec![
        turns_then_concurrent_edits(1),
        turns_then_concurrent_edits(40),
        turns_then_concurrent_edits(600),
    ];
    docs.extend([2, 5].map(concurrent_edits_on_shared_history));
    let base = peer(100);
    for step in 0..100 {
        edit(&base, step);
    }
    docs.extend([(2, 30), (3, 7)].map(|(heads, edits)| branches_on(&base, heads, edits)));
    // Durable Objects load documents from snapshots, which Loro reads lazily.
    let loaded: Vec<LoroDoc> = docs
        .iter()
        .map(|doc| LoroDoc::from_snapshot(&doc.export(ExportMode::Snapshot).unwrap()).unwrap())
        .collect();
    for doc in docs.into_iter().chain(loaded) {
        let Search::Root { retained_ops } = walk(&doc, u32::MAX) else {
            panic!("no root for {:?}", doc.oplog_frontiers());
        };
        assert_eq!(loro_shallow_history(&doc), u64::from(retained_ops) + 1);
        assert_eq!(walk(&doc, retained_ops), Search::Root { retained_ops });
        if retained_ops > 0 {
            assert_eq!(walk(&doc, retained_ops - 1), Search::OverBudget);
        }
    }
}

#[test]
fn independent_histories_export_shallow_only_while_small() {
    let small = independent_histories(3);
    assert_eq!(walk(&small, u32::MAX), Search::NoRoot);
    // Loro keeps all history when there is no single version to start from.
    assert_eq!(loro_shallow_history(&small), history_len(&small));
    let (snapshot, choice) = export(&small, DOCUMENT_ID).unwrap();
    assert_eq!(
        choice,
        CompactExport::Shallow {
            retained_ops: u32::try_from(history_len(&small)).unwrap()
        }
    );
    assert_same_document(&snapshot, &small);

    let large = independent_histories(1_000);
    let (snapshot, choice) = export(&large, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Full);
    assert_same_document(&snapshot, &large);
}

#[test]
fn a_large_full_snapshot_gives_way_to_a_shallow_one_that_keeps_more_history() {
    let base = peer(100);
    overwrite_large_values(&base);
    let doc = branches_on(&base, 2, 300);
    assert!(doc.export(ExportMode::Snapshot).unwrap().len() > MAX_FULL_SNAPSHOT_BYTES);
    let Search::Root { retained_ops } = walk(&doc, u32::MAX) else {
        panic!("no root for {:?}", doc.oplog_frontiers());
    };
    assert!(retained_ops > MAX_SHALLOW_RETAINED_OPS);
    assert!(retained_ops <= MAX_SHALLOW_RETAINED_OPS_FOR_LARGE_DOCUMENTS);

    let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Shallow { retained_ops });
    assert!(snapshot.len() < MAX_FULL_SNAPSHOT_BYTES);
    let restored = assert_same_document(&snapshot, &doc);
    assert!(restored.is_shallow());
}

#[test]
fn a_large_full_snapshot_stays_full_when_a_shallow_one_would_keep_too_much() {
    let base = peer(100);
    overwrite_large_values(&base);
    let doc = branches_on(&base, 2, 2_100);
    assert!(doc.export(ExportMode::Snapshot).unwrap().len() > MAX_FULL_SNAPSHOT_BYTES);
    assert_eq!(
        walk(&doc, MAX_SHALLOW_RETAINED_OPS_FOR_LARGE_DOCUMENTS),
        Search::OverBudget
    );

    let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Full);
    let restored = assert_same_document(&snapshot, &doc);
    assert!(!restored.is_shallow());
}

#[test]
fn an_empty_document_has_no_root_and_exports_shallow() {
    let doc = LoroDoc::new();
    assert_eq!(walk(&doc, u32::MAX), Search::NoRoot);
    let (snapshot, choice) = export(&doc, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Shallow { retained_ops: 0 });
    assert_same_document(&snapshot, &doc);
}

/// One edit from a third peer, then two peers taking turns `rounds` times,
/// then the third peer and one of the two editing at the same time.
fn turns_after_a_third_peer_then_concurrent_edits(rounds: usize) -> LoroDoc {
    let (first, left, right) = (peer(1), peer(2), peer(3));
    edit(&first, 0);
    sync(&first, &left);
    sync(&first, &right);
    for round in 0..rounds {
        edit(&left, round);
        sync(&left, &right);
        edit(&right, round);
        sync(&right, &left);
    }
    sync(&right, &first);
    edit(&first, 1);
    edit(&left, rounds);
    sync(&left, &first);
    LoroDoc::from_snapshot(&first.export(ExportMode::Snapshot).unwrap()).unwrap()
}

#[test]
fn a_root_below_the_state_exports_shallow_only_while_the_history_is_short() {
    let short = turns_after_a_third_peer_then_concurrent_edits(100);
    assert_eq!(short.oplog_frontiers().len(), 2);
    let (snapshot, choice) = export(&short, DOCUMENT_ID).unwrap();
    assert!(
        matches!(choice, CompactExport::Shallow { retained_ops } if retained_ops > 0),
        "{choice:?}"
    );
    assert_same_document(&snapshot, &short);

    // Loro's checkout of the root costs time that grows with the whole
    // history here, though the export would keep two operations.
    let long = turns_after_a_third_peer_then_concurrent_edits(5_500);
    assert!(long.len_changes() > MAX_CHANGES_FOR_SHALLOW_BELOW_STATE);
    assert!(matches!(walk(&long, u32::MAX), Search::Root { retained_ops } if retained_ops < 10));
    let (snapshot, choice) = export(&long, DOCUMENT_ID).unwrap();
    assert_eq!(choice, CompactExport::Full);
    assert!(!assert_same_document(&snapshot, &long).is_shallow());
}

/// Deterministic pseudo-random numbers for the walk comparison below.
struct Xorshift(u64);

impl Xorshift {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }
}

fn random_edit(doc: &LoroDoc, random: &mut Xorshift) {
    let text = doc.get_text("content");
    match random.below(4) {
        0 if text.len_unicode() > 4 => {
            let start = usize::try_from(random.below(text.len_unicode() as u64 - 2)).unwrap();
            text.mark(start..start + 2, "bold", true).unwrap();
        }
        1 => {
            let key = format!("key{}", random.below(5));
            doc.get_map("properties").insert(&key, 1).unwrap();
        }
        _ => text
            .insert(
                0,
                &"ab".repeat(usize::try_from(random.below(3)).unwrap() + 1),
            )
            .unwrap(),
    }
    doc.commit();
}

/// The Durable Object's documents: peers edit and sync at random, and the
/// server merges some of them, sometimes after loading a full or shallow
/// snapshot and taking more edits on top.
fn random_server_document(seed: u64) -> LoroDoc {
    let mut random = Xorshift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let peers: Vec<LoroDoc> = (1..=2 + random.below(3)).map(peer).collect();
    if random.below(2) == 0 {
        for _ in 0..random.below(20) {
            random_edit(&peers[0], &mut random);
        }
        for other in &peers[1..] {
            sync(&peers[0], other);
        }
    }
    for _ in 0..random.below(80) {
        let from = usize::try_from(random.below(peers.len() as u64)).unwrap();
        if random.below(4) == 0 {
            let to = usize::try_from(random.below(peers.len() as u64)).unwrap();
            if from != to {
                sync(&peers[from], &peers[to]);
            }
        } else {
            random_edit(&peers[from], &mut random);
        }
    }
    let loading = random.below(3);
    let mut server =
        LoroDoc::from_snapshot(&peers[0].export(ExportMode::Snapshot).unwrap()).unwrap();
    if loading == 2 {
        let shallow = server
            .export(ExportMode::shallow_snapshot_owned(server.state_frontiers()))
            .unwrap();
        server = LoroDoc::from_snapshot(&shallow).unwrap();
    }
    for other in &peers[1..] {
        if random.below(2) == 0 {
            // A peer whose edits are below a shallow server's root is refused.
            let _ = server.import(
                &other
                    .export(ExportMode::updates(&server.oplog_vv()))
                    .unwrap(),
            );
        }
    }
    for _ in 0..random.below(3) {
        random_edit(&peers[1], &mut random);
    }
    if random.below(2) == 0 {
        let _ = server.import(
            &peers[1]
                .export(ExportMode::updates(&server.oplog_vv()))
                .unwrap(),
        );
    }
    if loading >= 1 {
        server = LoroDoc::from_snapshot(&server.export(ExportMode::Snapshot).unwrap()).unwrap();
    }
    server
}

#[test]
fn the_walk_counts_the_history_loro_keeps_on_random_documents() {
    for seed in 1..=300 {
        let doc = random_server_document(seed);
        if doc.oplog_frontiers().is_empty() {
            continue;
        }
        let kept = loro_shallow_history(&doc);
        match walk(&doc, u32::MAX) {
            Search::Root { retained_ops } => {
                assert_eq!(kept, u64::from(retained_ops) + 1, "seed {seed}");
            }
            Search::NoRoot => assert_eq!(kept, history_len(&doc), "seed {seed}"),
            Search::OverBudget => panic!("seed {seed}: no budget was set"),
        }
    }
}
