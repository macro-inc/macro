//! One unified search: the caller's turn, then every source read through its
//! port, merged into one page.
//!
//! The request has been checked and its typed operators read before it gets
//! here (query, terms, operators, paging, cursor, session ids, email
//! filters), so a malformed search fails at once instead of waiting behind
//! the caller's other searches. Everything from the caller's turn on is
//! decided here: the names the query typed resolve ([`TurnInputs`]), which
//! sources run, the arguments each index gets, and how their pages merge.

use std::collections::{BTreeSet, HashSet};

use item_filters::{
    CalendarEventFilters, CallFilters, ChannelFilters, ChatFilters, CrmCompanyFilters,
    DocumentFilters, EmailFilters, ProjectFilters, SearchOn,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::OpenSearchEntityType;
use opensearch_types::search::agent_sessions::{AgentSessionSearchArgs, AgentSessionSearchMode};
use opensearch_types::search::calendar_events::OrganizerCalendars;
use opensearch_types::search::call_records::CallRecordSearchMode;
use opensearch_types::search::documents::{
    DocumentSearchMode, DocumentTermMatching, PropertyFilterArg,
};
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::UnifiedSearchArgs;
use rootcause::Report;
use search_cursor_types::{SearchCursor, SearchCursorOption};
use uuid::Uuid;

use crate::access::{
    AccessFacts, EmailSearch, MailFrom, ResolveError, SourceArgs, SourceFilters, SourceInclusion,
    resolve_source_args,
};
use crate::admission::{AdmissionRefusal, admit};
use crate::agent_session::{AgentSessionSearchService, AgentSessionSearchSource};
use crate::content::{ContentIndex, ContentSearchError, search_content};
use crate::email_search::{EmailSearchService, EmailSearchSource};
use crate::names::{
    CrmSearch, NameIndex, NameMatch, channel_name_page, chat_name_page, crm_company_page,
};
use crate::search_allowance::SearchTokenBuckets;
use crate::search_lanes::{SearchCaller, SearchLanes};
use crate::term_matching::{
    TermMatchingRollout, resolve_document_term_matching, term_matching_for_cursor,
};
use crate::unified_page::{
    ContentHits, PageCursors, SourcePages, calendar_events_searchable, merge_unified_page,
};

#[cfg(test)]
mod test;

/// What a unified search reads through: the caller's lane and allowance, and
/// a port per source.
pub struct UnifiedSearchService<'a, Facts, Names, Crm, Index, Emails, Sessions> {
    /// How many unified searches each caller runs at once in this process.
    pub lanes: &'a SearchLanes,
    /// The search allowance each account's user API keys share.
    pub allowance: &'a dyn SearchTokenBuckets,
    /// Which callers get dynamic term matching on document content.
    pub term_matching: &'a dyn TermMatchingRollout,
    /// Whether calendar events may be searched in this environment.
    pub calendar_search_enabled: bool,
    /// What each source lets the caller see.
    pub access: Facts,
    /// Chat and channel names.
    pub names: Names,
    /// The caller's CRM companies.
    pub crm: Crm,
    /// The content index.
    pub content: Index,
    /// Which email threads the caller can search.
    pub emails: EmailSearchService<Emails>,
    /// Which agent sessions the caller can search.
    pub agent_sessions: AgentSessionSearchService<Sessions>,
}

/// The sources a search asks for, each with its filters.
pub struct RequestedSources {
    pub documents: bool,
    pub document_filters: DocumentFilters,
    pub channels: bool,
    pub channel_filters: ChannelFilters,
    pub chats: bool,
    pub chat_filters: ChatFilters,
    pub emails: bool,
    pub email_filters: EmailFilters,
    pub projects: bool,
    pub project_filters: ProjectFilters,
    pub call_records: bool,
    pub call_filters: CallFilters,
    pub calendar_events: bool,
    pub calendar_event_filters: CalendarEventFilters,
    pub agent_sessions: bool,
    /// Agent sessions the search is narrowed to; empty for all.
    pub agent_session_ids: Vec<Uuid>,
    pub agent_session_owners: Vec<String>,
    /// CRM is opt-in: it runs only for a caller that asks and has a team.
    pub crm: bool,
    pub crm_company_filters: CrmCompanyFilters,
    /// `from:me` (true) or `-from:me` (false): mail from one of the
    /// caller's own inboxes, or from none of them.
    pub from_me: Option<bool>,
    /// Each `from:` joined by `OR`: mail from one of each one's senders.
    pub mail_from: Vec<MailFrom>,
}

/// What a search reads in the caller's turn: the tag, inbox and channel
/// names its typed operators named resolve for the caller only then, and
/// narrow the sources it asks for.
pub trait TurnInputs: Send {
    /// Why the names could not be read.
    type Error: Send;

    /// The sources the search reaches, with the names resolved.
    fn resolve(self) -> impl Future<Output = Result<ResolvedSources, Self::Error>> + Send;
}

/// The sources a search reaches once its typed names resolved.
pub struct ResolvedSources {
    pub sources: RequestedSources,
    /// Tag groups every hit must meet, each by any one of its option ids;
    /// empty for no tag filter.
    pub tag_groups: Vec<Vec<String>>,
    /// Property filters for the people the typed names named, added to the
    /// request's own.
    pub property_filters: Vec<PropertyFilterArg>,
    /// What a minus before `from:`, `author:` or `assignee:` left out.
    pub left_out: LeftOutSources,
    /// The calendars whose events an organizer `me` reaches when the caller
    /// made them.
    pub organizer_calendars: OrganizerCalendars,
}

/// What a minus before `from:`, `author:` or `assignee:` left out, by the
/// field each source says it by.
#[derive(Debug, Default, Clone)]
pub struct LeftOutSources {
    /// Task property filters a hit must meet none of: the assignees left out.
    pub assignee_filters: Vec<PropertyFilterArg>,
    /// Who made a document or a task, by user id.
    pub owners: Vec<String>,
    /// Who sent a channel message or said a call segment, by user id.
    pub senders: Vec<String>,
    /// Who organized a calendar event, by address.
    pub organizers: Vec<String>,
    /// Calendars whose events made there by one of their creators are left out.
    pub organizer_calendars: OrganizerCalendars,
}

/// A checked unified search request.
pub struct UnifiedSearch<Inputs> {
    pub caller: SearchCaller,
    /// The search draws on the account's API-key allowance.
    pub draws_allowance: bool,
    pub search_on: SearchOn,
    /// The text names read outside the index are matched with.
    pub query: String,
    /// The query's terms, matched against the index.
    pub terms: Vec<String>,
    /// The words and phrases a minus left out, for every kind searched.
    pub excluded_terms: Vec<String>,
    /// How terms match in the index, as the index names it.
    pub match_type: String,
    /// Names match the query exactly.
    pub exact_match: bool,
    pub collapse: bool,
    pub page_size: u32,
    /// Where the previous page left off; `None` on the first page.
    pub cursor: Option<SearchCursor>,
    /// How the request asks terms to match document content.
    pub term_matching: DocumentTermMatching,
    /// The request's and the typed property filters.
    pub property_filters: Vec<PropertyFilterArg>,
    /// Document sub types the typed operators left out.
    pub excluded_sub_types: Vec<String>,
    /// The query named senders (`from:`), which a call's or a channel's name
    /// says nothing of.
    pub names_senders: bool,
    /// The moment relative dates were read against, pinned in the next
    /// cursor when the query read one.
    pub query_time_millis: Option<i64>,
    /// The sources, read in the caller's turn.
    pub sources: Inputs,
}

/// One page of unified search hits, with the CRM access the search ran under
/// when it searched CRM.
#[derive(Debug)]
pub struct UnifiedPage<Access> {
    pub hits: Vec<SearchHit>,
    pub next_cursor: Option<String>,
    pub crm_access: Option<Access>,
}

/// Why a unified search failed.
#[derive(Debug)]
pub enum UnifiedSearchError<SourceError, IndexError> {
    /// The caller's turn or allowance refused the search.
    Refused(AdmissionRefusal),
    /// A source port failed or rejected its filters.
    Source(SourceError),
    /// The content index failed.
    Index(IndexError),
    /// Scoping emails or agent sessions, or checking thread states, failed.
    Internal(Report),
}

/// The entity types a search reaches, as one sorted span value: the
/// OpenSearch indices it queries plus the sources name-searched outside
/// OpenSearch that run.
pub fn searched_entity_types(
    indices: &HashSet<OpenSearchEntityType>,
    name_sources: &[(&'static str, bool)],
) -> String {
    indices
        .iter()
        .map(|index| index.query_name())
        .chain(
            name_sources
                .iter()
                .filter(|(_, searched)| *searched)
                .map(|(name, _)| *name),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",")
}

impl<Facts, Names, Crm, Index, Emails, Sessions>
    UnifiedSearchService<'_, Facts, Names, Crm, Index, Emails, Sessions>
where
    Facts: AccessFacts,
    Names: NameIndex<Error = Facts::Error>,
    Crm: CrmSearch<Error = Facts::Error>,
    Index: ContentIndex,
    Emails: EmailSearchSource,
    Sessions: AgentSessionSearchSource,
{
    /// Run one unified search for `user` once it is the caller's turn.
    ///
    /// `caller_id` is the caller as the request named it, which the term
    /// matching rollout is keyed by. Records the search's span fields on the
    /// current span.
    pub async fn search<Inputs: TurnInputs<Error = Facts::Error>>(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        caller_id: &str,
        organization_id: Option<i32>,
        request: UnifiedSearch<Inputs>,
    ) -> Result<UnifiedPage<Crm::Access>, UnifiedSearchError<Facts::Error, Index::Error>> {
        let UnifiedSearch {
            caller,
            draws_allowance,
            search_on,
            query,
            terms: search_terms,
            excluded_terms,
            match_type,
            exact_match,
            collapse,
            page_size,
            cursor,
            term_matching: requested_term_matching,
            property_filters,
            excluded_sub_types,
            names_senders,
            query_time_millis,
            sources,
        } = request;

        // Ids a source parses only when it runs (channel and CRM company ids)
        // are checked in its turn, as they were before lanes: a caller the
        // source doesn't apply to never fails on them.
        let _turn = admit(
            self.lanes,
            self.allowance,
            caller,
            draws_allowance.then_some(user),
        )
        .await
        .map_err(UnifiedSearchError::Refused)?;

        // Tag, inbox, channel and people's names resolve for the caller in
        // their turn.
        let ResolvedSources {
            sources,
            tag_groups,
            property_filters: named_property_filters,
            left_out,
            organizer_calendars,
        } = sources
            .resolve()
            .await
            .map_err(UnifiedSearchError::Source)?;
        let mut property_filters = property_filters;
        property_filters.extend(named_property_filters);
        // A tag filter keeps only the tag-indexed sources; channels and CRM
        // drop out below, so response pages contain only rows the filter was
        // actually applied to.
        let tags_active = !tag_groups.is_empty();

        // CRM is opt-in: only when the caller asks for it does this resolve a
        // team membership. No membership → empty CRM slice, not a failed
        // search. It is read after the caller's turn, so the membership is
        // current when the search runs however long the turn took.
        let crm_access = if sources.crm {
            self.crm
                .team_access()
                .await
                .map_err(UnifiedSearchError::Source)?
        } else {
            None
        };
        let should_include_crm = crm_access.is_some() && !tags_active;
        let agent_sessions = self
            .agent_sessions
            .scope(
                user,
                &sources.agent_session_ids,
                &sources.agent_session_owners,
                sources.agent_sessions,
                tags_active,
            )
            .await
            .map_err(UnifiedSearchError::Internal)?;

        let should_include_documents = sources.documents;
        // A tag filter drops channels (and CRM, above) because they aren't
        // tag-indexed. Every tag-indexed source — documents, chats, projects,
        // emails, call records, calendar events — stays included and applies
        // the filter itself.
        let should_include_channels = sources.channels && !tags_active;
        // Channel names are searched in Postgres below; only a content search
        // needs the viewer's channel ids for the OpenSearch messages index.
        let should_search_channel_messages =
            should_include_channels && !matches!(search_on, SearchOn::Name);
        let should_include_chats = sources.chats;
        let should_include_projects = sources.projects;
        let should_include_emails = sources.emails;
        let should_include_call_records = sources.call_records;
        let should_include_calendar_events =
            calendar_events_searchable(sources.calendar_events, self.calendar_search_enabled);

        // Term matching only applies to document content, so a search that
        // leaves it out never reads the rollout.
        let searches_document_content =
            should_include_documents && !matches!(search_on, SearchOn::Name);
        let requested_term_matching = if searches_document_content {
            requested_term_matching
        } else {
            DocumentTermMatching::All
        };

        let first_page_term_matching = cursor
            .as_ref()
            .and_then(|cursor| cursor.document_term_matching);
        tracing::Span::current().record(
            "search.term_matching_from_cursor",
            first_page_term_matching.is_some(),
        );

        let (filter_responses, document_term_matching) = tokio::join!(
            resolve_source_args(
                &self.access,
                &self.emails,
                user,
                organization_id,
                SourceFilters {
                    documents: &sources.document_filters,
                    channels: &sources.channel_filters,
                    chats: &sources.chat_filters,
                    emails: &sources.email_filters,
                    projects: &sources.project_filters,
                    calls: &sources.call_filters,
                    calendar_events: &sources.calendar_event_filters,
                    from_me: sources.from_me,
                    mail_from: &sources.mail_from,
                    organizer_calendars: &organizer_calendars,
                },
                SourceInclusion {
                    documents: should_include_documents,
                    channel_messages: should_search_channel_messages,
                    chats: should_include_chats,
                    emails: should_include_emails,
                    projects: should_include_projects,
                    calls: should_include_call_records,
                    calendar_events: should_include_calendar_events,
                },
            ),
            resolve_document_term_matching(
                self.term_matching,
                caller_id,
                requested_term_matching,
                search_terms.len(),
                first_page_term_matching,
            ),
        );
        tracing::Span::current().record(
            "search.term_matching",
            tracing::field::debug(document_term_matching),
        );
        let SourceArgs {
            documents: mut filter_document_response,
            channel_messages: mut filter_channel_response,
            chats: mut filter_chat_response,
            emails: email,
            projects: mut filter_project_response,
            calls: mut filter_call_record_response,
            calendar_events: mut filter_calendar_event_response,
        } = filter_responses.map_err(|error| match error {
            ResolveError::Facts(error) => UnifiedSearchError::Source(error),
            ResolveError::EmailScope(error) => UnifiedSearchError::Internal(error),
        })?;

        // Set terms on each index's search args.
        //
        // Every content index gets whitespace-split terms. Emails match each
        // term independently across many fields ANDed inside OpenSearch;
        // channel messages are single-doc-per-message so each token must
        // appear in the same message via bool.must. Documents, chats, and
        // call records are join-shape, where each term becomes a separate
        // has_child clause ANDed via bool.must. Projects and calendar events
        // are flat and match terms against their name/title only.
        filter_document_response.terms = search_terms.clone();
        filter_document_response.property_filters = property_filters;
        filter_document_response.excluded_sub_types = excluded_sub_types;
        filter_document_response.excluded_property_filters = left_out.assignee_filters;
        filter_document_response.excluded_owner_ids = left_out.owners;
        filter_document_response.tag_groups = tag_groups.clone();
        filter_document_response.term_matching = document_term_matching;
        filter_channel_response.terms = search_terms.clone();
        filter_channel_response.excluded_sender_ids = left_out.senders.clone();
        filter_chat_response.terms = search_terms.clone();
        filter_chat_response.tag_groups = tag_groups.clone();
        let email_searchable = email.is_some();
        let (mut filter_email_response, email_hit_states) = match email {
            Some(EmailSearch {
                args,
                hit_states,
                shared_capped,
                project_capped,
            }) => {
                tracing::Span::current().record("search.email_shared_capped", shared_capped);
                tracing::Span::current().record("search.email_project_capped", project_capped);
                (args, hit_states)
            }
            None => Default::default(),
        };
        filter_email_response.terms = search_terms.clone();
        filter_email_response.tag_groups = tag_groups.clone();
        filter_call_record_response.terms = search_terms.clone();
        filter_call_record_response.excluded_speaker_ids = left_out.senders;
        filter_call_record_response.tag_groups = tag_groups.clone();
        filter_project_response.terms = search_terms.clone();
        filter_project_response.tag_groups = tag_groups.clone();
        filter_calendar_event_response.terms = search_terms.clone();
        filter_calendar_event_response.excluded_organizer_emails = left_out.organizers;
        filter_calendar_event_response.excluded_organizer_calendars = left_out.organizer_calendars;
        filter_calendar_event_response.tag_groups = tag_groups;

        // Where each source resumes; the originals are needed again to
        // compute the next page's cursor.
        let read_from = PageCursors::of(cursor.as_ref());

        let mut unified_search_args = UnifiedSearchArgs {
            agent_session_search_args: AgentSessionSearchArgs {
                terms: search_terms.clone(),
                session_ids: agent_sessions
                    .iter()
                    .map(|session| session.id.to_string())
                    .collect(),
                mode: match search_on {
                    SearchOn::Name => AgentSessionSearchMode::Name,
                    SearchOn::Content => AgentSessionSearchMode::Content,
                    SearchOn::NameContent => AgentSessionSearchMode::NameContent,
                },
            },
            user_id: user.as_ref().to_string(),
            excluded_terms: excluded_terms.clone(),
            // With cursor-based pagination, we always start from "page 0"
            // relative to the cursor.
            page: 0,
            page_size,
            cursor: read_from.content.clone(),
            match_type,
            collapse,
            search_indices: {
                let mut indices = HashSet::new();
                if !agent_sessions.is_empty() {
                    indices.insert(OpenSearchEntityType::AgentSessions);
                }
                if should_include_documents
                    && !(filter_document_response.ids_only
                        && filter_document_response.document_ids.is_empty())
                {
                    indices.insert(OpenSearchEntityType::Documents);
                }
                if should_include_chats
                    && !(filter_chat_response.ids_only && filter_chat_response.chat_ids.is_empty())
                {
                    indices.insert(OpenSearchEntityType::Chats);
                }
                if email_searchable {
                    indices.insert(OpenSearchEntityType::Emails);
                }
                if should_search_channel_messages && !filter_channel_response.channel_ids.is_empty()
                {
                    indices.insert(OpenSearchEntityType::Channels);
                }
                if should_include_call_records && !filter_call_record_response.call_ids.is_empty() {
                    indices.insert(OpenSearchEntityType::CallRecords);
                }
                if should_include_projects
                    && !(filter_project_response.ids_only
                        && filter_project_response.project_ids.is_empty())
                {
                    indices.insert(OpenSearchEntityType::Projects);
                }
                // An event set narrowed to nothing would be rejected by the
                // query builder rather than matching everything, so drop the
                // index.
                if should_include_calendar_events
                    && !(filter_calendar_event_response.ids_only
                        && filter_calendar_event_response.calendar_event_ids.is_empty())
                {
                    indices.insert(OpenSearchEntityType::CalendarEvents);
                }
                indices
            },
            document_search_args: filter_document_response,
            email_search_args: filter_email_response,
            channel_message_search_args: filter_channel_response,
            chat_search_args: filter_chat_response.clone(),
            call_record_search_args: filter_call_record_response,
            project_search_args: filter_project_response,
            calendar_event_search_args: filter_calendar_event_response,
        };

        // Documents, email subjects, project names, call names, and calendar
        // event titles are name-searched in OpenSearch. In Name mode keep only
        // those indices: chats and channels name-search outside the index.
        // Documents match `document_name`, emails their subject, projects
        // their `name`, calls their `name`, calendar events their `title`.
        // Projects and calendar events have no content, so a content-only
        // search drops them.
        match search_on {
            SearchOn::Name => {
                unified_search_args.document_search_args.mode = DocumentSearchMode::Name;
                unified_search_args.call_record_search_args.mode = CallRecordSearchMode::Name;
                unified_search_args.email_search_args.subject_only = true;
                unified_search_args.search_indices.retain(|i| {
                    *i == OpenSearchEntityType::Documents
                        || *i == OpenSearchEntityType::AgentSessions
                        || *i == OpenSearchEntityType::Emails
                        || *i == OpenSearchEntityType::Projects
                        || *i == OpenSearchEntityType::CallRecords
                        || *i == OpenSearchEntityType::CalendarEvents
                });
            }
            SearchOn::NameContent => {
                unified_search_args.document_search_args.mode = DocumentSearchMode::NameContent;
                unified_search_args.call_record_search_args.mode =
                    CallRecordSearchMode::NameContent;
            }
            SearchOn::Content => {
                unified_search_args.document_search_args.mode = DocumentSearchMode::Content;
                unified_search_args
                    .search_indices
                    .remove(&OpenSearchEntityType::Projects);
                unified_search_args
                    .search_indices
                    .remove(&OpenSearchEntityType::CalendarEvents);
            }
        }
        // A call's name says nothing of who spoke, so a `from:` search of
        // calls matches their segments only.
        if names_senders {
            match search_on {
                SearchOn::Name => {
                    unified_search_args
                        .search_indices
                        .remove(&OpenSearchEntityType::CallRecords);
                }
                SearchOn::NameContent | SearchOn::Content => {
                    unified_search_args.call_record_search_args.mode =
                        CallRecordSearchMode::Content;
                }
            }
        }
        let searches_names = matches!(search_on, SearchOn::Name | SearchOn::NameContent);
        tracing::Span::current().record(
            "search.entity_types",
            searched_entity_types(
                &unified_search_args.search_indices,
                &[
                    ("chats", should_include_chats && searches_names),
                    ("channels", should_include_channels && searches_names),
                    ("crm_companies", should_include_crm && searches_names),
                ],
            ),
        );

        // Read the included sources in parallel. A name source whose cursor
        // is done reads nothing.
        let matching = NameMatch {
            term: &query,
            excluded_terms: &excluded_terms,
        };
        let channel_term = channel_name_search_term(&query);
        let channel_matching = NameMatch {
            term: &channel_term,
            excluded_terms: &excluded_terms,
        };
        let (chat_results, channel_results, content_results, crm_results) = tokio::join!(
            chat_name_page(
                &self.names,
                user,
                (should_include_chats && searches_names).then_some(&filter_chat_response),
                matching,
                page_size,
                read_from.chat_name.clone(),
            ),
            channel_name_page(
                &self.names,
                user,
                // A channel's name says nothing of who posted in it.
                (should_include_channels && searches_names && !names_senders)
                    .then_some(&sources.channel_filters),
                channel_matching,
                exact_match,
                page_size,
                read_from.channel_name.clone(),
            ),
            async {
                let args = unified_search_args;
                if args.search_indices.is_empty() || args.cursor.is_done() {
                    Ok(ContentHits {
                        hits: vec![],
                        cursor: SearchCursorOption::Done,
                        email_states_checked: false,
                    })
                } else {
                    search_content(&self.content, &self.emails, user, args, &email_hit_states)
                        .await
                        .map_err(|error| match error {
                            ContentSearchError::Index(error) => UnifiedSearchError::Index(error),
                            ContentSearchError::ThreadStates(error) => {
                                UnifiedSearchError::Internal(error)
                            }
                        })
                }
            },
            crm_company_page(
                &self.crm,
                crm_access
                    .as_ref()
                    .filter(|_| should_include_crm && searches_names),
                &sources.crm_company_filters,
                matching,
                page_size,
                read_from.crm_company.clone(),
            ),
        );

        let (hits, next_cursor) = merge_unified_page(
            SourcePages {
                chat_names: chat_results.map_err(UnifiedSearchError::Source)?,
                channel_names: channel_results.map_err(UnifiedSearchError::Source)?,
                content: content_results?,
                crm_companies: crm_results.map_err(UnifiedSearchError::Source)?,
            },
            &read_from,
            page_size,
            term_matching_for_cursor(
                requested_term_matching,
                search_terms.len(),
                document_term_matching,
            ),
            query_time_millis,
        );

        Ok(UnifiedPage {
            hits,
            next_cursor,
            crm_access,
        })
    }
}

/// `name_term` without its `OR` words, unless no other word with a letter or
/// digit is left: a channel's name is matched word by word, and `OR` is no
/// word to find.
pub fn channel_name_search_term(name_term: &str) -> String {
    let is_or = |word: &str| word.eq_ignore_ascii_case("OR");
    let words: Vec<&str> = name_term.split_whitespace().collect();
    if !words
        .iter()
        .any(|word| !is_or(word) && word.chars().any(char::is_alphanumeric))
    {
        return name_term.to_string();
    }
    words
        .into_iter()
        .filter(|word| !is_or(word))
        .collect::<Vec<_>>()
        .join(" ")
}
