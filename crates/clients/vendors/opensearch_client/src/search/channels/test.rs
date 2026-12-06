use super::*;
use crate::search::model::Hit;
use opensearch_query_builder::ToOpenSearchJson;

fn channel_index(updated_at_millis: Option<i64>) -> ChannelMessageIndex {
    let id = uuid::Uuid::new_v4();
    ChannelMessageIndex {
        entity_id: uuid::Uuid::new_v4(),
        channel_type: "team".to_string(),
        org_id: None,
        message_id: id,
        thread_id: id,
        sender_id: "macro|gab@macro.com".to_string(),
        mentions: vec![],
        created_at_millis: updated_at_millis,
        updated_at_millis,
    }
}

fn hit_for(source: ChannelMessageIndex) -> Hit<ChannelMessageIndex> {
    Hit {
        index: "channels_v2".to_string(),
        matched_queries: vec!["channels".to_string()],
        score: Some(1.0),
        source,
        highlight: None,
        inner_hits: None,
    }
}

/// A millisecond timestamp is preserved at full precision, and two hits in the
/// same second but different milliseconds sort distinctly by `updated_at`.
#[test]
fn millis_timestamps_are_distinct_within_a_second() {
    let earlier = channel_hit_to_search_hit(hit_for(channel_index(Some(1_700_000_000_123))));
    let later = channel_hit_to_search_hit(hit_for(channel_index(Some(1_700_000_000_456))));

    let earlier_ts = earlier.updated_at.expect("updated_at");
    let later_ts = later.updated_at.expect("updated_at");

    assert_eq!(earlier_ts.timestamp_millis(), 1_700_000_000_123);
    assert_eq!(later_ts.timestamp_millis(), 1_700_000_000_456);
    assert!(
        later_ts > earlier_ts,
        "sub-second ordering must be preserved"
    );
}

#[test]
fn author_only_match_without_highlight_keeps_message_and_thread_deep_links() {
    for thread in [None, Some(uuid::Uuid::now_v7())] {
        let mut source = channel_index(Some(1_700_000_000_123));
        let message_id = source.message_id;
        source.thread_id = thread.unwrap_or(message_id);
        let result = channel_hit_to_search_hit(hit_for(source));
        let Some(SearchGotoContent::Channels(goto)) = result.goto else {
            panic!("channel hit must retain a deep link without highlights");
        };
        assert_eq!(goto.channel_message_id, message_id);
        assert_eq!(goto.thread_id, thread);
        assert_eq!(goto.sender_id, "macro|gab@macro.com");
    }
}

#[test]
fn test_build_bool_query() -> anyhow::Result<()> {
    let builder = ChannelMessageQueryBuilder::new(vec!["test".to_string()])
        .match_type("exact")
        .page_size(20)
        .page(1)
        .user_id("user123")
        .collapse(true)
        .ids(vec!["id1".to_string(), "id2".to_string()])
        .thread_ids(vec!["thread1".to_string(), "thread2".to_string()])
        .mentions(vec!["mention1".to_string(), "mention2".to_string()])
        .sender_ids(vec!["sender1".to_string(), "sender2".to_string()]);

    let result = builder.build_bool_query()?;

    let expected = serde_json::json!({
        "bool": {
            "must": [
                {
                    "bool": {
                        "minimum_should_match": 1,
                        "should": [
                            {"bool": {"minimum_should_match": 1, "should": [
                                {"match_phrase": {"content": "test"}},
                                {"match_phrase": {"imported_author": "test"}},
                                {"match_phrase": {"links": "test"}}
                            ]}}
                        ]
                    }
                }
            ],
            "filter": [
                {
                    "bool": {
                        "minimum_should_match": 1,
                        "should": [
                            {"terms": {"entity_id": ["id1", "id2"]}},
                            {"term": {"sender_id": "user123"}}
                        ]
                    }
                },
                {"term": {"_index": "channels"}},
                {"terms": {"thread_id": ["thread1", "thread2"]}},
                {"terms": {"mentions": ["mention1", "mention2"]}},
                {"terms": {"sender_id": ["sender1", "sender2"]}}
            ]
        }
    });

    assert_eq!(result.build().to_json(), expected);

    Ok(())
}

#[test]
fn test_build_bool_query_multi_term_ands_inside_opensearch() -> anyhow::Result<()> {
    // Terms may match the body or author but must belong to the same message.
    // Quoted phrases like "foo bar" arrive here as a single token and use
    // the same `match_phrase` path.
    let builder = ChannelMessageQueryBuilder::new(vec!["foo".to_string(), "bar baz".to_string()])
        .match_type("exact")
        .user_id("user123")
        .ids(vec!["id1".to_string()]);

    let result = builder.build_bool_query()?;

    let expected = serde_json::json!({
        "bool": {
            "must": [
                {
                    "bool": {
                        "minimum_should_match": 1,
                        "should": [
                            {
                                "bool": {
                                    "must": [
                                        {"bool": {"minimum_should_match": 1, "should": [
                                            {"match_phrase": {"content": "foo"}},
                                            {"match_phrase": {"imported_author": "foo"}},
                                            {"match_phrase": {"links": "foo"}}
                                        ]}},
                                        {"bool": {"minimum_should_match": 1, "should": [
                                            {"match_phrase": {"content": "bar baz"}},
                                            {"match_phrase": {"imported_author": "bar baz"}},
                                            {"match_phrase": {"links": "bar baz"}}
                                        ]}}
                                    ]
                                }
                            }
                        ]
                    }
                }
            ],
            "filter": [
                {
                    "bool": {
                        "minimum_should_match": 1,
                        "should": [
                            { "terms": { "entity_id": ["id1"] } },
                            { "term": { "sender_id": "user123" } }
                        ]
                    }
                },
                { "term": { "_index": "channels" } }
            ]
        }
    });

    assert_eq!(result.build().to_json(), expected);

    Ok(())
}

/// A cursor goes back only to the order that made it: one from the other
/// order would send the wrong number of sort values, which OpenSearch refuses.
#[test]
fn a_cursor_from_the_other_order_starts_the_search_over() -> anyhow::Result<()> {
    let updated_at = SearchMethodCursor::UpdatedAt {
        entity_id: uuid::Uuid::from_u128(1),
        updated_at: chrono::DateTime::from_timestamp_millis(1_763_000_000_000)
            .ok_or_else(|| anyhow::anyhow!("a valid instant"))?,
        hit_id: Some(uuid::Uuid::from_u128(2)),
    };
    let thread = SearchMethodCursor::Thread {
        thread_id: uuid::Uuid::from_u128(3),
        message_id: uuid::Uuid::from_u128(4),
    };
    for (cursor, sort_mode, resumes) in [
        (&updated_at, ChannelSortMode::Message, true),
        (&updated_at, ChannelSortMode::Thread, false),
        (&thread, ChannelSortMode::Thread, true),
        (&thread, ChannelSortMode::Message, false),
    ] {
        let request = build_channel_search_request(&ChannelSearchArgs {
            user_id: "user123".to_string(),
            page_size: 20,
            match_type: "partial".to_string(),
            terms: vec!["budget".to_string()],
            channel_ids: vec!["channel1".to_string()],
            cursor: SearchCursorOption::NotDone(Some(cursor.clone())),
            sort_mode,
            ..Default::default()
        })?
        .to_json();

        match request.get("search_after") {
            Some(sent) => {
                assert!(resumes, "{sort_mode:?} sort sent {cursor:?}");
                assert_eq!(sent, &serde_json::json!(cursor.search_after()));
                assert_eq!(
                    sent.as_array().map(Vec::len),
                    request["sort"].as_array().map(Vec::len),
                    "as many values as sort keys"
                );
            }
            None => assert!(!resumes, "{sort_mode:?} sort dropped {cursor:?}"),
        }
    }
    Ok(())
}

#[test]
fn a_channel_search_of_a_sender_alone_lists_their_messages_in_its_channels() -> anyhow::Result<()> {
    let request = build_channel_search_request(&ChannelSearchArgs {
        user_id: "user123".to_string(),
        page_size: 20,
        match_type: "partial".to_string(),
        channel_ids: vec!["channel1".to_string()],
        sender_ids: vec!["sender1".to_string()],
        ..Default::default()
    })?
    .to_json();

    assert_eq!(
        request["query"],
        serde_json::json!({
            "bool": {
                "filter": [
                    {"terms": {"entity_id": ["channel1"]}},
                    {"term": {"_index": "channels"}},
                    {"terms": {"sender_id": ["sender1"]}}
                ]
            }
        })
    );
    Ok(())
}

#[test]
fn senders_alone_are_refused_unless_the_search_lists_them() {
    let sender = || {
        ChannelMessageQueryBuilder::new(vec![])
            .match_type("partial")
            .user_id("user123")
            .sender_ids(vec!["sender1".to_string()])
    };
    // Unified search builds the channel clause without the opt-in.
    assert!(sender().build_bool_query().is_err());
    assert!(sender().lists_senders_alone().build_bool_query().is_ok());
    let nobody = ChannelMessageQueryBuilder::new(vec![])
        .match_type("partial")
        .lists_senders_alone();
    assert!(nobody.build_bool_query().is_err());
}

#[test]
fn mentions_alone_list_the_messages_mentioning_them() -> anyhow::Result<()> {
    let mentioned = || {
        ChannelMessageQueryBuilder::new(vec![])
            .match_type("partial")
            .user_id("user123")
            .mentions(vec![
                "user:macro|ana@example.com".to_string(),
                "document:doc-1".to_string(),
            ])
    };
    // Unified search, which lists senders alone but not mentions, still
    // needs a word beside a mention.
    assert!(mentioned().build_bool_query().is_err());
    assert!(
        mentioned()
            .lists_senders_alone()
            .build_bool_query()
            .is_err()
    );
    let alone = mentioned()
        .lists_mentions_alone()
        .build_bool_query()?
        .build()
        .to_json();
    assert!(alone["bool"]["must"].is_null(), "no word to match: {alone}");
    let filters = alone["bool"]["filter"].to_string();
    assert!(
        filters.contains("\"mentions\"") && filters.contains("document:doc-1"),
        "filters by the mentions: {alone}"
    );
    Ok(())
}

#[test]
fn a_sender_left_out_drops_their_messages_and_alone_lists_everyone_elses() -> anyhow::Result<()> {
    let left_out = serde_json::json!([{"terms": {"sender_id": ["macro|ana@example.com"]}}]);
    let builder = |terms: Vec<String>| {
        ChannelMessageQueryBuilder::new(terms)
            .match_type("partial")
            .user_id("user123")
            .excluded_sender_ids(vec!["macro|ana@example.com".to_string()])
    };

    let json = builder(vec!["launch".to_string()])
        .build_bool_query()?
        .build()
        .to_json();
    assert_eq!(json["bool"]["must_not"], left_out);
    assert!(
        json["bool"]["must"].is_array(),
        "the word still has to match"
    );

    assert!(
        builder(vec![]).build_bool_query().is_err(),
        "with no word, only a search that lists senders alone"
    );
    let alone = builder(vec![])
        .lists_senders_alone()
        .build_bool_query()?
        .build()
        .to_json();
    assert!(alone["bool"]["must"].is_null(), "no word to match: {alone}");
    assert_eq!(alone["bool"]["must_not"], left_out);
    Ok(())
}
