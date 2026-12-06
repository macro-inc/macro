use super::*;

fn status(
    uid_validity: u32,
    uid_next: u32,
    messages: u32,
    highest_modseq: Option<u64>,
) -> MailboxStatus {
    MailboxStatus {
        uid_validity: Some(UidValidity::new(uid_validity).unwrap()),
        uid_next: Some(UidNext::new(uid_next).unwrap()),
        messages,
        highest_modseq: highest_modseq.and_then(ModSeq::new),
    }
}

/// A checkpoint whose full scan finished `ago` before `now()`.
fn stored(observed: MailboxStatus, ago: Duration) -> StoredStatus {
    let completed = now() - ago;
    StoredStatus {
        status: Some(observed),
        last_full_sync: Some(completed),
        full_sync_due: Some(completed + FULL_SYNC_DELAY),
        ..StoredStatus::default()
    }
}

const PLAIN: ServerCaps = ServerCaps {
    condstore: false,
    objectid: false,
    gmail: false,
    uidplus: false,
};
const CONDSTORE: ServerCaps = ServerCaps {
    condstore: true,
    objectid: false,
    gmail: false,
    uidplus: false,
};

#[test]
fn precheck_skips_the_select_when_status_counters_match_a_recent_full_scan() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        precheck(&s, &status(7, 11, 10, None), now(), false),
        Precheck::Unchanged
    );
}

#[test]
fn precheck_selects_when_only_highestmodseq_moved() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    assert_eq!(
        precheck(&s, &status(7, 11, 10, Some(91)), now(), false),
        Precheck::Select
    );
}

#[test]
fn precheck_selects_when_the_full_scan_timer_is_due_without_condstore() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(31));
    assert_eq!(
        precheck(&s, &status(7, 11, 10, None), now(), false),
        Precheck::Select
    );
}

#[test]
fn precheck_skips_the_select_when_highestmodseq_is_unchanged_even_if_the_timer_is_due() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::hours(3));
    assert_eq!(
        precheck(&s, &status(7, 11, 10, Some(90)), now(), false),
        Precheck::Unchanged
    );
}

#[test]
fn precheck_skips_two_empty_counts() {
    let s = stored(status(7, 11, 0, None), Duration::hours(3));
    assert_eq!(
        precheck(&s, &status(7, 12, 0, None), now(), false),
        Precheck::Unchanged
    );
}

#[test]
fn precheck_selects_on_new_mail_a_uidvalidity_change_a_first_sync_or_force() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    assert_eq!(
        precheck(&s, &status(7, 12, 11, Some(91)), now(), false),
        Precheck::Select
    );
    assert_eq!(
        precheck(&s, &status(8, 11, 10, Some(90)), now(), false),
        Precheck::Select
    );
    assert_eq!(
        precheck(&s, &status(7, 11, 10, Some(90)), now(), true),
        Precheck::Select
    );
    assert_eq!(
        precheck(
            &StoredStatus::default(),
            &status(7, 11, 10, Some(90)),
            now(),
            false
        ),
        Precheck::Select
    );
}

#[test]
fn plan_full_scans_a_folder_without_a_checkpoint() {
    assert_eq!(
        plan(
            &StoredStatus::default(),
            &status(7, 11, 10, None),
            &PLAIN,
            now()
        ),
        FolderPlan::FullScan {
            reason: FullScanReason::FirstSync
        }
    );
    assert_eq!(
        plan(
            &StoredStatus::default(),
            &status(7, 1, 0, Some(1)),
            &CONDSTORE,
            now()
        ),
        FolderPlan::FullScan {
            reason: FullScanReason::FirstSync
        }
    );
}

#[test]
fn plan_rebuilds_only_when_both_uidvalidity_values_are_valid_and_differ() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(8, 3, 2, None), &PLAIN, now()),
        FolderPlan::Rebuild {
            previous_uid_validity: UidValidity::new(7).unwrap()
        }
    );
    let mut missing = status(8, 3, 2, None);
    missing.uid_validity = None;
    assert_ne!(
        plan(&s, &missing, &PLAIN, now()).decision(),
        "rebuild",
        "a missing UIDVALIDITY in SELECT is not a change (sync-operations.js:73)"
    );
}

#[test]
fn plan_skips_an_unchanged_highestmodseq() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::hours(3));
    assert_eq!(
        plan(&s, &status(7, 11, 10, Some(90)), &CONDSTORE, now()),
        FolderPlan::Skip(SkipReason::ModseqUnchanged)
    );
}

#[test]
fn plan_skips_a_folder_that_stayed_empty() {
    let s = stored(status(7, 11, 0, None), Duration::hours(3));
    assert_eq!(
        plan(&s, &status(7, 13, 0, None), &PLAIN, now()),
        FolderPlan::Skip(SkipReason::Empty)
    );
}

#[test]
fn plan_uses_changedsince_when_condstore_only_moved_modseq_or_added_mail() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    // flags only
    assert_eq!(
        plan(&s, &status(7, 11, 10, Some(95)), &CONDSTORE, now()),
        FolderPlan::ChangedSince {
            modseq: ModSeq::new(90).unwrap()
        }
    );
    // new mail, counters agree
    assert_eq!(
        plan(&s, &status(7, 13, 12, Some(97)), &CONDSTORE, now()),
        FolderPlan::ChangedSince {
            modseq: ModSeq::new(90).unwrap()
        }
    );
}

#[test]
fn plan_full_scans_condstore_folders_whose_deltas_disagree() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 11, 9, Some(91)), &CONDSTORE, now()),
        FolderPlan::FullScan {
            reason: FullScanReason::CountersDisagree
        }
    );
    // one arrival and one expunge: same count, uidnext moved
    assert_eq!(
        plan(&s, &status(7, 12, 10, Some(92)), &CONDSTORE, now()),
        FolderPlan::FullScan {
            reason: FullScanReason::CountersDisagree
        }
    );
}

#[test]
fn plan_fetches_new_mail_only_without_condstore_when_the_deltas_agree() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 14, 13, None), &PLAIN, now()),
        FolderPlan::NewOnly {
            from_uid: Uid::new(11).unwrap()
        }
    );
}

#[test]
fn plan_simple_partial_on_a_condstore_session_without_a_stored_modseq_falls_back_to_uidnext() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 12, 11, Some(4)), &CONDSTORE, now()),
        FolderPlan::NewOnly {
            from_uid: Uid::new(11).unwrap()
        }
    );
}

#[test]
fn plan_condstore_capable_server_without_condstore_enabled_uses_new_only() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 12, 11, Some(91)), &PLAIN, now()),
        FolderPlan::NewOnly {
            from_uid: Uid::new(11).unwrap()
        }
    );
}

#[test]
fn plan_skips_unchanged_counters_after_a_recent_full_scan() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 11, 10, None), &PLAIN, now()),
        FolderPlan::Skip(SkipReason::Unchanged)
    );
}

#[test]
fn plan_full_scans_unchanged_counters_when_the_timer_is_due_without_condstore() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(40));
    assert_eq!(
        plan(&s, &status(7, 11, 10, None), &PLAIN, now()),
        FolderPlan::FullScan {
            reason: FullScanReason::TimerDue
        }
    );
}

#[test]
fn plan_full_scans_a_deletion_without_condstore() {
    let s = stored(status(7, 11, 10, None), Duration::minutes(5));
    assert_eq!(
        plan(&s, &status(7, 11, 9, None), &PLAIN, now()),
        FolderPlan::FullScan {
            reason: FullScanReason::CountersDisagree
        }
    );
}

#[test]
fn the_jittered_due_time_decides_recency() {
    let completed = now() - Duration::minutes(27);
    let early = StoredStatus {
        status: Some(status(7, 11, 10, None)),
        last_full_sync: Some(completed),
        full_sync_due: Some(full_sync_due(completed, 0.0)),
        ..StoredStatus::default()
    };
    let late = StoredStatus {
        full_sync_due: Some(full_sync_due(completed, 1.0)),
        ..early
    };
    assert!(!is_recent_full_sync(&early, now()));
    assert!(is_recent_full_sync(&late, now()));
}

#[test]
fn helpers_match_upstream_on_their_edge_values() {
    let s = stored(status(7, 11, 10, Some(90)), Duration::minutes(5));
    assert!(!has_uid_validity_changed(
        &StoredStatus::default(),
        &status(7, 1, 0, None)
    ));
    assert!(has_no_modseq_changes(&s, &status(7, 99, 99, Some(90))));
    assert!(!has_no_modseq_changes(
        &stored(status(7, 11, 10, None), Duration::zero()),
        &status(7, 11, 10, None)
    ));
    assert!(!can_use_condstore_partial_sync(
        &CONDSTORE,
        &s,
        &status(7, 11, 10, None)
    ));
    assert!(!can_use_simple_partial_sync(
        &s,
        &status(7, 11, 10, Some(90))
    ));
    assert!(can_skip_sync(&s, &status(7, 11, 10, Some(91)), now()));
    for plan in [
        FolderPlan::Skip(SkipReason::Empty),
        FolderPlan::NewOnly {
            from_uid: Uid::new(1).unwrap(),
        },
        FolderPlan::ChangedSince {
            modseq: ModSeq::new(1).unwrap(),
        },
        FolderPlan::FullScan {
            reason: FullScanReason::TimerDue,
        },
        FolderPlan::Rebuild {
            previous_uid_validity: UidValidity::new(1).unwrap(),
        },
    ] {
        assert!(
            ["skip", "new_only", "changedsince", "full_scan", "rebuild"].contains(&plan.decision())
        );
    }
}

#[test]
fn a_uidvalidity_change_during_a_first_scan_is_a_rebuild() {
    // No checkpoint yet; the stored position was taken in epoch 7.
    let stored = StoredStatus {
        scan: Some(ScanProgress {
            after: 64_000,
            started: status(7, 90_001, 90_000, None),
            kind: ScanKind::Full,
            window_end: None,
        }),
        ..StoredStatus::default()
    };
    assert_eq!(
        plan(&stored, &status(8, 10, 9, None), &PLAIN, now()),
        FolderPlan::Rebuild {
            previous_uid_validity: UidValidity::new(7).unwrap()
        }
    );
    // The same epoch resumes the stored position.
    assert_eq!(
        plan(&stored, &status(7, 90_050, 90_049, None), &PLAIN, now()),
        FolderPlan::Resume(stored.scan.unwrap())
    );
}

#[test]
fn stored_positions_resume_as_the_plan_that_stored_them() {
    let checkpoint = stored(status(7, 101, 100, Some(40)), Duration::minutes(1));
    for kind in [
        ScanKind::Full,
        ScanKind::NewOnly,
        ScanKind::ChangedSince {
            modseq: ModSeq::new(40).unwrap(),
        },
    ] {
        let scan = ScanProgress {
            after: 50,
            started: status(7, 201, 200, Some(60)),
            kind,
            window_end: None,
        };
        let with_scan = StoredStatus {
            scan: Some(scan),
            ..checkpoint
        };
        assert_eq!(
            plan(
                &with_scan,
                &status(7, 250, 249, Some(70)),
                &CONDSTORE,
                now()
            ),
            FolderPlan::Resume(scan)
        );
    }
}

#[test]
fn a_due_timer_wins_over_new_mail_without_condstore() {
    // Continuous arrivals keep the deltas agreeing; the flag sweep still runs.
    let checkpoint = stored(status(7, 101, 100, None), Duration::minutes(40));
    assert_eq!(
        plan(&checkpoint, &status(7, 102, 101, None), &PLAIN, now()),
        FolderPlan::FullScan {
            reason: FullScanReason::TimerDue
        }
    );
    // Not yet due: new mail only.
    let recent = stored(status(7, 101, 100, None), Duration::minutes(5));
    assert_eq!(
        plan(&recent, &status(7, 102, 101, None), &PLAIN, now()),
        FolderPlan::NewOnly {
            from_uid: Uid::new(101).unwrap()
        }
    );
    // CONDSTORE sees flag changes through CHANGEDSINCE: upstream precedence stays.
    let condstore = stored(status(7, 101, 100, Some(40)), Duration::minutes(40));
    assert_eq!(
        plan(
            &condstore,
            &status(7, 102, 101, Some(41)),
            &CONDSTORE,
            now()
        ),
        FolderPlan::ChangedSince {
            modseq: ModSeq::new(40).unwrap()
        }
    );
}

#[test]
fn owed_unreadable_retries_select_the_folder_on_their_own_schedule() {
    let checkpoint = StoredStatus {
        unreadable_due: Some(now() + Duration::minutes(5)),
        ..stored(status(7, 101, 100, Some(40)), Duration::minutes(1))
    };
    let unchanged = status(7, 101, 100, Some(40));
    assert_eq!(
        precheck(&checkpoint, &unchanged, now(), false),
        Precheck::Unchanged
    );
    assert_eq!(
        precheck(&checkpoint, &unchanged, now() + Duration::minutes(6), false),
        Precheck::Select
    );
}
