//! One search of every kind finds each seeded item as its own kind: the
//! entity a hit comes back as is the clause name OpenSearch reports in its
//! `matched_queries`, so every kind's name must reach its hits and no other.

use std::collections::BTreeSet;

use anyhow::bail;
use opensearch::{DeleteByQueryParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        agent_sessions::{AgentSessionSearchArgs, AgentSessionSearchMode},
        call_records::CallRecordSearchMode,
        documents::DocumentSearchMode,
        unified::{
            UnifiedCalendarEventSearchArgs, UnifiedCallRecordSearchArgs,
            UnifiedChannelMessageSearchArgs, UnifiedChatSearchArgs, UnifiedDocumentSearchArgs,
            UnifiedEmailSearchArgs, UnifiedProjectSearchArgs, UnifiedSearchArgs,
        },
    },
    upsert::{
        agent_session::{
            AgentSessionMessageAuthor, AgentSessionMessageDocument, ReconcileAgentSessionArgs,
        },
        calendar_event::UpsertCalendarEventArgs,
        call_record::UpsertCallRecordSegmentArgs,
        channel_message::UpsertChannelMessageArgs,
        chat_message::UpsertChatMessageArgs,
        document::UpsertDocumentArgs,
        email::UpsertEmailArgs,
        project::UpsertProjectArgs,
    },
};
use opensearch_types::{OpenSearchEntityType, SearchEntityType};
use search_cursor_types::SearchCursorOption;
use strum::IntoEnumIterator as _;
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const WORD: &str = "quokka";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_f100 + n)
}

const DOCUMENT: u128 = 1;
const CHAT: u128 = 2;
const CHAT_MESSAGE: u128 = 3;
const CALL: u128 = 4;
const CALL_SEGMENT: u128 = 5;
const EMAIL_THREAD: u128 = 6;
const INBOX: u128 = 7;
const CHANNEL: u128 = 8;
const CHANNEL_MESSAGE: u128 = 9;
const PROJECT: u128 = 10;
const CALENDAR_EVENT: u128 = 11;
const CALENDAR_LINK: u128 = 12;
const AGENT_SESSION: u128 = 13;

/// Each kind's seeded item, as the search must return it.
const SEEDED: [(SearchEntityType, u128); 8] = [
    (SearchEntityType::Documents, DOCUMENT),
    (SearchEntityType::Chats, CHAT),
    (SearchEntityType::CallRecords, CALL),
    (SearchEntityType::Emails, EMAIL_THREAD),
    (SearchEntityType::Channels, CHANNEL),
    (SearchEntityType::Projects, PROJECT),
    (SearchEntityType::CalendarEvents, CALENDAR_EVENT),
    (SearchEntityType::AgentSessions, AGENT_SESSION),
];

/// Every `entity_id` this test writes: parents carry their own, chat
/// messages and call segments theirs.
fn written_ids() -> Vec<String> {
    (1..=AGENT_SESSION).map(|n| id(n).to_string()).collect()
}

#[tokio::test]
async fn a_search_of_every_kind_returns_each_hit_as_its_own_kind() -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    for entity in OpenSearchEntityType::iter() {
        let index = entity.index_name();
        let others = count_documents(
            &raw,
            index,
            serde_json::json!({ "bool": { "must_not": [{ "terms": { "entity_id": written_ids() } }] } }),
        )
        .await?;
        if others != 0 {
            bail!("`{index}` at {url} holds {others} documents this test did not write");
        }
    }

    let session_version = u64::try_from(chrono::Utc::now().timestamp_micros())?;
    let result = seed_and_search(&client, &raw, session_version).await;
    let removed = remove(&client, &raw, session_version).await;
    let found = match (result, removed) {
        (Err(error), Err(cleanup)) => {
            bail!("{error:#}; removing what it seeded also failed: {cleanup:#}")
        }
        (result, removed) => {
            removed?;
            result?
        }
    };

    let expected: BTreeSet<(String, Uuid)> = SEEDED
        .iter()
        .map(|(kind, n)| (format!("{kind:?}"), id(*n)))
        .collect();
    assert_eq!(found, expected);
    Ok(())
}

async fn seed_and_search(
    client: &OpensearchClient,
    raw: &OpenSearch,
    session_version: u64,
) -> anyhow::Result<BTreeSet<(String, Uuid)>> {
    let at = EpochMillis::new(UPDATED_AT_MILLIS)?;
    let content = format!("a {WORD} crossed the road");

    client
        .bulk_upsert_documents(
            &[UpsertDocumentArgs {
                document_id: id(DOCUMENT).to_string(),
                node_id: "node-1".to_string(),
                document_name: format!("{WORD} notes"),
                file_type: "md".to_string(),
                owner_id: VIEWER.to_string(),
                raw_content: None,
                content: content.clone(),
                updated_at_millis: at,
                sub_type: None,
                properties: Vec::new(),
                is_email_attachment: false,
            }],
            None,
        )
        .await?;
    client
        .upsert_chat_message(
            &UpsertChatMessageArgs {
                chat_id: id(CHAT).to_string(),
                chat_message_id: id(CHAT_MESSAGE).to_string(),
                user_id: VIEWER.to_string(),
                role: "user".to_string(),
                created_at_millis: at,
                updated_at_millis: at,
                title: format!("{WORD} chat"),
                content: content.clone(),
                properties: Vec::new(),
            },
            None,
        )
        .await?;
    client
        .bulk_upsert_call_record_segments(
            &[UpsertCallRecordSegmentArgs {
                call_id: id(CALL).to_string(),
                transcript_id: id(CALL_SEGMENT).to_string(),
                channel_id: None,
                participant_ids: vec![VIEWER.to_string()],
                channel_name: None,
                name: Some(format!("{WORD} call")),
                speaker_id: VIEWER.to_string(),
                sequence_num: 0,
                content: content.clone(),
                started_at_millis: at,
                ended_at_millis: None,
                properties: Vec::new(),
            }],
            None,
        )
        .await?;
    let email = UpsertEmailArgs {
        thread_id: id(EMAIL_THREAD).to_string(),
        message_id: id(EMAIL_THREAD).to_string(),
        sender: "sender@example.com".to_string(),
        sender_name: Some("Sender".to_string()),
        reply_to: None,
        recipients: vec!["viewer@example.com".to_string()],
        recipient_names: vec!["Viewer".to_string()],
        cc: Vec::new(),
        cc_names: Vec::new(),
        bcc: Vec::new(),
        bcc_names: Vec::new(),
        labels: Vec::new(),
        link_id: id(INBOX).to_string(),
        user_id: VIEWER.to_string(),
        updated_at_millis: at,
        subject: Some(format!("{WORD} sighting")),
        sent_at_millis: Some(at),
        content: content.clone(),
        properties: Vec::new(),
    };
    // Email writes are fenced by version, so a seed after an earlier run's
    // delete must carry a later one.
    let writes = client
        .write_email_documents(session_version, &[email], &[], None)
        .await?;
    if writes.refused_stale > 0 {
        bail!("the index refused the seeded email as stale");
    }
    client
        .upsert_channel_message(
            &UpsertChannelMessageArgs {
                channel_id: id(CHANNEL).to_string(),
                channel_type: "private".to_string(),
                org_id: None,
                message_id: id(CHANNEL_MESSAGE).to_string(),
                thread_id: id(CHANNEL_MESSAGE).to_string(),
                sender_id: VIEWER.to_string(),
                imported_author: None,
                mentions: Vec::new(),
                content: content.clone(),
                links: Vec::new(),
                created_at_millis: at,
                updated_at_millis: at,
            },
            None,
        )
        .await?;
    client
        .upsert_project(
            &UpsertProjectArgs {
                project_id: id(PROJECT).to_string(),
                name: format!("{WORD} project"),
                owner_id: VIEWER.to_string(),
                parent_project_id: None,
                created_at_millis: at,
                updated_at_millis: at,
                properties: Vec::new(),
            },
            None,
        )
        .await?;
    client
        .upsert_calendar_event(
            &UpsertCalendarEventArgs {
                event_id: id(CALENDAR_EVENT).to_string(),
                title: format!("{WORD} review"),
                source_names: Vec::new(),
                owner_id: VIEWER.to_string(),
                source_link_id: id(CALENDAR_LINK).to_string(),
                ical_uid: format!("{}@example.com", id(CALENDAR_EVENT)),
                status: "confirmed".to_string(),
                is_recurring: false,
                starts_at_millis: Some(at),
                ends_at_millis: Some(at),
                start_date: None,
                end_date: None,
                organizer_email: None,
                creator_email: None,
                attendee_emails: Vec::new(),
                organizer_names: Vec::new(),
                attendee_names: Vec::new(),
                created_at_millis: at,
                updated_at_millis: at,
                properties: Vec::new(),
            },
            None,
        )
        .await?;
    client
        .reconcile_agent_session(
            &ReconcileAgentSessionArgs {
                agent_session_id: id(AGENT_SESSION).to_string(),
                name: format!("{WORD} session"),
                owner_id: VIEWER.to_string(),
                bot_id: "bot".to_string(),
                thread_id: None,
                originating_message_id: None,
                created_at_millis: at,
                updated_at_millis: at,
                version: session_version,
                messages: vec![AgentSessionMessageDocument {
                    turn: 0,
                    author: AgentSessionMessageAuthor::User,
                    author_user_id: Some(VIEWER.to_string()),
                    content: content.clone(),
                }],
            },
            None,
        )
        .await?;
    for entity in OpenSearchEntityType::iter() {
        refresh(raw, entity.index_name()).await?;
    }

    let terms = vec![WORD.to_string()];
    let (hits, cursor) = client
        .search_unified(UnifiedSearchArgs {
            user_id: VIEWER.to_string(),
            page_size: 50,
            match_type: "partial".to_string(),
            cursor: SearchCursorOption::default(),
            search_indices: OpenSearchEntityType::iter().collect(),
            agent_session_search_args: AgentSessionSearchArgs {
                terms: terms.clone(),
                session_ids: vec![id(AGENT_SESSION).to_string()],
                mode: AgentSessionSearchMode::NameContent,
            },
            document_search_args: UnifiedDocumentSearchArgs {
                terms: terms.clone(),
                mode: DocumentSearchMode::NameContent,
                ..Default::default()
            },
            email_search_args: UnifiedEmailSearchArgs {
                terms: terms.clone(),
                inbox_link_ids: vec![id(INBOX).to_string()],
                ..Default::default()
            },
            channel_message_search_args: UnifiedChannelMessageSearchArgs {
                terms: terms.clone(),
                channel_ids: vec![id(CHANNEL).to_string()],
                ..Default::default()
            },
            chat_search_args: UnifiedChatSearchArgs {
                terms: terms.clone(),
                ..Default::default()
            },
            call_record_search_args: UnifiedCallRecordSearchArgs {
                terms: terms.clone(),
                call_ids: vec![id(CALL).to_string()],
                ids_only: true,
                mode: CallRecordSearchMode::NameContent,
                ..Default::default()
            },
            project_search_args: UnifiedProjectSearchArgs {
                terms: terms.clone(),
                ..Default::default()
            },
            calendar_event_search_args: UnifiedCalendarEventSearchArgs {
                terms,
                ..Default::default()
            },
            ..Default::default()
        })
        .await?;
    if !matches!(cursor, SearchCursorOption::Done) {
        bail!("the search filled a whole page; raise page_size");
    }
    Ok(hits
        .iter()
        .map(|hit| (format!("{:?}", hit.entity_type), hit.entity_id))
        .collect())
}

/// Remove everything this test wrote. Every refresh and delete is tried
/// even when one fails, so one transient error leaves no other kind behind
/// to fail the next test's empty-index check.
async fn remove(
    client: &OpensearchClient,
    raw: &OpenSearch,
    session_version: u64,
) -> anyhow::Result<()> {
    // A seed that failed part way has written documents no search sees
    // until a refresh, and the deletes by query find only what a search sees.
    let mut failures = refresh_every_index(raw).await;
    let document = id(DOCUMENT).to_string();
    let chat = id(CHAT).to_string();
    let call = id(CALL).to_string();
    let project = id(PROJECT).to_string();
    let calendar_event = id(CALENDAR_EVENT).to_string();
    let agent_session = id(AGENT_SESSION).to_string();
    let deletes = [
        ("document", client.delete_document(&document, None).await),
        ("chat", client.delete_chat(&chat, None).await),
        ("call", client.delete_call_record(&call, None).await),
        ("project", client.delete_project(&project, None).await),
        (
            "calendar event",
            client.delete_calendar_event(&calendar_event, None).await,
        ),
        (
            "agent session",
            client
                .delete_agent_session(&agent_session, None, session_version + 1)
                .await,
        ),
    ];
    failures.extend(
        deletes
            .into_iter()
            .filter_map(|(kind, result)| result.err().map(|error| format!("{kind}: {error}"))),
    );

    for index in ["emails", "channels"] {
        let deleted = async {
            raw.delete_by_query(DeleteByQueryParts::Index(&[index]))
                .refresh(true)
                .body(serde_json::json!({ "query": { "terms": { "entity_id": written_ids() } } }))
                .send()
                .await?
                .error_for_status_code()?;
            anyhow::Ok(())
        };
        if let Err(error) = deleted.await {
            failures.push(format!("{index}: {error:#}"));
        }
    }
    failures.extend(refresh_every_index(raw).await);
    if !failures.is_empty() {
        bail!("removing what was seeded failed: {}", failures.join("; "));
    }
    Ok(())
}

/// Refresh every search index, returning a line for each that failed rather
/// than stopping at the first.
async fn refresh_every_index(raw: &OpenSearch) -> Vec<String> {
    let mut failures = Vec::new();
    for entity in OpenSearchEntityType::iter() {
        let index = entity.index_name();
        if let Err(error) = refresh(raw, index).await {
            failures.push(format!("refreshing {index}: {error:#}"));
        }
    }
    failures
}
