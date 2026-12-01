//! A local commit made with event recording suspended has no event, so the
//! undo manager gets its recorded inverse from record_projected_checkpoint.
//! Undo must use that inverse instead of checking the document out.
use super::*;
use crate::{cursor::PosType, loro::ExportMode, LoroDoc};

/// Commit the pending text insert with event recording suspended, as the
/// native editor does, then record its projected checkpoint.
fn commit_suppressed(doc: &LoroDoc, undo: &UndoManager) {
    assert!(doc.app_state().lock().suspend_recording_for_local_commit());
    doc.commit_then_renew();
    doc.app_state().lock().start_recording();
    assert!(undo.accepts_projected_checkpoint(""));
    undo.record_projected_checkpoint().unwrap();
}

#[test]
fn undo_of_suppressed_commits_uses_their_recorded_inverses() {
    let doc = LoroDoc::new_auto_commit();
    doc.set_peer_id(1).unwrap();
    let undo = UndoManager::new(&doc);
    let text = doc.get_text("text");
    text.insert(0, "hello", PosType::Unicode).unwrap();
    commit_suppressed(&doc, &undo);
    text.insert(5, " world", PosType::Unicode).unwrap();
    commit_suppressed(&doc, &undo);
    text.delete(0, 1, PosType::Unicode).unwrap();
    commit_suppressed(&doc, &undo);
    assert_eq!(text.to_string(), "ello world");
    let steps = undo.undo_count();
    assert_eq!(steps, 3);

    SKIP_VERIFY.with(|s| s.set(true));
    RECORDED_INVERSES_USED.with(|n| n.set(0));
    for _ in 0..steps {
        assert!(undo.undo().unwrap());
    }
    let undone = RECORDED_INVERSES_USED.with(|n| n.get());
    SKIP_VERIFY.with(|s| s.set(false));

    assert_eq!(text.to_string(), "");
    assert_eq!(undone, steps);
}

#[test]
fn suppressed_commits_merged_in_a_group_still_undo_without_checkout() {
    let doc = LoroDoc::new_auto_commit();
    doc.set_peer_id(1).unwrap();
    let undo = UndoManager::new(&doc);
    let text = doc.get_text("text");
    undo.group_start().unwrap();
    for (index, ch) in "abc".chars().enumerate() {
        text.insert(index, &ch.to_string(), PosType::Unicode).unwrap();
        commit_suppressed(&doc, &undo);
    }
    undo.group_end();
    assert_eq!(undo.undo_count(), 1);

    SKIP_VERIFY.with(|s| s.set(true));
    RECORDED_INVERSES_USED.with(|n| n.set(0));
    assert!(undo.undo().unwrap());
    let undone = RECORDED_INVERSES_USED.with(|n| n.get());
    SKIP_VERIFY.with(|s| s.set(false));

    assert_eq!(text.to_string(), "");
    assert_eq!(undone, 1);
}

#[test]
fn a_stale_inverse_never_reaches_a_later_checkpoint() {
    let doc = LoroDoc::new_auto_commit();
    doc.set_peer_id(1).unwrap();
    let undo = UndoManager::new(&doc);
    let text = doc.get_text("text");
    text.insert(0, "a", PosType::Unicode).unwrap();
    assert!(doc.app_state().lock().suspend_recording_for_local_commit());
    doc.commit_then_renew();
    doc.app_state().lock().start_recording();
    // The editor skips the projected checkpoint; the next commit records an
    // ordinary event and must not pick up the earlier inverse.
    undo.record_new_checkpoint().unwrap();
    text.insert(1, "b", PosType::Unicode).unwrap();
    doc.commit_then_renew();
    undo.record_projected_checkpoint().unwrap();
    assert_eq!(text.to_string(), "ab");
    while undo.undo().unwrap() {}
    assert_eq!(text.to_string(), "");
}

#[test]
fn a_remote_change_to_another_container_does_not_split_the_next_undo_step() {
    let doc = LoroDoc::new_auto_commit();
    doc.set_peer_id(1).unwrap();
    let undo = UndoManager::new(&doc);
    undo.set_merge_interval(1 << 50);
    doc.get_text("text")
        .insert(0, "hi", PosType::Unicode)
        .unwrap();
    commit_suppressed(&doc, &undo);

    let remote = LoroDoc::new_auto_commit();
    remote.set_peer_id(2).unwrap();
    remote.get_map("m").insert("k", false).unwrap();
    doc.import(&remote.export(ExportMode::all_updates()).unwrap())
        .unwrap();

    doc.get_map("m").insert("own", true).unwrap();
    doc.commit_then_renew();
    assert_eq!(undo.undo_count(), 1);
}
