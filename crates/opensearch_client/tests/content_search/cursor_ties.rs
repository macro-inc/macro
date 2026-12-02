//! A page that ends between two hits of one entity in one millisecond (two
//! messages of one channel, or of one email thread) resumes after the last hit
//! it showed, and a page that ends on a hit without a message id (a document)
//! or on an email without a sent time resumes after that one: paging through
//! unified search and find in a channel lists every hit exactly once, however
//! small the page.

use std::collections::BTreeMap;

use anyhow::bail;
use models_opensearch::OpenSearchEntityType;
use models_search_cursor::SearchCursorOption;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        channels::{ChannelSearchArgs, ChannelSortMode},
        documents::DocumentSearchMode,
        model::{SearchGotoContent, SearchHit},
        unified::{
            UnifiedChannelMessageSearchArgs, UnifiedDocumentSearchArgs, UnifiedEmailSearchArgs,
            UnifiedSearchArgs,
        },
    },
    upsert::{
        channel_message::UpsertChannelMessageArgs, document::UpsertDocumentArgs,
        email::UpsertEmailArgs,
    },
};
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const CHANNELS: &str = "channels";
const EMAILS: &str = "emails";
const CHANNEL: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f000);
const THREAD: Uuid = Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f100);
/// One hit each, in the same millisecond, sorted between the channel and the
/// thread and after the thread, so pages also end on a hit without a message id.
const DOCUMENTS: [Uuid; 2] = [
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f050),
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f150),
];
const LINK: &str = "5ea4c400-0000-4000-8000-00000000f1f1";
/// Messages per channel and per thread, all sent in one millisecond.
const TIED: u128 = 5;
const WORD: &str = "tiebreak";

fn channel_message(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f010 + n)
}

fn email_message(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f110 + n)
}

#[tokio::test]
async fn a_page_that_ends_inside_a_tie_resumes_after_its_last_hit() -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    for (index, entities) in seeded() {
        let others = count_documents(
            &raw,
            index,
            serde_json::json!({ "bool": { "must_not": [
                { "terms": { "entity_id": entities } }
            ] } }),
        )
        .await?;
        if others != 0 {
            bail!("`{index}` at {url} holds {others} documents this test did not write");
        }
    }

    let result = seed_and_page(&client, &raw).await;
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

async fn seed_and_page(client: &OpensearchClient, raw: &OpenSearch) -> anyhow::Result<Vec<String>> {
    for n in 0..TIED {
        client
            .upsert_channel_message(&channel_args(n)?, None)
            .await?;
    }
    let emails = (0..TIED)
        .map(email_args)
        .collect::<anyhow::Result<Vec<_>>>()?;
    // Email writes are fenced by version, as the other email tests explain.
    let version = u64::try_from(chrono::Utc::now().timestamp_micros())?;
    let writes = client
        .write_email_documents(version, &emails, &[], None)
        .await?;
    if writes.refused_stale > 0 {
        bail!(
            "the index refused {} seeded messages as stale",
            writes.refused_stale
        );
    }
    let chunks = DOCUMENTS
        .iter()
        .map(document_args)
        .collect::<anyhow::Result<Vec<_>>>()?;
    client.bulk_upsert_documents(&chunks, None).await?;
    for (index, _) in seeded() {
        refresh(raw, index).await?;
    }

    let in_unified: Vec<Uuid> = (0..TIED)
        .map(channel_message)
        .chain((0..TIED).map(email_message))
        .chain(DOCUMENTS)
        .collect();
    let in_channel: Vec<Uuid> = (0..TIED).map(channel_message).collect();

    let mut failures = Vec::new();
    for page_size in [1, 2, 3] {
        let unified = page_through(|cursor| async move {
            let (hits, next) = client
                .search_unified(UnifiedSearchArgs {
                    user_id: VIEWER.to_string(),
                    page_size,
                    match_type: "partial".to_string(),
                    cursor,
                    search_indices: [
                        OpenSearchEntityType::Channels,
                        OpenSearchEntityType::Emails,
                        OpenSearchEntityType::Documents,
                    ]
                    .into(),
                    channel_message_search_args: UnifiedChannelMessageSearchArgs {
                        terms: vec![WORD.to_string()],
                        channel_ids: vec![CHANNEL.to_string()],
                        ..Default::default()
                    },
                    email_search_args: UnifiedEmailSearchArgs {
                        terms: vec![WORD.to_string()],
                        inbox_link_ids: vec![LINK.to_string()],
                        label_link_ids: vec![LINK.to_string()],
                        ..Default::default()
                    },
                    document_search_args: UnifiedDocumentSearchArgs {
                        terms: vec![WORD.to_string()],
                        document_ids: DOCUMENTS.iter().map(Uuid::to_string).collect(),
                        mode: DocumentSearchMode::Content,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .await?;
            Ok((hits, next))
        })
        .await?;
        failures.extend(compare("unified search", page_size, &in_unified, &unified));

        let channel = page_through(|cursor| async move {
            let page = client
                .search_channel(ChannelSearchArgs {
                    user_id: VIEWER.to_string(),
                    page_size,
                    match_type: "partial".to_string(),
                    cursor,
                    terms: vec![WORD.to_string()],
                    channel_ids: vec![CHANNEL.to_string()],
                    sort_mode: ChannelSortMode::Message,
                    ..Default::default()
                })
                .await?;
            Ok((page.hits, page.next_cursor))
        })
        .await?;
        failures.extend(compare(
            "find in a channel",
            page_size,
            &in_channel,
            &channel,
        ));
    }
    Ok(failures)
}

/// How many times each hit came back across every page, or an error when the
/// pages never end.
async fn page_through<F, Fut>(mut next_page: F) -> anyhow::Result<BTreeMap<Uuid, usize>>
where
    F: FnMut(SearchCursorOption) -> Fut,
    Fut: Future<Output = anyhow::Result<(Vec<SearchHit>, SearchCursorOption)>>,
{
    let mut seen = BTreeMap::new();
    let mut cursor = SearchCursorOption::default();
    // Every page holds at least one hit, so this many pages means a loop.
    for _ in 0..=4 * TIED {
        let (hits, next) = next_page(cursor).await?;
        for id in hits.iter().map(hit_of) {
            *seen.entry(id).or_insert(0) += 1;
        }
        match next {
            SearchCursorOption::Done => return Ok(seen),
            next => cursor = next,
        }
    }
    bail!("the pages never ended")
}

/// A message by its own id; any other hit, such as a document, by its
/// entity's, so a hit this test did not seed shows up as one.
fn hit_of(hit: &SearchHit) -> Uuid {
    match &hit.goto {
        Some(SearchGotoContent::Channels(goto)) => goto.channel_message_id,
        Some(SearchGotoContent::Emails(goto)) => goto.email_message_id,
        _ => hit.entity_id,
    }
}

/// Each index this test writes, with the entities it writes there.
fn seeded() -> [(&'static str, Vec<String>); 3] {
    [
        (CHANNELS, vec![CHANNEL.to_string()]),
        (EMAILS, vec![THREAD.to_string()]),
        (
            OpenSearchEntityType::Documents.index_name(),
            DOCUMENTS.iter().map(Uuid::to_string).collect(),
        ),
    ]
}

fn document_args(id: &Uuid) -> anyhow::Result<UpsertDocumentArgs> {
    Ok(UpsertDocumentArgs {
        document_id: id.to_string(),
        node_id: "1".to_string(),
        document_name: format!("{WORD} notes"),
        file_type: "md".to_string(),
        owner_id: VIEWER.to_string(),
        raw_content: None,
        content: format!("{WORD} notes"),
        updated_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
        sub_type: None,
        properties: Vec::new(),
        is_email_attachment: false,
    })
}

fn compare(
    search: &str,
    page_size: u32,
    expected: &[Uuid],
    seen: &BTreeMap<Uuid, usize>,
) -> Vec<String> {
    let missing: Vec<&Uuid> = expected
        .iter()
        .filter(|id| !seen.contains_key(id))
        .collect();
    let repeated: Vec<(&Uuid, &usize)> = seen.iter().filter(|(_, times)| **times > 1).collect();
    let extra: Vec<&Uuid> = seen.keys().filter(|id| !expected.contains(id)).collect();
    if missing.is_empty() && repeated.is_empty() && extra.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "{search}, {page_size} a page: missing {missing:?}, repeated {repeated:?}, not seeded {extra:?}"
    )]
}

fn channel_args(n: u128) -> anyhow::Result<UpsertChannelMessageArgs> {
    let id = channel_message(n).to_string();
    Ok(UpsertChannelMessageArgs {
        channel_id: CHANNEL.to_string(),
        channel_type: "private".to_string(),
        org_id: None,
        message_id: id.clone(),
        thread_id: id,
        sender_id: VIEWER.to_string(),
        imported_author: None,
        mentions: Vec::new(),
        content: format!("{WORD} message {n}"),
        links: Vec::new(),
        created_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
        updated_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
    })
}

fn email_args(n: u128) -> anyhow::Result<UpsertEmailArgs> {
    Ok(UpsertEmailArgs {
        thread_id: THREAD.to_string(),
        message_id: email_message(n).to_string(),
        sender: "ana@example.com".to_string(),
        sender_name: Some("Ana".to_string()),
        reply_to: None,
        recipients: vec!["bo@example.com".to_string()],
        recipient_names: vec!["Bo".to_string()],
        cc: Vec::new(),
        cc_names: Vec::new(),
        bcc: Vec::new(),
        bcc_names: Vec::new(),
        labels: vec!["INBOX".to_string()],
        link_id: LINK.to_string(),
        user_id: VIEWER.to_string(),
        updated_at_millis: EpochMillis::new(UPDATED_AT_MILLIS)?,
        subject: Some(format!("{WORD} thread")),
        // The first has no sent time: the sort places it by its updated time,
        // in the same millisecond, and a page that ends on it resumes there.
        sent_at_millis: (n != 0)
            .then(|| EpochMillis::new(UPDATED_AT_MILLIS))
            .transpose()?,
        content: format!("{WORD} reply {n}"),
        properties: Vec::new(),
    })
}

async fn remove(raw: &OpenSearch) -> anyhow::Result<()> {
    for (index, entities) in seeded() {
        refresh(raw, index).await?;
        raw.delete_by_query(DeleteByQueryParts::Index(&[index]))
            .refresh(true)
            .body(serde_json::json!({ "query": { "terms": { "entity_id": entities } } }))
            .send()
            .await?
            .error_for_status_code()?;
    }
    Ok(())
}
