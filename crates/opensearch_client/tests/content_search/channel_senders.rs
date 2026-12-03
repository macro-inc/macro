//! Find in a channel lists one person's messages there: a channel search that
//! names senders and no words finds every message they sent in the channels
//! asked for, and none of their messages in other channels. Words beside the
//! senders still have to match. The unified search lists them the same way
//! over the caller's channels, each message with its text, and lists every
//! message but theirs for senders a minus left out. The messages share
//! one time, so paging one message at a time follows the cursor through a tie
//! and must still bring each back once.

use std::collections::BTreeSet;

use anyhow::bail;
use models_opensearch::OpenSearchEntityType;
use models_search_cursor::SearchCursorOption;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        channels::{ChannelSearchArgs, ChannelSortMode},
        model::{SearchGotoContent, SearchHit},
        unified::{UnifiedChannelMessageSearchArgs, UnifiedSearchArgs},
    },
    upsert::channel_message::UpsertChannelMessageArgs,
};
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const CHANNELS: &str = "channels";
const CHANNEL: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_d000);
const ELSEWHERE: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_e000);
const TEAMMATE: &str = "macro|search-test-teammate@example.com";

fn message(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_d100 + n)
}

struct Message {
    n: u128,
    channel: Uuid,
    sender: &'static str,
    content: &'static str,
}

const MESSAGES: [Message; 5] = [
    Message {
        n: 1,
        channel: CHANNEL,
        sender: VIEWER,
        content: "The budget review moved to Friday",
    },
    Message {
        n: 2,
        channel: CHANNEL,
        sender: TEAMMATE,
        content: "Budget numbers are in",
    },
    Message {
        n: 3,
        channel: CHANNEL,
        sender: TEAMMATE,
        content: "Lunch is at noon",
    },
    // The searcher's own message in another channel.
    Message {
        n: 4,
        channel: ELSEWHERE,
        sender: VIEWER,
        content: "The budget in another channel",
    },
    Message {
        n: 5,
        channel: ELSEWHERE,
        sender: TEAMMATE,
        content: "Budget notes in another channel",
    },
];

struct Case {
    senders: &'static [&'static str],
    /// A minus stood before the senders, which only the unified search
    /// reads: their messages are left out, not required.
    left_out: bool,
    terms: &'static [&'static str],
    expected: &'static [u128],
}

const CASES: [Case; 6] = [
    Case {
        senders: &[VIEWER],
        left_out: false,
        terms: &[],
        expected: &[1],
    },
    Case {
        senders: &[TEAMMATE],
        left_out: false,
        terms: &[],
        expected: &[2, 3],
    },
    Case {
        senders: &[VIEWER, TEAMMATE],
        left_out: false,
        terms: &[],
        expected: &[1, 2, 3],
    },
    Case {
        senders: &[TEAMMATE],
        left_out: false,
        terms: &["budget"],
        expected: &[2],
    },
    Case {
        senders: &[VIEWER],
        left_out: true,
        terms: &[],
        expected: &[2, 3],
    },
    Case {
        senders: &[TEAMMATE],
        left_out: true,
        terms: &["budget"],
        expected: &[1],
    },
];

#[tokio::test]
async fn a_sender_alone_lists_their_messages_in_the_channel() -> anyhow::Result<()> {
    run(Search::Channel).await
}

#[tokio::test]
async fn a_sender_alone_lists_their_messages_in_the_unified_search() -> anyhow::Result<()> {
    run(Search::Unified).await
}

/// Which search the cases run through.
#[derive(Clone, Copy)]
enum Search {
    /// Find in a channel's own search.
    Channel,
    /// The unified search, over the caller's channels.
    Unified,
}

async fn run(search: Search) -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    let others = count_documents(
        &raw,
        CHANNELS,
        serde_json::json!({ "bool": { "must_not": [
        { "terms": { "entity_id": [CHANNEL.to_string(), ELSEWHERE.to_string()] } }
    ] } }),
    )
    .await?;
    if others != 0 {
        bail!("`{CHANNELS}` at {url} holds {others} documents this test did not write");
    }

    let result = seed_and_search(&client, &raw, search).await;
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
    search: Search,
) -> anyhow::Result<Vec<String>> {
    for seeded in &MESSAGES {
        client
            .upsert_channel_message(&upsert_args(seeded)?, None)
            .await?;
    }
    refresh(raw, CHANNELS).await?;

    let mut failures = Vec::new();
    for case in CASES
        .iter()
        .filter(|case| matches!(search, Search::Unified) || !case.left_out)
    {
        for page_size in [1, 50] {
            let hits = page_through(client, search, case, page_size).await?;
            if case.terms.is_empty()
                && let Some(hit) = hits.iter().find(|hit| hit.highlight.content.is_empty())
            {
                failures.push(format!(
                    "senders {:?} with no word, {page_size} a page: {:?} came back without its text",
                    case.senders,
                    message_id(hit)
                ));
            }
            let found: Vec<Uuid> = hits.iter().filter_map(message_id).collect();
            let distinct: BTreeSet<Uuid> = found.iter().copied().collect();
            let expected: BTreeSet<Uuid> = case.expected.iter().map(|n| message(*n)).collect();
            if distinct != expected || found.len() != distinct.len() {
                failures.push(format!(
                    "senders {:?} (left out: {}), terms {:?}, {page_size} a page: expected {expected:?} once each, found {found:?}",
                    case.senders, case.left_out, case.terms
                ));
            }
        }
    }
    Ok(failures)
}

/// Every hit of `case` through `search`, following the cursor at `page_size`
/// hits a page, or an error when the pages never end.
async fn page_through(
    client: &OpensearchClient,
    search: Search,
    case: &Case,
    page_size: u32,
) -> anyhow::Result<Vec<SearchHit>> {
    let terms: Vec<String> = case.terms.iter().map(|term| term.to_string()).collect();
    let sender_ids: Vec<String> = case.senders.iter().map(|id| id.to_string()).collect();
    let mut hits = Vec::new();
    let mut cursor = SearchCursorOption::default();
    // Every page but an empty last one holds a hit, so more pages than
    // messages means a loop.
    for _ in 0..=MESSAGES.len() {
        let (page, next) = match search {
            Search::Channel => {
                let page = client
                    .search_channel(ChannelSearchArgs {
                        user_id: VIEWER.to_string(),
                        page_size,
                        match_type: "partial".to_string(),
                        cursor,
                        terms: terms.clone(),
                        channel_ids: vec![CHANNEL.to_string()],
                        sender_ids: sender_ids.clone(),
                        sort_mode: ChannelSortMode::Message,
                        ..Default::default()
                    })
                    .await?;
                (page.hits, page.next_cursor)
            }
            Search::Unified => {
                client
                    .search_unified(UnifiedSearchArgs {
                        user_id: VIEWER.to_string(),
                        page_size,
                        match_type: "partial".to_string(),
                        cursor,
                        search_indices: [OpenSearchEntityType::Channels].into_iter().collect(),
                        channel_message_search_args: if case.left_out {
                            UnifiedChannelMessageSearchArgs {
                                terms: terms.clone(),
                                channel_ids: vec![CHANNEL.to_string()],
                                excluded_sender_ids: sender_ids.clone(),
                                ..Default::default()
                            }
                        } else {
                            UnifiedChannelMessageSearchArgs {
                                terms: terms.clone(),
                                channel_ids: vec![CHANNEL.to_string()],
                                sender_ids: sender_ids.clone(),
                                ..Default::default()
                            }
                        },
                        ..Default::default()
                    })
                    .await?
            }
        };
        hits.extend(page);
        match next {
            SearchCursorOption::Done => return Ok(hits),
            next => cursor = next,
        }
    }
    bail!(
        "senders {:?}, {page_size} a page: the pages never ended",
        case.senders
    )
}

fn upsert_args(seeded: &Message) -> anyhow::Result<UpsertChannelMessageArgs> {
    let id = message(seeded.n).to_string();
    Ok(UpsertChannelMessageArgs {
        channel_id: seeded.channel.to_string(),
        channel_type: "private".to_string(),
        org_id: None,
        message_id: id.clone(),
        thread_id: id,
        sender_id: seeded.sender.to_string(),
        imported_author: None,
        mentions: Vec::new(),
        content: seeded.content.to_string(),
        links: Vec::new(),
        created_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
        updated_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
    })
}

fn message_id(hit: &SearchHit) -> Option<Uuid> {
    match &hit.goto {
        Some(SearchGotoContent::Channels(goto)) => Some(goto.channel_message_id),
        _ => None,
    }
}

async fn remove(raw: &OpenSearch) -> anyhow::Result<()> {
    refresh(raw, CHANNELS).await?;
    raw.delete_by_query(DeleteByQueryParts::Index(&[CHANNELS]))
        .refresh(true)
        .body(serde_json::json!({ "query": { "terms": {
            "entity_id": [CHANNEL.to_string(), ELSEWHERE.to_string()]
        } } }))
        .send()
        .await?
        .error_for_status_code()?;
    Ok(())
}
