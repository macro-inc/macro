use super::*;

mod paging;
use chrono::{TimeZone, Utc};
use opensearch_types::search::model::{Highlight, SearchGotoChannel, SearchGotoContent};

/// Helper to create a TaggedSearchHit for testing
fn make_tagged_hit(
    entity_id: Uuid,
    updated_at: Option<chrono::DateTime<Utc>>,
    source: SearchSource,
) -> TaggedSearchHit {
    TaggedSearchHit {
        hit: SearchHit {
            entity_id,
            entity_type: SearchEntityType::Documents,
            updated_at,
            score: Some(1.0),
            highlight: Highlight::default(),
            goto: None,
        },
        source,
    }
}

/// Helper to create a timestamp for testing
fn ts(secs: i64) -> chrono::DateTime<Utc> {
    Utc.timestamp_opt(secs, 0).unwrap()
}

// ==================== Tests for compute_next_cursor ====================

#[test]
fn test_compute_next_cursor_search_done_but_truncated_in_merge_continues() {
    // The sub-search reported Done, but the cross-source merge dropped some of
    // this source's entities (included < original). Those must resurface next
    // page, so the cursor continues from the last included hit rather than ending
    // — returning Done here would silently lose the bumped entities.
    let entity_id = Uuid::new_v4();
    let timestamp = ts(1000);
    let last_hit = make_tagged_hit(entity_id, Some(timestamp), SearchSource::Content);

    let result = compute_next_cursor(
        &SearchCursorOption::Done,
        5,  // included_count
        10, // original_count (more than included — truncated in merge)
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    match result {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, got_ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, entity_id);
            assert_eq!(got_ts, timestamp);
        }
        _ => panic!("Expected NotDone with cursor, got {:?}", result),
    }
}

/// A merge that cuts a page short after a channel message resumes after that
/// message, not after every message of its channel in the same millisecond.
#[test]
fn a_cursor_from_a_cut_page_carries_its_last_message() {
    let channel = Uuid::new_v4();
    let message = Uuid::new_v4();
    let mut last_hit = make_tagged_hit(channel, Some(ts(1000)), SearchSource::Content);
    last_hit.hit.entity_type = SearchEntityType::Channels;
    last_hit.hit.goto = Some(SearchGotoContent::Channels(SearchGotoChannel {
        channel_message_id: message,
        thread_id: None,
        sender_id: "macro|sender@example.com".to_string(),
        created_at: ts(1000),
        updated_at: ts(1000),
    }));

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(None),
        3,
        5,
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    let SearchCursorOption::NotDone(Some(cursor)) = result else {
        panic!("Expected NotDone with cursor, got {result:?}");
    };
    assert_eq!(
        cursor.search_after(),
        vec![
            serde_json::json!(ts(1000).timestamp_millis()),
            serde_json::json!(channel.to_string()),
            serde_json::json!(message.to_string()),
        ]
    );
}

#[test]
fn test_compute_next_cursor_excluded_results_with_included_generates_cursor() {
    // When some results were excluded (included < original) and we have included results,
    // generate cursor from the last included hit
    let entity_id = Uuid::new_v4();
    let timestamp = ts(1000);
    let last_hit = make_tagged_hit(entity_id, Some(timestamp), SearchSource::Content);

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(None), // search says not done
        3,                                  // included_count
        5,                                  // original_count (more results were fetched)
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    match result {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, entity_id);
            assert_eq!(ts, timestamp);
        }
        _ => panic!("Expected NotDone with cursor, got {:?}", result),
    }
}

#[test]
fn test_compute_next_cursor_search_has_more_with_included_generates_cursor() {
    // When search indicates more results (has_more) and we have included results,
    // generate cursor from the last included hit
    let entity_id = Uuid::new_v4();
    let timestamp = ts(2000);
    let last_hit = make_tagged_hit(entity_id, Some(timestamp), SearchSource::ChatName);

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id: Uuid::new_v4(),
            updated_at: ts(500),
            hit_id: None,
        })), // search has more
        5, // included_count
        5, // original_count (all included)
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    match result {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, entity_id);
            assert_eq!(ts, timestamp);
        }
        _ => panic!("Expected NotDone with cursor, got {:?}", result),
    }
}

#[test]
fn test_compute_next_cursor_excluded_results_no_included_carries_forward() {
    // When results were excluded but none were included in final page,
    // carry forward the original cursor
    let original_entity_id = Uuid::new_v4();
    let original_timestamp = ts(500);
    let original_cursor = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: original_entity_id,
        updated_at: original_timestamp,
        hit_id: None,
    }));

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(None), // search not done
        0,                                  // included_count (none included)
        5,                                  // original_count (had results)
        None,                               // no last hit
        &original_cursor,
    );

    match result {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, original_entity_id);
            assert_eq!(ts, original_timestamp);
        }
        _ => panic!("Expected original cursor carried forward, got {:?}", result),
    }
}

#[test]
fn test_compute_next_cursor_all_included_search_done_returns_done() {
    // When all results were included and search indicates it's done,
    // return Done
    let result = compute_next_cursor(
        &SearchCursorOption::Done, // search is done
        5,                         // included_count
        5,                         // original_count (all included)
        Some(&make_tagged_hit(
            Uuid::new_v4(),
            Some(ts(1000)),
            SearchSource::Content,
        )),
        &SearchCursorOption::NotDone(None),
    );

    assert!(result.is_done());
}

#[test]
fn test_compute_next_cursor_all_included_but_search_not_done_continues() {
    // When all fetched results were included but search indicates more exist,
    // generate cursor from last included (search may have more pages)
    let entity_id = Uuid::new_v4();
    let timestamp = ts(1000);
    let last_hit = make_tagged_hit(entity_id, Some(timestamp), SearchSource::Content);

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(None), // search says not done (more exists)
        5,                                  // included_count
        5,                                  // original_count (all fetched were included)
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    // Since search says not done, we should continue pagination
    match result {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, entity_id);
            assert_eq!(ts, timestamp);
        }
        _ => panic!("Expected NotDone with cursor, got {:?}", result),
    }
}

/// A page that ends on a hit without a time resumes after it, at the 0 its
/// search sorts it at, rather than starting the source over from the top.
#[test]
fn test_compute_next_cursor_hit_without_timestamp_resumes_after_it() {
    let entity_id = Uuid::new_v4();
    let last_hit = make_tagged_hit(entity_id, None, SearchSource::Content);

    let result = compute_next_cursor(
        &SearchCursorOption::NotDone(None),
        3,
        5,
        Some(&last_hit),
        &SearchCursorOption::NotDone(None),
    );

    match result {
        SearchCursorOption::NotDone(Some(cursor)) => assert_eq!(
            cursor.as_updated_at(),
            Some((entity_id, chrono::DateTime::UNIX_EPOCH))
        ),
        _ => panic!("Expected a cursor at time 0, got {:?}", result),
    }
}

// ==================== Tests for merge_page ====================

#[test]
fn merge_page_budgets_entities_and_keeps_a_documents_chunks_together() {
    let e1 = Uuid::from_u128(1);
    let e2 = Uuid::from_u128(2);
    let e3 = Uuid::from_u128(3);
    // e1 contributes three matching chunks, which share its time; the budget
    // is two entities.
    let combined = vec![
        make_tagged_hit(e1, Some(ts(3000)), SearchSource::Content),
        make_tagged_hit(e1, Some(ts(3000)), SearchSource::Content),
        make_tagged_hit(e1, Some(ts(3000)), SearchSource::Content),
        make_tagged_hit(e2, Some(ts(2000)), SearchSource::Content),
        make_tagged_hit(e3, Some(ts(1000)), SearchSource::Content),
    ];

    let page: Vec<Uuid> = merge_page(combined, 2)
        .iter()
        .map(|t| t.hit.entity_id)
        .collect();

    assert_eq!(page, vec![e1, e1, e1, e2]);
}

/// A channel's later message waits for the next page rather than jump a
/// result that was cut: its cursor would then pass the cut result for good.
#[test]
fn merge_page_ends_at_the_first_entity_that_does_not_fit() {
    let c = Uuid::from_u128(1);
    let d = Uuid::from_u128(2);
    let e = Uuid::from_u128(3);
    let combined = vec![
        make_tagged_hit(c, Some(ts(10)), SearchSource::Content),
        make_tagged_hit(d, Some(ts(9)), SearchSource::Content),
        make_tagged_hit(e, Some(ts(8)), SearchSource::ChatName),
        make_tagged_hit(c, Some(ts(7)), SearchSource::Content),
    ];

    let page: Vec<Uuid> = merge_page(combined, 2)
        .iter()
        .map(|t| t.hit.entity_id)
        .collect();

    assert_eq!(page, vec![c, d]);
}

/// Results of one time keep the order their own search gave them, so a
/// source's last hit on the page is the last its own order reached.
#[test]
fn merge_page_keeps_each_sources_order_among_ties() {
    let low = Uuid::from_u128(1);
    let high = Uuid::from_u128(2);
    // Content sorts ties by entity id ascending, the name searches descending.
    let combined = vec![
        make_tagged_hit(high, Some(ts(5)), SearchSource::ChatName),
        make_tagged_hit(low, Some(ts(5)), SearchSource::ChatName),
        make_tagged_hit(low, Some(ts(5)), SearchSource::Content),
        make_tagged_hit(high, Some(ts(5)), SearchSource::Content),
    ];

    let page: Vec<(SearchSource, Uuid)> = merge_page(combined, 10)
        .iter()
        .map(|t| (t.source, t.hit.entity_id))
        .collect();

    assert_eq!(
        page,
        vec![
            (SearchSource::ChatName, high),
            (SearchSource::ChatName, low),
            (SearchSource::Content, low),
            (SearchSource::Content, high),
        ]
    );
}

/// A hit without a time and one at time 0 tie, as content's search sorts
/// them, so they keep the order it gave them.
#[test]
fn merge_page_ties_a_missing_time_with_time_zero() {
    let untimed = Uuid::from_u128(1);
    let at_zero = Uuid::from_u128(2);
    let combined = vec![
        make_tagged_hit(untimed, None, SearchSource::Content),
        make_tagged_hit(
            at_zero,
            Some(chrono::DateTime::UNIX_EPOCH),
            SearchSource::Content,
        ),
    ];

    let page: Vec<Uuid> = merge_page(combined, 10)
        .iter()
        .map(|t| t.hit.entity_id)
        .collect();

    assert_eq!(page, vec![untimed, at_zero]);
}

// ==================== Tests for find_last_of_source ====================

#[test]
fn test_find_last_of_source_finds_correct_source() {
    let doc_id = Uuid::new_v4();
    let chat_id = Uuid::new_v4();
    let doc2_id = Uuid::new_v4();

    let results = vec![
        make_tagged_hit(doc_id, Some(ts(1000)), SearchSource::Content),
        make_tagged_hit(chat_id, Some(ts(2000)), SearchSource::ChatName),
        make_tagged_hit(doc2_id, Some(ts(3000)), SearchSource::Content),
    ];

    let last_doc = find_last_of_source(&results, SearchSource::Content);
    assert!(last_doc.is_some());
    assert_eq!(last_doc.unwrap().hit.entity_id, doc2_id);

    let last_chat = find_last_of_source(&results, SearchSource::ChatName);
    assert!(last_chat.is_some());
    assert_eq!(last_chat.unwrap().hit.entity_id, chat_id);
}

#[test]
fn test_find_last_of_source_returns_none_when_not_found() {
    let results = vec![
        make_tagged_hit(Uuid::new_v4(), Some(ts(1000)), SearchSource::ChatName),
        make_tagged_hit(Uuid::new_v4(), Some(ts(2000)), SearchSource::ChatName),
    ];

    let last_email = find_last_of_source(&results, SearchSource::Content);
    assert!(last_email.is_none());
}

#[test]
fn test_find_last_of_source_empty_results() {
    let results: Vec<TaggedSearchHit> = vec![];
    let result = find_last_of_source(&results, SearchSource::Content);
    assert!(result.is_none());
}

// ==================== Tests for cursor_from_tagged ====================

#[test]
fn test_cursor_from_tagged_with_timestamp() {
    let entity_id = Uuid::new_v4();
    let timestamp = ts(1000);
    let hit = make_tagged_hit(entity_id, Some(timestamp), SearchSource::Content);

    let cursor = cursor_from_tagged(&hit);
    let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
    assert_eq!(id, entity_id);
    assert_eq!(ts, timestamp);
}

/// A hit without a time sorts at 0 in its search, so a page that ends on it
/// resumes there instead of starting over from the top.
#[test]
fn test_cursor_from_tagged_without_timestamp_resumes_at_time_zero() {
    let entity_id = Uuid::new_v4();
    let hit = make_tagged_hit(entity_id, None, SearchSource::Content);

    let cursor = cursor_from_tagged(&hit);
    assert_eq!(
        cursor.as_updated_at(),
        Some((entity_id, chrono::DateTime::UNIX_EPOCH))
    );
}

// ==================== Integration-style tests ====================

#[test]
fn test_cursor_logic_pagination_scenario() {
    // Simulate a pagination scenario where:
    // - Search returned 10 content entities
    // - Only 3 made it into the final page (others had newer timestamps from other sources)
    // - The cursor should point to the last included content entity

    let content_ids: Vec<Uuid> = (0..10).map(|_| Uuid::new_v4()).collect();
    let timestamps: Vec<chrono::DateTime<Utc>> = (0..10).map(|i| ts(1000 + i * 100)).collect();

    // Create the final tagged results (simulating merged & sorted output)
    let final_tagged: Vec<TaggedSearchHit> = vec![
        make_tagged_hit(Uuid::new_v4(), Some(ts(5000)), SearchSource::ChatName),
        make_tagged_hit(content_ids[9], Some(timestamps[9]), SearchSource::Content),
        make_tagged_hit(Uuid::new_v4(), Some(ts(4000)), SearchSource::CrmCompany),
        make_tagged_hit(content_ids[8], Some(timestamps[8]), SearchSource::Content),
        make_tagged_hit(content_ids[7], Some(timestamps[7]), SearchSource::Content),
    ];

    let content_next_cursor = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: content_ids[6],
        updated_at: timestamps[6],
        hit_id: None,
    }));

    let included_content = final_tagged
        .iter()
        .filter(|h| h.source == SearchSource::Content)
        .count();
    let content_count = 10; // Original fetch returned 10

    let new_content_cursor = compute_next_cursor(
        &content_next_cursor,
        included_content,
        content_count,
        find_last_of_source(&final_tagged, SearchSource::Content),
        &SearchCursorOption::NotDone(None),
    );

    // Should generate cursor from last included content entity (content_ids[7])
    match new_content_cursor {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, ts) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, content_ids[7]);
            assert_eq!(ts, timestamps[7]);
        }
        _ => panic!(
            "Expected cursor from last included content entity, got {:?}",
            new_content_cursor
        ),
    }
}

#[test]
fn test_cursor_logic_source_exhausted_scenario() {
    // Simulate when a source is exhausted (returned fewer than requested)
    // - Search returned 3 content entities (less than page_size of 10)
    // - All 3 made it into the final page
    // - Cursor should be Done since source is exhausted

    let final_tagged: Vec<TaggedSearchHit> = vec![
        make_tagged_hit(Uuid::new_v4(), Some(ts(3000)), SearchSource::Content),
        make_tagged_hit(Uuid::new_v4(), Some(ts(2000)), SearchSource::Content),
        make_tagged_hit(Uuid::new_v4(), Some(ts(1000)), SearchSource::Content),
    ];

    let content_next_cursor = SearchCursorOption::Done; // Search says done

    let new_content_cursor = compute_next_cursor(
        &content_next_cursor,
        3, // all included
        3, // all returned
        find_last_of_source(&final_tagged, SearchSource::Content),
        &SearchCursorOption::NotDone(None),
    );

    assert!(new_content_cursor.is_done());
}

// ==================== CRM source cursor scenarios ====================

#[test]
fn test_cursor_logic_crm_starved_preserves_cursor() {
    // The regression-prone case for the newly-added CRM source: CRM returned
    // a page of hits and reported more available, but the global merge/sort
    // put only newer non-CRM hits on this page. The CRM cursor must be carried
    // forward unchanged — advancing it (or marking it Done) would skip the CRM
    // hits that never made it onto a page. This mirrors the exact arguments
    // `perform_unified_search` passes for the CRM source.
    let incoming_crm_id = Uuid::new_v4();
    let incoming_crm_ts = ts(500);
    let incoming_crm_cursor = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: incoming_crm_id,
        updated_at: incoming_crm_ts,
        hit_id: None,
    }));

    // Final page: all non-CRM (CRM starved out by newer doc/chat hits).
    let final_tagged: Vec<TaggedSearchHit> = vec![
        make_tagged_hit(Uuid::new_v4(), Some(ts(9000)), SearchSource::Content),
        make_tagged_hit(Uuid::new_v4(), Some(ts(8000)), SearchSource::ChatName),
    ];

    // CRM returned hits this round and reported more available.
    let crm_next_cursor = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::new_v4(),
        updated_at: ts(100),
        hit_id: None,
    }));
    let included_crm = final_tagged
        .iter()
        .filter(|h| h.source == SearchSource::CrmCompany)
        .count();
    assert_eq!(included_crm, 0, "precondition: no CRM hit made the page");

    let new_crm_cursor = compute_next_cursor(
        &crm_next_cursor,
        included_crm,
        5, // CRM originally returned a full page of hits
        find_last_of_source(&final_tagged, SearchSource::CrmCompany),
        &incoming_crm_cursor,
    );

    match new_crm_cursor {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, t) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, incoming_crm_id, "CRM cursor must not advance");
            assert_eq!(t, incoming_crm_ts, "CRM cursor must not advance");
        }
        other => panic!(
            "expected the incoming CRM cursor preserved, got {:?}",
            other
        ),
    }
}

#[test]
fn test_cursor_logic_crm_included_advances_cursor() {
    // The companion case: when a CRM hit does make the page, the CRM cursor
    // advances to the last included CRM hit (keyset position for the next page).
    let crm_id = Uuid::new_v4();
    let crm_ts = ts(7000);
    let final_tagged: Vec<TaggedSearchHit> = vec![
        make_tagged_hit(Uuid::new_v4(), Some(ts(9000)), SearchSource::Content),
        make_tagged_hit(crm_id, Some(crm_ts), SearchSource::CrmCompany),
    ];

    let crm_next_cursor = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::new_v4(),
        updated_at: ts(100),
        hit_id: None,
    }));
    let included_crm = final_tagged
        .iter()
        .filter(|h| h.source == SearchSource::CrmCompany)
        .count();

    let new_crm_cursor = compute_next_cursor(
        &crm_next_cursor,
        included_crm,
        5,
        find_last_of_source(&final_tagged, SearchSource::CrmCompany),
        &SearchCursorOption::NotDone(None),
    );

    match new_crm_cursor {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (id, t) = cursor.as_updated_at().expect("expected UpdatedAt cursor");
            assert_eq!(id, crm_id);
            assert_eq!(t, crm_ts);
        }
        other => panic!(
            "expected cursor at the last included CRM hit, got {:?}",
            other
        ),
    }
}

#[test]
fn enforce_term_limits_accepts_at_max() {
    let terms: Vec<String> = (0..MAX_SEARCH_TERMS).map(|i| format!("t{i}")).collect();
    let out = enforce_term_limits(terms.clone()).expect("at-limit term count should pass");
    assert_eq!(out, terms);
}

#[test]
fn enforce_term_limits_rejects_over_max() {
    let terms: Vec<String> = (0..=MAX_SEARCH_TERMS).map(|i| format!("t{i}")).collect();
    assert_eq!(terms.len(), MAX_SEARCH_TERMS + 1);
    assert!(matches!(enforce_term_limits(terms), Err(TooManyTerms)));
}

#[test]
fn enforce_term_limits_truncates_long_term() {
    let long = "a".repeat(MAX_TERM_CHARS + 25);
    let out = enforce_term_limits(vec![long]).expect("single term is under the count cap");
    assert_eq!(out[0].chars().count(), MAX_TERM_CHARS);
}

#[test]
fn enforce_term_limits_leaves_short_terms_untouched() {
    let terms = vec!["hello".to_string(), "world".to_string()];
    let out = enforce_term_limits(terms.clone()).expect("short terms pass");
    assert_eq!(out, terms);
}

#[test]
fn enforce_term_limits_truncates_on_char_boundary() {
    let long = "é".repeat(MAX_TERM_CHARS + 10);
    let out = enforce_term_limits(vec![long]).expect("single term is under the count cap");
    assert_eq!(out[0].chars().count(), MAX_TERM_CHARS);
}

/// The flag is the only thing keeping calendar events out of a deployed
/// environment's search results, so the override direction matters: a request
/// that asks for them must still get nothing while the flag is off.
#[test]
fn the_calendar_flag_overrides_what_the_request_asked_for() {
    assert!(
        calendar_events_searchable(true, true),
        "requested and enabled is the only combination that searches calendar"
    );
    assert!(
        !calendar_events_searchable(true, false),
        "an explicit request must not defeat a disabled environment"
    );
    assert!(
        !calendar_events_searchable(false, true),
        "an enabled environment must still honour a NIL-excluded request"
    );
    assert!(!calendar_events_searchable(false, false));
}

// ============ Tests for read_until_page_kept (email thread states) ============

/// A mailbox of `total` email threads, newest first, one hit each.
fn mailbox(total: u128) -> Vec<SearchHit> {
    (0..total)
        .map(|n| SearchHit {
            entity_id: Uuid::from_u128(n + 1),
            entity_type: SearchEntityType::Emails,
            updated_at: Some(ts(1_000_000 - n as i64)),
            score: None,
            highlight: Highlight::default(),
            goto: None,
        })
        .collect()
}

/// Pages through `hits` the way OpenSearch does: `page_size` hits after the
/// cursor's anchor, and a cursor on the last one while more remain.
fn page_after(
    hits: &[SearchHit],
    cursor: &SearchCursorOption,
    page_size: usize,
) -> (Vec<SearchHit>, SearchCursorOption) {
    let start = match cursor {
        SearchCursorOption::NotDone(Some(cursor)) => {
            let (anchor, _) = cursor.as_updated_at().unwrap();
            hits.iter().position(|hit| hit.entity_id == anchor).unwrap() + 1
        }
        _ => 0,
    };
    let page: Vec<SearchHit> = hits.iter().skip(start).take(page_size).cloned().collect();
    let more = start + page.len() < hits.len();
    let cursor = match page.last() {
        Some(last) if more => SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id: last.entity_id,
            updated_at: last.updated_at.unwrap(),
            hit_id: None,
        })),
        _ => SearchCursorOption::Done,
    };
    (page, cursor)
}

fn anchor(cursor: &SearchCursorOption) -> Uuid {
    match cursor {
        SearchCursorOption::NotDone(Some(cursor)) => cursor.as_updated_at().unwrap().0,
        other => panic!("expected a cursor, got {other:?}"),
    }
}

fn page_args(page_size: u32) -> UnifiedSearchArgs {
    UnifiedSearchArgs {
        page_size,
        ..Default::default()
    }
}

async fn read_with_matching(
    hits: &[SearchHit],
    page_size: u32,
    matches: impl Fn(Uuid) -> bool,
    cursor: SearchCursorOption,
) -> (ContentHits, StateCheckRounds) {
    let mut args = page_args(page_size);
    args.cursor = cursor;
    read_until_page_kept::<_, _, _, _, std::convert::Infallible>(
        args,
        |args| std::future::ready(Ok(page_after(hits, &args.cursor, args.page_size as usize))),
        |ids: Vec<Uuid>| {
            std::future::ready(Ok(ids.into_iter().filter(|id| matches(*id)).collect()))
        },
    )
    .await
    .unwrap()
}

fn ids(content: &ContentHits) -> Vec<u128> {
    content
        .hits
        .iter()
        .map(|hit| hit.entity_id.as_u128())
        .collect()
}

#[tokio::test]
async fn matching_threads_behind_a_first_page_that_all_fails_are_returned() {
    // The first 100 hits fail the filter; the matching threads come after.
    let hits = mailbox(400);
    let matches = |id: Uuid| id.as_u128() > 100 && id.as_u128().is_multiple_of(2);

    let (content, rounds) =
        read_with_matching(&hits, 100, matches, SearchCursorOption::NotDone(None)).await;

    assert_eq!(content.hits.len(), 100);
    assert_eq!(ids(&content)[0], 102);
    assert_eq!(*ids(&content).last().unwrap(), 300);
    assert!(content.hits.iter().all(|hit| matches(hit.entity_id)));
    assert_eq!(rounds.rounds, 3);
    assert!(!rounds.bound_reached);
    // The next page starts after the last hit read, past the ones dropped.
    assert_eq!(anchor(&content.cursor).as_u128(), 300);
}

#[tokio::test]
async fn a_short_mailbox_ends_with_what_matched() {
    let hits = mailbox(150);
    let matches = |id: Uuid| id.as_u128() > 140;

    let (content, rounds) =
        read_with_matching(&hits, 100, matches, SearchCursorOption::NotDone(None)).await;

    assert_eq!(ids(&content), (141..=150).collect::<Vec<_>>());
    assert!(content.cursor.is_done());
    assert_eq!(rounds.rounds, 2);
    assert!(!rounds.bound_reached);
}

#[tokio::test]
async fn reading_stops_at_the_bound_and_resumes_past_every_hit_read() {
    // One match, far beyond what one request reads.
    let page_size = 100u128;
    let read_per_request = page_size * u128::from(MAX_EMAIL_STATE_ROUNDS);
    let hits = mailbox(read_per_request * 3);
    let target = read_per_request * 2 + 7;
    let matches = |id: Uuid| id.as_u128() == target;

    let (first, rounds) =
        read_with_matching(&hits, 100, matches, SearchCursorOption::NotDone(None)).await;

    assert!(first.hits.is_empty());
    assert_eq!(rounds.rounds, MAX_EMAIL_STATE_ROUNDS);
    assert!(rounds.bound_reached);
    assert_eq!(rounds.threads_checked, read_per_request as usize);

    // Each request moves the cursor a full bound on, so the match is reached.
    let (second, _) = read_with_matching(&hits, 100, matches, first.cursor).await;
    assert!(second.hits.is_empty());
    let (third, rounds) = read_with_matching(&hits, 100, matches, second.cursor).await;
    assert_eq!(ids(&third), vec![target]);
    assert!(third.cursor.is_done());
    assert!(!rounds.bound_reached);
}

#[tokio::test]
async fn other_entity_types_are_kept_without_a_check() {
    let mut hits = mailbox(10);
    hits[3].entity_type = SearchEntityType::Documents;
    let checked = std::sync::Mutex::new(Vec::new());

    let (content, _) = read_until_page_kept::<_, _, _, _, std::convert::Infallible>(
        page_args(100),
        |args| std::future::ready(Ok(page_after(&hits, &args.cursor, args.page_size as usize))),
        |ids: Vec<Uuid>| {
            checked.lock().unwrap().extend(ids);
            std::future::ready(Ok(HashSet::new()))
        },
    )
    .await
    .unwrap();

    assert_eq!(ids(&content), vec![4]);
    assert!(!checked.lock().unwrap().contains(&Uuid::from_u128(4)));
}

#[test]
fn a_checked_page_that_kept_nothing_still_moves_on() {
    let read_past = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::from_u128(500),
        updated_at: ts(500),
        hit_id: None,
    }));
    let original = SearchCursorOption::NotDone(None);

    let next = next_content_cursor(true, &read_past, 0, 0, None, &original);

    assert_eq!(anchor(&next), Uuid::from_u128(500));
}

#[test]
fn a_checked_page_resumes_after_the_last_hit_read_not_the_last_kept() {
    let read_past = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::from_u128(500),
        updated_at: ts(500),
        hit_id: None,
    }));
    let last_kept = make_tagged_hit(Uuid::from_u128(20), Some(ts(980)), SearchSource::Content);

    let next = next_content_cursor(
        true,
        &read_past,
        3,
        3,
        Some(&last_kept),
        &SearchCursorOption::NotDone(None),
    );

    assert_eq!(anchor(&next), Uuid::from_u128(500));
}

#[test]
fn a_checked_page_truncated_by_the_merge_resumes_after_the_last_hit_shown() {
    let read_past = SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: Uuid::from_u128(500),
        updated_at: ts(500),
        hit_id: None,
    }));
    let last_kept = make_tagged_hit(Uuid::from_u128(20), Some(ts(980)), SearchSource::Content);

    let next = next_content_cursor(
        true,
        &read_past,
        2,
        3,
        Some(&last_kept),
        &SearchCursorOption::NotDone(None),
    );

    assert_eq!(anchor(&next), Uuid::from_u128(20));
}

#[tokio::test]
async fn a_checked_page_counts_hits_as_an_unfiltered_page_does() {
    // Two messages per thread: a page of 100 hits holds 50 threads.
    let hits: Vec<SearchHit> = mailbox(400)
        .into_iter()
        .map(|mut hit| {
            hit.entity_id = Uuid::from_u128(hit.entity_id.as_u128().div_ceil(2));
            hit
        })
        .collect();

    let (content, rounds) =
        read_with_matching(&hits, 100, |_| true, SearchCursorOption::NotDone(None)).await;

    assert_eq!(content.hits.len(), 100);
    assert_eq!(rounds.rounds, 1);
}

// ==================== Tests for merge_unified_page ====================

/// A page takes the newest entities across sources, and a content source cut
/// short by the budget resumes after its last kept hit.
#[test]
fn merge_unified_page_keeps_the_newest_entities_and_resumes_the_cut_source() {
    let chat = Uuid::from_u128(1);
    let document = Uuid::from_u128(2);
    let older_document = Uuid::from_u128(3);
    let hit = |id, secs| make_tagged_hit(id, Some(ts(secs)), SearchSource::Content).hit;

    let (hits, next_cursor) = merge_unified_page(
        SourcePages {
            chat_names: SourcePage {
                hits: vec![hit(chat, 3000)],
                next: SearchCursorOption::Done,
            },
            channel_names: SourcePage::done(),
            content: ContentHits {
                hits: vec![
                    hit(document, 2000),
                    hit(document, 2000),
                    hit(older_document, 1000),
                ],
                cursor: SearchCursorOption::Done,
                email_states_checked: false,
                bound: None,
            },
            crm_companies: SourcePage::done(),
        },
        &PageCursors::default(),
        2,
        None,
        Some(1_763_000_000_000),
    );

    assert_eq!(
        hits.iter().map(|hit| hit.entity_id).collect::<Vec<_>>(),
        vec![chat, document, document]
    );
    let cursor =
        SearchCursor::decode(&next_cursor.expect("the older document is left")).expect("decodes");
    assert!(cursor.chat_name_cursor.is_done());
    let SearchCursorOption::NotDone(Some(content)) = cursor.content_cursor else {
        panic!("content resumes after its last kept hit");
    };
    assert_eq!(content.as_updated_at(), Some((document, ts(2000))));
    assert_eq!(
        cursor.query_time_millis,
        Some(1_763_000_000_000),
        "a later page reads relative dates against the first page's moment"
    );
}

/// Once every source is done and kept whole there is no next page.
#[test]
fn merge_unified_page_has_no_next_cursor_when_every_source_is_done() {
    let (hits, next_cursor) = merge_unified_page(
        SourcePages {
            chat_names: SourcePage::done(),
            channel_names: SourcePage::done(),
            content: ContentHits {
                hits: vec![],
                cursor: SearchCursorOption::Done,
                email_states_checked: false,
                bound: None,
            },
            crm_companies: SourcePage::done(),
        },
        &PageCursors::default(),
        10,
        Some(CursorTermMatching::Dynamic),
        None,
    );

    assert!(hits.is_empty());
    assert_eq!(next_cursor, None);
}

/// A content source bounded by a narrowed sender's window ends the page at
/// the bound for every source, and content resumes at the bound.
#[test]
fn a_content_bound_cuts_every_source_and_content_resumes_there() {
    let newer_chat = Uuid::from_u128(1);
    let thread = Uuid::from_u128(2);
    let older_chat = Uuid::from_u128(3);
    let hit = |id, secs| make_tagged_hit(id, Some(ts(secs)), SearchSource::Content).hit;

    let (hits, next_cursor) = merge_unified_page(
        SourcePages {
            chat_names: SourcePage {
                hits: vec![hit(newer_chat, 3000), hit(older_chat, 1000)],
                next: SearchCursorOption::Done,
            },
            channel_names: SourcePage::done(),
            content: ContentHits {
                hits: vec![hit(thread, 2000)],
                cursor: SearchCursorOption::NotDone(Some(bound_cursor(ts(1500)))),
                email_states_checked: false,
                bound: Some(ts(1500)),
            },
            crm_companies: SourcePage::done(),
        },
        &PageCursors::default(),
        10,
        None,
        None,
    );

    assert_eq!(
        hits.iter().map(|hit| hit.entity_id).collect::<Vec<_>>(),
        vec![newer_chat, thread],
        "the chat older than the bound waits for content past it"
    );
    let cursor = SearchCursor::decode(&next_cursor.expect("content goes on past the bound"))
        .expect("decodes");
    let SearchCursorOption::NotDone(Some(chats)) = cursor.chat_name_cursor else {
        panic!("chats resume after the newer chat");
    };
    assert_eq!(chats.as_updated_at(), Some((newer_chat, ts(3000))));
    let SearchCursorOption::NotDone(Some(content)) = cursor.content_cursor else {
        panic!("content resumes at the bound");
    };
    assert_eq!(content.as_updated_at(), Some((Uuid::nil(), ts(1500))));
}

/// A bounded content source the page budget cuts before the bound resumes
/// after its last kept hit, as any cut source does; a hit at the bound itself
/// waits for the next page.
#[test]
fn a_bounded_content_source_cut_by_the_budget_resumes_after_its_last_hit() {
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let at_bound = Uuid::from_u128(3);
    let hit = |id, secs| make_tagged_hit(id, Some(ts(secs)), SearchSource::Content).hit;

    let (hits, next_cursor) = merge_unified_page(
        SourcePages {
            chat_names: SourcePage::done(),
            channel_names: SourcePage::done(),
            content: ContentHits {
                hits: vec![hit(first, 3000), hit(second, 2000), hit(at_bound, 1500)],
                cursor: SearchCursorOption::NotDone(Some(bound_cursor(ts(1500)))),
                email_states_checked: false,
                bound: Some(ts(1500)),
            },
            crm_companies: SourcePage::done(),
        },
        &PageCursors::default(),
        1,
        None,
        None,
    );

    assert_eq!(
        hits.iter().map(|hit| hit.entity_id).collect::<Vec<_>>(),
        vec![first]
    );
    let cursor = SearchCursor::decode(&next_cursor.expect("more content")).expect("decodes");
    let SearchCursorOption::NotDone(Some(content)) = cursor.content_cursor else {
        panic!("content resumes after its last kept hit");
    };
    assert_eq!(content.as_updated_at(), Some((first, ts(3000))));

    let (hits, _) = merge_unified_page(
        SourcePages {
            chat_names: SourcePage::done(),
            channel_names: SourcePage::done(),
            content: ContentHits {
                hits: vec![hit(first, 3000), hit(at_bound, 1500)],
                cursor: SearchCursorOption::NotDone(Some(bound_cursor(ts(1500)))),
                email_states_checked: false,
                bound: Some(ts(1500)),
            },
            crm_companies: SourcePage::done(),
        },
        &PageCursors::default(),
        10,
        None,
        None,
    );
    assert_eq!(
        hits.iter().map(|hit| hit.entity_id).collect::<Vec<_>>(),
        vec![first]
    );
}
