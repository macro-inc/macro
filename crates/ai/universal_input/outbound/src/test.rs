use super::clairic::{ClairicFieldExtractor, CloudflareAccountId, CloudflareApiToken};
use super::*;
use {ai_usage_core::AiFeature, ai_usage_core::NoOpUsageRecorder};

fn live_extractor() -> impl FieldExtractor {
    let recorder: Arc<dyn UsageRecorder> = Arc::new(NoOpUsageRecorder);
    universal_input_core::search::WithSearchExtraction::new(
        universal_input_core::FallbackFieldExtractor::new(
            ClairicFieldExtractor::from_config(
                &CloudflareAccountId::new().unwrap_or(CloudflareAccountId::Unset),
                &CloudflareApiToken::new().unwrap_or(CloudflareApiToken::Unset),
                recorder.clone(),
            )
            .unwrap(),
            AgentFieldExtractor::new(recorder),
        ),
    )
}

/// A draft, the authors it names and the queries a document search may read from it.
type DocumentSearchCase = (
    &'static str,
    &'static [&'static str],
    Option<&'static [&'static str]>,
);

/// Authors compare as the client reads them: any first-person word is the viewer.
const DOCUMENT_SEARCH_CASES: [DocumentSearchCase; 14] = [
    ("search documents from julia", &["julia"], None),
    ("search documents from Person A", &["Person A"], None),
    ("search for documents from Person B", &["Person B"], None),
    ("find documents from Person C", &["Person C"], None),
    ("find all the documents from Person A", &["Person A"], None),
    (
        "show me documents written by Person A last week",
        &["Person A"],
        None,
    ),
    (
        "find all the budget documents from Person A",
        &["Person A"],
        Some(&["budget"]),
    ),
    // Close to a worked example that names an author: none may be borrowed.
    (
        "show me the hiring deck",
        &[],
        Some(&["hiring", "hiring deck"]),
    ),
    // Whoever shared or sent the documents is their author.
    (
        "files Person C shared with me about pricing",
        &["Person C"],
        Some(&["pricing"]),
    ),
    ("any files sam sent me last week", &["sam"], None),
    (
        "the contract Person B sent me",
        &["Person B"],
        Some(&["contract"]),
    ),
    (
        "bring up everything Person B has written",
        &["Person B"],
        None,
    ),
    ("show docs written by me last week", &["me"], None),
    // With no sharer named, the topic stays, with or without who received it.
    (
        "the onboarding docs shared with me",
        &[],
        Some(&[
            "onboarding shared with me",
            "shared with me onboarding",
            "onboarding",
        ]),
    ),
];

/// The viewer, written as any first-person word, or a name as written.
fn as_read(author: &str) -> String {
    match author.trim().to_lowercase().as_str() {
        "me" | "my" | "mine" | "myself" | "i" => "me".to_owned(),
        name => name.to_owned(),
    }
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn document_search_reads_its_author() {
    use universal_input_core::search::{SearchSuggestions, SearchType, WithSearchExtraction};
    let recorder: Arc<dyn UsageRecorder> = Arc::new(NoOpUsageRecorder);
    // What users get, and each adapter as it answers when it is the one used.
    let composed = live_extractor();
    let primary = ClairicFieldExtractor::from_config(
        &CloudflareAccountId::new().unwrap_or(CloudflareAccountId::Unset),
        &CloudflareApiToken::new().unwrap_or(CloudflareApiToken::Unset),
        recorder.clone(),
    )
    .unwrap()
    .map(WithSearchExtraction::new);
    let fallback = WithSearchExtraction::new(AgentFieldExtractor::new(recorder));
    let mut misses = vec![];
    for (text, author, query) in DOCUMENT_SEARCH_CASES {
        let input = ExtractInputRequest {
            text: text.into(),
            intent: InputIntent::Search,
            revision: 1,
            reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
            time_zone: "UTC".into(),
            search_type: Some(SearchType::DocumentOrFile),
            property_definitions: vec![],
        };
        let usage = || UsageContext::system(AiFeature::DynamicCompletionsApi);
        let mut answers = vec![("composed", composed.extract(&input, usage()).await)];
        if let Some(primary) = &primary {
            match primary.extract(&input, usage()).await {
                // Clairic declined, timed out or was unavailable: the fallback
                // answers, checked below.
                Err(
                    InputError::Extraction
                    | InputError::Timeout
                    | InputError::RateLimited
                    | InputError::Unavailable,
                ) => {}
                answer => answers.push(("primary", answer)),
            }
        }
        answers.push(("fallback", fallback.extract(&input, usage()).await));
        for (source, answer) in answers {
            let InputSuggestions::Search(SearchSuggestions::DocumentOrFile(fields)) =
                answer.unwrap()
            else {
                panic!("{source}: expected document search");
            };
            let query_read = match (fields.query.as_deref(), query) {
                (None, None) => true,
                (Some(read), Some(accepted)) => accepted.contains(&read),
                _ => false,
            };
            let authors_read = fields.author.iter().map(|a| as_read(a)).collect::<Vec<_>>()
                == author.iter().map(|a| as_read(a)).collect::<Vec<_>>();
            if !query_read || !authors_read {
                misses.push(format!("{source} {text}: {fields:?}"));
            }
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

#[test]
fn document_search_examples_are_answers_sent_only_to_document_searches() {
    use universal_input_core::search::{DocumentSearchSuggestions, SearchType};
    let examples: Vec<_> = include_str!("../../core/prompts/search_document_examples.txt")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert!(!examples.is_empty());
    // The live cases' authors never appear, so examples cannot teach them their answers.
    let live_authors: Vec<String> = DOCUMENT_SEARCH_CASES
        .iter()
        .flat_map(|(_, authors, _)| authors.iter().map(|author| as_read(author)))
        .filter(|author| author != "me")
        .collect();
    for line in &examples {
        let (draft, answer) = line.split_once(" -> ").expect(line);
        // Exactly the fields the model's strict schema requires.
        let fields: Value = serde_json::from_str(answer).expect(line);
        let mut keys: Vec<_> = fields.as_object().expect(line).keys().collect();
        keys.sort();
        assert_eq!(keys, ["author", "query"], "{line}");
        serde_json::from_value::<DocumentSearchSuggestions>(fields).expect(line);
        let words = format!(" {} ", draft.to_lowercase());
        for author in &live_authors {
            assert!(!words.contains(&format!(" {author} ")), "{line}");
        }
    }
    assert_eq!(
        search_turns(SearchType::DocumentOrFile).len(),
        examples.len() * 2
    );
    for other in [
        SearchType::All,
        SearchType::Channels,
        SearchType::Task,
        SearchType::Email,
        SearchType::Calls,
        SearchType::Folders,
        SearchType::Agent,
        SearchType::Calendar,
    ] {
        assert!(search_turns(other).is_empty(), "{other:?}");
    }
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn search_type_reads_documents_written_by_a_person() {
    use universal_input_core::search::{SearchExtractor, SearchType};
    let recorder: Arc<dyn UsageRecorder> = Arc::new(NoOpUsageRecorder);
    // What users get, and each adapter as it answers when it is the one used.
    let composed = universal_input_core::FallbackFieldExtractor::new(
        ClairicFieldExtractor::from_config(
            &CloudflareAccountId::new().unwrap_or(CloudflareAccountId::Unset),
            &CloudflareApiToken::new().unwrap_or(CloudflareApiToken::Unset),
            recorder.clone(),
        )
        .unwrap(),
        AgentFieldExtractor::new(recorder.clone()),
    );
    let primary = ClairicFieldExtractor::from_config(
        &CloudflareAccountId::new().unwrap_or(CloudflareAccountId::Unset),
        &CloudflareApiToken::new().unwrap_or(CloudflareApiToken::Unset),
        recorder.clone(),
    )
    .unwrap();
    let fallback = AgentFieldExtractor::new(recorder);
    for (text, expected) in [
        (
            "find documents written by Person A",
            SearchType::DocumentOrFile,
        ),
        ("find documents written by sam", SearchType::DocumentOrFile),
        (
            "find the docs written by Person C",
            SearchType::DocumentOrFile,
        ),
        (
            "find files written by sam about pricing",
            SearchType::DocumentOrFile,
        ),
        ("meeting notes from sam", SearchType::DocumentOrFile),
        // What a person posted is a message search.
        (
            "what has Person A posted about the migration",
            SearchType::Channels,
        ),
        // No category, but what a person wrote, shared or sent: their documents,
        // unless they emailed it.
        (
            "bring up everything Person B has written",
            SearchType::DocumentOrFile,
        ),
        (
            "find the contract Person B sent me",
            SearchType::DocumentOrFile,
        ),
        (
            "what did Person A email me about the offsite",
            SearchType::Email,
        ),
        // A person but no listed verb: still every kind of item.
        ("anything from Person A", SearchType::All),
        // Nothing to list but a topic: every kind of item.
        ("search for quarterly revenue", SearchType::All),
        ("look up the pricing deck", SearchType::All),
    ] {
        let input = ExtractInputRequest {
            text: text.into(),
            intent: InputIntent::Search,
            revision: 1,
            reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
            time_zone: "UTC".into(),
            search_type: None,
            property_definitions: vec![],
        };
        let usage = || UsageContext::system(AiFeature::DynamicCompletionsApi);
        let mut answers = vec![(
            "composed",
            composed.select_search_type(&input, usage()).await,
        )];
        if let Some(primary) = &primary {
            match primary.select_search_type(&input, usage()).await {
                // Clairic declined, timed out or was unavailable: the fallback
                // answers, checked below.
                Err(
                    InputError::Extraction
                    | InputError::Timeout
                    | InputError::RateLimited
                    | InputError::Unavailable,
                ) => {}
                answer => answers.push(("primary", answer)),
            }
        }
        answers.push((
            "fallback",
            fallback.select_search_type(&input, usage()).await,
        ));
        for (source, answer) in answers {
            assert_eq!(answer.unwrap(), expected, "{source} {text}");
        }
    }
}

#[test]
fn search_options_follow_the_supplied_catalog_and_unknown_values_are_rejected() {
    use universal_input_core::search::{SearchSuggestions, SearchType};
    let input = ExtractInputRequest {
        text: "search blocked tasks".into(),
        intent: InputIntent::Search,
        revision: 1,
        reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
        time_zone: "UTC".into(),
        search_type: None,
        property_definitions: vec![universal_input_core::InputPropertyDefinition {
            name: "Status".into(),
            options: vec!["Blocked".into()],
        }],
    };
    let schema = search_schema(&input, SearchType::Task);
    assert_eq!(
        schema["properties"]["status"]["items"]["enum"],
        json!(["Blocked"])
    );
    assert_eq!(schema["properties"]["priority"]["maxItems"], 0);
    let fields =
        json!({"query":null,"status":["blocked"],"priority":[],"assignees":[],"created_by":[]});
    let SearchSuggestions::Task(fields) = decode_search(&input, SearchType::Task, fields).unwrap()
    else {
        panic!("expected task search");
    };
    assert_eq!(fields.status, ["Blocked"]);
    assert!(
        decode_search(
            &input,
            SearchType::Task,
            json!({"query":null,"status":["invented"],"priority":[],"assignees":[],"created_by":[]})
        )
        .is_err()
    );
    for malformed in [json!([]), json!("query"), json!(false), Value::Null] {
        assert!(decode_search(&input, SearchType::All, malformed).is_err());
    }
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn message_search_reads_who_posted_said_or_messaged() {
    use universal_input_core::search::{SearchSuggestions, SearchType, WithSearchExtraction};
    let recorder: Arc<dyn UsageRecorder> = Arc::new(NoOpUsageRecorder);
    // What users get, and each adapter as it answers when it is the one used.
    let composed = live_extractor();
    let primary = ClairicFieldExtractor::from_config(
        &CloudflareAccountId::new().unwrap_or(CloudflareAccountId::Unset),
        &CloudflareApiToken::new().unwrap_or(CloudflareApiToken::Unset),
        recorder.clone(),
    )
    .unwrap()
    .map(WithSearchExtraction::new);
    let fallback = WithSearchExtraction::new(AgentFieldExtractor::new(recorder));
    let mut misses = vec![];
    // Draft, sender, channel, the queries the search may read, and whether
    // Clairic may drop the query (see the negated case).
    for (text, from, channel, queries, clairic_drops_query) in [
        (
            "what has Person A posted about the migration",
            &["Person A"][..],
            &[][..],
            &[Some("migration")][..],
            false,
        ),
        (
            "what Person B wrote to me about the offsite",
            &["Person B"],
            &[],
            &[Some("offsite")],
            false,
        ),
        (
            "what did Person C say about pricing in #sales",
            &["Person C"],
            &["sales"],
            &[Some("pricing")],
            false,
        ),
        // A channel with nobody named: no sender.
        (
            "what was posted in #general about hiring",
            &[],
            &["general"],
            &[Some("hiring")],
            false,
        ),
        // A name inside the topic is not a sender.
        (
            "what was posted about Person A's promotion",
            &[],
            &[],
            &[Some("Person A's promotion"), Some("Person A promotion")],
            false,
        ),
        // A negated sender adds none and its wording stays. Clairic drops the
        // wording, as it did before these prompts named who posted, and the
        // composition answers with Clairic's result when Clairic answers.
        (
            "messages not posted by Person A",
            &[],
            &[],
            &[
                Some("not posted by Person A"),
                Some("messages not posted by Person A"),
            ],
            true,
        ),
    ] {
        let input = ExtractInputRequest {
            text: text.into(),
            intent: InputIntent::Search,
            revision: 1,
            reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
            time_zone: "UTC".into(),
            search_type: Some(SearchType::Channels),
            property_definitions: vec![],
        };
        let usage = || UsageContext::system(AiFeature::DynamicCompletionsApi);
        let mut answers = vec![("composed", composed.extract(&input, usage()).await)];
        if let Some(primary) = &primary {
            match primary.extract(&input, usage()).await {
                // Clairic declined, timed out or was unavailable: the fallback
                // answers, checked below.
                Err(
                    InputError::Extraction
                    | InputError::Timeout
                    | InputError::RateLimited
                    | InputError::Unavailable,
                ) => {}
                answer => answers.push(("primary", answer)),
            }
        }
        answers.push(("fallback", fallback.extract(&input, usage()).await));
        for (source, answer) in answers {
            let InputSuggestions::Search(SearchSuggestions::Channels(fields)) = answer.unwrap()
            else {
                panic!("{source}: expected message search");
            };
            // Clients strip the `#` that marks a channel name.
            let channels: Vec<_> = fields
                .r#in
                .iter()
                .map(|name| name.strip_prefix('#').unwrap_or(name).to_owned())
                .collect();
            if fields.from != from
                || channels != channel
                || !(queries.contains(&fields.query.as_deref())
                    || (clairic_drops_query && source != "fallback" && fields.query.is_none()))
            {
                misses.push(format!("{source} {text}: {fields:?}"));
            }
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn search_query_excludes_consumed_filters_without_losing_the_topic() {
    let extractor = live_extractor();
    for (text, query, from, channel) in [
        (
            "search channels for messages from Person A",
            None,
            "Person A",
            None,
        ),
        (
            "search channels for messages from user@example.com",
            None,
            "user@example.com",
            None,
        ),
        (
            "search channels for messages from user@example.com in #team",
            None,
            "user@example.com",
            // The channel's name: `#` only marks it, and clients strip it.
            Some("team"),
        ),
        (
            "search channels for messages from user@example.com about budget",
            Some("budget"),
            "user@example.com",
            None,
        ),
        (
            "search messages from user@example.com about growth in 2026",
            Some("growth in 2026"),
            "user@example.com",
            None,
        ),
    ] {
        let input = ExtractInputRequest {
            text: text.into(),
            intent: InputIntent::Search,
            revision: 1,
            reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
            time_zone: "UTC".into(),
            search_type: None,
            property_definitions: vec![],
        };
        let suggestions = extractor
            .extract(
                &input,
                UsageContext::system(AiFeature::DynamicCompletionsApi),
            )
            .await
            .unwrap();
        let InputSuggestions::Search(universal_input_core::search::SearchSuggestions::Channels(
            fields,
        )) = suggestions
        else {
            panic!("expected search suggestions");
        };
        assert_eq!(fields.query.as_deref(), query, "{text}: {fields:?}");
        assert_eq!(fields.from, [from], "{text}");
        assert_eq!(
            fields.r#in,
            channel.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            "{text}"
        );
    }
    for (text, expected) in [
        (
            "search high priority tasks assigned to Person A",
            json!({"type":"task", "query":null, "status":[], "priority":["high"], "assignees":["Person A"], "created_by":[]}),
        ),
        (
            "search in progress high priority tasks assigned to Person A created by Person B about android",
            json!({"type":"task", "query":"android", "status":["in progress"], "priority":["high"], "assignees":["Person A"], "created_by":["Person B"]}),
        ),
        (
            "tasks related to android",
            json!({"type":"task", "query":"android", "status":[], "priority":[], "assignees":[], "created_by":[]}),
        ),
        (
            "search documents from Person A",
            json!({"type":"document-or-file", "query":null, "author":["Person A"]}),
        ),
        (
            "find the frogs doc that Person A shared with me last week",
            json!({"type":"document-or-file", "query":"frogs", "author":["Person A"]}),
        ),
        (
            "show me the tasks assigned to me that are in progress",
            json!({"type":"task", "query":null, "status":["in progress"], "priority":[], "assignees":["me"], "created_by":[]}),
        ),
    ] {
        let input = ExtractInputRequest {
            text: text.into(),
            intent: InputIntent::Search,
            revision: 1,
            reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
            time_zone: "UTC".into(),
            search_type: None,
            property_definitions: vec![
                universal_input_core::InputPropertyDefinition {
                    name: "Status".into(),
                    options: vec![
                        "Not Started".into(),
                        "In Progress".into(),
                        "In Review".into(),
                        "Completed".into(),
                        "Canceled".into(),
                    ],
                },
                universal_input_core::InputPropertyDefinition {
                    name: "Priority".into(),
                    options: vec![
                        "Urgent".into(),
                        "High".into(),
                        "Medium".into(),
                        "Low".into(),
                    ],
                },
            ],
        };
        let InputSuggestions::Search(fields) = extractor
            .extract(
                &input,
                UsageContext::system(AiFeature::DynamicCompletionsApi),
            )
            .await
            .unwrap()
        else {
            panic!("expected search");
        };
        let mut fields = serde_json::to_value(fields).unwrap();
        for name in ["priority", "status"] {
            if let Some(values) = fields.get_mut(name).and_then(Value::as_array_mut) {
                for value in values {
                    *value = json!(value.as_str().unwrap().to_lowercase());
                }
            }
        }
        assert_eq!(fields, expected, "{text}");
    }
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn named_channel_message_separates_the_recipient_and_entire_body() {
    let input = ExtractInputRequest {
        text: "message bug reports, cmd k menu not closing".into(),
        intent: InputIntent::Message,
        revision: 1,
        reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
        time_zone: "UTC".into(),
        search_type: None,
        property_definitions: vec![],
    };
    let InputSuggestions::Message(fields) = live_extractor()
        .extract(
            &input,
            UsageContext::system(AiFeature::DynamicCompletionsApi),
        )
        .await
        .unwrap()
    else {
        panic!("expected message");
    };
    assert_eq!(fields.recipients.len(), 1, "{fields:?}");
    assert!(fields.recipients[0].eq_ignore_ascii_case("bug reports"));
    assert_eq!(fields.body.as_deref(), Some("cmd k menu not closing"));
}

#[tokio::test]
#[ignore = "requires configured model provider credentials"]
async fn calendar_clock_and_separate_daypart_form_one_start_time() {
    use universal_input_core::temporal::{
        Daypart, StartExpression, TemporalExpressions, TemporalExtractor,
    };
    let recorder: Arc<dyn UsageRecorder> = Arc::new(NoOpUsageRecorder);
    let input = ExtractInputRequest {
        text: "tomorrow morning at 8 investor meeting with julia and teo".into(),
        intent: InputIntent::Calendar,
        revision: 1,
        reference_time: "2026-10-27T12:00:00Z".parse().unwrap(),
        time_zone: "UTC".into(),
        search_type: None,
        property_definitions: vec![],
    };
    let temporal = temporal::AgentTemporalExtractor::new(recorder);
    let expressions = temporal
        .extract_temporal(
            &input,
            UsageContext::system(AiFeature::DynamicCompletionsApi),
        )
        .await
        .unwrap();
    let TemporalExpressions::Calendar(fields) = expressions else {
        panic!("expected calendar expressions");
    };
    let Some(StartExpression::Local {
        clock: Some(clock), ..
    }) = fields.start
    else {
        panic!("expected one start clock");
    };
    assert_eq!(clock.span, "8");
    assert_eq!(clock.hour, 8);
    assert!(matches!(clock.daypart, Some(Daypart::Morning)));
    assert!(
        fields.end.is_none(),
        "a daypart modifier cannot add an end clock"
    );
}
