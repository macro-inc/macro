use crate::api::context::SearchHandlerState;
use crate::api::search::simple::SearchError;
use email_contacts_core::reads::ThreadContactsMap;
use email_links_core::ports::InboxDirectory;
use email_thread_summary_core::ThreadSummaryError;
use email_types::service::message::{MessageSenderInfo, ThreadHistoryInfo};
use indexmap::IndexMap;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use opensearch_client::search::model::SearchGotoContent;
use properties_types::{EntityReference, EntityType};
use search_service_core::adapters::SearchAdapters;
use search_service_core::email_search::EmailSearchSource;
use search_types::email::{
    EmailSearchParticipant, EmailSearchResponseItem, EmailSearchResponseItemWithMetadata,
    EmailSearchResult,
};
use soup_types::SoupProperty;
use std::collections::HashMap;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

fn thread_summary_error(error: ThreadSummaryError) -> SearchError {
    SearchError::InternalError(error.into())
}

/// Enriches email search results with metadata
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_emails<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
) -> Result<Vec<EmailSearchResponseItemWithMetadata>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == opensearch_types::SearchEntityType::Emails)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }

    // Resolve every inbox the user can access (their own + delegated) so hits
    // from delegated inboxes are enriched rather than dropped.
    let inboxes = ctx
        .adapters
        .email_links()
        .accessible_inboxes(user_id)
        .await
        .map_err(|error| SearchError::InternalError(error.into()))?;
    let link_ids: Vec<Uuid> = inboxes.iter().map(|l| l.id).collect();

    // Extract thread IDs from results
    let thread_ids: Vec<Uuid> = results.iter().map(|r| r.entity_id).collect();

    // Fetch email thread metadata directly from DB
    let mut thread_histories = ctx
        .thread_summaries
        .thread_summaries(&link_ids, &thread_ids)
        .await
        .map_err(thread_summary_error)?;

    // A shared thread lives in someone else's inbox: read it through that
    // inbox once a grant to the caller confirms it is shared with them.
    let viewer = MacroUserId::parse_from_str(user_id)
        .map_err(|_| SearchError::InvalidUserId)?
        .lowercase();
    let unresolved_ids: Vec<Uuid> = thread_ids
        .iter()
        .filter(|id| !thread_histories.contains_key(id))
        .copied()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let shared = ctx
        .email_search()
        .shared_among(&viewer, &link_ids, &unresolved_ids)
        .await
        .map_err(|error| SearchError::InternalError(anyhow::anyhow!("{error}")))?;
    let mut link_ids = link_ids;
    if !shared.is_empty() {
        let mut shared_link_ids: Vec<Uuid> = shared.iter().map(|thread| thread.link_id).collect();
        shared_link_ids.sort();
        shared_link_ids.dedup();
        let shared_thread_ids: Vec<Uuid> = shared.iter().map(|thread| thread.thread_id).collect();
        thread_histories.extend(
            ctx.thread_summaries
                .thread_summaries(&shared_link_ids, &shared_thread_ids)
                .await
                .map_err(thread_summary_error)?,
        );
        link_ids.extend(shared_link_ids);
    }

    let message_ids: Vec<Uuid> = results
        .iter()
        .filter_map(|r| {
            if let Some(goto) = &r.goto {
                match goto {
                    // This should only ever be an email goto
                    SearchGotoContent::Emails(goto) => Some(goto.email_message_id),
                    _ => None,
                }
            } else {
                None
            }
        })
        .collect();

    let emails = ctx.adapters.emails();
    let (message_senders_map, contacts_map) = tokio::try_join!(
        async {
            emails
                .message_senders(&link_ids, &message_ids)
                .await
                .map_err(anyhow::Error::from)
        },
        async {
            emails
                .thread_senders(&thread_ids)
                .await
                .map_err(anyhow::Error::from)
        },
    )
    .map_err(SearchError::InternalError)?;

    // Fetch thread properties (e.g. tags) so rows can render and re-check
    // them, mirroring the documents enrichment.
    let thread_entity_refs: Vec<EntityReference> = thread_ids
        .iter()
        .map(|id| EntityReference::new(id.to_string(), EntityType::Thread))
        .collect();
    // Scope tags to the viewer so another user's personal tags never leak into
    // the response. System properties still ride along via the key list.
    let viewer_user_id =
        MacroUserIdStr::parse_from_str(user_id).map_err(|_| SearchError::InvalidUserId)?;
    let properties_map: HashMap<String, Vec<SoupProperty>> = ctx
        .adapters
        .entity_properties(
            &thread_entity_refs,
            SystemPropertyKey::all_system_property_keys(),
            &viewer_user_id,
        )
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to fetch thread properties"))
        .unwrap_or_default()
        .into_iter()
        .map(|(id, props)| {
            (
                id,
                props
                    .into_iter()
                    .map(SoupProperty::from)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();

    // Construct enriched results
    let enriched_results = construct_search_result(
        results,
        thread_histories,
        message_senders_map,
        contacts_map,
        properties_map,
    )
    .map_err(SearchError::InternalError)?;

    Ok(enriched_results)
}

pub fn construct_search_result(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    thread_histories: HashMap<Uuid, ThreadHistoryInfo>,
    message_senders: HashMap<Uuid, MessageSenderInfo>,
    contacts_map: ThreadContactsMap,
    properties_map: HashMap<String, Vec<SoupProperty>>,
) -> anyhow::Result<Vec<EmailSearchResponseItemWithMetadata>> {
    // construct entity hit map of id -> vec<hits> using IndexMap to preserve insertion order
    let entity_id_hit_map: IndexMap<Uuid, Vec<EmailSearchResult>> = search_results
        .into_iter()
        .filter_map(|hit| {
            let result = if let Some(SearchGotoContent::Emails(goto)) = hit.goto {
                let sender_info = message_senders.get(&goto.email_message_id);
                let sender = sender_info
                    .map(|a| a.sender.clone())
                    .unwrap_or(goto.sender.clone());
                let pretty_sender = sender_info
                    .map(|a| a.pretty_sender.clone())
                    .unwrap_or(goto.sender.clone());
                Some(EmailSearchResult {
                    message_id: Some(goto.email_message_id),
                    bcc: goto.bcc,
                    cc: goto.cc,
                    labels: goto.labels,
                    sent_at: goto.sent_at,
                    sender,
                    pretty_sender,
                    recipients: goto.recipients,
                    highlight: hit.highlight.into(),
                    score: hit.score,
                })
            } else {
                let thread_info = thread_histories.get(&hit.entity_id);
                if let Some(thread_info) = thread_info {
                    let sender = thread_info.sender.clone();
                    let pretty_sender = thread_info.pretty_sender.clone();
                    // name match
                    Some(EmailSearchResult {
                        message_id: None,
                        bcc: vec![],
                        cc: vec![],
                        labels: vec![],
                        sent_at: None,
                        sender,
                        pretty_sender,
                        recipients: vec![],
                        highlight: hit.highlight.into(),
                        score: hit.score,
                    })
                } else {
                    tracing::warn!("No thread info found for entity id {}", hit.entity_id);
                    None
                }
            };

            result.map(|a| (hit.entity_id, a))
        })
        .fold(IndexMap::new(), |mut map, (entity_id, result)| {
            map.entry(entity_id).or_insert_with(Vec::new).push(result);
            map
        });

    // now construct the search results in the original search result order
    let result: Vec<EmailSearchResponseItemWithMetadata> = entity_id_hit_map
        .into_iter()
        .filter_map(|(entity_id, hits)| {
            if let Some(info) = thread_histories.get(&entity_id) {
                let info = info.clone();
                let participants = contacts_map
                    .get(&entity_id)
                    .map(|contacts| {
                        contacts
                            .iter()
                            .map(|(email, name)| EmailSearchParticipant {
                                email: email.clone(),
                                name: name.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                let properties = properties_map
                    .get(&entity_id.to_string())
                    .cloned()
                    .filter(|p| !p.is_empty());
                Some(EmailSearchResponseItemWithMetadata {
                    created_at: info.created_at,
                    updated_at: info.updated_at,
                    viewed_at: info.viewed_at,
                    snippet: info.snippet,
                    is_read: info.is_read,
                    inbox_visible: info.inbox_visible,
                    has_received_mail: info.has_received_mail,
                    is_draft: info.is_draft,
                    is_important: info.is_important,
                    properties,
                    extra: EmailSearchResponseItem {
                        id: entity_id,
                        thread_id: entity_id,
                        owner_id: info.user_id.clone(),
                        user_id: info.user_id,
                        link_id: info.link_id,
                        name: info.subject.clone(),
                        subject: info.subject,
                        email_message_search_results: hits,
                        participants,
                    },
                })
            } else {
                None
            }
        })
        .collect();

    Ok(result)
}

#[cfg(test)]
mod test;
