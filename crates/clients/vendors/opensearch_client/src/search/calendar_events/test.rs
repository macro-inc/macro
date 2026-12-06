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
    assert_eq!(must.len(), 1, "one title clause per query: {must:?}");
    // Either the canonical title or any copy's title satisfies the terms.
    let titles = &must[0]["bool"];
    assert_eq!(titles["minimum_should_match"], 1);
    let fields: Vec<_> = titles["should"]
        .as_array()
        .expect("title should array")
        .iter()
        .map(|clause| {
            clause
                .as_object()
                .and_then(|object| object.values().next())
                .and_then(|inner| inner.as_object())
                .and_then(|inner| inner.keys().next().cloned())
                .expect("single-field title clause")
        })
        .collect();
    assert_eq!(fields, ["name", "source_names"], "{titles:?}");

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
