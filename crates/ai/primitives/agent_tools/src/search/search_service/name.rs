use super::context::SearchToolContext;
use super::types::{
    PAGE_SIZE, SearchEntityType, SearchMatchType, SearchToolResponse, annotate_result_tags,
    resolve_tag_filters, search_filters, tag_filter_mode,
};
use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolCallError, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use document_storage_rpc::{ChannelNameSearchQuery, DynSearch, UnifiedSearchQuery, is_search_busy};
use email_core::ports::EmailService;
use item_filters::{EmailFilters, EntityFilters};
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::service::tag_sets::{TagFilter, TagMatch};
use schemars::JsonSchema;
use search_types::channel::{ChannelNameSearchRequest, ChannelNameSearchResponse};
use search_types::unified::{UnifiedSearchRequest, UnifiedSearchResponseItem};
use serde::Deserialize;

#[cfg(test)]
mod test;

#[derive(Debug, JsonSchema, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[schemars(
    description = "Search items by their name or title: document name, email subject, agent session title, channel name, project name, call-record name, or calendar event title. A term holding @ also finds the channels and DMs the user is in by another member's email address, whole or in part (ana@example.com, ana@, @example.com). This is keyword search, not semantic search: queries only match literal words/tokens, prefixes, or exact quoted terms that appear in the indexed title/name. Use this for targeted name/title lookup, not for activity-summary questions like \"what happened today\", \"what's going on\", \"catch me up\", or \"what happened in standup today\"; those should start with ListEntities using time/type/channel filters. For emails, whitespace-separated terms are ANDed and each is a prefix match against the subject. For all other types the whole query is matched as a single adjacent phrase prefix — so pass 1-3 targeted keywords drawn from words that would literally appear in the title, not the user's natural-language description; long phrases will not match. Matching defaults to prefix; set matchType to 'exact' to match whole tokens/phrases with no prefix expansion. Wrap a multi-word phrase in double quotes to keep it together as one adjacent phrase. If the user's request combines a person with a topic, run separate searches (NameSearch for the person, ContentSearch for the topic) rather than one combined query. Leave entityTypes empty by default; only filter when the user explicitly scopes to a type, and keep that scope on follow-ups and retries. Results for documents, emails, projects, and call records include the tags visible to the user as {label, scope} pairs; to restrict a search to tagged items, pass the tag labels in the tags argument (ListTags shows which tags exist). A calendar event result is one copy of the event on a calendar the user can see, not all of them theirs: calendarName names that calendar, contributesToAvailability says whether it is on the user's schedule, and role says whether they organize it or are a guest. A result without contributesToAvailability carries none of this, as on an event shared with them, so say you cannot tell rather than infer anything from the missing fields. Otherwise only role says the user organizes an event: organizer is whoever the provider names, which on a read-only calendar can be the user's own mailbox, so without a role tell them they do not organize it. Say \"your calendar\" only when contributesToAvailability is true or there is a role. Any other result is what that calendar shows, not where the user is or what they are doing, even when they ask about \"my\" event: never call it their appointment, trip or meeting. Say \"alex@example.com's calendar has...\" when calendarName shows whose it is; if it does not, say you cannot tell rather than guess.",
    title = "NameSearch"
)]
pub struct NameSearch {
    #[schemars(
        description = "The name or title to search. Pass 1-3 keywords drawn from words that would literally appear in the title, not the user's natural-language description. Whitespace-separated terms are ANDed. For non-email types the whole query is matched as a single adjacent phrase prefix, so long phrases will not match. For emails each term is matched against the subject. Wrap a multi-word phrase in double quotes to match it as one phrase. Use matchType 'exact' for whole-token matching instead of prefix."
    )]
    pub name: String,

    #[schemars(
        description = "Matching mode. 'partial' (the default) matches each single word as a prefix, so `scri` matches `script`. 'exact' matches each term as a complete token or phrase with no prefix expansion — use it when the user wants an exact word, identifier, code, email address, or quoted phrase rather than a prefix."
    )]
    #[serde(default)]
    pub match_type: SearchMatchType,

    #[schemars(
        description = "Which types of items to search. Leave empty (the default) to search all types — this is almost always what you want. Only set this when the user's request clearly targets one or more specific types. Examples: ['documents'], ['emails', 'documents'], ['channels'], ['call_records']."
    )]
    #[serde(default)]
    pub entity_types: Vec<SearchEntityType>,

    #[schemars(
        description = "Restrict email results to a single connected inbox, given as that inbox's email address (from ListInboxes). Omit to search every inbox the user can access. Only set this when the user scopes the request to a specific mailbox. Only affects email results."
    )]
    #[serde(default)]
    pub inbox: Option<String>,

    #[schemars(description = "\
Restrict results to items carrying the given tags — any of them by default, every one of \
them with tagsMatch=\"all\". Each entry names a tag by its label, matched case-insensitively \
against the user's own tags; only set scope (\"personal\" or \"team\") when the user \
distinguishes between their personal and team tags. An unknown label fails with the list of \
available tags — call ListTags first when unsure what tags exist. Only taggable items \
(documents, emails, projects, call records, calendar events) can match, so \
channels are dropped \
while a tag filter is active.")]
    #[serde(default)]
    pub tags: Option<Vec<TagFilter>>,

    #[schemars(description = "\
How multiple entries in tags combine: \"any\" (the default) matches items carrying at least \
one of the tags, \"all\" only items carrying every one of them. With \"all\", a label that \
exists in both the personal and team sets is ambiguous — set scope on that entry to pick one. \
Ignored unless tags is set.")]
    #[serde(default)]
    pub tags_match: TagMatch,
}

impl ToolAnnotated for NameSearch {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Search by name");
}

#[async_trait]
impl AsyncTool<SearchToolContext> for NameSearch {
    type Output = SearchToolResponse;

    #[tracing::instrument(skip_all, fields(user_id=?(*request_context.user_id).as_ref()), err)]
    async fn call(
        &self,
        search_context: ServiceContext<SearchToolContext>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!(self=?self, "Name search params");

        if self.name.trim().is_empty() {
            return Err(ToolCallError {
                description: "name must not be empty".to_string(),
                internal_error: anyhow::anyhow!("name must not be empty"),
            });
        }

        let mut email_filters = EmailFilters {
            importance: Some(true),
            ..Default::default()
        };
        if let Some(inbox) = self
            .inbox
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let inboxes = search_context
                .email_service
                .get_inboxes_for_macro_id(MacroUserIdStr((*request_context.user_id).clone()))
                .await
                .map_err(|e| ToolCallError {
                    description: format!("Failed to resolve inboxes: {e}"),
                    internal_error: e.into(),
                })?;
            let caller_macro_id = request_context.user_id.to_string();
            let link = email_inbound::toolset::resolve_inbox_selector(
                &inboxes,
                &caller_macro_id,
                Some(inbox),
            )?;
            email_filters.link_ids = vec![link.id.to_string()];
        }
        let tag_filter_active = self.tags.as_ref().is_some_and(|tags| !tags.is_empty());
        let mut tag_sets = None;
        let mut tag_option_ids = Vec::new();
        if let Some(filters) = self.tags.as_deref().filter(|t| !t.is_empty()) {
            let (sets, option_ids) = resolve_tag_filters(
                &search_context,
                (*request_context.user_id).as_ref(),
                filters,
                self.tags_match,
            )
            .await?;
            tag_sets = Some(sets);
            tag_option_ids = option_ids;
        }

        let base_filters = EntityFilters {
            email_filters,
            tag_option_ids,
            tag_filter_mode: tag_filter_mode(self.tags_match),
            ..Default::default()
        };
        let non_channel_types = if self.entity_types.is_empty() {
            vec![
                SearchEntityType::Documents,
                SearchEntityType::AgentSessions,
                SearchEntityType::Emails,
                SearchEntityType::Projects,
                SearchEntityType::CallRecords,
                SearchEntityType::CalendarEvents,
            ]
        } else {
            self.entity_types
                .iter()
                .filter(|entity_type| **entity_type != SearchEntityType::Channels)
                .cloned()
                .collect()
        };
        let include_channels = !tag_filter_active
            && (self.entity_types.is_empty()
                || self.entity_types.contains(&SearchEntityType::Channels));
        let search_request = (!non_channel_types.is_empty()).then(|| UnifiedSearchRequest {
            query: self.name.to_owned(),
            match_type: self.match_type.into(),
            filters: search_filters(&non_channel_types, base_filters),
            search_on: search_types::SearchOn::Name,
            include_crm: false,
            calendar_event_scope: Default::default(),
            term_matching: search_types::TermMatching::All,
            collapse: None,
            time_zone: None,
        });
        let channels_only = search_request.is_none();
        let channel_request = include_channels.then(|| ChannelNameSearchRequest {
            query: self.name.to_owned(),
            match_type: self.match_type.into(),
        });
        let acting_user = MacroUserIdStr((*request_context.user_id).clone());

        let (response, channel_response) = tokio::try_join!(
            async {
                let Some(search_request) = search_request else {
                    return Ok(None);
                };
                search_context
                    .search_client
                    .search_unified(UnifiedSearchQuery {
                        acting_user: acting_user.clone(),
                        request: search_request,
                        cursor: None,
                        page_size: PAGE_SIZE,
                    })
                    .await
                    .map(Some)
                    .map_err(|e| ToolCallError {
                        description: format!("failed to perform name search: {e}"),
                        internal_error: anyhow::Error::from_boxed(e),
                    })
            },
            async {
                let Some(channel_request) = channel_request else {
                    return Ok(None);
                };
                channel_names(
                    &*search_context.search_client,
                    channels_only,
                    ChannelNameSearchQuery {
                        acting_user: acting_user.clone(),
                        request: channel_request,
                        cursor: None,
                        page_size: PAGE_SIZE,
                    },
                )
                .await
            },
        )?;

        // Drop the chat the agent is currently running inside so it never
        // surfaces itself in its own search results.
        let mut results = response
            .map(|response| response.results)
            .unwrap_or_default();
        results.extend(
            channel_response
                .into_iter()
                .flat_map(|response| response.results)
                .map(UnifiedSearchResponseItem::Channel),
        );
        results.sort_by(|a, b| {
            b.updated_at()
                .cmp(&a.updated_at())
                .then_with(|| b.entity_id().cmp(&a.entity_id()))
        });
        results.truncate(PAGE_SIZE as usize);
        if let Some(self_chat_id) = search_context.self_chat_id {
            results.retain(|item| item.entity_id() != self_chat_id);
        }

        let results = annotate_result_tags(
            &search_context,
            (*request_context.user_id).as_ref(),
            results,
            tag_sets,
        )
        .await?;

        Ok(SearchToolResponse { results })
    }
}

/// The channels a name search finds. When DSS answers search busy (a channel
/// name search that ran out of time), a search for other types too answers
/// without channels rather than failing; a search for channels alone fails,
/// so an empty answer never claims no channel has the name.
async fn channel_names(
    search_client: &dyn DynSearch,
    channels_only: bool,
    query: ChannelNameSearchQuery,
) -> Result<Option<ChannelNameSearchResponse>, ToolCallError> {
    match search_client.search_channel_names(query).await {
        Ok(response) => Ok(Some(response)),
        Err(error) if !channels_only && is_search_busy(&error) => {
            tracing::warn!(error = %error, "channel name search busy; answering without channels");
            Ok(None)
        }
        Err(error) => Err(ToolCallError {
            description: format!("failed to search channel names: {error}"),
            internal_error: anyhow::Error::from_boxed(error),
        }),
    }
}
