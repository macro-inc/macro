//! Paging through the merged sources the way a client does, with each source
//! paging the way its own search does: every result comes back exactly once,
//! however the sources' results tie, interleave or lack a time.

use super::*;
use opensearch_types::search::model::{SearchGotoChannel, SearchGotoContent, SearchGotoDocument};
use search_cursor_types::SearchCursor;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// What a hit is within its entity.
#[derive(Clone, Copy)]
enum Part {
    /// One of the entity's messages (a channel's).
    Message(u128),
    /// One of a document's matching chunks: a document is one hit of its
    /// search, its chunks returned together.
    Chunk(u128),
    /// The entity itself, as a name search finds it.
    Whole,
}

/// A result of one source.
#[derive(Clone, Copy)]
struct Seeded {
    entity: u128,
    part: Part,
    millis: Option<i64>,
}

const fn at(entity: u128, part: Part, millis: Option<i64>) -> Seeded {
    Seeded {
        entity,
        part,
        millis,
    }
}

/// Content: channels whose messages interleave (C's at 100 and 80 with E's
/// between them, which two names push past a page of three) and tie (A, B and
/// C at 50, beside a document of three chunks and two chat names), a chat also
/// found by its name (0x70), a document at 30, two messages with no time, which
/// the sort puts at 0, and one stamped at 0 itself, which sorts beside them.
const CONTENT: [Seeded; 17] = [
    at(0xc0, Part::Message(1), Some(100)),
    at(0xe0, Part::Message(3), Some(85)),
    at(0xc0, Part::Message(4), Some(80)),
    at(0xd0, Part::Message(2), Some(70)),
    at(0x70, Part::Message(11), Some(45)),
    at(0xa0, Part::Message(5), Some(50)),
    at(0xb0, Part::Message(6), Some(50)),
    at(0xc0, Part::Message(7), Some(50)),
    at(0xf0, Part::Chunk(1), Some(50)),
    at(0xf0, Part::Chunk(2), Some(50)),
    at(0xf0, Part::Chunk(3), Some(50)),
    at(0xc0, Part::Message(8), Some(40)),
    at(0xf1, Part::Chunk(1), Some(30)),
    at(0xe0, Part::Message(12), Some(25)),
    at(0x10, Part::Message(9), None),
    at(0x11, Part::Message(10), None),
    at(0x12, Part::Message(13), Some(0)),
];

/// Chat names: two between C's messages, two tied with content, and 0x70,
/// whose content also matches.
const CHATS: [Seeded; 6] = [
    at(0x30, Part::Whole, Some(96)),
    at(0x31, Part::Whole, Some(95)),
    at(0x70, Part::Whole, Some(60)),
    at(0x40, Part::Whole, Some(50)),
    at(0x50, Part::Whole, Some(50)),
    at(0x60, Part::Whole, Some(20)),
];

/// Channel names and CRM companies, one of each tied with content.
const CHANNEL_NAMES: [Seeded; 3] = [
    at(0x80, Part::Whole, Some(90)),
    at(0x81, Part::Whole, Some(50)),
    at(0x82, Part::Whole, Some(10)),
];
const CRM: [Seeded; 2] = [
    at(0x90, Part::Whole, Some(75)),
    at(0x91, Part::Whole, Some(50)),
];

/// Content messages a thread-state check leaves out: read, never shown.
const FAILS_STATE_CHECK: [u128; 3] = [2, 7, 9];

fn hit(seeded: &Seeded) -> SearchHit {
    let (entity_type, goto) = match seeded.part {
        Part::Message(message) => (
            SearchEntityType::Channels,
            Some(SearchGotoContent::Channels(SearchGotoChannel {
                channel_message_id: Uuid::from_u128(message),
                thread_id: None,
                sender_id: "macro|sender@example.com".to_string(),
                created_at: chrono::DateTime::UNIX_EPOCH,
                updated_at: chrono::DateTime::UNIX_EPOCH,
            })),
        ),
        Part::Chunk(chunk) => (
            SearchEntityType::Documents,
            Some(SearchGotoContent::Documents(SearchGotoDocument {
                node_id: chunk.to_string(),
                raw_content: None,
            })),
        ),
        Part::Whole => (SearchEntityType::Chats, None),
    };
    SearchHit {
        entity_id: Uuid::from_u128(seeded.entity),
        entity_type,
        updated_at: seeded
            .millis
            .and_then(chrono::DateTime::from_timestamp_millis),
        score: None,
        highlight: Highlight::default(),
        goto,
    }
}

/// What a hit is, for counting: its entity and the part of it.
fn identity(hit: &SearchHit) -> (u128, String) {
    let part = match &hit.goto {
        Some(SearchGotoContent::Channels(goto)) => {
            format!("message {}", goto.channel_message_id.as_u128())
        }
        Some(SearchGotoContent::Documents(goto)) => format!("chunk {}", goto.node_id),
        _ => "whole".to_string(),
    };
    (hit.entity_id.as_u128(), part)
}

fn millis(hit: &SearchHit) -> i64 {
    hit.updated_at.map_or(0, |at| at.timestamp_millis())
}

/// Content's sort: time descending (none sorts as 0), entity id ascending,
/// message id ascending with no message first, as `updated_at_sort` does.
type ContentKey = (Reverse<i64>, String, String);

fn content_key(millis: i64, entity: Uuid, message: Option<Uuid>) -> ContentKey {
    (
        Reverse(millis),
        entity.to_string(),
        message.map(|m| m.to_string()).unwrap_or_default(),
    )
}

/// The name searches' sort: time descending, id descending.
type NameKey = (Reverse<i64>, Reverse<String>);

/// One source's search: the first `page_size` of its top-level results after
/// `from` in its own order (a document's chunks are one, as OpenSearch returns
/// them), and a cursor on the last of them while more remain. Hits that
/// `kept` rejects are read but left out, as the thread-state check does.
fn search<K: Ord>(
    seeded: &[Seeded],
    from: &SearchCursorOption,
    page_size: usize,
    key_of_hit: impl Fn(&SearchHit) -> K,
    key_of_cursor: impl Fn(&SearchMethodCursor) -> K,
    kept: impl Fn(&SearchHit) -> bool,
) -> SourcePage {
    let after = match from {
        SearchCursorOption::Done => return SourcePage::done(),
        SearchCursorOption::NotDone(None) => None,
        SearchCursorOption::NotDone(Some(cursor)) => Some(key_of_cursor(cursor)),
    };
    let mut hits: Vec<SearchHit> = seeded.iter().map(hit).collect();
    hits.sort_by_key(&key_of_hit);
    // Top-level results: hits with one key (a document's chunks) are one.
    let mut units: Vec<(K, Vec<SearchHit>)> = Vec::new();
    for hit in hits {
        let key = key_of_hit(&hit);
        if after.as_ref().is_some_and(|after| key <= *after) {
            continue;
        }
        match units.last_mut() {
            Some((last, unit)) if *last == key => unit.push(hit),
            _ => units.push((key, vec![hit])),
        }
    }
    let more = units.len() > page_size;
    units.truncate(page_size);
    let next = match units.last().and_then(|(_, unit)| unit.last()) {
        Some(last) if more => SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id: last.entity_id,
            updated_at: last.updated_at.unwrap_or(chrono::DateTime::UNIX_EPOCH),
            hit_id: last.hit_id(),
        })),
        _ => SearchCursorOption::Done,
    };
    SourcePage {
        hits: units
            .into_iter()
            .flat_map(|(_, unit)| unit)
            .filter(|hit| kept(hit))
            .collect(),
        next,
    }
}

fn content_page(from: &SearchCursorOption, page_size: usize, checks_state: bool) -> SourcePage {
    search(
        &CONTENT,
        from,
        page_size,
        |hit| content_key(millis(hit), hit.entity_id, hit.hit_id()),
        |cursor| match cursor {
            SearchMethodCursor::UpdatedAt {
                entity_id,
                updated_at,
                hit_id,
            } => content_key(updated_at.timestamp_millis(), *entity_id, *hit_id),
            SearchMethodCursor::Thread { .. } => panic!("content pages by time"),
        },
        |hit| {
            !checks_state
                || hit
                    .hit_id()
                    .is_none_or(|id| !FAILS_STATE_CHECK.contains(&id.as_u128()))
        },
    )
}

fn name_page(seeded: &[Seeded], from: &SearchCursorOption, page_size: usize) -> SourcePage {
    search(
        seeded,
        from,
        page_size,
        |hit| -> NameKey { (Reverse(millis(hit)), Reverse(hit.entity_id.to_string())) },
        |cursor| {
            let (id, at) = cursor.as_updated_at().expect("names page by time");
            (Reverse(at.timestamp_millis()), Reverse(id.to_string()))
        },
        |_| true,
    )
}

/// How many times each result came back across every page, or `None` when the
/// pages never end.
fn page_through(page_size: usize, checks_state: bool) -> Option<BTreeMap<(u128, String), usize>> {
    let mut seen = BTreeMap::new();
    let mut chat_from = SearchCursorOption::default();
    let mut channel_from = SearchCursorOption::default();
    let mut content_from = SearchCursorOption::default();
    let mut crm_from = SearchCursorOption::default();
    let total = CONTENT.len() + CHATS.len() + CHANNEL_NAMES.len() + CRM.len();
    for _ in 0..4 * total {
        let content = content_page(&content_from, page_size, checks_state);
        let pages = SourcePages {
            chat_names: name_page(&CHATS, &chat_from, page_size),
            channel_names: name_page(&CHANNEL_NAMES, &channel_from, page_size),
            content: ContentHits {
                hits: content.hits,
                cursor: content.next,
                email_states_checked: checks_state,
                bound: None,
            },
            crm_companies: name_page(&CRM, &crm_from, page_size),
        };
        let read_from = PageCursors {
            chat_name: chat_from.clone(),
            channel_name: channel_from.clone(),
            content: content_from.clone(),
            crm_company: crm_from.clone(),
        };
        let (hits, next) = merge_unified_page(
            pages,
            &read_from,
            u32::try_from(page_size).unwrap(),
            None,
            None,
        );
        for hit in &hits {
            *seen.entry(identity(hit)).or_insert(0) += 1;
        }
        let Some(next) = next else {
            return Some(seen);
        };
        let next = SearchCursor::decode(&next).expect("a cursor the merge encoded");
        chat_from = next.chat_name_cursor;
        channel_from = next.channel_name_cursor;
        content_from = next.content_cursor;
        crm_from = next.crm_company_cursor;
    }
    None
}

fn check(checks_state: bool) {
    let expected: Vec<(u128, String)> = CONTENT
        .iter()
        .filter(|seeded| {
            !checks_state
                || !matches!(seeded.part, Part::Message(m) if FAILS_STATE_CHECK.contains(&m))
        })
        .chain(CHATS.iter())
        .chain(CHANNEL_NAMES.iter())
        .chain(CRM.iter())
        .map(|seeded| identity(&hit(seeded)))
        .collect();
    for page_size in 1..=6 {
        let Some(seen) = page_through(page_size, checks_state) else {
            panic!("{page_size} a page: the pages never ended");
        };
        let missing: Vec<_> = expected
            .iter()
            .filter(|key| !seen.contains_key(key))
            .collect();
        let repeated: Vec<_> = seen.iter().filter(|(_, times)| **times > 1).collect();
        let unexpected: Vec<_> = seen.keys().filter(|key| !expected.contains(key)).collect();
        assert!(
            missing.is_empty() && repeated.is_empty() && unexpected.is_empty(),
            "{page_size} a page: missing {missing:x?}, repeated {repeated:x?}, not expected {unexpected:x?}"
        );
    }
}

#[test]
fn every_result_comes_back_once_however_its_sources_tie_or_interleave() {
    check(false);
}

/// Hits the thread-state check leaves out are read but never shown, and the
/// rest still come back exactly once.
#[test]
fn every_kept_result_comes_back_once_when_a_state_check_leaves_some_out() {
    check(true);
}
