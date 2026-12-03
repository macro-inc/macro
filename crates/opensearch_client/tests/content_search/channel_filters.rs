//! Unified search lists channel messages by whom they mention, when they were
//! sent and the type of their channel, with or without words beside them, and
//! only in the channels the caller reads. A send-date range is a doc-values
//! script, so it holds beside words that the plain highlighter highlights.

use std::collections::BTreeSet;

use anyhow::bail;
use models_opensearch::OpenSearchEntityType;
use models_search_cursor::SearchCursorOption;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        model::{SearchGotoContent, SearchHit},
        unified::{UnifiedChannelMessageSearchArgs, UnifiedSearchArgs},
    },
    upsert::channel_message::UpsertChannelMessageArgs,
};
use uuid::Uuid;

use crate::{SEARCH_INDICES, VIEWER, count_documents, refresh, test_clients};

const CHANNELS: &str = "channels";
const CHANNEL: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f000);
const DIRECT: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f100);
const UNREAD: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f200);
const ADA: &str = "macro|search-test-ada@example.com";
const DAY: i64 = 86_400_000;
const MONDAY: i64 = 1_767_571_200_000;

fn message(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f300 + n)
}

struct Message {
    n: u128,
    channel: Uuid,
    channel_type: &'static str,
    mentions: &'static [&'static str],
    sent_at: i64,
    content: &'static str,
}

const MESSAGES: [Message; 5] = [
    Message {
        n: 1,
        channel: CHANNEL,
        channel_type: "public",
        mentions: &[ADA],
        sent_at: MONDAY,
        content: "Budget review with @ada on Monday",
    },
    Message {
        n: 2,
        channel: CHANNEL,
        channel_type: "public",
        mentions: &[ADA],
        sent_at: MONDAY + DAY,
        content: "Lunch with @ada",
    },
    Message {
        n: 3,
        channel: CHANNEL,
        channel_type: "public",
        mentions: &[],
        sent_at: MONDAY + DAY,
        content: "Budget numbers are in",
    },
    Message {
        n: 4,
        channel: DIRECT,
        channel_type: "direct_message",
        mentions: &[ADA],
        sent_at: MONDAY + DAY,
        content: "Budget question for @ada",
    },
    // A channel the caller does not read: no filter may reach it.
    Message {
        n: 5,
        channel: UNREAD,
        channel_type: "public",
        mentions: &[ADA],
        sent_at: MONDAY + DAY,
        content: "Budget secrets for @ada",
    },
];

#[derive(Default)]
struct Case {
    terms: &'static [&'static str],
    mentions: &'static [&'static str],
    channel_types: &'static [&'static str],
    after: Option<i64>,
    before: Option<i64>,
    expected: &'static [u128],
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            mentions: &[ADA],
            expected: &[1, 2, 4],
            ..Default::default()
        },
        Case {
            after: Some(MONDAY + DAY),
            expected: &[2, 3, 4],
            ..Default::default()
        },
        Case {
            before: Some(MONDAY + DAY),
            expected: &[1],
            ..Default::default()
        },
        Case {
            mentions: &[ADA],
            after: Some(MONDAY + DAY),
            before: Some(MONDAY + 2 * DAY),
            expected: &[2, 4],
            ..Default::default()
        },
        // Words beside the range: the highlighter runs over the hits.
        Case {
            terms: &["budget"],
            after: Some(MONDAY + DAY),
            expected: &[3, 4],
            ..Default::default()
        },
        Case {
            terms: &["budget"],
            mentions: &[ADA],
            channel_types: &["direct_message"],
            expected: &[4],
            ..Default::default()
        },
    ]
}

#[tokio::test]
async fn messages_are_listed_by_mention_send_date_and_channel_type() -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    let ours = [CHANNEL.to_string(), DIRECT.to_string(), UNREAD.to_string()];
    let others = count_documents(
        &raw,
        CHANNELS,
        serde_json::json!({ "bool": { "must_not": [{ "terms": { "entity_id": ours } }] } }),
    )
    .await?;
    if others != 0 {
        bail!("`{CHANNELS}` at {url} holds {others} documents this test did not write");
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
    for seeded in &MESSAGES {
        client
            .upsert_channel_message(&upsert_args(seeded)?, None)
            .await?;
    }
    refresh(raw, CHANNELS).await?;

    let mut failures = Vec::new();
    for case in cases() {
        let (hits, _) = client
            .search_unified(UnifiedSearchArgs {
                user_id: VIEWER.to_string(),
                page_size: 50,
                match_type: "partial".to_string(),
                cursor: SearchCursorOption::default(),
                search_indices: [OpenSearchEntityType::Channels].into(),
                channel_message_search_args: UnifiedChannelMessageSearchArgs {
                    terms: case.terms.iter().map(|term| term.to_string()).collect(),
                    // The caller reads two of the three channels.
                    channel_ids: vec![CHANNEL.to_string(), DIRECT.to_string()],
                    mentions: case
                        .mentions
                        .iter()
                        .map(|id| format!("user:{id}"))
                        .collect(),
                    channel_types: case.channel_types.iter().map(|t| t.to_string()).collect(),
                    created_after_millis: case.after,
                    created_before_millis: case.before,
                    ..Default::default()
                },
                ..Default::default()
            })
            .await?;
        let found: BTreeSet<Uuid> = hits.iter().filter_map(message_id).collect();
        let expected: BTreeSet<Uuid> = case.expected.iter().map(|n| message(*n)).collect();
        if found != expected {
            failures.push(format!(
                "terms {:?}, mentions {:?}, types {:?}, after {:?}, before {:?}: expected {expected:?}, found {found:?}",
                case.terms, case.mentions, case.channel_types, case.after, case.before
            ));
        }
        for hit in &hits {
            if hit.highlight.content.is_empty() {
                failures.push(format!("{:?} came back without its text", message_id(hit)));
            }
            if let Some(SearchGotoContent::Channels(goto)) = &hit.goto
                && goto.channel_message_id != message(3)
                && goto.mentioned_user_ids != [ADA]
            {
                failures.push(format!(
                    "{} names {:?} as mentioned",
                    goto.channel_message_id, goto.mentioned_user_ids
                ));
            }
        }
    }
    Ok(failures)
}

fn upsert_args(seeded: &Message) -> anyhow::Result<UpsertChannelMessageArgs> {
    let id = message(seeded.n).to_string();
    Ok(UpsertChannelMessageArgs {
        channel_id: seeded.channel.to_string(),
        channel_type: seeded.channel_type.to_string(),
        org_id: None,
        message_id: id.clone(),
        thread_id: id,
        sender_id: VIEWER.to_string(),
        imported_author: None,
        mentions: seeded
            .mentions
            .iter()
            .map(|user| format!("user:{user}"))
            .collect(),
        content: seeded.content.to_string(),
        links: Vec::new(),
        created_at_millis: EpochMillis::new(seeded.sent_at)?,
        updated_at_millis: EpochMillis::new(seeded.sent_at)?,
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
            "entity_id": [CHANNEL.to_string(), DIRECT.to_string(), UNREAD.to_string()]
        } } }))
        .send()
        .await?
        .error_for_status_code()?;
    Ok(())
}
