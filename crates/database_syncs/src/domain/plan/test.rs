use chrono::TimeZone;
use models_databases::{CellValue, ColumnId};
use uuid::Uuid;

use super::*;

const TITLE: ColumnId = ColumnId::from_uuid(Uuid::from_u128(1));
const KICKOFF_ROW: RowId = RowId::from_uuid(Uuid::from_u128(100));
const REVIEW_ROW: RowId = RowId::from_uuid(Uuid::from_u128(101));

#[test]
fn a_new_source_row_is_inserted_and_an_unchanged_one_left_alone() {
    let kickoff = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff".to_string()),
    }];
    let review = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Review".to_string()),
    }];
    let mappings = vec![RowMapping {
        external_id: "kickoff".to_string(),
        row_id: KICKOFF_ROW,
        fingerprint: Some(fingerprint(&kickoff)),
        refused_at: None,
        revision: None,
        seen_generation: 0,
        deferred: false,
    }];

    let planned = plan(
        &mappings,
        &HashSet::from([KICKOFF_ROW]),
        vec![
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: kickoff,
                revision: None,
            },
            SourceRow {
                external_id: "review".to_string(),
                cells: review.clone(),
                revision: None,
            },
        ],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![RowInsert {
                external_id: "review".to_string(),
                row_id: None,
                fingerprint: fingerprint(&review),
                revision: None,
                cells: review,
            }],
            updates: vec![],
            deletes: vec![],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn a_changed_source_row_rewrites_its_row() {
    let before = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff".to_string()),
    }];
    let after = vec![CellWrite {
        column: TITLE,
        value: CellValue::Clear,
    }];
    let mappings = vec![RowMapping {
        external_id: "kickoff".to_string(),
        row_id: KICKOFF_ROW,
        fingerprint: Some(fingerprint(&before)),
        refused_at: None,
        revision: None,
        seen_generation: 0,
        deferred: false,
    }];

    let planned = plan(
        &mappings,
        &HashSet::from([KICKOFF_ROW]),
        vec![SourceRow {
            external_id: "kickoff".to_string(),
            cells: after.clone(),
            revision: None,
        }],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![],
            updates: vec![RowUpdate {
                external_id: "kickoff".to_string(),
                row_id: KICKOFF_ROW,
                fingerprint: fingerprint(&after),
                revision: None,
                cells: after,
            }],
            deletes: vec![],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn a_complete_read_deletes_the_rows_the_source_lost() {
    let mappings = vec![
        RowMapping {
            external_id: "kickoff".to_string(),
            row_id: KICKOFF_ROW,
            fingerprint: Some([1; 32]),
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
        RowMapping {
            external_id: "review".to_string(),
            row_id: REVIEW_ROW,
            fingerprint: Some([2; 32]),
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
    ];

    let planned = plan(&mappings, &HashSet::from([KICKOFF_ROW]), vec![], Some(1));

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![],
            updates: vec![],
            deletes: vec![
                RowDelete {
                    external_id: "kickoff".to_string(),
                    row_id: Some(KICKOFF_ROW),
                },
                RowDelete {
                    external_id: "review".to_string(),
                    row_id: None,
                },
            ],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn an_incomplete_read_deletes_nothing() {
    let mappings = vec![RowMapping {
        external_id: "kickoff".to_string(),
        row_id: KICKOFF_ROW,
        fingerprint: Some([1; 32]),
        refused_at: None,
        revision: None,
        seen_generation: 0,
        deferred: false,
    }];

    let planned = plan(&mappings, &HashSet::from([KICKOFF_ROW]), vec![], None);

    assert_eq!(planned, SyncPlan::default());
}

#[test]
fn an_unfinished_insert_is_rewritten_when_its_row_exists_and_retried_under_its_id_when_not() {
    let kickoff = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff".to_string()),
    }];
    let review = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Review".to_string()),
    }];
    let mappings = vec![
        RowMapping {
            external_id: "kickoff".to_string(),
            row_id: KICKOFF_ROW,
            fingerprint: None,
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
        RowMapping {
            external_id: "review".to_string(),
            row_id: REVIEW_ROW,
            fingerprint: None,
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
    ];

    let planned = plan(
        &mappings,
        &HashSet::from([KICKOFF_ROW]),
        vec![
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: kickoff.clone(),
                revision: None,
            },
            SourceRow {
                external_id: "review".to_string(),
                cells: review.clone(),
                revision: None,
            },
        ],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![RowInsert {
                external_id: "review".to_string(),
                row_id: Some(REVIEW_ROW),
                fingerprint: fingerprint(&review),
                revision: None,
                cells: review,
            }],
            updates: vec![RowUpdate {
                external_id: "kickoff".to_string(),
                row_id: KICKOFF_ROW,
                fingerprint: fingerprint(&kickoff),
                revision: None,
                cells: kickoff,
            }],
            deletes: vec![],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn a_row_deleted_in_macro_comes_back_as_a_new_row() {
    let kickoff = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff".to_string()),
    }];
    let mappings = vec![RowMapping {
        external_id: "kickoff".to_string(),
        row_id: KICKOFF_ROW,
        fingerprint: Some(fingerprint(&kickoff)),
        refused_at: None,
        revision: None,
        seen_generation: 0,
        deferred: false,
    }];

    let planned = plan(
        &mappings,
        &HashSet::new(),
        vec![SourceRow {
            external_id: "kickoff".to_string(),
            cells: kickoff.clone(),
            revision: None,
        }],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![RowInsert {
                external_id: "kickoff".to_string(),
                row_id: None,
                fingerprint: fingerprint(&kickoff),
                revision: None,
                cells: kickoff,
            }],
            updates: vec![],
            deletes: vec![],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn a_source_row_listed_twice_is_written_once() {
    let first = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff".to_string()),
    }];
    let second = vec![CellWrite {
        column: TITLE,
        value: CellValue::Text("Kickoff again".to_string()),
    }];

    let planned = plan(
        &[],
        &HashSet::new(),
        vec![
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: first.clone(),
                revision: None,
            },
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: second,
                revision: None,
            },
        ],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![RowInsert {
                external_id: "kickoff".to_string(),
                row_id: None,
                fingerprint: fingerprint(&first),
                revision: None,
                cells: first,
            }],
            updates: vec![],
            deletes: vec![],
            retries: vec![],
            settled: vec![],
        }
    );
}

#[test]
fn rows_the_table_refused_are_retried_after_the_others_least_recently_refused_first() {
    let cells = |title: &str| {
        vec![CellWrite {
            column: TITLE,
            value: CellValue::Text(title.to_string()),
        }]
    };
    let at = |second: u32| {
        Some(
            chrono::Utc
                .with_ymd_and_hms(2026, 11, 6, 9, 0, second)
                .unwrap(),
        )
    };
    let mappings = vec![
        RowMapping {
            external_id: "kickoff".to_string(),
            row_id: KICKOFF_ROW,
            fingerprint: None,
            refused_at: at(30),
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
        RowMapping {
            external_id: "review".to_string(),
            row_id: REVIEW_ROW,
            fingerprint: Some(fingerprint(&cells("Review"))),
            refused_at: at(10),
            revision: None,
            seen_generation: 0,
            deferred: false,
        },
    ];

    let planned = plan(
        &mappings,
        &HashSet::from([REVIEW_ROW]),
        vec![
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: cells("Kickoff"),
                revision: None,
            },
            SourceRow {
                external_id: "review".to_string(),
                cells: cells("Review, renamed"),
                revision: None,
            },
            SourceRow {
                external_id: "retro".to_string(),
                cells: cells("Retro"),
                revision: None,
            },
        ],
        Some(1),
    );

    assert_eq!(
        planned,
        SyncPlan {
            inserts: vec![RowInsert {
                external_id: "retro".to_string(),
                row_id: None,
                fingerprint: fingerprint(&cells("Retro")),
                revision: None,
                cells: cells("Retro"),
            }],
            updates: vec![],
            deletes: vec![],
            retries: vec![
                RowRetry::Update(RowUpdate {
                    external_id: "review".to_string(),
                    row_id: REVIEW_ROW,
                    fingerprint: fingerprint(&cells("Review, renamed")),
                    revision: None,
                    cells: cells("Review, renamed"),
                }),
                RowRetry::Insert(RowInsert {
                    external_id: "kickoff".to_string(),
                    row_id: Some(KICKOFF_ROW),
                    fingerprint: fingerprint(&cells("Kickoff")),
                    revision: None,
                    cells: cells("Kickoff"),
                }),
            ],
            settled: vec![],
        }
    );
}

fn titled(title: &str) -> Vec<CellWrite> {
    vec![CellWrite {
        column: TITLE,
        value: CellValue::Text(title.to_string()),
    }]
}

fn edited(hour: u32) -> Option<DateTime<Utc>> {
    Some(Utc.with_ymd_and_hms(2026, 11, 6, hour, 0, 0).unwrap())
}

#[test]
fn a_read_older_than_the_row_as_written_changes_nothing() {
    let mappings = vec![RowMapping {
        external_id: "kickoff".to_string(),
        row_id: KICKOFF_ROW,
        fingerprint: Some(fingerprint(&titled("Kickoff, v2"))),
        refused_at: None,
        revision: edited(10),
        seen_generation: 0,
        deferred: false,
    }];

    let stale = plan(
        &mappings,
        &HashSet::from([KICKOFF_ROW]),
        vec![SourceRow {
            external_id: "kickoff".to_string(),
            cells: titled("Kickoff, v1"),
            revision: edited(9),
        }],
        Some(1),
    );
    let same_time = plan(
        &mappings,
        &HashSet::from([KICKOFF_ROW]),
        vec![SourceRow {
            external_id: "kickoff".to_string(),
            cells: titled("Kickoff, renamed in Macro"),
            revision: edited(10),
        }],
        Some(1),
    );

    assert_eq!(stale, SyncPlan::default());
    assert_eq!(
        same_time.updates.len(),
        1,
        "an equal revision may still differ"
    );
}

#[test]
fn a_row_listed_twice_is_planned_at_its_newest_revision() {
    let planned = plan(
        &[],
        &HashSet::new(),
        vec![
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: titled("Kickoff, v2"),
                revision: edited(10),
            },
            SourceRow {
                external_id: "kickoff".to_string(),
                cells: titled("Kickoff, v1"),
                revision: edited(9),
            },
            SourceRow {
                external_id: "review".to_string(),
                cells: titled("Review, v1"),
                revision: edited(9),
            },
            SourceRow {
                external_id: "review".to_string(),
                cells: titled("Review, v2"),
                revision: edited(10),
            },
        ],
        Some(1),
    );

    assert_eq!(
        planned
            .inserts
            .iter()
            .map(|insert| (insert.external_id.as_str(), insert.cells.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("kickoff", titled("Kickoff, v2")),
            ("review", titled("Review, v2")),
        ]
    );
}

#[test]
fn the_run_ending_a_scan_deletes_only_rows_no_part_of_it_read() {
    let mapping = |external_id: &str, row: u128, seen_generation: i64| RowMapping {
        external_id: external_id.to_string(),
        row_id: RowId::from_uuid(Uuid::from_u128(row)),
        fingerprint: Some(fingerprint(&titled(external_id))),
        refused_at: None,
        revision: None,
        seen_generation,
        deferred: false,
    };
    let mappings = vec![
        mapping("read_earlier", 200, 7),
        mapping("read_now", 201, 6),
        mapping("gone", 202, 6),
    ];
    let present = HashSet::from([200, 201, 202].map(|row| RowId::from_uuid(Uuid::from_u128(row))));
    let read_now = || {
        vec![SourceRow {
            external_id: "read_now".to_string(),
            cells: titled("read_now"),
            revision: None,
        }]
    };

    let ending = plan(&mappings, &present, read_now(), Some(7));
    let mid_scan = plan(&mappings, &present, read_now(), None);

    assert_eq!(
        ending.deletes,
        vec![RowDelete {
            external_id: "gone".to_string(),
            row_id: Some(RowId::from_uuid(Uuid::from_u128(202))),
        }]
    );
    assert!(mid_scan.deletes.is_empty());
}
