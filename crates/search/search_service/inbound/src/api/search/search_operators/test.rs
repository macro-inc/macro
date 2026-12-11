use item_filters::CallStatus;
use opensearch_client::search::calendar_events::OrganizerCalendars;
use search_types::MatchType;
use search_types::unified::SearchEntityFilters;
use uuid::Uuid;
use {
    system_properties_core::model::PriorityOption, system_properties_core::model::StatusOption,
    system_properties_core::model::SystemPropertyKey,
};

use super::{
    Kinds, LeftOut, MAX_CHANNEL_NAMES, MAX_PERSON_NAMES, MailFrom, Name, SearchOperators,
    TagFilter, TypedConditions, apply_names, apply_search_operators, leave_out_names,
    own_organizer_calendars, reaches_beyond_email, read_search_operators,
};
use crate::api::search::simple::SearchError;
use crate::api::search::terms::{as_searched, split_operator_terms};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use rootcause::Report;
use search_service_core::email_search::TagOption;
use search_service_core::operator_names::{
    InboxAddress, NamedIds, OperatorNameSource, OperatorNamesService, OwnOrganizers, TypedNames,
};

const VIEWER: &str = "macro|viewer@example.com";

fn terms(query: &str) -> Vec<String> {
    split_operator_terms(&[query.to_string()])
}

/// What a search of every kind sends, agent sessions included.
fn every_kind() -> SearchEntityFilters {
    SearchEntityFilters::from(item_filters::EntityFilters {
        agent_session_filters: item_filters::AgentSessionFilters {
            include: true,
            ..Default::default()
        },
        ..Default::default()
    })
}

fn apply_to(filters: &mut SearchEntityFilters, query: &str) -> (SearchOperators, TypedConditions) {
    apply_search_operators(filters, terms(query), MatchType::Partial, VIEWER).unwrap()
}

fn apply(query: &str) -> (SearchEntityFilters, SearchOperators, TypedConditions) {
    let mut filters = every_kind();
    let (read, conditions) = apply_to(&mut filters, query);
    (filters, read, conditions)
}

/// The kinds `filters` still search, in a fixed order.
fn kinds(filters: &SearchEntityFilters) -> Vec<&'static str> {
    [
        ("documents", filters.should_include_documents),
        ("chats", filters.should_include_chats),
        ("agent_sessions", filters.should_include_agent_sessions),
        ("emails", filters.should_include_emails),
        ("channels", filters.should_include_channels),
        ("calls", filters.should_include_call_records),
        ("folders", filters.should_include_projects),
        ("calendar", filters.should_include_calendar_events),
    ]
    .into_iter()
    .filter_map(|(kind, included)| included.then_some(kind))
    .collect()
}

fn filter_values(conditions: &TypedConditions, definition: Uuid) -> Vec<Vec<String>> {
    conditions
        .property_filters
        .iter()
        .filter(|filter| filter.definition_id == definition.to_string())
        .map(|filter| filter.values.clone())
        .collect()
}

#[derive(serde::Deserialize)]
struct TypedQuery {
    typed: String,
    operators: usize,
    /// The kinds the query reaches, by the names `type:` gives them.
    kinds: Option<Vec<String>>,
    /// The words left to search for.
    terms: Option<Vec<String>>,
}

/// `kinds` by the names `type:` gives them, in the field's order.
fn kind_names(kinds: Kinds) -> Vec<String> {
    [
        ("task", Kinds::TASKS),
        ("doc", Kinds::DOCUMENTS),
        ("email", Kinds::EMAIL),
        ("channel", Kinds::CHANNELS),
        ("call", Kinds::CALLS),
        ("folder", Kinds::FOLDERS),
        ("agent", Kinds::AGENTS),
        ("calendar", Kinds::CALENDAR),
    ]
    .into_iter()
    .filter(|(_, kind)| kinds.has(*kind))
    .map(|(name, _)| name.to_string())
    .collect()
}

/// Typed queries and how many operators each holds: each is read as the
/// operators listed, and the rest of its terms stay words, searched without
/// the quotes they were typed in.
#[test]
fn typed_queries_read_exactly_the_operators_listed() {
    let cases: Vec<TypedQuery> = serde_json::from_str(include_str!("typed_operators.json"))
        .expect("typed_operators.json lists queries and how many operators each holds");

    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let mut read = read_search_operators(terms(&case.typed), Kinds::ALL);
            read.terms = read.terms.into_iter().map(as_searched).collect();
            let kinds = kind_names(read.kinds());
            let wrong_kinds = case.kinds.as_ref().is_some_and(|want| *want != kinds);
            let wrong_terms = case.terms.as_ref().is_some_and(|want| *want != read.terms);
            (read.operators != case.operators || wrong_kinds || wrong_terms).then(|| {
                format!(
                    "{} read {} operators, kinds {kinds:?}, terms {:?}",
                    case.typed, read.operators, read.terms
                )
            })
        })
        .collect();

    assert!(wrong.is_empty(), "read otherwise than listed: {wrong:?}");
}

#[test]
fn an_or_is_no_word_unless_it_is_all_there_is() {
    let read = read_search_operators(terms("tea OR coffee or"), Kinds::ALL);
    assert_eq!(read.terms, ["tea", "coffee"]);

    let read = read_search_operators(terms("type:email from:ana OR from:me"), Kinds::ALL);
    assert_eq!(
        read.terms,
        ["from:ana", "from:me"],
        "Mail's senders stay words, without their OR"
    );

    let read = read_search_operators(terms("OR"), Kinds::ALL);
    assert_eq!(read.terms, ["OR"]);
}

#[test]
fn the_words_around_operators_are_left_in_order() {
    let read = read_search_operators(terms("launch type:task OR notes tag:a OR"), Kinds::ALL);

    assert_eq!(
        read.terms,
        ["launch", "notes"],
        "an OR that joins nothing beside an operator is dropped"
    );
    assert_eq!(read.operators, 2);
}

#[test]
fn type_names_the_kinds_searched() {
    let (filters, _, conditions) = apply("type:task launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert!(conditions.excluded_sub_types.is_empty());

    let (filters, _, conditions) = apply("type:doc launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert!(filters.document_filters.sub_types.is_empty());
    assert_eq!(
        conditions.excluded_sub_types,
        ["task"],
        "documents alone leave tasks out"
    );

    let (filters, _, _) = apply("type:agent OR type:email launch");
    assert_eq!(kinds(&filters), ["chats", "agent_sessions", "emails"]);

    let (filters, _, _) = apply("type:folder launch");
    assert_eq!(kinds(&filters), ["folders"]);
}

/// An item has one type, so types repeated without `OR` are alternatives, as
/// GitHub's `is:issue is:pr` is.
#[test]
fn types_repeated_without_or_are_alternatives() {
    let (filters, read, _) = apply("type:task type:email launch");

    assert_eq!(kinds(&filters), ["documents", "emails"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert_eq!(read.terms, ["launch"]);
}

/// An `OR` reads the operators beside it as typed, though the one before it
/// joined an earlier group: between two names it joins nothing.
#[test]
fn or_reads_its_neighbours_as_typed() {
    let read = read_search_operators(
        terms("type:task tag:a type:doc OR tag:b budget"),
        Kinds::ALL,
    );
    let tags: Vec<usize> = read
        .groups
        .iter()
        .filter(|group| group.name == Name::Tag)
        .map(|group| group.values.len())
        .collect();
    assert_eq!(tags, [1, 1]);
    assert_eq!(read.terms, ["budget"]);

    let read = read_search_operators(
        terms("type:task tag:a type:doc OR type:email budget"),
        Kinds::ALL,
    );
    let types: Vec<usize> = read
        .groups
        .iter()
        .filter(|group| group.name == Name::Type)
        .map(|group| group.values.len())
        .collect();
    assert_eq!(types, [3]);
    assert_eq!(read.terms, ["budget"]);
}

/// Repeated statuses are alternatives too, one status filter of any of them,
/// while repeated tags must each hold.
#[test]
fn statuses_repeated_without_or_are_alternatives() {
    let (_, _, conditions) = apply("status:in_progress status:completed launch");

    assert_eq!(
        filter_values(&conditions, SystemPropertyKey::STATUS_UUID),
        [vec![
            StatusOption::InProgress.uuid().to_string(),
            StatusOption::Completed.uuid().to_string(),
        ]]
    );
}

/// A file type `type:` names narrows the documents searched to it, by the file
/// types Drive's file type filter groups under it.
#[test]
fn a_file_type_narrows_documents_to_it() {
    let (filters, _, conditions) = apply("type:pdf launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(filters.document_filters.file_types, ["pdf"]);
    assert_eq!(conditions.excluded_sub_types, ["task"]);

    // A group stands for its extensions that search indexes.
    let (filters, _, _) = apply("type:code launch");
    assert!(filters.document_filters.file_types.len() > 1);
    assert!(
        filters
            .document_filters
            .file_types
            .contains(&"rs".to_string())
    );

    // Search indexes no image, so images reach no document.
    let (filters, _, _) = apply("type:images launch");
    assert!(kinds(&filters).is_empty(), "{:?}", kinds(&filters));

    let (filters, _, _) = apply("type:pdf OR type:docx type:email launch");
    assert_eq!(kinds(&filters), ["documents", "emails"]);
    assert_eq!(filters.document_filters.file_types, ["pdf", "docx"]);
}

/// Markdown is Drive's: Markdown documents that are not tasks, snippets or
/// skills, which `type:snippet` and `type:skill` name by their sub type.
#[test]
fn markdown_leaves_out_what_its_sub_types_name() {
    let (filters, _, conditions) = apply("type:md launch");
    assert_eq!(filters.document_filters.file_types, ["md"]);
    assert_eq!(conditions.excluded_sub_types, ["task", "snippet", "skill"]);

    let (filters, _, _) = apply("type:snippet OR type:skill launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(filters.document_filters.sub_types, ["snippet", "skill"]);
    assert!(filters.document_filters.file_types.is_empty());
}

/// `doc` beside a file type keeps every document.
#[test]
fn doc_beside_a_file_type_keeps_every_document() {
    let (filters, _, _) = apply("type:doc type:pdf launch");
    assert!(filters.document_filters.file_types.is_empty());
}

/// A file type and a kind named by its sub type can't be alternatives in one
/// document filter, so the search is refused rather than answered wrong.
#[test]
fn a_file_type_and_a_sub_type_are_refused_together() {
    for query in [
        "type:task OR type:pdf launch",
        "type:task type:md launch",
        "type:snippet type:pdf launch",
    ] {
        let mut filters = every_kind();
        let refused = apply_search_operators(
            &mut filters,
            terms(query),
            MatchType::Partial,
            "macro|me@example.com",
        );
        assert!(
            matches!(refused, Err(SearchError::TypesDontCombine)),
            "{query}: {refused:?}"
        );
    }
    let (filters, _, _) = apply("type:task OR type:snippet launch");
    assert_eq!(filters.document_filters.sub_types, ["snippet", "task"]);
}

/// `open` names every status category a task is still worked on in, so it
/// matches every catalog's options.
#[test]
fn open_names_the_categories_still_worked_on() {
    let (_, read, conditions) = apply("status:open launch");

    assert_eq!(read.operators, 1);
    assert_eq!(
        status_filters(&conditions),
        [(
            [
                StatusOption::BACKLOG_UUID,
                StatusOption::NOT_STARTED_UUID,
                StatusOption::IN_PROGRESS_UUID,
                StatusOption::IN_REVIEW_UUID,
            ]
            .map(|id| id.to_string())
            .to_vec(),
            vec!["backlog", "unstarted", "started"]
        )]
    );
}

/// A category word and an option name in one operator are one filter, OR'd.
#[test]
fn a_category_and_an_option_share_one_status_filter() {
    let (_, _, conditions) = apply("status:done OR status:in_progress launch");

    assert_eq!(
        status_filters(&conditions),
        [(
            vec![
                StatusOption::COMPLETED_UUID.to_string(),
                StatusOption::IN_PROGRESS_UUID.to_string(),
            ],
            vec!["completed"]
        )]
    );
}

fn status_filters(conditions: &TypedConditions) -> Vec<(Vec<String>, Vec<&str>)> {
    conditions
        .property_filters
        .iter()
        .filter(|filter| filter.definition_id == SystemPropertyKey::STATUS_UUID.to_string())
        .map(|filter| {
            (
                filter.values.clone(),
                filter
                    .status_categories
                    .iter()
                    .map(String::as_str)
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn task_operators_narrow_the_search_to_tasks() {
    let (filters, _, conditions) = apply("status:in_progress priority:urgent launch");

    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert_eq!(
        filter_values(&conditions, SystemPropertyKey::STATUS_UUID),
        [vec![StatusOption::InProgress.uuid().to_string()]]
    );
    assert_eq!(
        filter_values(&conditions, SystemPropertyKey::PRIORITY_UUID),
        [vec![PriorityOption::Urgent.uuid().to_string()]]
    );
}

#[test]
fn or_joins_values_and_repeating_requires_each() {
    let (_, _, joined) = apply("assignee:me OR assignee:bo@example.com launch");
    assert_eq!(
        filter_values(&joined, SystemPropertyKey::ASSIGNEES_UUID),
        [vec![VIEWER.to_string(), "macro|bo@example.com".to_string()]]
    );

    let (_, _, both) = apply("assignee:me assignee:Bo@Example.com launch");
    assert_eq!(
        filter_values(&both, SystemPropertyKey::ASSIGNEES_UUID),
        [
            vec![VIEWER.to_string()],
            vec!["macro|bo@example.com".to_string()]
        ]
    );
}

#[test]
fn a_status_joined_across_tasks_and_calls_filters_each() {
    let (filters, _, conditions) = apply("status:completed OR status:missed launch");

    assert_eq!(kinds(&filters), ["documents", "calls"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert_eq!(
        filter_values(&conditions, SystemPropertyKey::STATUS_UUID),
        [vec![StatusOption::Completed.uuid().to_string()]]
    );
    assert_eq!(filters.call_filters.status, Some(CallStatus::Missed));
}

#[test]
fn a_call_status_the_request_contradicts_leaves_calls_out() {
    let mut filters = every_kind();
    filters.call_filters.attended = Some(true);

    apply_to(&mut filters, "status:missed launch");

    assert!(kinds(&filters).is_empty());
}

#[test]
fn author_means_a_task_creator_unless_type_names_documents() {
    let (filters, _, _) = apply("author:me launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert_eq!(filters.document_filters.owners, [VIEWER]);

    let (filters, _, conditions) = apply("type:doc author:ana@example.com launch");
    assert_eq!(kinds(&filters), ["documents"]);
    assert_eq!(conditions.excluded_sub_types, ["task"]);
    assert_eq!(filters.document_filters.owners, ["macro|ana@example.com"]);
}

#[test]
fn an_author_beside_a_sender_without_a_type_names_the_events_organizer() {
    for query in [
        "from:me author:me",
        "author:me from:me",
        "-from:me -author:me",
    ] {
        let (filters, read, _) = apply(query);
        assert_eq!(kinds(&filters), ["calendar"], "{query}");
        assert_eq!(read.operators, 2, "{query}");
        assert!(read.terms.is_empty(), "{query}: {:?}", read.terms);
    }

    let query = "from:ana@example.com author:ana@example.com standup";
    let (filters, read, _) = apply(query);
    let (typed, _, _) = apply(&format!("type:calendar {query}"));
    assert_eq!(kinds(&filters), ["calendar"]);
    assert_eq!(read.terms, ["standup"]);
    assert_eq!(
        filters.calendar_event_filters, typed.calendar_event_filters,
        "the organizer type:calendar names"
    );
}

#[test]
fn operators_that_share_no_kind_match_nothing() {
    for query in [
        "from:me assignee:me",
        "-from:me -assignee:me",
        "status:open from:ana@example.com",
        "assignee:me in:#launch",
        "type:task from:me",
        "type:task -from:me",
        "type:calendar in:launch",
        "type:doc in:#launch",
    ] {
        let (filters, read, _) = apply(query);
        assert!(kinds(&filters).is_empty(), "{query}: {:?}", kinds(&filters));
        assert_eq!(read.operators, 2, "{query}: both are read");
        assert!(read.terms.is_empty(), "{query}: {:?}", read.terms);
    }

    for query in [
        "status:open OR status:missed from:me author:me",
        "type:task OR type:call from:me author:me",
    ] {
        let (filters, read, _) = apply(query);
        assert!(kinds(&filters).is_empty(), "{query}: {:?}", kinds(&filters));
        assert_eq!(read.operators, 4, "{query}: every one is read");
        assert!(read.terms.is_empty(), "{query}: {:?}", read.terms);
    }
}

#[test]
fn an_author_the_request_leaves_out_matches_nothing() {
    let mut filters = every_kind();
    filters.document_filters.owners = vec!["macro|bo@example.com".to_string()];

    apply_to(&mut filters, "author:me launch");

    assert!(kinds(&filters).is_empty());
}

#[test]
fn from_names_senders_and_speakers_beside_a_type() {
    let (filters, read, conditions) = apply("type:channel OR type:call from:me launch");
    assert_eq!(kinds(&filters), ["channels", "calls"]);
    assert_eq!(filters.channel_filters.sender_ids, [VIEWER]);
    assert_eq!(filters.call_filters.speaker_ids, [VIEWER]);
    assert_eq!(read.terms, ["launch"]);
    assert_eq!(conditions.from_me, Some(true));
}

#[test]
fn from_names_who_sent_it_on_every_kind_with_a_sender() {
    let (filters, read, conditions) = apply("from:Ana@Example.com launch");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com"]
    );
    assert_eq!(filters.call_filters.speaker_ids, ["macro|ana@example.com"]);
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["ana@example.com"],
        "events that address organized"
    );
    assert_eq!(
        filters.email_filters.text_matches,
        [item_filters::EmailTextMatch {
            part: item_filters::EmailTextPart::From,
            text: "ana@example.com".to_string(),
            exclude: false,
        }],
        "mail from that address, as Mail's from: reads it"
    );
    assert_eq!(read.terms, ["launch"]);
    assert!(conditions.names_senders);
    assert_eq!(conditions.from_me, None);

    let (filters, _, conditions) = apply("from:me launch");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(filters.channel_filters.sender_ids, [VIEWER]);
    assert!(filters.email_filters.text_matches.is_empty());
    assert_eq!(
        conditions.from_me,
        Some(true),
        "mail from the caller's inboxes"
    );
}

#[test]
fn from_beside_a_channel_keeps_the_search_to_that_channel() {
    let (filters, read, _) = apply("from:ana@example.com in:#launch test");
    assert_eq!(kinds(&filters), ["channels", "calls"]);
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com"]
    );
    assert_eq!(read.names().channels, ["launch"]);
    assert_eq!(read.terms, ["test"]);
}

#[test]
fn from_stays_mails_where_only_email_is_left() {
    for query in ["type:email -from:me launch", "type:email from:me launch"] {
        let (filters, read, _) = apply(query);
        assert!(
            filters.channel_filters.sender_ids.is_empty(),
            "{query}: {:?}",
            read.terms
        );
        assert!(
            read.terms.iter().any(|term| term.contains("from:")),
            "{query}: the email operators read it"
        );
    }

    let mut mail_only = every_kind();
    mail_only.should_include_documents = false;
    mail_only.should_include_chats = false;
    mail_only.should_include_agent_sessions = false;
    mail_only.should_include_channels = false;
    mail_only.should_include_call_records = false;
    mail_only.should_include_projects = false;
    mail_only.should_include_calendar_events = false;
    for query in [
        "from:me in:travel lunch",
        "from:ana@example.com OR from:me lunch",
        "-from:ana@example.com OR -from:me lunch",
    ] {
        let (read, conditions) = apply_to(&mut mail_only.clone(), query);
        assert_eq!(read.operators, 0, "{query}: Mail's own field is unchanged");
        assert!(conditions.mail_from.is_empty(), "{query}");
    }
}

#[test]
fn me_or_an_address_is_read_where_the_request_reaches_more_than_email() {
    let mut email_and_documents = every_kind();
    email_and_documents.should_include_chats = false;
    email_and_documents.should_include_agent_sessions = false;
    email_and_documents.should_include_channels = false;
    email_and_documents.should_include_call_records = false;
    email_and_documents.should_include_projects = false;
    email_and_documents.should_include_calendar_events = false;
    for query in [
        "from:ana@example.com OR from:me launch",
        "type:email from:ana@example.com OR from:me launch",
    ] {
        let mut filters = email_and_documents.clone();
        let (read, conditions) = apply_to(&mut filters, query);
        assert_eq!(
            read.terms,
            ["launch"],
            "{query}: Mail's operators read no OR"
        );
        assert_eq!(kinds(&filters), ["emails"], "{query}");
        assert_eq!(
            conditions.mail_from,
            [mail_from(true, &["ana@example.com"])],
            "{query}"
        );
    }
}

#[test]
fn from_a_name_is_read_here_where_it_reaches_channels_or_calls() {
    let (_, read, _) = apply("from:ana launch");
    assert_eq!(read.operators, 1);
    assert_eq!(read.terms, ["launch"]);
    assert_eq!(read.names().people, ["ana"]);
}

#[test]
fn one_of_two_senders_by_address_is_mail_from_either() {
    let (filters, _, conditions) = apply("from:ana@example.com OR from:bo@example.com launch");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com", "macro|bo@example.com"]
    );
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["ana@example.com", "bo@example.com"],
        "an event organized by either"
    );
    assert!(filters.email_filters.text_matches.is_empty());
    assert_eq!(conditions.from_me, None);
    assert_eq!(
        conditions.mail_from,
        [mail_from(false, &["ana@example.com", "bo@example.com"])]
    );
}

#[test]
fn me_or_an_address_beside_a_search_of_email_is_mail_from_either() {
    for query in [
        "from:ana@example.com OR from:me type:email launch",
        "type:email from:Ana@Example.com or from:me launch",
    ] {
        let (filters, read, conditions) = apply(query);
        assert_eq!(kinds(&filters), ["emails"], "{query}");
        assert_eq!(
            read.terms,
            ["launch"],
            "{query}: Mail's operators read no OR"
        );
        assert_eq!(conditions.from_me, None, "{query}");
        assert_eq!(
            conditions.mail_from,
            [mail_from(true, &["ana@example.com"])],
            "{query}"
        );
    }

    let (filters, read, conditions) =
        apply("from:ana@example.com OR from:me newer_than:30d launch");
    assert!(
        kinds(&filters).contains(&"emails"),
        "the date reaches mail from either"
    );
    assert_eq!(read.terms, ["newer_than:30d", "launch"]);
    assert_eq!(
        conditions.mail_from,
        [mail_from(true, &["ana@example.com"])]
    );
}

#[test]
fn a_minus_from_me_beside_me_or_an_address_keeps_the_mail() {
    let (filters, _, conditions) = apply("from:ana@example.com OR from:me -from:me launch");
    assert!(
        kinds(&filters).contains(&"emails"),
        "Ana's mail is from either and not from me"
    );
    assert_eq!(conditions.from_me, Some(false));
    assert_eq!(
        conditions.mail_from,
        [mail_from(true, &["ana@example.com"])]
    );
}

#[test]
fn a_minus_from_joined_by_or_beside_a_search_of_email_leaves_out_each_sender() {
    let (filters, read, conditions) = apply("type:email -from:ana@example.com OR -from:me launch");
    assert_eq!(kinds(&filters), ["emails"]);
    assert_eq!(read.terms, ["launch"], "no OR is a word to find");
    assert_eq!(
        filters.email_filters.text_matches,
        [email_from("ana@example.com", true)]
    );
    assert_eq!(conditions.from_me, Some(false));
}

#[test]
fn a_minus_from_joined_by_or_beside_an_inbox_leaves_out_each_sender() {
    let (filters, read, conditions) =
        apply("-from:ana OR -from:bo@example.com inbox:work@example.com launch");
    assert_eq!(kinds(&filters), ["emails"]);
    assert_eq!(read.terms, ["launch"]);
    assert_eq!(
        filters.email_filters.text_matches,
        [email_from("ana", true), email_from("bo@example.com", true)],
        "a name leaves out the mail Mail's -from: of it would"
    );
    assert_eq!(conditions.from_me, None);
}

#[test]
fn a_name_among_senders_joined_by_or_still_leaves_email_out() {
    let (filters, _, conditions) = apply("from:ana OR from:me launch");
    assert_eq!(kinds(&filters), ["channels", "calls", "calendar"]);
    assert!(conditions.mail_from.is_empty());

    let (filters, read, conditions) = apply("from:ana OR from:me type:email launch");
    assert_eq!(kinds(&filters), ["emails"]);
    assert_eq!(
        read.terms,
        ["from:ana", "from:me", "launch"],
        "Mail's operators read them, one sender each"
    );
    assert!(conditions.mail_from.is_empty());
}

#[test]
fn each_from_joined_by_or_is_a_sender_group_of_its_own() {
    let (filters, _, conditions) = apply(
        "type:email from:ana@example.com OR from:bo@example.com from:Bo@Example.com OR from:me launch",
    );
    assert_eq!(kinds(&filters), ["emails"]);
    assert_eq!(conditions.from_me, None);
    assert_eq!(
        conditions.mail_from,
        [
            mail_from(false, &["ana@example.com", "bo@example.com"]),
            mail_from(true, &["bo@example.com"]),
        ],
        "the caller's own addresses decide what both meet"
    );
}

#[test]
fn two_senders_leave_calls_out_unless_type_asks_for_calls() {
    let (filters, _, _) = apply("from:me from:bo@example.com launch");
    assert!(
        !kinds(&filters).contains(&"calls"),
        "a call search can't ask for a segment by each"
    );
}

#[test]
fn in_without_a_hash_names_the_channel_and_the_mail_label() {
    let (filters, read, _) = apply("in:Travel lunch");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls"]);
    assert_eq!(read.names().channels, ["Travel"]);
    assert_eq!(
        filters.email_filters.label_names,
        [item_filters::EmailLabelMatch {
            name: "Travel".to_string(),
            exclude: false,
        }]
    );
    assert_eq!(read.terms, ["lunch"]);

    let (filters, read, _) = apply("in:#launch OR in:travel lunch");
    assert_eq!(read.names().channels, ["launch", "travel"]);
    assert_eq!(filters.email_filters.label_names.len(), 1, "the one label");

    let (filters, _, _) = apply("in:launch OR in:travel lunch");
    assert_eq!(
        kinds(&filters),
        ["channels", "calls"],
        "mail can't meet either of two labels"
    );
    assert!(filters.email_filters.label_names.is_empty());
}

#[test]
fn in_names_a_mail_view_and_stays_mails_where_only_email_is_left() {
    for query in [
        "in:inbox lunch",
        "in:sent lunch",
        "in:focus lunch",
        "-in:travel lunch",
        "type:email in:travel lunch",
    ] {
        let (filters, read, _) = apply(query);
        assert!(read.names().channels.is_empty(), "{query}");
        assert!(filters.email_filters.label_names.is_empty(), "{query}");
    }
}

#[test]
fn from_an_address_names_that_user_as_sender() {
    let (filters, read, _) = apply("type:channel from:Ana@Example.com launch");
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com"]
    );
    assert_eq!(read.terms, ["launch"]);
}

#[test]
fn from_requires_each_sender_and_refuses_two_speakers() {
    let (filters, _, conditions) = apply("type:channel from:me from:bo@example.com launch");
    assert!(kinds(&filters).is_empty(), "a message has one sender");
    assert!(conditions.names_senders);

    let refused = apply_search_operators(
        &mut every_kind(),
        terms("type:call from:me from:bo@example.com launch"),
        MatchType::Partial,
        VIEWER,
    );
    assert!(matches!(refused, Err(SearchError::SpeakersDontCombine)));
}

#[test]
fn in_hash_names_a_label_in_a_search_that_cannot_reach_channels() {
    let mut filters = every_kind();
    filters.should_include_channels = false;
    filters.should_include_call_records = false;

    let (read, _) = apply_to(&mut filters, "in:#travel lunch");

    assert_eq!(read.operators, 0);
    assert_eq!(
        read.terms,
        ["in:#travel", "lunch"],
        "the email operators read it"
    );
}

#[test]
fn in_hash_names_a_label_where_the_other_operators_leave_only_email() {
    for query in [
        "type:email in:#travel lunch",
        "inbox:ana@example.com in:#travel lunch",
    ] {
        let (filters, read, _) = apply(query);

        assert!(
            read.terms.contains(&"in:#travel".to_string()),
            "{query}: {:?}",
            read.terms
        );
        assert_eq!(kinds(&filters), ["emails"], "{query}");
    }
}

#[test]
fn named_operators_narrow_to_the_kinds_they_apply_to() {
    let (filters, read, _) = apply("tag:finance launch");
    assert_eq!(
        kinds(&filters),
        [
            "documents",
            "chats",
            "agent_sessions",
            "emails",
            "calls",
            "folders",
            "calendar"
        ],
        "channels carry no tags"
    );
    assert_eq!(
        read.names(),
        TypedNames {
            tags: vec!["finance".to_string()],
            ..TypedNames::default()
        }
    );

    let (filters, _, _) = apply("inbox:ana@example.com launch");
    assert_eq!(kinds(&filters), ["emails"]);

    let (filters, read, _) = apply("in:#Launch notes");
    assert_eq!(kinds(&filters), ["channels", "calls"]);
    assert_eq!(read.names().channels, ["Launch"]);
}

#[test]
fn a_search_that_does_not_read_words_reads_no_operators() {
    let mut filters = every_kind();
    let (read, _) =
        apply_search_operators(&mut filters, terms("type:task"), MatchType::Regexp, VIEWER)
            .unwrap();

    assert_eq!(read.operators, 0);
    assert_eq!(read.terms, ["type:task"]);
    assert_eq!(kinds(&filters), kinds(&every_kind()));
}

#[test]
fn too_many_channel_names_are_refused() {
    let query = (0..=MAX_CHANNEL_NAMES)
        .map(|n| format!("in:#c{n}"))
        .collect::<Vec<_>>()
        .join(" ");

    let refused =
        apply_search_operators(&mut every_kind(), terms(&query), MatchType::Partial, VIEWER);

    assert!(matches!(
        refused,
        Err(SearchError::TooManyChannelNames(MAX_CHANNEL_NAMES))
    ));
}

#[test]
fn a_channel_name_that_reaches_nothing_leaves_the_label_to_search() {
    let names = named(&[], &[], &[("launch", 20)]);

    let (mut filters, read, _) = apply("in:travel lunch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["emails"], "no channel is called travel");

    let (mut filters, read, _) = apply("in:launch notes");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["emails", "channels", "calls"]);
    assert_eq!(filters.channel_filters.channel_ids, [id(20)]);
}

#[test]
fn operators_alone_search_email_alone() {
    let (filters, read, _) = apply("inbox:ana@example.com");
    assert!(read.terms.is_empty());
    assert!(!reaches_beyond_email(&filters, false, false, false));

    let (filters, read, _) = apply("type:task status:in_progress");
    assert!(read.terms.is_empty());
    assert!(
        reaches_beyond_email(&filters, false, false, false),
        "tasks match words"
    );
}

/// The operator name reads of these tests: tag options, inboxes, channels
/// and people's names as fixed tables.
#[derive(Default)]
struct FixedNames {
    tag_options: Vec<TagOption>,
    inboxes: Vec<InboxAddress>,
    channels: Vec<(String, Uuid)>,
    people: Vec<(String, Vec<String>)>,
}

impl OperatorNameSource for FixedNames {
    async fn tag_options(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<TagOption>, Report> {
        Ok(self.tag_options.clone())
    }

    async fn inboxes(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<InboxAddress>, Report> {
        Ok(self.inboxes.clone())
    }

    async fn own_organizers(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<OwnOrganizers, Report> {
        Ok(OwnOrganizers::default())
    }

    async fn channels_named(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        name: &str,
        _: usize,
    ) -> Result<Vec<Uuid>, Report> {
        Ok(self
            .channels
            .iter()
            .filter(|(channel, _)| channel == name)
            .map(|(_, id)| *id)
            .collect())
    }

    async fn people_named(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        name: &str,
        _: usize,
    ) -> Result<Vec<String>, Report> {
        Ok(self
            .people
            .iter()
            .filter(|(person, _)| person == name)
            .flat_map(|(_, ids)| ids.clone())
            .collect())
    }
}

/// Names as the operator name lookup resolves them for these tests, read
/// through the real lookup from fixed tables.
fn named(
    tags: &[(&str, &[u128])],
    inboxes: &[(&str, u128)],
    channels: &[(&str, u128)],
) -> NamedIds {
    let source = FixedNames {
        tag_options: tags
            .iter()
            .flat_map(|(name, ids)| {
                ids.iter().map(|id| TagOption {
                    label: name.to_string(),
                    option_id: Uuid::from_u128(*id),
                })
            })
            .collect(),
        inboxes: inboxes
            .iter()
            .map(|(address, id)| InboxAddress {
                link_id: Uuid::from_u128(*id),
                address: address.to_string(),
            })
            .collect(),
        channels: channels
            .iter()
            .map(|(name, id)| (name.to_string(), Uuid::from_u128(*id)))
            .collect(),
        people: Vec::new(),
    };
    let names = TypedNames {
        tags: tags.iter().map(|(name, _)| name.to_string()).collect(),
        inboxes: inboxes
            .iter()
            .map(|(address, _)| address.to_string())
            .collect(),
        channels: channels.iter().map(|(name, _)| name.to_string()).collect(),
        people: Vec::new(),
        own_organizers: false,
    };
    resolve(source, &names)
}

/// `names` as the real lookup resolves them from `source` for the viewer.
fn resolve(source: FixedNames, names: &TypedNames) -> NamedIds {
    let viewer = MacroUserId::parse_from_str(VIEWER)
        .expect("a valid viewer")
        .lowercase();
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a test runtime")
        .block_on(OperatorNamesService(source).resolve(&viewer, names))
        .expect("fixed names resolve")
}

fn id(n: u128) -> String {
    Uuid::from_u128(n).to_string()
}

fn tags_for(query: &str, named: &NamedIds, requested: TagFilter) -> TagFilter {
    let (mut filters, read, _) = apply(&format!("{query} launch"));
    apply_names(&read, named, &mut filters, requested, VIEWER).0
}

fn groups(groups: &[&[u128]]) -> TagFilter {
    TagFilter {
        groups: groups
            .iter()
            .map(|group| group.iter().map(|n| id(*n)).collect())
            .collect(),
    }
}

#[test]
fn tags_join_with_or_and_require_each_otherwise() {
    let names = named(
        &[("finance", &[1]), ("legal", &[2]), ("q3", &[3])],
        &[],
        &[],
    );

    assert_eq!(
        tags_for("tag:finance OR tag:legal", &names, TagFilter::default()),
        groups(&[&[1, 2]])
    );
    assert_eq!(
        tags_for("tag:finance tag:legal", &names, TagFilter::default()),
        groups(&[&[1], &[2]])
    );
    assert_eq!(
        tags_for(
            "tag:finance OR tag:legal tag:q3",
            &names,
            TagFilter::default()
        ),
        groups(&[&[1, 2], &[3]])
    );
}

#[test]
fn a_tag_name_in_several_tag_sets_is_one_group_beside_another_tag() {
    let names = named(&[("finance", &[1, 4]), ("q3", &[3])], &[], &[]);

    assert_eq!(
        tags_for("tag:finance tag:q3", &names, TagFilter::default()),
        groups(&[&[1, 4], &[3]])
    );
}

#[test]
fn typed_tags_are_required_beside_the_requests_own() {
    let names = named(&[("finance", &[1]), ("legal", &[2])], &[], &[]);

    assert_eq!(
        tags_for(
            "tag:finance",
            &names,
            TagFilter::requested(vec![id(9)], false)
        ),
        groups(&[&[9], &[1]])
    );
    assert_eq!(
        tags_for(
            "tag:finance OR tag:legal",
            &names,
            TagFilter::requested(vec![id(8), id(9)], false)
        ),
        groups(&[&[8, 9], &[1, 2]])
    );
    assert_eq!(
        tags_for(
            "tag:finance",
            &names,
            TagFilter::requested(vec![id(8), id(9)], true)
        ),
        groups(&[&[8], &[9], &[1]])
    );
    assert_eq!(
        tags_for("tag:finance", &names, groups(&[&[1]])),
        groups(&[&[1]]),
        "a group already required changes nothing"
    );
}

#[test]
fn a_tag_name_that_reaches_nothing_matches_nothing() {
    let names = named(&[("finance", &[])], &[], &[]);
    let (mut filters, read, _) = apply("tag:finance launch");

    let (tags, _) = apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);

    assert!(kinds(&filters).is_empty());
    assert_eq!(tags, TagFilter::default());
}

#[test]
fn names_narrow_the_requests_own_inboxes_and_channels() {
    let names = named(&[], &[("ana@example.com", 10)], &[("launch", 20)]);

    let mut filters = every_kind();
    filters.email_filters.link_ids = vec![id(11)];
    let (read, _) = apply_to(&mut filters, "inbox:ana@example.com launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert!(
        kinds(&filters).is_empty(),
        "the request reads another inbox only"
    );

    let mut filters = every_kind();
    filters.channel_filters.channel_ids = vec![id(20), id(21)];
    let (read, _) = apply_to(&mut filters, "in:#launch notes");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(filters.channel_filters.channel_ids, [id(20)]);
}

#[test]
fn inbox_and_channel_names_narrow_to_what_they_reach() {
    let names = named(&[], &[("ana@example.com", 10)], &[("launch", 20)]);

    let (mut filters, read, _) = apply("inbox:ana@example.com launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["emails"]);
    assert_eq!(filters.email_filters.link_ids, [id(10)]);

    let (mut filters, read, _) = apply("in:#Launch notes");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["channels", "calls"]);
    assert_eq!(filters.channel_filters.channel_ids, [id(20)]);
    assert_eq!(filters.call_filters.channel_ids, [id(20)]);

    let (mut filters, read, _) = apply("inbox:bo@example.com launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert!(
        kinds(&filters).is_empty(),
        "an inbox the caller doesn't read"
    );

    let (mut filters, read, _) = apply("in:#ops launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert!(kinds(&filters).is_empty(), "a channel the caller isn't in");
}

/// People's names as the operator name lookup resolves them for these
/// tests, read through the real lookup from a fixed directory.
fn people(named: &[(&str, &[&str])]) -> NamedIds {
    let source = FixedNames {
        people: named
            .iter()
            .map(|(name, ids)| {
                (
                    name.to_string(),
                    ids.iter().map(|id| id.to_string()).collect(),
                )
            })
            .collect(),
        ..FixedNames::default()
    };
    let names = TypedNames {
        people: named.iter().map(|(name, _)| name.to_string()).collect(),
        ..TypedNames::default()
    };
    resolve(source, &names)
}

#[test]
fn a_persons_name_reads_as_an_operator_its_people_known_once_it_resolves() {
    let (_, read, conditions) = apply("assignee:Pine budget");
    assert_eq!(read.operators, 1);
    assert_eq!(read.terms, ["budget"]);
    assert!(conditions.property_filters.is_empty());
    assert_eq!(read.names().people, ["pine"]);

    let (_, read, _) = apply("assignee:pine@ budget");
    assert_eq!(read.operators, 0, "a half-typed address names no one");
}

#[test]
fn an_assignee_by_name_is_any_of_the_people_it_names_beside_me() {
    let names = people(&[(
        "pine",
        &["macro|pine@example.com", "macro|pinero@example.com"],
    )]);
    let (mut filters, read, _) = apply("assignee:me OR assignee:pine budget");
    let (_, property_filters) =
        apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);

    assert_eq!(property_filters.len(), 1);
    assert_eq!(
        property_filters[0].definition_id,
        SystemPropertyKey::ASSIGNEES_UUID.to_string()
    );
    assert_eq!(
        property_filters[0].values,
        [VIEWER, "macro|pine@example.com", "macro|pinero@example.com"]
    );
    assert_eq!(kinds(&filters), ["documents"]);
}

#[test]
fn an_author_by_name_narrows_the_documents_to_theirs() {
    let names = people(&[("pine", &["macro|pine@example.com"])]);
    let (mut filters, read, _) = apply("author:pine budget");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(filters.document_filters.owners, ["macro|pine@example.com"]);
    assert_eq!(kinds(&filters), ["documents"]);
}

#[test]
fn from_a_name_names_its_people_as_senders_and_keeps_mails_own_match() {
    let names = people(&[(
        "ana",
        &["macro|ana@example.com", "macro|anabel@example.com"],
    )]);
    let (mut filters, read, conditions) = apply("from:Ana budget");
    assert!(conditions.names_senders);
    assert_eq!(
        filters.email_filters.text_matches,
        [item_filters::EmailTextMatch {
            part: item_filters::EmailTextPart::From,
            text: "ana".to_string(),
            exclude: false,
        }],
        "mail from anyone that name names, external senders too"
    );

    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com", "macro|anabel@example.com"]
    );
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["ana@example.com", "anabel@example.com"]
    );
    assert_eq!(
        filters.call_filters.speaker_ids,
        ["macro|ana@example.com", "macro|anabel@example.com"]
    );
}

#[test]
fn a_name_that_names_nobody_leaves_out_what_its_operator_narrows() {
    let nobody = people(&[]);

    let (mut filters, read, _) = apply("assignee:zed budget");
    let (_, property_filters) =
        apply_names(&read, &nobody, &mut filters, TagFilter::default(), VIEWER);
    assert!(property_filters.is_empty());
    assert!(kinds(&filters).is_empty());

    let (mut filters, read, _) = apply("from:zed budget");
    apply_names(&read, &nobody, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(
        kinds(&filters),
        ["emails"],
        "mail still matches a sender by that name"
    );
}

#[test]
fn a_search_names_at_most_five_people_by_name() {
    let mut filters = every_kind();
    let five = "from:a OR from:b OR from:c OR from:d OR from:e OR from:A launch";
    assert!(
        apply_search_operators(&mut filters, terms(five), MatchType::Partial, VIEWER).is_ok(),
        "a repeated name counts once"
    );
    let mut filters = every_kind();
    let six = "from:a OR from:b OR from:c OR from:d OR from:e OR from:f launch";
    assert!(matches!(
        apply_search_operators(&mut filters, terms(six), MatchType::Partial, VIEWER),
        Err(SearchError::TooManyPersonNames(MAX_PERSON_NAMES))
    ));
}

#[test]
fn only_names_whose_operator_still_reaches_a_kind_are_looked_up() {
    let (mut filters, read, _) = apply("from:ana launch");
    assert_eq!(read.names_reaching(&filters).people, ["ana"]);
    filters.should_include_channels = false;
    filters.should_include_call_records = false;
    assert_eq!(
        read.names_reaching(&filters).people,
        ["ana"],
        "an organizer's name reaches calendar events"
    );
    filters.should_include_calendar_events = false;
    assert!(
        read.names_reaching(&filters).people.is_empty(),
        "a sender's name reaches no channel, call or event left"
    );

    let (mut filters, read, _) = apply("assignee:pine launch");
    assert_eq!(read.names_reaching(&filters).people, ["pine"]);
    filters.should_include_documents = false;
    assert!(read.names_reaching(&filters).people.is_empty());
}

#[test]
fn an_address_and_a_name_together_are_any_of_them() {
    let names = people(&[("pine", &["macro|pine@example.com"])]);
    let (mut filters, read, _) = apply("author:bo@example.com OR author:pine launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(
        filters.document_filters.owners,
        ["macro|bo@example.com", "macro|pine@example.com"]
    );
}

#[test]
fn two_senders_by_name_must_each_hold() {
    let names = people(&[
        (
            "ana",
            &["macro|ana@example.com", "macro|anabel@example.com"],
        ),
        ("anabel", &["macro|anabel@example.com"]),
    ]);
    let (mut filters, read, _) = apply("type:channel from:ana from:anabel launch");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|anabel@example.com"]
    );
}

#[test]
fn a_sender_alone_by_a_name_naming_nobody_leaves_channels_and_calls_out() {
    let names = people(&[]);
    let (mut filters, read, _) = apply("from:zed");
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert!(!filters.should_include_channels);
    assert!(!filters.should_include_call_records);
}

/// Each name `type:` gives calendar events.
const CALENDAR_TYPES: [&str; 6] = [
    "calendar",
    "calendars",
    "event",
    "events",
    "meeting",
    "meetings",
];

#[test]
fn from_and_author_beside_a_calendar_type_name_its_organizer() {
    for calendar in CALENDAR_TYPES {
        for operator in ["from", "author"] {
            let query = format!("type:{calendar} {operator}:Ana@Example.com");
            let (filters, read, _) = apply(&query);
            assert_eq!(read.operators, 2, "{query}");
            assert!(read.terms.is_empty(), "{query}: {:?}", read.terms);
            assert_eq!(kinds(&filters), ["calendar"], "{query}");
            assert_eq!(
                filters.calendar_event_filters.organizers,
                ["ana@example.com"],
                "{query}"
            );
            assert!(read.names_organizer(), "{query}");
        }
    }
}

const TEAM_CALENDAR: &str = "team123@group.calendar.example.com";

/// The viewer's organizers: `addresses` and a group calendar they write.
fn own_organizers(addresses: &[&str]) -> NamedIds {
    NamedIds::default().with_own_organizers(OwnOrganizers {
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
        group_calendars: vec![TEAM_CALENDAR.to_string()],
    })
}

#[test]
fn me_as_an_organizer_is_each_own_inbox_and_what_the_caller_made_on_its_group_calendars() {
    for query in [
        "type:meeting from:me",
        "author:me type:event",
        "type:calendar author:me",
    ] {
        let (mut filters, read, _) = apply(query);
        assert!(
            filters.calendar_event_filters.organizers.is_empty(),
            "{query}: known once the caller's inboxes are read"
        );
        assert!(read.names_reaching(&filters).own_organizers, "{query}");

        let own = own_organizers(&["viewer@example.com", "viewer@outlook.example"]);
        apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
        assert_eq!(kinds(&filters), ["calendar"], "{query}");
        assert_eq!(
            filters.calendar_event_filters.organizers,
            ["viewer@example.com", "viewer@outlook.example"],
            "{query}: a group calendar names nobody on its own"
        );
        assert_eq!(
            own_organizer_calendars(&read, &own, &filters),
            OrganizerCalendars {
                calendars: vec![TEAM_CALENDAR.to_string()],
                creators: vec![
                    "viewer@example.com".to_string(),
                    "viewer@outlook.example".to_string()
                ],
            },
            "{query}: only the events the caller made there"
        );
    }
}

#[test]
fn group_calendars_count_only_while_every_organizer_operator_names_me() {
    let own = own_organizers(&["viewer@example.com"]);
    let calendars = |query: &str| {
        let (mut filters, read, _) = apply(query);
        apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
        own_organizer_calendars(&read, &own, &filters)
    };

    assert_eq!(
        calendars("type:calendar from:me OR from:ana@example.com").calendars,
        [TEAM_CALENDAR],
        "me among the alternatives"
    );
    assert_eq!(
        calendars("type:calendar from:me author:me").calendars,
        [TEAM_CALENDAR]
    );
    assert_eq!(
        calendars("type:calendar from:me author:Viewer@Example.com"),
        OrganizerCalendars::default(),
        "a typed address stands for itself alone"
    );
    assert_eq!(
        calendars("type:calendar from:ana@example.com"),
        OrganizerCalendars::default()
    );
    assert_eq!(
        calendars("type:task assignee:me launch"),
        OrganizerCalendars::default(),
        "no organizer named"
    );

    let (mut filters, read, _) = apply("from:me launch");
    apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
    filters.should_include_calendar_events = false;
    assert_eq!(
        own_organizer_calendars(&read, &own, &filters),
        OrganizerCalendars::default(),
        "events no longer searched"
    );
}

#[test]
fn me_with_no_inbox_of_their_own_organized_no_event() {
    let (mut filters, read, _) = apply("type:calendar from:me");
    apply_names(
        &read,
        &NamedIds::default(),
        &mut filters,
        TagFilter::default(),
        VIEWER,
    );
    assert!(kinds(&filters).is_empty());
}

#[test]
fn own_organizers_are_read_only_for_an_organizer_me_on_events_still_searched() {
    let (_, read, _) = apply("type:calendar from:ana@example.com");
    assert!(!read.names().own_organizers);
    let (filters, read, _) = apply("type:calendar from:ana@example.com");
    assert!(!read.names_reaching(&filters).own_organizers);

    let (mut filters, read, _) = apply("from:me launch");
    assert!(read.names_reaching(&filters).own_organizers);
    filters.should_include_calendar_events = false;
    assert!(!read.names_reaching(&filters).own_organizers);

    let (filters, read, _) = apply("assignee:me type:task launch");
    assert!(!read.names_reaching(&filters).own_organizers);
}

#[test]
fn an_organizer_by_name_is_the_people_it_names() {
    let names = people(&[(
        "ana",
        &["macro|ana@example.com", "macro|anabel@example.com"],
    )]);
    let (mut filters, read, _) = apply("type:events author:ana");
    assert_eq!(read.names_reaching(&filters).people, ["ana"]);
    apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["calendar"]);
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["ana@example.com", "anabel@example.com"]
    );

    let (mut filters, read, _) = apply("type:events from:zed");
    apply_names(
        &read,
        &people(&[]),
        &mut filters,
        TagFilter::default(),
        VIEWER,
    );
    assert!(kinds(&filters).is_empty(), "a name naming nobody");
}

#[test]
fn organizers_joined_by_or_are_any_of_them_and_repeated_must_each_hold() {
    let own = own_organizers(&["viewer@example.com"]);

    let (mut filters, read, _) = apply("type:calendar from:me OR from:ana@example.com");
    apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["ana@example.com", "viewer@example.com"]
    );

    let (filters, _, _) = apply("type:calendar from:ana@example.com author:bo@example.com");
    assert!(kinds(&filters).is_empty(), "an event has one organizer");

    let (mut filters, read, _) = apply("type:calendar from:me author:Viewer@Example.com");
    apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
    assert_eq!(kinds(&filters), ["calendar"]);
    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["viewer@example.com"]
    );
}

#[test]
fn me_or_a_person_by_name_is_everything_me_finds_and_their_events() {
    let named = own_organizers(&["viewer@example.com"]).with_people(vec![(
        "ana".to_string(),
        vec!["macro|ana@example.com".to_string()],
    )]);

    let (mut filters, read, _) = apply("type:calendar from:me OR from:ana");
    apply_names(&read, &named, &mut filters, TagFilter::default(), VIEWER);

    assert_eq!(
        filters.calendar_event_filters.organizers,
        ["viewer@example.com", "ana@example.com"]
    );
    assert_eq!(
        own_organizer_calendars(&read, &named, &filters),
        OrganizerCalendars {
            calendars: vec![TEAM_CALENDAR.to_string()],
            creators: vec!["viewer@example.com".to_string()],
        },
        "what the caller made on their group calendars still counts beside Ana"
    );
}

#[test]
fn an_organizer_the_request_leaves_out_matches_no_event() {
    let mut filters = every_kind();
    filters.calendar_event_filters.organizers = vec!["bo@example.com".to_string()];
    apply_to(&mut filters, "type:calendar from:ana@example.com");
    assert!(kinds(&filters).is_empty());
}

#[test]
fn author_beside_tasks_and_events_names_the_creator_and_the_organizer() {
    let (filters, read, _) = apply("type:meeting OR type:task author:me launch");
    assert_eq!(kinds(&filters), ["documents", "calendar"]);
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert_eq!(filters.document_filters.owners, [VIEWER]);
    assert!(read.names_reaching(&filters).own_organizers);
}

fn mail_from(me: bool, addresses: &[&str]) -> MailFrom {
    MailFrom {
        me,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    }
}

fn email_from(text: &str, exclude: bool) -> item_filters::EmailTextMatch {
    item_filters::EmailTextMatch {
        part: item_filters::EmailTextPart::From,
        text: text.to_string(),
        exclude,
    }
}

#[test]
fn a_minus_from_leaves_out_who_sent_it_on_every_kind_with_a_sender() {
    let (filters, read, conditions) = apply("-from:Ana@Example.com launch");
    assert_eq!(read.operators, 1);
    assert_eq!(read.terms, ["launch"]);
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert!(filters.channel_filters.sender_ids.is_empty());
    assert!(filters.call_filters.speaker_ids.is_empty());
    assert!(filters.calendar_event_filters.organizers.is_empty());
    assert_eq!(
        conditions.left_out,
        LeftOut {
            senders: vec!["macro|ana@example.com".to_string()],
            organizers: vec!["ana@example.com".to_string()],
            ..LeftOut::default()
        }
    );
    assert_eq!(
        filters.email_filters.text_matches,
        [email_from("ana@example.com", true)],
        "mail not from that address, as Mail's -from: reads it"
    );
    assert!(
        conditions.names_senders,
        "a channel or call by name has no sender"
    );
    assert_eq!(conditions.from_me, None);

    let (filters, _, conditions) = apply("-from:me");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(conditions.left_out.senders, [VIEWER]);
    assert!(
        conditions.left_out.organizers.is_empty(),
        "known once the caller's inboxes are read"
    );
    assert!(filters.email_filters.text_matches.is_empty());
    assert_eq!(
        conditions.from_me,
        Some(false),
        "mail from none of the caller's inboxes"
    );
}

#[test]
fn a_minus_from_me_beside_a_calendar_type_leaves_out_every_event_from_me_finds() {
    for query in [
        "-from:me type:calendar",
        "type:meeting -from:me sync",
        "-author:me type:event",
    ] {
        let (mut filters, read, conditions) = apply(query);
        assert_eq!(read.operators, 2, "{query}");
        assert_eq!(kinds(&filters), ["calendar"], "{query}");
        assert!(
            read.names_organizer(),
            "{query}: lists the rest with no word"
        );
        assert!(read.names_reaching(&filters).own_organizers, "{query}");

        let own = own_organizers(&["viewer@example.com", "viewer@outlook.example"]);
        apply_names(&read, &own, &mut filters, TagFilter::default(), VIEWER);
        let mut left_out = conditions.left_out;
        leave_out_names(&read, &own, &mut left_out);
        assert_eq!(kinds(&filters), ["calendar"], "{query}");
        assert!(
            filters.calendar_event_filters.organizers.is_empty(),
            "{query}: no organizer is required"
        );
        assert_eq!(
            own_organizer_calendars(&read, &own, &filters),
            OrganizerCalendars::default(),
            "{query}"
        );
        assert_eq!(
            left_out.organizers,
            ["viewer@example.com", "viewer@outlook.example"],
            "{query}"
        );
        assert_eq!(
            left_out.organizer_calendars,
            OrganizerCalendars {
                calendars: vec![TEAM_CALENDAR.to_string()],
                creators: vec![
                    "viewer@example.com".to_string(),
                    "viewer@outlook.example".to_string()
                ],
            },
            "{query}: and what the caller made on their group calendars"
        );
    }
}

#[test]
fn minus_senders_leave_out_each_of_them_whether_joined_by_or_or_not() {
    for query in [
        "-from:ana@example.com -from:bo@example.com launch",
        "-from:ana@example.com OR -from:bo@example.com launch",
    ] {
        let (filters, read, conditions) = apply(query);
        assert_eq!(read.terms, ["launch"], "{query}");
        assert_eq!(
            kinds(&filters),
            ["emails", "channels", "calls", "calendar"],
            "{query}: a call can meet both, segment by segment"
        );
        assert_eq!(
            conditions.left_out.senders,
            ["macro|ana@example.com", "macro|bo@example.com"],
            "{query}"
        );
        assert_eq!(
            conditions.left_out.organizers,
            ["ana@example.com", "bo@example.com"],
            "{query}"
        );
        assert_eq!(
            filters.email_filters.text_matches,
            [
                email_from("ana@example.com", true),
                email_from("bo@example.com", true)
            ],
            "{query}"
        );
    }
}

#[test]
fn or_joins_no_sender_to_one_a_minus_leaves_out() {
    let (filters, read, conditions) = apply("from:ana@example.com OR -from:bo@example.com launch");
    assert_eq!(read.operators, 2);
    assert_eq!(read.terms, ["launch"], "the OR between them is dropped");
    assert_eq!(
        filters.channel_filters.sender_ids,
        ["macro|ana@example.com"],
        "both hold"
    );
    assert_eq!(conditions.left_out.senders, ["macro|bo@example.com"]);
    assert_eq!(
        filters.email_filters.text_matches,
        [
            email_from("ana@example.com", false),
            email_from("bo@example.com", true)
        ]
    );
}

#[test]
fn a_sender_and_a_minus_sender_beside_each_other_both_hold() {
    let (filters, _, conditions) = apply("from:me -from:ana@example.com launch");
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);
    assert_eq!(filters.channel_filters.sender_ids, [VIEWER]);
    assert_eq!(filters.call_filters.speaker_ids, [VIEWER]);
    assert_eq!(conditions.left_out.senders, ["macro|ana@example.com"]);
    assert_eq!(conditions.from_me, Some(true));
    assert_eq!(
        filters.email_filters.text_matches,
        [email_from("ana@example.com", true)]
    );

    let (filters, _, conditions) = apply("from:me -from:me launch");
    assert_eq!(filters.channel_filters.sender_ids, [VIEWER]);
    assert_eq!(conditions.left_out.senders, [VIEWER], "nothing meets both");
    assert!(
        !filters.should_include_emails,
        "mail from the caller and from none of their inboxes"
    );
}

#[test]
fn a_minus_author_or_assignee_leaves_out_their_documents_and_tasks() {
    let (filters, read, conditions) = apply("-author:me type:doc");
    assert!(read.terms.is_empty());
    assert_eq!(kinds(&filters), ["documents"]);
    assert!(filters.document_filters.owners.is_empty());
    assert_eq!(conditions.left_out.owners, [VIEWER]);

    let (filters, _, conditions) = apply("-author:me launch");
    assert_eq!(
        filters.document_filters.sub_types,
        ["task"],
        "author: means a task's creator, with a minus too"
    );
    assert_eq!(conditions.left_out.owners, [VIEWER]);

    let (filters, _, conditions) = apply("-assignee:me type:task launch");
    assert_eq!(filters.document_filters.sub_types, ["task"]);
    assert!(
        conditions.property_filters.is_empty(),
        "no assignee is required"
    );
    assert_eq!(conditions.left_out.assignees, [VIEWER]);
    let assignees: Vec<(String, Vec<String>)> = conditions
        .left_out
        .assignee_filters()
        .into_iter()
        .map(|filter| (filter.definition_id, filter.values))
        .collect();
    assert_eq!(
        assignees,
        [(
            SystemPropertyKey::ASSIGNEES_UUID.to_string(),
            vec![VIEWER.to_string()]
        )]
    );
}

#[test]
fn a_minus_person_by_name_leaves_out_the_people_it_names() {
    let names = people(&[("ana", &["macro|ana@example.com", "macro|ana.b@example.com"])]);
    let ana = ["macro|ana@example.com", "macro|ana.b@example.com"];
    let left_out_by = |query: &str| {
        let (mut filters, read, conditions) = apply(query);
        assert_eq!(read.names_reaching(&filters).people, ["ana"], "{query}");
        apply_names(&read, &names, &mut filters, TagFilter::default(), VIEWER);
        assert!(filters.channel_filters.sender_ids.is_empty(), "{query}");
        assert!(filters.document_filters.owners.is_empty(), "{query}");
        assert!(conditions.property_filters.is_empty(), "{query}");
        let mut left_out = conditions.left_out;
        leave_out_names(&read, &names, &mut left_out);
        left_out
    };

    assert_eq!(left_out_by("type:channel -from:ana launch").senders, ana);
    assert_eq!(left_out_by("type:doc -author:ana launch").owners, ana);
    assert_eq!(left_out_by("type:task -assignee:ana launch").assignees, ana);
    assert_eq!(
        left_out_by("type:calendar -from:ana").organizers,
        ["ana@example.com", "ana.b@example.com"]
    );
}

#[test]
fn a_minus_name_naming_nobody_leaves_out_nothing_and_with_no_word_lists_nothing() {
    let nobody = people(&[]);
    let (mut filters, read, conditions) = apply("-from:zed");
    apply_names(&read, &nobody, &mut filters, TagFilter::default(), VIEWER);
    let mut left_out = conditions.left_out;
    leave_out_names(&read, &nobody, &mut left_out);
    assert_eq!(left_out, LeftOut::default());
    assert_eq!(
        filters.email_filters.text_matches,
        [email_from("zed", true)],
        "mail leaves out the senders that name names, as Mail's -from: does"
    );
    assert_eq!(kinds(&filters), ["emails", "channels", "calls", "calendar"]);

    left_out.leave_out_unlisted(&mut filters);
    assert_eq!(
        kinds(&filters),
        ["emails"],
        "nobody to list channels, calls or events by, as from:zed"
    );

    let (mut filters, _, conditions) = apply("-from:me");
    conditions.left_out.leave_out_unlisted(&mut filters);
    assert_eq!(kinds(&filters), ["emails", "channels", "calls"]);
}

#[test]
fn a_minus_before_any_other_operator_leaves_out_a_word() {
    for query in [
        "-tag:finance launch",
        "-status:open launch",
        "-priority:high launch",
        "-type:task launch",
        "-in:#launch launch",
    ] {
        let (_, read, conditions) = apply(query);
        assert_eq!(read.operators, 0, "{query}");
        assert_eq!(read.terms.len(), 2, "{query}: {:?}", read.terms);
        assert_eq!(conditions.left_out, LeftOut::default(), "{query}");
    }
}

#[test]
fn a_minus_sender_follows_the_plain_operator_where_it_reads_no_kind() {
    let mut filters = every_kind();
    filters.should_include_calendar_events = false;
    filters.should_include_channels = false;
    filters.should_include_call_records = false;
    let (read, conditions) = apply_to(&mut filters, "type:doc -from:me launch");
    assert_eq!(read.terms, ["-from:me", "launch"], "as type:doc from:me");
    assert_eq!(conditions.left_out, LeftOut::default());
}

#[test]
fn from_stays_a_word_where_the_request_reaches_no_event_channel_or_call() {
    let mut filters = every_kind();
    filters.should_include_calendar_events = false;
    filters.should_include_channels = false;
    filters.should_include_call_records = false;
    let (read, _) = apply_to(&mut filters, "type:calendar from:me");
    assert_eq!(read.terms, ["from:me"]);
}

#[test]
fn an_organizer_alone_lists_their_events_with_no_word() {
    let (filters, read, _) = apply("type:calendar from:me");
    assert!(read.terms.is_empty());
    assert!(reaches_beyond_email(&filters, false, false, false));
    assert!(
        !reaches_beyond_email(&filters, false, false, true),
        "events list their organizer's"
    );

    let (filters, _, _) = apply("type:task OR type:calendar author:me");
    assert!(
        reaches_beyond_email(&filters, false, false, true),
        "tasks still need a word"
    );
}
