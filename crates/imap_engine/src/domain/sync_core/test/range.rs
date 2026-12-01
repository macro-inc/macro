use super::*;

fn window(after: u32, end: u32, remaining_messages: u32, index: Option<u32>) -> Option<UidRange> {
    get_fetch_range(
        ScanCursor {
            after,
            end,
            remaining_messages,
        },
        index,
    )
}

#[test]
fn a_dense_folder_is_scanned_one_batch_of_uids_at_a_time() {
    assert_eq!(
        window(0, 300_000, 300_000, None),
        Some(UidRange {
            first: 1,
            last: 1000
        })
    );
    assert_eq!(
        window(1000, 300_000, 299_000, Some(2000)),
        Some(UidRange {
            first: 1001,
            last: 2000
        })
    );
}

#[test]
fn a_sparse_folder_widens_the_window_to_hold_about_one_batch_of_messages() {
    assert_eq!(
        window(0, 5_000_000, 300_000, None),
        Some(UidRange {
            first: 1,
            last: 16_667
        })
    );
}

#[test]
fn the_index_caps_a_window_at_one_batch_of_stored_rows() {
    assert_eq!(
        window(0, 5_000_000, 300_000, Some(4_000)),
        Some(UidRange {
            first: 1,
            last: 4_000
        })
    );
}

#[test]
fn a_window_is_never_narrower_than_one_batch_of_uids() {
    // More messages than UIDs left is inconsistent; never shrink below the batch.
    assert_eq!(
        window(0, 500, 900, None),
        Some(UidRange {
            first: 1,
            last: 500
        })
    );
    assert_eq!(
        window(0, 50_000, 60_000, None),
        Some(UidRange {
            first: 1,
            last: 1000
        })
    );
}

#[test]
fn with_no_messages_left_the_rest_is_one_window_unless_the_index_has_more_rows() {
    assert_eq!(
        window(40_000, 300_000, 0, None),
        Some(UidRange {
            first: 40_001,
            last: 300_000
        })
    );
    assert_eq!(
        window(40_000, 300_000, 0, Some(41_500)),
        Some(UidRange {
            first: 40_001,
            last: 41_500
        })
    );
}

#[test]
fn the_scan_stops_at_the_select_time_end() {
    assert_eq!(window(300_000, 300_000, 0, None), None);
    assert_eq!(window(0, 0, 0, None), None);
    assert_eq!(
        window(u32::MAX - 2, u32::MAX - 1, 5, None),
        Some(UidRange {
            first: u32::MAX - 1,
            last: u32::MAX - 1
        })
    );
}

fn range(first: u32, last: u32) -> UidRange {
    UidRange { first, last }
}

/// Width in UIDs.
fn width(range: UidRange) -> u64 {
    u64::from(range.last) - u64::from(range.first) + 1
}

#[test]
fn narrowing_without_usable_rows_halves_the_window() {
    // Empty reply, rows only outside the window, and fewer distinct rows than the limit.
    for seen in [vec![], vec![1, 2, 5_000], vec![150; 3_000]] {
        assert_eq!(
            narrow_window(range(100, 4_099), &seen),
            range(100, 2_099),
            "{seen:?}"
        );
    }
}

#[test]
fn narrowing_ends_at_the_limit_th_distinct_uid_in_any_order() {
    // Out of order, with duplicates and strays: the 2000th distinct UID inside is 2_099.
    let mut seen = (100..=4_099).rev().collect::<Vec<u32>>();
    seen.extend(100..=600);
    seen.extend([1, 99, 4_100, u32::MAX]);
    seen.reverse();
    let limit = u32::try_from(WINDOW_ROW_LIMIT).unwrap();
    assert_eq!(
        narrow_window(range(100, 100_000), &seen),
        range(100, 100 + limit - 1)
    );
}

#[test]
fn narrowing_never_keeps_more_than_half_even_when_rows_cluster_high() {
    // 2000 distinct rows all in the top of the window: the estimate would barely
    // shrink it, so the midpoint wins.
    let seen = (998_001..=1_000_000).collect::<Vec<u32>>();
    assert_eq!(narrow_window(range(1, 1_000_000), &seen), range(1, 500_000));
}

#[test]
fn narrowing_handles_the_u32_endpoints() {
    assert_eq!(
        narrow_window(range(u32::MAX, u32::MAX), &[u32::MAX]),
        range(u32::MAX, u32::MAX)
    );
    assert_eq!(
        narrow_window(range(u32::MAX - 1, u32::MAX), &[]),
        range(u32::MAX - 1, u32::MAX - 1)
    );
    assert_eq!(
        narrow_window(range(1, u32::MAX), &[]),
        range(1, u32::MAX / 2 + 1)
    );
    let seen = (u32::MAX - 5_000..=u32::MAX).collect::<Vec<_>>();
    let narrowed = narrow_window(range(u32::MAX - 10_000, u32::MAX), &seen);
    assert!(narrowed.last < u32::MAX && narrowed.first == u32::MAX - 10_000);
}

#[test]
fn repeated_narrowing_reaches_one_uid_in_at_most_thirty_two_steps() {
    // An adversarial server that always returns the same 2001 rows at the top.
    let seen = (u32::MAX - 2_000..=u32::MAX).collect::<Vec<_>>();
    let mut window = range(1, u32::MAX);
    let mut steps = 0;
    while window.first != window.last {
        let next = narrow_window(window, &seen);
        assert!(
            width(next) * 2 <= width(window) + 1,
            "{window:?} -> {next:?}"
        );
        window = next;
        steps += 1;
    }
    assert!(steps <= 32, "{steps}");
}
