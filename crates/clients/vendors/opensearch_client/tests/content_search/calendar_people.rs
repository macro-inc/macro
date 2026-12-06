//! A typed word finds a calendar event by a guest or its organizer, by a name
//! they go by or the start of their address, as well as by its title, and a
//! hit found through a person shows that person as its snippet. Several words
//! must each match the title or someone on the event, so a name beside a word
//! narrows. A domain alone matches no address, and a word under three
//! characters only an address whose part before the `@` it is.

use std::collections::BTreeSet;

use anyhow::bail;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        model::SearchHit,
        unified::{UnifiedCalendarEventSearchArgs, UnifiedSearchArgs},
    },
    upsert::calendar_event::UpsertCalendarEventArgs,
};
use opensearch_types::{OpenSearchEntityType, SearchEntityType};
use search_cursor_types::SearchCursorOption;
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const CALENDAR_EVENTS: &str = "calendar_events";
const VIEWER_ADDRESS: &str = "search-test-viewer@example.com";
const COLLEAGUE_ADDRESS: &str = "search-test-colleague@example.com";
const GUEST_ADDRESS: &str = "wren@example.com";
const GUEST_NAME: &str = "Wren Halloway";
const SHORT_ADDRESS: &str = "jo@example.com";
const LONGER_ADDRESS: &str = "jordan@example.com";
const LINK: Uuid = Uuid::from_u128(0x5ea4_c500_0000_4000_8000_0000_0000_c0ff);

fn event(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c500_0000_4000_8000_0000_0000_c100 + n)
}

struct Event {
    n: u128,
    title: &'static str,
    organizer: &'static str,
    organizer_names: &'static [&'static str],
    attendees: &'static [&'static str],
    attendee_names: &'static [&'static str],
}

const GUEST_NAMED: u128 = 1;
const GUEST_ORGANIZES: u128 = 2;
const NAME_IN_TITLE: u128 = 3;
const NOBODY_NAMED: u128 = 4;
const GUEST_UNNAMED: u128 = 5;
const SHORT_ADDRESS_GUEST: u128 = 6;

const EVENTS: [Event; 6] = [
    Event {
        n: GUEST_NAMED,
        title: "Design review",
        organizer: COLLEAGUE_ADDRESS,
        organizer_names: &["Juno Petrakis"],
        attendees: &[COLLEAGUE_ADDRESS, GUEST_ADDRESS],
        attendee_names: &["Juno Petrakis", GUEST_NAME],
    },
    // The organizer is a guest too, under the same name.
    Event {
        n: GUEST_ORGANIZES,
        title: "Roadmap sync",
        organizer: GUEST_ADDRESS,
        organizer_names: &[GUEST_NAME],
        attendees: &[GUEST_ADDRESS, VIEWER_ADDRESS],
        attendee_names: &[GUEST_NAME],
    },
    Event {
        n: NAME_IN_TITLE,
        title: "Wren onboarding",
        organizer: VIEWER_ADDRESS,
        organizer_names: &[],
        attendees: &[],
        attendee_names: &[],
    },
    Event {
        n: NOBODY_NAMED,
        title: "Design sync",
        organizer: COLLEAGUE_ADDRESS,
        organizer_names: &["Juno Petrakis"],
        attendees: &[COLLEAGUE_ADDRESS, VIEWER_ADDRESS],
        attendee_names: &["Juno Petrakis"],
    },
    // Nothing gives the guest's name: only the address finds them.
    Event {
        n: GUEST_UNNAMED,
        title: "Budget",
        organizer: VIEWER_ADDRESS,
        organizer_names: &[],
        attendees: &[GUEST_ADDRESS],
        attendee_names: &[],
    },
    Event {
        n: SHORT_ADDRESS_GUEST,
        title: "Coffee",
        organizer: VIEWER_ADDRESS,
        organizer_names: &[],
        attendees: &[SHORT_ADDRESS, LONGER_ADDRESS],
        attendee_names: &[],
    },
];

struct Case {
    match_type: &'static str,
    terms: &'static [&'static str],
    left_out: &'static [&'static str],
    expected: &'static [u128],
    /// The snippet one of the hits shows, when the case checks one.
    snippet: Option<(u128, &'static [&'static str])>,
}

const CASES: [Case; 14] = [
    // A first name alone finds the events of the person who has it, as a
    // guest and as organizer, and a title holding it.
    Case {
        match_type: "partial",
        terms: &["wren"],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES, NAME_IN_TITLE, GUEST_UNNAMED],
        left_out: &[],
        snippet: Some((GUEST_ORGANIZES, &["<macro_em>Wren</macro_em> Halloway"])),
    },
    Case {
        match_type: "partial",
        terms: &["Wren", "Halloway"],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES],
        left_out: &[],
        snippet: Some((
            GUEST_NAMED,
            &["<macro_em>Wren</macro_em> <macro_em>Halloway</macro_em>"],
        )),
    },
    Case {
        match_type: "partial",
        terms: &["hallo"],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES],
        left_out: &[],
        snippet: None,
    },
    // A name beside a title word narrows to the events with both.
    Case {
        match_type: "partial",
        terms: &["wren", "design"],
        expected: &[GUEST_NAMED],
        left_out: &[],
        snippet: Some((GUEST_NAMED, &["<macro_em>Wren</macro_em> Halloway"])),
    },
    Case {
        match_type: "partial",
        terms: &[GUEST_ADDRESS],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES, GUEST_UNNAMED],
        left_out: &[],
        snippet: Some((GUEST_UNNAMED, &["<macro_em>wren@example.com</macro_em>"])),
    },
    Case {
        match_type: "partial",
        terms: &["Wren@exa"],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES, GUEST_UNNAMED],
        left_out: &[],
        snippet: Some((GUEST_UNNAMED, &["<macro_em>wren@example.com</macro_em>"])),
    },
    // Title words find what they found before, and show no person.
    Case {
        match_type: "partial",
        terms: &["design"],
        expected: &[GUEST_NAMED, NOBODY_NAMED],
        left_out: &[],
        snippet: Some((NOBODY_NAMED, &[])),
    },
    Case {
        match_type: "exact",
        terms: &["design", "review"],
        expected: &[GUEST_NAMED],
        left_out: &[],
        snippet: Some((GUEST_NAMED, &[])),
    },
    // The domain every address shares finds none of them.
    Case {
        match_type: "partial",
        terms: &["example.com"],
        expected: &[],
        left_out: &[],
        snippet: None,
    },
    Case {
        match_type: "partial",
        terms: &["nobodyhasthisname"],
        expected: &[],
        left_out: &[],
        snippet: None,
    },
    // Under three characters, a word is the whole part before the `@`.
    Case {
        match_type: "partial",
        terms: &["jo"],
        expected: &[SHORT_ADDRESS_GUEST],
        left_out: &[],
        snippet: Some((
            SHORT_ADDRESS_GUEST,
            &["<macro_em>jo@example.com</macro_em>"],
        )),
    },
    Case {
        match_type: "partial",
        terms: &["jor"],
        expected: &[SHORT_ADDRESS_GUEST],
        left_out: &[],
        snippet: Some((
            SHORT_ADDRESS_GUEST,
            &["<macro_em>jordan@example.com</macro_em>"],
        )),
    },
    Case {
        match_type: "exact",
        terms: &["wren"],
        expected: &[GUEST_NAMED, GUEST_ORGANIZES, NAME_IN_TITLE, GUEST_UNNAMED],
        left_out: &[],
        snippet: None,
    },
    // A name a minus left out drops the events that person is on.
    Case {
        match_type: "partial",
        terms: &["design"],
        left_out: &["wren"],
        expected: &[NOBODY_NAMED],
        snippet: None,
    },
];

#[tokio::test]
async fn a_word_finds_an_event_by_a_guest_or_its_organizer() -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    let others = count_documents(
        &raw,
        CALENDAR_EVENTS,
        serde_json::json!({ "bool": { "must_not": [
            { "terms": { "entity_id": seeded_ids() } }
        ] } }),
    )
    .await?;
    if others != 0 {
        bail!("`{CALENDAR_EVENTS}` at {url} holds {others} documents this test did not write");
    }

    let result = seed_and_search(&client, &raw).await;
    let removed = remove(&raw).await;
    let failures = match (result, removed) {
        (Err(error), Err(cleanup)) => {
            bail!("{error:#}; removing what it seeded also failed: {cleanup:#}")
        }
        (result, removed) => {
            removed?;
            result?
        }
    };
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

async fn seed_and_search(
    client: &OpensearchClient,
    raw: &OpenSearch,
) -> anyhow::Result<Vec<String>> {
    for seeded in &EVENTS {
        client
            .upsert_calendar_event(&upsert_args(seeded)?, None)
            .await?;
    }
    refresh(raw, CALENDAR_EVENTS).await?;

    let mut failures = Vec::new();
    for case in &CASES {
        let (hits, cursor) = client
            .search_unified(UnifiedSearchArgs {
                user_id: VIEWER.to_string(),
                page_size: 50,
                match_type: case.match_type.to_string(),
                cursor: SearchCursorOption::default(),
                search_indices: [OpenSearchEntityType::CalendarEvents].into_iter().collect(),
                excluded_terms: case.left_out.iter().map(|term| term.to_string()).collect(),
                calendar_event_search_args: UnifiedCalendarEventSearchArgs {
                    terms: case.terms.iter().map(|term| term.to_string()).collect(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .await?;
        if !matches!(cursor, SearchCursorOption::Done) {
            bail!("{:?} filled a whole page; raise page_size", case.terms);
        }
        let found: BTreeSet<Uuid> = hits
            .iter()
            .filter(|hit| hit.entity_type == SearchEntityType::CalendarEvents)
            .map(|hit| hit.entity_id)
            .collect();
        let expected: BTreeSet<Uuid> = case.expected.iter().map(|n| event(*n)).collect();
        if found != expected || hits.len() != found.len() {
            failures.push(format!(
                "{} {:?} without {:?}: expected {expected:?}, found {:?}",
                case.match_type,
                case.terms,
                case.left_out,
                hits.iter()
                    .map(|hit| (hit.entity_type.clone(), hit.entity_id))
                    .collect::<Vec<_>>()
            ));
        }
        if let Some((n, snippet)) = case.snippet {
            let shown = snippet_of(&hits, event(n));
            if shown != Some(strings(snippet)) {
                failures.push(format!(
                    "{} {:?}: event {n} should show {snippet:?}, shows {shown:?}",
                    case.match_type, case.terms
                ));
            }
        }
    }
    Ok(failures)
}

fn snippet_of(hits: &[SearchHit], id: Uuid) -> Option<Vec<String>> {
    hits.iter()
        .find(|hit| hit.entity_id == id)
        .map(|hit| hit.highlight.content.clone())
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn upsert_args(seeded: &Event) -> anyhow::Result<UpsertCalendarEventArgs> {
    let id = event(seeded.n);
    let at = EpochMillis::new(UPDATED_AT_MILLIS)?;
    Ok(UpsertCalendarEventArgs {
        event_id: id.to_string(),
        title: seeded.title.to_string(),
        source_names: vec![seeded.title.to_string()],
        owner_id: VIEWER.to_string(),
        source_link_id: LINK.to_string(),
        ical_uid: format!("{id}@example.com"),
        status: "confirmed".to_string(),
        is_recurring: false,
        starts_at_millis: Some(at),
        ends_at_millis: Some(at),
        start_date: None,
        end_date: None,
        organizer_email: Some(seeded.organizer.to_string()),
        creator_email: Some(seeded.organizer.to_string()),
        attendee_emails: strings(seeded.attendees),
        organizer_names: strings(seeded.organizer_names),
        attendee_names: strings(seeded.attendee_names),
        created_at_millis: at,
        updated_at_millis: at,
        properties: Vec::new(),
    })
}

fn seeded_ids() -> Vec<String> {
    EVENTS
        .iter()
        .map(|seeded| event(seeded.n).to_string())
        .collect()
}

async fn remove(raw: &OpenSearch) -> anyhow::Result<()> {
    refresh(raw, CALENDAR_EVENTS).await?;
    raw.delete_by_query(DeleteByQueryParts::Index(&[CALENDAR_EVENTS]))
        .refresh(true)
        .body(serde_json::json!({ "query": { "terms": { "entity_id": seeded_ids() } } }))
        .send()
        .await?
        .error_for_status_code()?;
    Ok(())
}
