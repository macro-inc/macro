use super::*;
use opensearch_query_builder::ToOpenSearchJson;

#[test]
fn test_build_bool_query_owner_or_delegated_link() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .match_type("exact")
        .page_size(20)
        .page(1)
        .user_id("user123")
        .link_ids(vec!["link1".to_string(), "link2".to_string()]);

    let json = builder.build_bool_query()?.build().to_json();

    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({"term": {"_index": "calendar_events"}})),
        "filter must constrain to the calendar_events index: {filter:?}"
    );
    // Access is owner OR delegated link — two disjoint fields OR'd, mirroring
    // the soup predicate.
    assert!(
        filter.contains(&serde_json::json!({
            "bool": {
                "minimum_should_match": 1,
                "should": [
                    {"term": {"owner_id": "user123"}},
                    {"terms": {"source_link_id": ["link1", "link2"]}}
                ]
            }
        })),
        "filter must admit owned or delegated events: {filter:?}"
    );

    let must = json["bool"]["must"].as_array().expect("must array");
    assert_eq!(
        must,
        &vec![exact_term("standup")],
        "one clause per word, matching a title or a person: {must:?}"
    );

    Ok(())
}

#[test]
fn test_owner_only_when_no_delegated_links() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()]).user_id("user123");
    let json = builder.build_bool_query()?.build().to_json();
    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({
            "bool": {
                "minimum_should_match": 1,
                "should": [{"term": {"owner_id": "user123"}}]
            }
        })),
        "a caller with no delegated inboxes sees only their own events: {filter:?}"
    );
    Ok(())
}

#[test]
fn test_filters_are_applied() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["review".to_string()])
        .user_id("user123")
        .statuses(vec!["confirmed".to_string()])
        .organizer_emails(vec!["boss@macro.com".to_string()])
        .attendee_emails(vec!["gab@macro.com".to_string()])
        .ids(vec!["event1".to_string()]);

    let json = builder.build_bool_query()?.build().to_json();
    let filter = json["bool"]["filter"].as_array().expect("filter array");

    for expected in [
        serde_json::json!({"terms": {"status": ["confirmed"]}}),
        serde_json::json!({"terms": {"organizer_email": ["boss@macro.com"]}}),
        serde_json::json!({"terms": {"attendee_emails": ["gab@macro.com"]}}),
        serde_json::json!({"terms": {"entity_id": ["event1"]}}),
    ] {
        assert!(
            filter.contains(&expected),
            "missing filter {expected:?} in {filter:?}"
        );
    }
    Ok(())
}

#[test]
fn test_ids_only_without_ids_errors() {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .user_id("user123")
        .ids_only(true);
    assert!(
        builder.build_bool_query().is_err(),
        "ids_only with an empty id set must not fall back to an unscoped query"
    );
}

#[test]
fn test_no_terms_errors() {
    let builder = CalendarEventQueryBuilder::new(vec![]).user_id("user123");
    assert!(builder.build_bool_query().is_err(), "terms are required");
}

#[test]
fn organizers_alone_list_their_events_without_a_title_match() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec![])
        .user_id("user123")
        .organizer_emails(vec!["ana@example.com".to_string()])
        .lists_organizers_alone();

    let json = builder.build_bool_query()?.build().to_json();

    assert!(
        json["bool"]["must"].is_null(),
        "no title clause without words: {json}"
    );
    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({"terms": {"organizer_email": ["ana@example.com"]}})),
        "the organizer still narrows: {filter:?}"
    );
    assert!(
        filter.contains(&serde_json::json!({
            "bool": {"minimum_should_match": 1, "should": [{"term": {"owner_id": "user123"}}]}
        })),
        "only events the caller can see: {filter:?}"
    );
    Ok(())
}

#[test]
fn listing_organizers_alone_still_needs_an_organizer_or_a_word() -> anyhow::Result<()> {
    let without_organizer = CalendarEventQueryBuilder::new(vec![])
        .user_id("user123")
        .lists_organizers_alone();
    assert!(
        without_organizer.build_bool_query().is_err(),
        "no word and no organizer lists nothing"
    );

    let with_word = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .user_id("user123")
        .organizer_emails(vec!["ana@example.com".to_string()])
        .lists_organizers_alone()
        .build_bool_query()?
        .build()
        .to_json();
    assert_eq!(
        with_word["bool"]["must"].as_array().map(Vec::len),
        Some(1),
        "a word still matches the title: {with_word}"
    );
    Ok(())
}

#[test]
fn organizers_are_matched_lowercased_as_they_are_indexed() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .user_id("user123")
        .organizer_emails(vec!["Ana@Example.com".to_string()]);

    let json = builder.build_bool_query()?.build().to_json();

    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({"terms": {"organizer_email": ["ana@example.com"]}})),
        "{filter:?}"
    );
    Ok(())
}

const TEAM_CALENDAR: &str = "c_team@group.calendar.example.com";

#[test]
fn an_organizer_calendar_counts_only_the_events_its_creators_made_there() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .user_id("user123")
        .organizer_emails(vec!["Ana@Example.com".to_string()])
        .organizer_calendars(OrganizerCalendars {
            calendars: vec![TEAM_CALENDAR.to_uppercase()],
            creators: vec!["Ana@Example.com".to_string()],
        });

    let json = builder.build_bool_query()?.build().to_json();

    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({"bool": {
            "minimum_should_match": 1,
            "should": [
                {"terms": {"organizer_email": ["ana@example.com"]}},
                {"bool": {"filter": [
                    {"terms": {"organizer_email": [TEAM_CALENDAR]}},
                    {"terms": {"creator_email": ["ana@example.com"]}},
                ]}},
            ],
        }})),
        "an event on the calendar counts only when its creator is named: {filter:?}"
    );
    assert!(
        !filter.contains(&serde_json::json!({"terms": {"organizer_email": ["ana@example.com"]}})),
        "the address alone no longer narrows on its own: {filter:?}"
    );
    Ok(())
}

#[test]
fn an_organizer_calendar_without_creators_adds_nothing() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .user_id("user123")
        .organizer_emails(vec!["ana@example.com".to_string()])
        .organizer_calendars(OrganizerCalendars {
            calendars: vec![TEAM_CALENDAR.to_string()],
            creators: Vec::new(),
        });

    let json = builder.build_bool_query()?.build().to_json();

    let filter = json["bool"]["filter"].as_array().expect("filter array");
    assert!(
        filter.contains(&serde_json::json!({"terms": {"organizer_email": ["ana@example.com"]}})),
        "{filter:?}"
    );
    assert!(
        !json.to_string().contains(TEAM_CALENDAR),
        "nobody made an event there: {json}"
    );
    Ok(())
}

#[test]
fn an_organizer_calendar_alone_lists_its_creators_events_without_a_title_match()
-> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec![])
        .user_id("user123")
        .organizer_calendars(OrganizerCalendars {
            calendars: vec![TEAM_CALENDAR.to_string()],
            creators: vec!["ana@example.com".to_string()],
        })
        .lists_organizers_alone();

    let json = builder.build_bool_query()?.build().to_json();

    assert!(
        json["bool"]["must"].is_null(),
        "no title clause without words: {json}"
    );
    assert!(
        json.to_string().contains(TEAM_CALENDAR),
        "the calendar still narrows: {json}"
    );
    Ok(())
}

#[test]
fn organizers_left_out_drop_their_events_and_what_their_creators_made_on_a_calendar()
-> anyhow::Result<()> {
    let builder = |terms: Vec<String>| {
        CalendarEventQueryBuilder::new(terms)
            .user_id("user123")
            .excluded_organizer_emails(vec!["Me@Example.com".to_string()])
            .excluded_organizer_calendars(OrganizerCalendars {
                calendars: vec![TEAM_CALENDAR.to_uppercase()],
                creators: vec!["Me@Example.com".to_string()],
            })
    };
    let left_out = serde_json::json!([{"bool": {
        "minimum_should_match": 1,
        "should": [
            {"terms": {"organizer_email": ["me@example.com"]}},
            {"bool": {"filter": [
                {"terms": {"organizer_email": [TEAM_CALENDAR]}},
                {"terms": {"creator_email": ["me@example.com"]}},
            ]}},
        ],
    }}]);

    let json = builder(vec!["standup".to_string()])
        .build_bool_query()?
        .build()
        .to_json();
    assert_eq!(json["bool"]["must_not"], left_out, "{json}");
    assert!(
        !json["bool"]["filter"]
            .to_string()
            .contains("me@example.com"),
        "no organizer is required: {json}"
    );

    let alone = builder(vec![])
        .lists_organizers_alone()
        .build_bool_query()?
        .build()
        .to_json();
    assert!(
        alone["bool"]["must"].is_null(),
        "no title clause without words: {alone}"
    );
    assert_eq!(alone["bool"]["must_not"], left_out);
    Ok(())
}

fn wildcard(field: &str, value: &str) -> serde_json::Value {
    serde_json::json!({"wildcard": {field: {"value": value, "case_insensitive": false}}})
}

fn addresses(patterns: &[&str]) -> serde_json::Value {
    let should: Vec<_> = ["organizer_email", "attendee_emails"]
        .iter()
        .flat_map(|field| patterns.iter().map(move |pattern| wildcard(field, pattern)))
        .collect();
    serde_json::json!({"bool": {"minimum_should_match": 1, "should": should}})
}

/// The clause an exact word runs: a title, a person's name, or a person's
/// address up to the `@`.
fn exact_term(term: &str) -> serde_json::Value {
    let mut should: Vec<_> = ["name", "source_names", "organizer_names", "attendee_names"]
        .iter()
        .map(|field| serde_json::json!({"match_phrase": {*field: term}}))
        .collect();
    should.push(addresses(&[&format!("{term}@*")]));
    serde_json::json!({"bool": {"minimum_should_match": 1, "should": should}})
}

/// The clause a partial word of three characters or more runs.
fn partial_term(term: &str) -> serde_json::Value {
    let mut should: Vec<_> = ["name", "source_names", "organizer_names", "attendee_names"]
        .iter()
        .map(|field| serde_json::json!({"match_bool_prefix": {*field: {"query": term}}}))
        .collect();
    should.push(addresses(&[&format!("{}*", term.to_lowercase())]));
    serde_json::json!({"bool": {"minimum_should_match": 1, "should": should}})
}

#[test]
fn each_word_matches_a_title_or_a_person_on_the_event() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["Teo".to_string(), "standup".to_string()])
        .match_type("partial")
        .user_id("user123");

    let json = builder.build_bool_query()?.build().to_json();

    assert_eq!(
        json["bool"]["must"],
        serde_json::json!([partial_term("Teo"), partial_term("standup")]),
        "{json}"
    );
    Ok(())
}

#[test]
fn a_word_left_out_drops_the_events_it_would_find() -> anyhow::Result<()> {
    let builder = CalendarEventQueryBuilder::new(vec!["standup".to_string()])
        .match_type("exact")
        .user_id("user123")
        .excluded_terms(vec!["teo".to_string()]);

    let json = builder.build_bool_query()?.build().to_json();

    assert_eq!(
        json["bool"]["must_not"],
        serde_json::json!([exact_term("teo")])
    );
    Ok(())
}

#[test]
fn a_word_names_an_address_from_its_start_and_never_by_its_domain_alone() {
    let cases: [(QueryKey, &str, Option<serde_json::Value>); 9] = [
        (
            QueryKey::MatchPhrasePrefix,
            "Teo",
            Some(addresses(&["teo*"])),
        ),
        (
            QueryKey::MatchPhrasePrefix,
            "teo@exa",
            Some(addresses(&["teo@exa*"])),
        ),
        // Under three characters, only the whole part before the `@`.
        (
            QueryKey::MatchPhrasePrefix,
            "jo",
            Some(addresses(&["jo@*"])),
        ),
        // A short start that already holds the `@` keeps it once.
        (QueryKey::MatchPhrasePrefix, "a@", Some(addresses(&["a@*"]))),
        (QueryKey::MatchPhrase, "teo", Some(addresses(&["teo@*"]))),
        (
            QueryKey::MatchPhrase,
            "Teo@Example.com",
            Some(addresses(&["teo@example.com"])),
        ),
        // Wildcard syntax a person typed is matched as written.
        (
            QueryKey::MatchPhrasePrefix,
            "a*b?",
            Some(addresses(&["a\\*b\\?*"])),
        ),
        (QueryKey::MatchPhrasePrefix, "teo smith", None),
        (QueryKey::Regexp, "te.*", None),
    ];
    for (query_key, term, expected) in cases {
        let query = address_query(query_key, term).map(|query| query.to_json());
        assert_eq!(query, expected, "{query_key:?} {term}");
    }
}

#[test]
fn only_typed_words_mark_addresses() {
    let named = addresses_named_query(
        QueryKey::MatchPhrasePrefix,
        &["teo".to_string(), "standup sync".to_string()],
    )
    .map(|query| query.to_json());
    assert_eq!(
        named,
        Some(
            serde_json::json!({"bool": {"minimum_should_match": 1, "should": [addresses(&["teo*"])]}})
        )
    );
    assert!(addresses_named_query(QueryKey::Regexp, &["teo".to_string()]).is_none());
}
