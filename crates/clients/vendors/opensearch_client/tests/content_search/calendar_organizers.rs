//! An organizer search finds the events organized from the caller's own
//! address and the events the caller made on a group calendar they write,
//! which Google names as the organizer of every event made on it. A
//! colleague's event on that calendar, an event the caller made on a calendar
//! not named, and an event a colleague organizes stay out, with or without a
//! word beside the organizer. A colleague's address joined by `OR` adds the
//! events they organize to the caller's. A minus (`-from:me`) leaves out
//! exactly what the organizer finds and keeps every other event.

use std::collections::BTreeSet;

use anyhow::bail;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        calendar_events::OrganizerCalendars,
        unified::{UnifiedCalendarEventSearchArgs, UnifiedSearchArgs},
    },
    upsert::calendar_event::UpsertCalendarEventArgs,
};
use opensearch_types::{OpenSearchEntityType, SearchEntityType};
use search_cursor_types::SearchCursorOption;
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const CALENDAR_EVENTS: &str = "calendar_events";
const VIEWER_ADDRESS: &str = "Search-Test-Viewer@example.com";
const COLLEAGUE_ADDRESS: &str = "search-test-colleague@example.com";
const TEAM_CALENDAR: &str = "C_Search-Test-Team@group.calendar.example.com";
const OTHER_CALENDAR: &str = "c_search-test-other@group.calendar.example.com";
const LINK: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_c0ff);

fn event(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_c100 + n)
}

struct Event {
    n: u128,
    title: &'static str,
    organizer: &'static str,
    creator: Option<&'static str>,
}

const OWN_ADDRESS: u128 = 1;
const MADE_ON_TEAM_CALENDAR: u128 = 2;
const COLLEAGUE_MADE_ON_TEAM_CALENDAR: u128 = 3;
const MADE_ON_OTHER_CALENDAR: u128 = 4;
const COLLEAGUE_ORGANIZES: u128 = 5;
const OWN_ADDRESS_OTHER_TITLE: u128 = 6;
const TEAM_CALENDAR_NO_CREATOR: u128 = 7;

const EVENTS: [Event; 7] = [
    Event {
        n: OWN_ADDRESS,
        title: "Quarterly planning",
        organizer: VIEWER_ADDRESS,
        creator: Some(VIEWER_ADDRESS),
    },
    Event {
        n: MADE_ON_TEAM_CALENDAR,
        title: "Quarterly review",
        organizer: TEAM_CALENDAR,
        creator: Some(VIEWER_ADDRESS),
    },
    Event {
        n: COLLEAGUE_MADE_ON_TEAM_CALENDAR,
        title: "Quarterly offsite",
        organizer: TEAM_CALENDAR,
        creator: Some(COLLEAGUE_ADDRESS),
    },
    Event {
        n: MADE_ON_OTHER_CALENDAR,
        title: "Quarterly sync",
        organizer: OTHER_CALENDAR,
        creator: Some(VIEWER_ADDRESS),
    },
    // The caller made it, but Google names the colleague as its organizer.
    Event {
        n: COLLEAGUE_ORGANIZES,
        title: "Quarterly check-in",
        organizer: COLLEAGUE_ADDRESS,
        creator: Some(VIEWER_ADDRESS),
    },
    Event {
        n: OWN_ADDRESS_OTHER_TITLE,
        title: "Lunch",
        organizer: VIEWER_ADDRESS,
        creator: Some(VIEWER_ADDRESS),
    },
    // Indexed before the creator was: nothing says who made it.
    Event {
        n: TEAM_CALENDAR_NO_CREATOR,
        title: "Quarterly kickoff",
        organizer: TEAM_CALENDAR,
        creator: None,
    },
];

struct Case {
    /// The organizer addresses: the caller's own, and anyone `OR` joins to them.
    organizers: &'static [&'static str],
    /// A minus stood before them: their events are left out, not required.
    left_out: bool,
    terms: &'static [&'static str],
    expected: &'static [u128],
}

const CASES: [Case; 7] = [
    Case {
        organizers: &[VIEWER_ADDRESS],
        left_out: false,
        terms: &[],
        expected: &[OWN_ADDRESS, MADE_ON_TEAM_CALENDAR, OWN_ADDRESS_OTHER_TITLE],
    },
    Case {
        organizers: &[VIEWER_ADDRESS],
        left_out: false,
        terms: &["quarterly"],
        expected: &[OWN_ADDRESS, MADE_ON_TEAM_CALENDAR],
    },
    // `-from:me`: every event `from:me` does not find.
    Case {
        organizers: &[VIEWER_ADDRESS],
        left_out: true,
        terms: &[],
        expected: &[
            COLLEAGUE_MADE_ON_TEAM_CALENDAR,
            MADE_ON_OTHER_CALENDAR,
            COLLEAGUE_ORGANIZES,
            TEAM_CALENDAR_NO_CREATOR,
        ],
    },
    Case {
        organizers: &[VIEWER_ADDRESS],
        left_out: true,
        terms: &["quarterly"],
        expected: &[
            COLLEAGUE_MADE_ON_TEAM_CALENDAR,
            MADE_ON_OTHER_CALENDAR,
            COLLEAGUE_ORGANIZES,
            TEAM_CALENDAR_NO_CREATOR,
        ],
    },
    // `-from:me -from:<colleague>`: neither's events.
    Case {
        organizers: &[VIEWER_ADDRESS, COLLEAGUE_ADDRESS],
        left_out: true,
        terms: &["quarterly"],
        expected: &[
            COLLEAGUE_MADE_ON_TEAM_CALENDAR,
            MADE_ON_OTHER_CALENDAR,
            TEAM_CALENDAR_NO_CREATOR,
        ],
    },
    // `from:me OR from:<colleague>`: everything `from:me` finds, and what the
    // colleague organizes.
    Case {
        organizers: &[VIEWER_ADDRESS, COLLEAGUE_ADDRESS],
        left_out: false,
        terms: &[],
        expected: &[
            OWN_ADDRESS,
            MADE_ON_TEAM_CALENDAR,
            COLLEAGUE_ORGANIZES,
            OWN_ADDRESS_OTHER_TITLE,
        ],
    },
    Case {
        organizers: &[VIEWER_ADDRESS, COLLEAGUE_ADDRESS],
        left_out: false,
        terms: &["quarterly"],
        expected: &[OWN_ADDRESS, MADE_ON_TEAM_CALENDAR, COLLEAGUE_ORGANIZES],
    },
];

#[tokio::test]
async fn an_organizer_me_finds_what_the_caller_made_on_a_group_calendar_they_write()
-> anyhow::Result<()> {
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
        let organizers: Vec<String> = case
            .organizers
            .iter()
            .map(|organizer| organizer.to_string())
            .collect();
        let made_on = OrganizerCalendars {
            calendars: vec![TEAM_CALENDAR.to_string()],
            creators: vec![VIEWER_ADDRESS.to_string()],
        };
        let calendar_event_search_args = if case.left_out {
            UnifiedCalendarEventSearchArgs {
                excluded_organizer_emails: organizers,
                excluded_organizer_calendars: made_on,
                ..Default::default()
            }
        } else {
            UnifiedCalendarEventSearchArgs {
                organizer_emails: organizers,
                organizer_calendars: made_on,
                ..Default::default()
            }
        };
        let (hits, cursor) = client
            .search_unified(UnifiedSearchArgs {
                user_id: VIEWER.to_string(),
                page_size: 50,
                match_type: "partial".to_string(),
                cursor: SearchCursorOption::default(),
                search_indices: [OpenSearchEntityType::CalendarEvents].into_iter().collect(),
                calendar_event_search_args: UnifiedCalendarEventSearchArgs {
                    terms: case.terms.iter().map(|term| term.to_string()).collect(),
                    ..calendar_event_search_args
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
                "organizers {:?} (left out: {}), terms {:?}: expected {expected:?}, found {:?}",
                case.organizers,
                case.left_out,
                case.terms,
                hits.iter()
                    .map(|hit| (hit.entity_type.clone(), hit.entity_id))
                    .collect::<Vec<_>>()
            ));
        }
    }
    Ok(failures)
}

fn upsert_args(seeded: &Event) -> anyhow::Result<UpsertCalendarEventArgs> {
    let id = event(seeded.n);
    let at = EpochMillis::new(UPDATED_AT_MILLIS)?;
    Ok(UpsertCalendarEventArgs {
        event_id: id.to_string(),
        title: seeded.title.to_string(),
        source_names: Vec::new(),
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
        creator_email: seeded.creator.map(str::to_string),
        attendee_emails: Vec::new(),
        organizer_names: Vec::new(),
        attendee_names: Vec::new(),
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
