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
fn a_search_with_no_words_lists_messages_only_by_a_message_filter() {
    let unnarrowed = || {
        ChannelMessageQueryBuilder::new(vec![])
            .match_type("partial")
            .ids_only(true)
            .ids(vec!["channel1".to_string()])
    };
    // Channel ids and types choose channels, not messages: no word, no list.
    assert!(unnarrowed().build_bool_query().is_err());
    assert!(
        unnarrowed()
            .channel_types(vec!["public".to_string()])
            .build_bool_query()
            .is_err()
    );
    for narrowed in [
        unnarrowed().sender_ids(vec!["sender1".to_string()]),
        unnarrowed().mentions(vec!["user:macro|ada@example.com".to_string()]),
        unnarrowed().thread_ids(vec!["thread1".to_string()]),
        unnarrowed().created_between(Some(1), None),
        unnarrowed().created_between(None, Some(1)),
    ] {
        assert!(narrowed.build_bool_query().is_ok());
    }
}

#[test]
fn a_mention_and_date_search_with_no_words_filters_within_the_readable_channels()
-> anyhow::Result<()> {
    let builder = ChannelMessageQueryBuilder::new(vec![])
        .match_type("partial")
        .user_id("user123")
        .ids_only(true)
        .ids(vec!["channel1".to_string()])
        .mentions(vec!["user:macro|ada@example.com".to_string()])
        .channel_types(vec!["direct_message".to_string()])
        .created_between(Some(1_700_000_000_000), Some(1_700_086_400_000));

    let result = builder.build_bool_query()?;

    assert_eq!(
        result.build().to_json(),
        serde_json::json!({
            "bool": {
                "filter": [
                    {"terms": {"entity_id": ["channel1"]}},
                    {"term": {"_index": "channels"}},
                    {"terms": {"mentions": ["user:macro|ada@example.com"]}},
                    {"terms": {"channel_type": ["direct_message"]}},
                    {"script": {"script": {
                        "source": "doc['created_at_millis'].size() > 0 && doc['created_at_millis'].value.toInstant().toEpochMilli() >= params.after && doc['created_at_millis'].value.toInstant().toEpochMilli() < params.before",
                        "lang": "painless",
                        "params": {"after": 1_700_000_000_000_i64, "before": 1_700_086_400_000_i64}
                    }}}
                ]
            }
        })
    );
    Ok(())
}

#[test]
fn filters_narrow_a_word_search_and_never_replace_the_channel_allowlist() -> anyhow::Result<()> {
    // The caller's filters are ANDed beside the access filter: whatever they
    // name, a message outside the channels the caller reads never matches.
    let builder = ChannelMessageQueryBuilder::new(vec!["launch".to_string()])
        .match_type("exact")
        .user_id("user123")
        .ids_only(true)
        .ids(vec!["channel1".to_string()])
        .sender_ids(vec!["macro|ada@example.com".to_string()])
        .created_between(Some(5), None);

    let json = builder.build_bool_query()?.build().to_json();

    let filters = json["bool"]["filter"].as_array().expect("filters");
    assert_eq!(
        filters[0],
        serde_json::json!({"terms": {"entity_id": ["channel1"]}})
    );
    assert_eq!(
        filters[1],
        serde_json::json!({"term": {"_index": "channels"}})
    );
    assert!(json["bool"]["should"].is_null());
    assert_eq!(json["bool"]["must"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[test]
fn a_hit_names_the_users_it_mentions_once_each() {
    let mut source = channel_index(Some(1_700_000_000_000));
    source.mentions = vec![
        "user:macro|ada@example.com".to_string(),
        "document:0199".to_string(),
        "user:macro|bo@example.com".to_string(),
        "user:macro|ada@example.com".to_string(),
    ];

    let hit = channel_hit_to_search_hit(hit_for(source));

    let Some(SearchGotoContent::Channels(goto)) = hit.goto else {
        panic!("a message hit carries its goto");
    };
    assert_eq!(
        goto.mentioned_user_ids,
        vec!["macro|ada@example.com", "macro|bo@example.com"]
    );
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

    let alone = builder(vec![]).build_bool_query()?.build().to_json();
    assert!(alone["bool"]["must"].is_null(), "no word to match: {alone}");
    assert_eq!(alone["bool"]["must_not"], left_out);
    Ok(())
}
