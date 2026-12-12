use super::*;

fn string_record(fields: &[(&str, &str)]) -> Record {
    Record {
        fields: fields
            .iter()
            .map(|(key, value)| ((*key).into(), CacheValue::String((*value).into())))
            .collect(),
    }
}

#[test]
fn only_directory_contacts_prove_person_membership() {
    for typename in ["GraphqlUser", "User", "GraphqlContact"] {
        let mut record = string_record(&[
            ("__typename", typename),
            ("name", "  CAFÉ   Person "),
            ("email", "PERSON@example.com"),
            ("userId", "macro|person@example.com"),
        ]);
        let key = EntityKey::entity(typename, &["viewer-scoped-record"]);
        let documents = project_search_documents(&key, &record);
        if typename != "GraphqlContact" {
            assert!(
                documents.is_empty(),
                "a profile alone is not directory membership"
            );
            continue;
        }
        assert_eq!(documents[0].bucket, "person");
        assert_eq!(documents[0].search_text, "café person | person@example.com");
        assert_eq!(
            documents[0].timestamp_ms, 0,
            "relationship recency is not DM activity"
        );
        record.fields.insert("name".into(), CacheValue::Null);
        assert_eq!(
            project_search_documents(&key, &record)[0].search_text,
            "person | person@example.com"
        );
    }
}

#[test]
fn projects_quick_access_document_without_decoding_other_records() {
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupDocument"),
        ("documentName", "  Quarterly   Plan "),
        ("fileType", "md"),
        ("updatedAt", "2025-01-02T03:04:05.123Z"),
    ]);
    record.fields.insert("subType".into(), CacheValue::Null);
    let document =
        project_search_documents(&EntityKey::entity("GraphqlSoupDocument", &["d1"]), &record)
            .pop()
            .unwrap();
    assert_eq!(document.bucket, "note");
    assert_eq!(document.search_text, "quarterly plan");
    assert_eq!(document.timestamp_ms, 1_735_787_045_123);
    assert_eq!(document.source_hash.len(), 16);
}

#[test]
fn projecting_from_stored_bytes_matches_encoding_the_record() {
    let key = EntityKey::entity("GraphqlSoupDocument", &["d1"]);
    for name in ["Plan".to_owned(), "Quarterly plan ".repeat(200)] {
        let record = string_record(&[
            ("__typename", "GraphqlSoupDocument"),
            ("documentName", &name),
            ("fileType", "md"),
        ]);
        let encoded = encode_record(&record);
        assert_eq!(
            project_encoded_search_documents(&key, &record, &encoded),
            project_search_documents(&key, &record)
        );
    }
}

#[test]
fn projection_removes_deleted_and_handles_subtype_refs() {
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupDocument"),
        ("documentName", "Todo"),
    ]);
    record.fields.insert(
        "subType".into(),
        CacheValue::Ref(EntityKey::entity("GraphqlTaskSubType", &["d1"])),
    );
    assert_eq!(
        project_search_documents(&EntityKey::entity("GraphqlSoupDocument", &["d1"]), &record)[0]
            .bucket,
        "task"
    );
    record.fields.insert(
        "deletedAt".into(),
        CacheValue::String("2025-01-01T00:00:00Z".into()),
    );
    assert!(
        project_search_documents(&EntityKey::entity("GraphqlSoupDocument", &["d1"]), &record)
            .is_empty()
    );
}

#[test]
fn rfc3339_timestamps_use_validated_dates_offsets_and_fractional_seconds() {
    assert_eq!(
        parse_rfc3339_millis("2025-01-02T05:34:05.123456+02:30"),
        Some(1_735_787_045_123)
    );
    assert_eq!(parse_rfc3339_millis("2025-02-30T00:00:00Z"), None);
    assert_eq!(parse_rfc3339_millis("not-a-timestamp"), None);
}

fn channel_named(search_text: &str) -> SearchDocument {
    SearchDocument {
        profile: SearchProfile::QuickAccessV1,
        record_key: EntityKey::entity("GraphqlSoupChannel", &["1"]),
        bucket: "channel".into(),
        search_text: normalize_search_text(search_text),
        timestamp_ms: 990,
        source_hash: "a".into(),
    }
}

const MODES: [TokenMatch; 2] = [TokenMatch::Subsequence, TokenMatch::UnbrokenRun];

fn score(document: &SearchDocument, query: &str, token_match: TokenMatch) -> Option<f64> {
    fuzzy_freshness_score(
        document,
        &SearchQuery::with_match(query, token_match),
        1_000,
    )
}

#[test]
fn a_word_matches_as_an_unbroken_run_only_when_the_request_asks() {
    // Each query's letters occur in order in the first name, spread across words.
    for (query, scattered, holds_it) in [
        ("acme", "Macro Support x campus events", "Acme renewal"),
        ("team", "The contract amendment", "Support team"),
        ("copper", "Macro Support x cold paper", "north-copper"),
    ] {
        let scattered = channel_named(scattered);
        let holds_it = channel_named(holds_it);
        for token_match in MODES {
            let request = SearchQuery::with_match(query, token_match);
            let loose = token_match == TokenMatch::Subsequence;
            assert_eq!(request.matches(&scattered.search_text), loose, "{query}");
            assert_eq!(
                score(&scattered, query, token_match).is_some(),
                loose,
                "{query}"
            );
            assert!(request.matches(&holds_it.search_text), "{query}");
            assert!(score(&holds_it, query, token_match).is_some(), "{query}");
        }
    }
}

#[test]
fn a_request_without_a_token_match_gets_the_looser_one() {
    let request: SearchRequest = serde_json::from_value(serde_json::json!({
        "profile": "quick-access-v1",
        "query": "qtr",
        "limit": 20,
        "nowMs": 1_000,
    }))
    .unwrap();
    assert_eq!(request.token_match, TokenMatch::Subsequence);
    let strict: SearchRequest = serde_json::from_value(serde_json::json!({
        "profile": "quick-access-v1",
        "query": "qtr",
        "tokenMatch": "unbrokenRun",
        "limit": 20,
        "nowMs": 1_000,
    }))
    .unwrap();
    assert_eq!(strict.token_match, TokenMatch::UnbrokenRun);
}

#[test]
fn query_words_split_at_unicode_white_space_as_the_browser_splits_them() {
    for token_match in MODES {
        assert!(SearchQuery::with_match("weekly\u{85}plan", token_match).matches("weekly plan"));
        assert!(!SearchQuery::with_match("weekly\u{feff}plan", token_match).matches("weekly plan"));
    }
}

#[test]
fn subsequence_scoring_measures_spans_in_characters() {
    assert_eq!(subsequence_score("aéxb", "ab"), Some(0.5));
}

#[test]
fn fuzzy_matching_rewards_prefix_and_freshness() {
    let recent = SearchDocument {
        profile: SearchProfile::QuickAccessV1,
        record_key: EntityKey::entity("GraphqlSoupDocument", &["1"]),
        bucket: "document".into(),
        search_text: "quarterly plan".into(),
        timestamp_ms: 990,
        source_hash: "a".into(),
    };
    assert!(score(&recent, "qtr plan", TokenMatch::Subsequence).is_some());
    assert!(score(&recent, "qtr plan", TokenMatch::UnbrokenRun).is_none());
    let run = TokenMatch::UnbrokenRun;
    let word_start = score(&recent, "quart plan", run).unwrap();
    assert!(word_start > score(&recent, "arter plan", run).unwrap());
    let stale = SearchDocument {
        timestamp_ms: 0,
        ..recent.clone()
    };
    assert!(word_start > score(&stale, "quart plan", run).unwrap());
    for token_match in MODES {
        assert!(score(&recent, "missing", token_match).is_none());
    }
}

#[test]
fn commas_separate_query_tokens_in_any_order() {
    let group = SearchDocument {
        profile: SearchProfile::QuickAccessV1,
        record_key: EntityKey::entity("GraphqlSoupChannel", &["1"]),
        bucket: "channel".into(),
        search_text: "avery morgan, blair chen".into(),
        timestamp_ms: 990,
        source_hash: "a".into(),
    };
    for token_match in MODES {
        for query in ["avery, blair", "blair, avery", "blair,avery", "blair, ave"] {
            assert!(
                score(&group, query, token_match).is_some(),
                "{query} must match"
            );
            assert!(SearchQuery::with_match(query, token_match).matches(&group.search_text));
        }
        assert!(score(&group, "blair, casey", token_match).is_none());
        assert!(score(&group, " , ", token_match).is_none());
    }
}

#[test]
fn soup_entity_recency_prefers_viewed_at_over_newer_activity() {
    for typename in [
        "GraphqlSoupDocument",
        "GraphqlSoupChat",
        "GraphqlSoupProject",
        "GraphqlSoupChannel",
        "GraphqlSoupCrmCompany",
    ] {
        let mut record = string_record(&[
            ("__typename", typename),
            ("name", "Viewed entity"),
            ("viewedAt", "2025-01-01T00:00:00Z"),
            ("updatedAt", "2025-01-03T00:00:00Z"),
            ("interactedAt", "2025-01-04T00:00:00Z"),
            ("createdAt", "2024-12-01T00:00:00Z"),
        ]);
        let key = EntityKey::entity(typename, &["entity"]);
        assert_eq!(
            project_search_documents(&key, &record)[0].timestamp_ms,
            parse_rfc3339_millis("2025-01-01T00:00:00Z").unwrap(),
            "{typename} must retain viewed-first ordering"
        );
        record.fields.insert("viewedAt".into(), CacheValue::Null);
        assert_eq!(
            project_search_documents(&key, &record)[0].timestamp_ms,
            parse_rfc3339_millis("2025-01-03T00:00:00Z").unwrap()
        );
        record.fields.remove("updatedAt");
        assert_eq!(
            project_search_documents(&key, &record)[0].timestamp_ms,
            parse_rfc3339_millis("2024-12-01T00:00:00Z").unwrap()
        );
    }
}

#[test]
fn initiative_projection_indexes_display_name_and_reads_metadata_recency() {
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupInitiative"),
        ("displayName", "  Launch   Plan "),
    ]);
    let metadata = |fields: &[(&str, &str)]| {
        CacheValue::Object(
            fields
                .iter()
                .map(|(key, value)| ((*key).into(), CacheValue::String((*value).into())))
                .collect(),
        )
    };
    record.fields.insert(
        "metadata".into(),
        metadata(&[
            ("viewedAt", "2025-01-01T00:00:00Z"),
            ("updatedAt", "2025-01-03T00:00:00Z"),
        ]),
    );
    let key = EntityKey::entity("GraphqlSoupInitiative", &["initiative"]);
    let document = project_search_documents(&key, &record).pop().unwrap();
    assert_eq!(document.bucket, "initiative");
    assert_eq!(document.search_text, "launch plan");
    assert_eq!(
        document.timestamp_ms,
        parse_rfc3339_millis("2025-01-01T00:00:00Z").unwrap()
    );

    record.fields.insert(
        "metadata".into(),
        metadata(&[("updatedAt", "2025-01-03T00:00:00Z")]),
    );
    assert_eq!(
        project_search_documents(&key, &record)[0].timestamp_ms,
        parse_rfc3339_millis("2025-01-03T00:00:00Z").unwrap()
    );
}

#[test]
fn crm_contact_projection_indexes_name_email_and_removes_hidden_records() {
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupCrmContact"),
        ("name", "Pat Example"),
        ("email", "pat@example.com"),
        ("lastInteraction", "2025-01-02T03:04:05.123Z"),
        ("createdAt", "2026-01-02T03:04:05.123Z"),
        ("updatedAt", "2026-01-03T03:04:05.123Z"),
        ("viewedAt", "2026-01-04T03:04:05.123Z"),
    ]);
    let key = EntityKey::entity("GraphqlSoupCrmContact", &["c1"]);
    let documents = project_search_documents(&key, &record);
    assert_eq!(documents[0].bucket, "crm_contact");
    assert!(documents[0].search_text.contains("pat@example.com"));
    assert_eq!(documents[0].timestamp_ms, 1_735_787_045_123);
    assert!(
        SearchProfile::QuickAccessV1
            .buckets()
            .contains(&"crm_contact")
    );
    record
        .fields
        .insert("hidden".into(), CacheValue::Bool(true));
    assert!(project_search_documents(&key, &record).is_empty());
}

#[test]
fn a_channel_is_found_by_its_outside_members_but_never_by_their_whole_address() {
    let key = EntityKey::entity("GraphqlSoupChannel", &["support"]);
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupChannel"),
        ("name", "Support x north"),
        ("channelType", "private"),
    ]);
    let member = |fields: &[(&str, &str)]| CacheValue::Object(string_record(fields).fields);
    let mut free_mail = string_record(&[("name", "Fay Fernsby"), ("email", "fay@free.example")]);
    free_mail.fields.insert("domain".into(), CacheValue::Null);
    let mut unnamed = string_record(&[("email", "ivo@north.example")]);
    unnamed.fields.insert("name".into(), CacheValue::Null);
    record.fields.insert(
        "outsideMembers".into(),
        CacheValue::List(vec![
            member(&[
                ("name", "Ana Customer"),
                ("email", "ana@copper.example"),
                ("domain", "copper.example"),
            ]),
            CacheValue::Object(free_mail.fields),
            CacheValue::Object(unnamed.fields),
        ]),
    );
    let documents = project_search_documents(&key, &record);
    assert_eq!(documents.len(), 1);
    let text = &documents[0].search_text;
    for found in [
        "copper",
        "ana",
        "customer",
        "fay",
        "ivo",
        "north",
        "copper.example",
    ] {
        assert!(
            SearchQuery::with_match(found, TokenMatch::UnbrokenRun).matches(text),
            "{found} in {text}"
        );
    }
    for missed in ["free", "fay@free", "ana@copper.example", "example", "exa"] {
        assert!(
            !SearchQuery::with_match(missed, TokenMatch::UnbrokenRun).matches(text),
            "{missed} in {text}"
        );
    }

    record.fields.remove("outsideMembers");
    assert_eq!(
        project_search_documents(&key, &record)[0].search_text,
        normalize_search_text("Support x north")
    );
}

#[test]
fn email_projection_matches_subject_and_all_senders_but_never_bodies() {
    let key = EntityKey::entity("GraphqlSoupEmailThread", &["thread"]);
    let mut record = string_record(&[
        ("__typename", "GraphqlSoupEmailThread"),
        ("name", "Weekly update"),
        ("senderName", "Alex"),
        ("senderEmail", "alex@example.com"),
        ("snippet", "quartz"),
        ("bodyText", "zebra"),
    ]);
    record.fields.insert(
        "senders".into(),
        CacheValue::List(vec![
            CacheValue::Object(
                string_record(&[("name", "Teo Earlier"), ("email", "teo@sender.test")]).fields,
            ),
            CacheValue::Object(
                string_record(&[("name", "Alex"), ("email", "alex@example.com")]).fields,
            ),
        ]),
    );
    let documents = project_search_documents(&key, &record);
    assert_eq!(documents.len(), 1);
    assert!(documents[0].search_text.contains("teo earlier"));
    assert!(documents[0].search_text.contains("teo@sender.test"));
    assert!(!documents[0].search_text.contains("quartz"));
    assert!(!documents[0].search_text.contains("zebra"));
    for query in ["t", "te", "teo", "teo@sender.test", "weekly"] {
        let request = SearchRequest {
            profile: SearchProfile::QuickAccessV1,
            buckets: vec!["email".into()],
            query: query.into(),
            cursor: None,
            limit: 50,
            now_ms: 0,
            token_match: Default::default(),
        };
        let normalized = SearchQuery::new(query);
        let mut ranker = SearchRanker::new(&request, &normalized);
        for document in &documents {
            ranker.push(document.as_borrowed());
        }
        let page = ranker.finish(0);
        assert_eq!(page.documents.len(), 1, "{query}");
    }
    record.fields.insert("name".into(), CacheValue::Null);
    assert!(
        project_search_documents(&key, &record)[0]
            .search_text
            .contains("teo")
    );
    record
        .fields
        .insert("hidden".into(), CacheValue::Bool(true));
    assert!(project_search_documents(&key, &record).is_empty());
    record.fields.remove("hidden");
    record.fields.insert(
        "deletedAt".into(),
        CacheValue::String("2026-01-01T00:00:00Z".into()),
    );
    assert!(project_search_documents(&key, &record).is_empty());
}

/// Values a projection could read from a field it does not list: text, a
/// timestamp, the texts buckets switch on, a flag, a number, and an object a
/// subtype or sender reads.
fn probe_values() -> Vec<CacheValue> {
    vec![
        CacheValue::String("2030-01-01T00:00:00Z".into()),
        CacheValue::String("direct_message".into()),
        CacheValue::String("md".into()),
        CacheValue::Bool(true),
        CacheValue::Number(CacheNumber::PosInt(1_900_000_000_000)),
        CacheValue::Object(
            [
                (
                    "__typename".to_owned(),
                    CacheValue::String("ProbeTask".into()),
                ),
                ("name".to_owned(), CacheValue::String("probe".into())),
            ]
            .into_iter()
            .collect(),
        ),
    ]
}

#[test]
fn quick_access_reads_only_the_inputs_it_lists() {
    // A schema change keeps the records of a type that loses a field unless
    // a derived row reads it: every field of these types the bundled schema
    // has, and the list leaves out, must not change a row.
    let schema = crate::meta::bundled_schema_ref();
    let without_hash = |documents: Vec<SearchDocument>| {
        documents
            .into_iter()
            .map(|document| SearchDocument {
                source_hash: String::new(),
                ..document
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        QUICK_ACCESS_INPUTS
            .iter()
            .map(|(typename, _)| *typename)
            .collect::<Vec<_>>(),
        QUICK_ACCESS_TYPENAMES
    );
    for (typename, inputs) in QUICK_ACCESS_INPUTS {
        let key = EntityKey::entity(typename, &["1"]);
        let mut base = Record::default();
        base.fields
            .insert("__typename".into(), CacheValue::String((*typename).into()));
        for field in inputs
            .iter()
            .filter(|field| !["deletedAt", "hidden"].contains(field))
        {
            base.fields.insert(
                (*field).into(),
                CacheValue::String("2024-01-01T00:00:00Z".into()),
            );
        }
        let expected = without_hash(project_search_documents(&key, &base));
        assert_eq!(expected.len(), 1, "{typename} projects a row");
        let ty = schema.type_meta(typename).expect("a bundled type");
        for field in ty
            .fields
            .iter()
            .filter(|field| !inputs.contains(&field.name.as_str()))
        {
            for probe in probe_values() {
                let mut record = base.clone();
                record.fields.insert(field.name.clone(), probe.clone());
                assert_eq!(
                    without_hash(project_search_documents(&key, &record)),
                    expected,
                    "{typename}.{} = {probe:?} changed the row",
                    field.name
                );
            }
        }
    }
}
