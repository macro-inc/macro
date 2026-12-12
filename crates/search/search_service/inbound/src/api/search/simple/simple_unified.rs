use crate::api::search::simple::filter::RequestAccessFacts;
use crate::api::search::simple::sources::{RequestCrm, StoreNameSources};
use search_service_core::adapters::SearchAdapters;
use search_service_core::email_search::reject_unsupported_email_filters;
use search_service_core::search_lanes::SearchCaller;
use search_service_core::unified_page::{
    MAX_SEARCH_TERMS, TooManyTerms, enforce_term_limits, to_property_filter_args, truncate_term,
};
use search_service_core::unified_search::{
    LeftOutSources, RequestedSources, ResolvedSources, TurnInputs, UnifiedSearch,
    UnifiedSearchError, UnifiedSearchService,
};

use crate::api::search::caller::{caller_label, draws_api_key_allowance, reaches, search_caller};
use crate::api::search::email_operators::{
    EmailQuery, QueryClock, apply_email_operators, reported_filters, time_zone,
};
use crate::api::search::search_operators::{
    LeftOut, MailFrom, SearchOperators, TagFilter, TypedConditions, apply_names,
    apply_search_operators, leave_out_names, own_organizer_calendars, reaches_beyond_email,
};
use crate::api::{
    context::SearchHandlerState,
    search::{SearchPaginationParams, simple::SearchError},
};
use axum::{
    extract::{self, State},
    response::Json,
};
use crm_core::auth::CrmTeamReceipt;
use entity_access_core::models::MemberTeamRole;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_client::search::model::SearchHit;
use opensearch_types::SearchEntityType;
use search_cursor_types::SearchCursor;
use search_service_core::operator_names::NamedIds;
use search_types::unified::SearchEntityFilters;
use search_types::{MatchType, SearchOn, SimpleSearchResponse, unified::UnifiedSearchRequest};
use shared_types::{response::ErrorResponse, user::UserContext};
use tracing::Instrument as _;
use uuid::Uuid;
use {
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use crate::api::search::terms::{
    TypedTerm, as_searched, channel_name_search_term, drop_wordless_terms, record_term_counts,
    requested_document_term_matching, split_operator_terms, take_left_out_terms, trimmed_query,
    typed_terms,
};

/// A search's terms with its email operators read out of them, then the
/// words a minus leaves out, all held to [`MAX_SEARCH_TERMS`] and
/// [`MAX_TERM_CHARS`](search_service_core::unified_page::MAX_TERM_CHARS).
#[derive(Debug)]
struct LimitedTerms {
    terms: Vec<String>,
    /// The words and phrases a minus left out, for every kind searched.
    /// Empty when the email operators took them as mail's conditions.
    excluded_terms: Vec<String>,
    email_query: Option<EmailQuery>,
}

/// Reads a search's email operators, then the words a minus leaves out of
/// what the operators leave ([`take_left_out_terms`]), takes the quotes off
/// the terms typed in them, which no reader took for anything but text
/// ([`as_searched`]), and holds them to
/// [`MAX_SEARCH_TERMS`] and [`MAX_TERM_CHARS`](search_service_core::unified_page::MAX_TERM_CHARS). Operators are read before
/// anything is cut to length, so a long label name is matched whole; the
/// words left, those left out and every text condition the search applies
/// are cut as terms are, and the typed conditions reported back are cut the
/// same way.
fn limited_terms(
    filters: &mut SearchEntityFilters,
    include_crm: bool,
    terms: Vec<String>,
    match_type: MatchType,
    clock: QueryClock,
) -> Result<LimitedTerms, SearchError> {
    if terms.len() > MAX_SEARCH_TERMS {
        return Err(SearchError::TooManyTerms);
    }
    let (terms, mut email_query) =
        apply_email_operators(filters, include_crm, terms, match_type, clock);
    let (terms, excluded_terms) = take_left_out_terms(terms, match_type);
    let terms: Vec<String> = terms.into_iter().map(as_searched).collect();
    let text_matches = filters.email_filters.text_matches.len();
    if terms.len() + excluded_terms.len() + text_matches > MAX_SEARCH_TERMS {
        return Err(SearchError::TooManyTerms);
    }
    let terms = enforce_term_limits(terms).map_err(|TooManyTerms| SearchError::TooManyTerms)?;
    let excluded_terms = excluded_terms.into_iter().map(truncate_term).collect();
    truncate_text_matches(&mut filters.email_filters);
    if let Some(query) = &mut email_query {
        truncate_text_matches(&mut query.filters);
    }
    Ok(LimitedTerms {
        terms,
        excluded_terms,
        email_query,
    })
}

/// A search's terms with every operator read out of them, and what the
/// operators chose.
#[derive(Debug)]
struct ReadQuery {
    terms: Vec<String>,
    /// The words and phrases a minus left out, for every kind searched.
    excluded_terms: Vec<String>,
    email_query: Option<EmailQuery>,
    typed: SearchOperators,
    conditions: TypedConditions,
    /// CRM companies stay in only when no operator was read: none can meet
    /// one.
    include_crm: bool,
    /// `from:me` (true) or `-from:me` (false), as either reader read it.
    from_me: Option<bool>,
}

/// Reads the operators that choose kinds and name tasks, tags, inboxes and
/// channels, then the email operators and the words a minus leaves out from
/// the terms they leave ([`limited_terms`]). Only email is searched by its
/// conditions alone, since every other kind's index matches words: a word
/// left out with no word to search beside it is refused as operators alone
/// are.
fn read_query(
    filters: &mut SearchEntityFilters,
    include_crm: bool,
    terms: Vec<String>,
    match_type: MatchType,
    clock: QueryClock,
    user_id: &str,
) -> Result<ReadQuery, SearchError> {
    if terms.len() > MAX_SEARCH_TERMS {
        return Err(SearchError::TooManyTerms);
    }
    let (mut typed, conditions) = apply_search_operators(filters, terms, match_type, user_id)?;
    let include_crm = include_crm && typed.operators == 0;
    let LimitedTerms {
        terms,
        excluded_terms,
        email_query,
    } = limited_terms(
        filters,
        include_crm,
        std::mem::take(&mut typed.terms),
        match_type,
        clock,
    )?;
    let include_crm = include_crm && email_query.is_none();
    // With no word, a sender lists what they sent in channels and said on
    // calls, beside the mail Mail's `from:` reaches, and an organizer the
    // events they organized. An `in:` name alone searches the mail it
    // reaches, as Mail's operators do: channels and calls need a word or a
    // sender to match.
    let lists_senders = terms.is_empty() && typed.names_sender();
    let lists_organizers = terms.is_empty() && typed.names_organizer();
    if terms.is_empty()
        && !lists_senders
        && filters.should_include_emails
        && typed.reaches_mail_alone()
    {
        filters.should_include_channels = false;
        filters.should_include_call_records = false;
    }
    let reads_conditions = typed.operators > 0 || !excluded_terms.is_empty();
    if reads_conditions
        && terms.is_empty()
        && reaches_beyond_email(filters, include_crm, lists_senders, lists_organizers)
    {
        return Err(SearchError::OperatorsNeedAWord);
    }
    let from_me = match (
        conditions.from_me,
        email_query.as_ref().and_then(|query| query.from_me),
    ) {
        (Some(typed), Some(mail)) if typed != mail => {
            filters.should_include_emails = false;
            None
        }
        (typed, mail) => typed.or(mail),
    };
    Ok(ReadQuery {
        terms,
        excluded_terms,
        email_query,
        typed,
        conditions,
        include_crm,
        from_me,
    })
}

impl ReadQuery {
    /// The text names are matched with: the query as typed, or the words
    /// left once typed operators or a minus took any out, with each `OR`
    /// that stood between two of them, since a chat's or a company's name
    /// holds the words as one phrase (`postgres or mysql`).
    fn name_search_term(&self, query: &str) -> String {
        if self.reads_conditions() {
            self.name_words(query)
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            query.to_string()
        }
    }

    /// The text channel names are matched with: [`Self::name_search_term`]'s
    /// words, as typed, without the `OR` that joins them.
    fn channel_name_search_term(&self, query: &str) -> String {
        channel_name_search_term(&self.name_words(query))
    }

    /// The query's terms, as typed, or the words left once typed operators
    /// or a minus took any out, with each `OR` that stood between two of
    /// them.
    fn name_words(&self, query: &str) -> Vec<TypedTerm> {
        let typed = typed_terms(&[query.to_string()]);
        if self.reads_conditions() {
            with_ors_between(&typed, &self.terms)
        } else {
            typed
        }
    }

    fn reads_conditions(&self) -> bool {
        self.typed.operators > 0 || !self.excluded_terms.is_empty()
    }
}

/// `terms`, the words read from `typed` in its order, with each `OR` that
/// stood between two of them put back, past any term without a letter or
/// digit, which the reader drops; `terms` alone when they can't be
/// found in `typed` in that order (cut to length). Once an `OR` is typed in
/// quotes, the reader has dropped every `OR` typed without them, so an `OR`
/// in `terms` is the quoted one.
fn with_ors_between(typed: &[TypedTerm], terms: &[String]) -> Vec<TypedTerm> {
    let quotes_an_or = typed.iter().any(TypedTerm::is_quoted_or);
    let mut words = Vec::with_capacity(terms.len());
    let mut ors = Vec::new();
    let mut next = terms.iter().peekable();
    let mut after_word = false;
    for token in typed {
        let may_be_a_term = !(quotes_an_or && token.is_or());
        if may_be_a_term && next.next_if(|term| **term == token.text).is_some() {
            if after_word {
                words.append(&mut ors);
            }
            words.push(token.clone());
            after_word = true;
        } else if after_word && token.is_or() {
            ors.push(token.clone());
        } else if token.text.chars().any(char::is_alphanumeric) {
            after_word = false;
            ors.clear();
        }
    }
    if next.peek().is_some() {
        return terms
            .iter()
            .map(|term| {
                let mut word = TypedTerm {
                    typed: term.clone(),
                    text: term.clone(),
                };
                if quotes_an_or && word.is_or() {
                    word.typed = format!("\"{term}\"");
                }
                word
            })
            .collect();
    }
    words
}

/// Each text condition in `filters` cut to [`MAX_TERM_CHARS`](search_service_core::unified_page::MAX_TERM_CHARS).
fn truncate_text_matches(filters: &mut item_filters::EmailFilters) {
    for text_match in &mut filters.text_matches {
        text_match.text = truncate_term(std::mem::take(&mut text_match.text));
    }
}

const DEFAULT_PAGE_SIZE: u32 = 10;

/// The span of one unified search. It carries what a slow search is filtered
/// by: who called (by their FusionAuth id, never the email-form user id, and
/// only when the caller has one: internal callers often don't), the mode, and
/// sizes. The request itself stays off it, since the query and the filter
/// values are whatever the user typed or picked.
fn unified_search_span(
    user: &MacroUserAuthentication,
    query_params: &SearchPaginationParams,
    req: &UnifiedSearchRequest,
) -> tracing::Span {
    let span = tracing::info_span!(
        "perform_unified_search",
        fusionauth_user_id = tracing::field::Empty,
        search.caller = caller_label(user),
        search.caller_agent = user.agent_id.is_some(),
        search.search_on = %req.search_on,
        search.match_type = %req.match_type,
        search.page_size = query_params.page_size.unwrap_or(DEFAULT_PAGE_SIZE),
        search.entity_types = tracing::field::Empty,
        search.terms = tracing::field::Empty,
        search.dropped_terms = tracing::field::Empty,
        search.email_operators = tracing::field::Empty,
        search.typed_operators = tracing::field::Empty,
        search.excluded_terms = tracing::field::Empty,
        search.term_matching = tracing::field::Empty,
        search.term_matching_from_cursor = tracing::field::Empty,
        search.email_shared_capped = tracing::field::Empty,
        search.email_project_capped = tracing::field::Empty,
        search.email_state_rounds = tracing::field::Empty,
        search.email_state_threads_checked = tracing::field::Empty,
        search.email_state_threads_kept = tracing::field::Empty,
        search.email_state_bound_reached = tracing::field::Empty,
        search.email_calendar_path = tracing::field::Empty,
        search.email_calendar_allowlist_threads = tracing::field::Empty,
        search.email_sent_path = tracing::field::Empty,
        search.email_sent_allowlist_threads = tracing::field::Empty,
        search.email_drafts_path = tracing::field::Empty,
        search.email_drafts_allowlist_threads = tracing::field::Empty,
        search.email_set_window_rounds = tracing::field::Empty,
        search.email_set_window_threads = tracing::field::Empty,
        search.email_set_window_filled = tracing::field::Empty,
        search.sender_path = tracing::field::Empty,
        search.sender_rounds = tracing::field::Empty,
        search.sender_allowlist_threads = tracing::field::Empty,
        search.sender_window_filled = tracing::field::Empty,
        search.lane = tracing::field::Empty,
        search.lane_wait_ms = tracing::field::Empty,
        search.lane_outcome = tracing::field::Empty,
        search.channel_names_outcome = tracing::field::Empty,
        search.rate_limit = tracing::field::Empty,
        search.rate_limit_remaining = tracing::field::Empty,
        search.rate_limit_wait_ms = tracing::field::Empty,
    );
    let fusion_user_id = user.user_context.fusion_user_id.as_str();
    if !fusion_user_id.is_empty() {
        span.record("fusionauth_user_id", fusion_user_id);
    }
    span
}

/// One page of unified search hits, with the CRM receipt the search ran
/// under when it was asked to search CRM.
pub(in crate::api::search) struct UnifiedSearchPage {
    pub(in crate::api::search) hits: Vec<SearchHit>,
    pub(in crate::api::search) next_cursor: Option<String>,
    pub(in crate::api::search) crm_access: Option<CrmTeamReceipt<MemberTeamRole>>,
    /// The email filters the query's typed operators became, if it typed any.
    pub(in crate::api::search) query_filters: Option<item_filters::EmailFilters>,
}

/// Creates a unified search request and performs the search
/// by calling individual simple search endpoints for each entity type
pub(in crate::api::search) async fn perform_unified_search<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>(
    ctx: &SearchHandlerState<Adapters>,
    user: &MacroUserAuthentication,
    include_crm: bool,
    query_params: SearchPaginationParams,
    req: UnifiedSearchRequest,
) -> Result<UnifiedSearchPage, SearchError> {
    let span = unified_search_span(user, &query_params, &req);
    // An account manager searches only the kinds its grant reaches; CRM is
    // outside every grant.
    let include_crm = include_crm && reaches(user, &SearchEntityType::CrmCompanies);
    async {
        search_unified_sources(
            ctx,
            &user.user_context,
            search_caller(user),
            draws_api_key_allowance(user),
            include_crm,
            query_params,
            req,
        )
        .await
        .map(|mut page| {
            page.hits.retain(|hit| reaches(user, &hit.entity_type));
            page
        })
        .inspect_err(|error| {
            // A limited search is the allowance working, marked on the span
            // by `search.rate_limit`, and the typed operators' refusals are
            // what someone typed; neither is a failure to report.
            if !matches!(
                error,
                SearchError::RateLimited { .. }
                    | SearchError::OperatorsNeedAWord
                    | SearchError::SpeakersDontCombine
                    | SearchError::TypesDontCombine
                    | SearchError::TooManyChannelNames(_)
                    | SearchError::TooManyPersonNames(_)
            ) {
                tracing::error!(error = %error);
            }
        })
    }
    .instrument(span)
    .await
}

/// The search's own name for how it matches its query, in the core's terms.
fn core_search_on(search_on: SearchOn) -> item_filters::SearchOn {
    match search_on {
        SearchOn::Name => item_filters::SearchOn::Name,
        SearchOn::Content => item_filters::SearchOn::Content,
        SearchOn::NameContent => item_filters::SearchOn::NameContent,
    }
}

/// The sources one request asks for, read in the caller's turn: the tag,
/// inbox and channel names its typed operators named resolve for the caller
/// then ([`apply_names`]).
struct RequestSources<'a, Adapters: SearchAdapters> {
    ctx: &'a SearchHandlerState<Adapters>,
    user_id: &'a MacroUserId<Lowercase<'a>>,
    typed: SearchOperators,
    filters: SearchEntityFilters,
    requested_tags: TagFilter,
    requested_sessions: Vec<Uuid>,
    include_crm: bool,
    crm_company_filters: item_filters::CrmCompanyFilters,
    from_me: Option<bool>,
    mail_from: Vec<MailFrom>,
    left_out: LeftOut,
    /// The query has no words to match, so a minus alone lists what it does
    /// not leave out.
    no_terms: bool,
}

impl<Adapters: SearchAdapters> TurnInputs for RequestSources<'_, Adapters> {
    type Error = SearchError;

    async fn resolve(self) -> Result<ResolvedSources, SearchError> {
        let RequestSources {
            ctx,
            user_id,
            typed,
            mut filters,
            requested_tags,
            requested_sessions,
            include_crm,
            crm_company_filters,
            from_me,
            mail_from,
            mut left_out,
            no_terms,
        } = self;
        // Calendar events are searched only where the flag allows, so an
        // organizer `me` reads no inboxes for a search that reaches no event.
        filters.should_include_calendar_events =
            search_service_core::unified_page::calendar_events_searchable(
                filters.should_include_calendar_events,
                ctx.calendar_search_enabled,
            );
        // Tag, inbox, channel and people's names resolve for the caller in their turn.
        let typed_names = typed.names_reaching(&filters);
        let named = if typed_names.is_empty() {
            NamedIds::default()
        } else {
            ctx.operator_names()
                .resolve(user_id, &typed_names)
                .await
                .map_err(|error| SearchError::InternalError(anyhow::anyhow!("{error}")))?
        };
        let (TagFilter { groups: tag_groups }, property_filters) = apply_names(
            &typed,
            &named,
            &mut filters,
            requested_tags,
            user_id.as_ref(),
        );
        leave_out_names(&typed, &named, &mut left_out);
        if no_terms {
            left_out.leave_out_unlisted(&mut filters);
        }
        let organizer_calendars = own_organizer_calendars(&typed, &named, &filters);
        Ok(ResolvedSources {
            tag_groups,
            property_filters,
            left_out: LeftOutSources {
                assignee_filters: left_out.assignee_filters(),
                owners: left_out.owners,
                senders: left_out.senders,
                organizers: left_out.organizers,
                organizer_calendars: left_out.organizer_calendars,
            },
            organizer_calendars,
            sources: RequestedSources {
                documents: filters.should_include_documents,
                document_filters: filters.document_filters,
                channels: filters.should_include_channels,
                channel_filters: filters.channel_filters,
                chats: filters.should_include_chats,
                chat_filters: filters.chat_filters,
                emails: filters.should_include_emails,
                email_filters: filters.email_filters,
                projects: filters.should_include_projects,
                project_filters: filters.project_filters,
                call_records: filters.should_include_call_records,
                call_filters: filters.call_filters,
                calendar_events: filters.should_include_calendar_events,
                calendar_event_filters: filters.calendar_event_filters,
                agent_sessions: filters.should_include_agent_sessions,
                agent_session_ids: requested_sessions,
                agent_session_owners: filters.agent_session_filters.owners,
                crm: include_crm,
                crm_company_filters,
                from_me,
                mail_from,
            },
        })
    }
}

async fn search_unified_sources<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>(
    ctx: &SearchHandlerState<Adapters>,
    user_context: &UserContext,
    caller: SearchCaller,
    draws_api_key_allowance: bool,
    include_crm: bool,
    query_params: SearchPaginationParams,
    req: UnifiedSearchRequest,
) -> Result<UnifiedSearchPage, SearchError> {
    let user_id = user_context.user_id.clone();

    if user_id.is_empty() {
        return Err(SearchError::NoUserId);
    }
    let user_id = MacroUserId::parse_from_str(&user_id)
        .map_err(|_| SearchError::InvalidUserId)?
        .lowercase();

    let search_on = req.search_on;
    let collapse = req.collapse.unwrap_or(false);

    // Parse cursor from query params
    let cursor: Option<SearchCursor> = query_params
        .cursor
        .as_ref()
        .and_then(|c| SearchCursor::decode(c));

    if let Some(cursor) = cursor.as_ref()
        && cursor.is_exhausted()
    {
        return Err(SearchError::InvalidCursor);
    }

    let page_size = query_params.page_size.unwrap_or(DEFAULT_PAGE_SIZE);
    if !(0..=100).contains(&page_size) {
        return Err(SearchError::InvalidPageSize);
    }

    let query = trimmed_query(&req.query)?.to_string();
    let terms: Vec<String> = vec![query];
    let match_type = req.match_type;
    let split_terms = split_operator_terms(&terms);
    let split_count = split_terms.len();
    let search_terms = drop_wordless_terms(split_terms, match_type);
    let requested_term_matching = req.term_matching;

    // Typed dates are read in the caller's zone, and a later page reads
    // relative ones against the first page's moment.
    let clock = QueryClock {
        now: cursor
            .as_ref()
            .and_then(|cursor| cursor.query_time_millis)
            .and_then(chrono::DateTime::from_timestamp_millis)
            .unwrap_or_else(chrono::Utc::now),
        zone: time_zone(req.time_zone.as_deref()).ok_or(SearchError::InvalidTimeZone)?,
    };

    // Property filters live at the top level of the request and only apply to
    // the OpenSearch documents index, so capture them before the conversion
    // (which drops them) and attach them to the document search args.
    // Tags, by contrast, are indexed on every taggable source, each of which
    // applies the tag filter itself.
    let property_filter_args = to_property_filter_args(&req.filters.property_filters);
    let requested_tags = TagFilter::requested(
        req.filters.tag_option_ids.clone(),
        req.filters.tag_filter_mode == item_filters::TagFilterMode::All,
    );

    // CRM is opt-in: it only runs when the caller resolved a team receipt
    // (set only when `include_crm` is true and the user has a qualifying
    // membership). `crm_company_filters` scopes/selects within the team.
    let crm_company_filters = req.filters.crm_company_filters.clone();

    let calendar_event_scope = req.calendar_event_scope;
    let mut search_filters = SearchEntityFilters::from(req.filters);
    let read = read_query(
        &mut search_filters,
        include_crm,
        search_terms,
        match_type,
        clock,
        user_id.as_ref(),
    )?;
    let name_search_term = read.name_search_term(&terms[0]);
    let channel_name_term = read.channel_name_search_term(&terms[0]);
    let ReadQuery {
        terms: search_terms,
        excluded_terms,
        email_query,
        typed,
        conditions:
            TypedConditions {
                property_filters: typed_property_filters,
                excluded_sub_types,
                names_senders,
                from_me: _,
                left_out,
                mail_from,
            },
        include_crm,
        from_me,
    } = read;
    let mut property_filter_args = property_filter_args;
    property_filter_args.extend(typed_property_filters);
    record_term_counts(
        &tracing::Span::current(),
        search_terms.len(),
        split_count - search_terms.len(),
    );
    tracing::Span::current().record(
        "search.email_operators",
        email_query.as_ref().map_or(0, |query| query.operators),
    );
    tracing::Span::current().record("search.typed_operators", typed.operators);
    tracing::Span::current().record("search.excluded_terms", excluded_terms.len());
    let requested_sessions = search_filters
        .agent_session_filters
        .ids
        .iter()
        .map(|id| {
            uuid::Uuid::parse_str(id).map_err(|_| SearchError::InvalidAgentSessionId(id.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    reject_unsupported_email_filters(&search_filters.email_filters)?;

    // The request's own checks (query, operators, paging, cursor, terms,
    // sessions, email filters) have passed, so a malformed request fails at
    // once instead of waiting behind the caller's other searches.
    let service = UnifiedSearchService {
        lanes: &ctx.search_lanes,
        allowance: ctx.api_key_search_buckets.as_ref(),
        term_matching: ctx.term_matching_rollout.as_ref(),
        calendar_search_enabled: ctx.calendar_search_enabled,
        access: RequestAccessFacts {
            ctx,
            calendar_event_scope,
        },
        names: StoreNameSources(ctx),
        crm: RequestCrm { ctx, user_context },
        content: ctx.adapters.content(),
        emails: ctx.email_search(),
        agent_sessions: ctx.agent_session_search(),
    };
    let no_terms = search_terms.is_empty();
    let page = service
        .search(
            &user_id,
            &user_context.user_id,
            user_context.organization_id,
            UnifiedSearch {
                caller,
                draws_allowance: draws_api_key_allowance,
                search_on: core_search_on(search_on),
                query: name_search_term,
                channel_query: channel_name_term,
                terms: search_terms,
                excluded_terms,
                match_type: match_type.to_string(),
                exact_match: match_type == MatchType::Exact,
                collapse,
                page_size,
                cursor,
                term_matching: requested_document_term_matching(requested_term_matching),
                property_filters: property_filter_args,
                excluded_sub_types,
                names_senders,
                query_time_millis: email_query
                    .as_ref()
                    .filter(|query| query.reads_now)
                    .map(|_| clock.now.timestamp_millis()),
                sources: RequestSources {
                    ctx,
                    user_id: &user_id,
                    typed,
                    filters: search_filters,
                    requested_tags,
                    requested_sessions,
                    include_crm,
                    crm_company_filters,
                    from_me,
                    mail_from,
                    left_out,
                    no_terms,
                },
            },
        )
        .await
        .map_err(|error| match error {
            UnifiedSearchError::Refused(refusal) => refusal.into(),
            UnifiedSearchError::Source(error) => error,
            UnifiedSearchError::Index(error) => SearchError::Search(error),
            UnifiedSearchError::Internal(error) => {
                SearchError::InternalError(anyhow::anyhow!("{error}"))
            }
        })?;

    Ok(UnifiedSearchPage {
        hits: page.hits,
        next_cursor: page.next_cursor,
        crm_access: page.crm_access,
        query_filters: email_query.as_ref().map(reported_filters),
    })
}

/// Perform a search through all items.
/// This is a simple search where we do not group your results by entity id.
#[utoipa::path(
    post,
    path = "/search/simple",
    operation_id = "simple_unified_search",
    params(
            ("page_size" = i64, Query, description = "The page size. Defaults to 10."),
            ("cursor" = Option<String>, Query, description = "Base64 encoded cursor for pagination."),
    ),
    responses(
            (status = 200, body=SimpleSearchResponse),
            (status = 400, body=ErrorResponse),
            (status = 401, body=ErrorResponse),
            (status = 429, body=ErrorResponse, description = "The caller's other searches kept every slot of its lane busy for 20 seconds, or the account's user API keys used their shared search allowance (200 at once, then one a second); retry after `Retry-After` seconds."),
            (status = 500, body=ErrorResponse),
    )
)]
pub async fn handler<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>(
    State(ctx): State<SearchHandlerState<Adapters>>,
    authorization: MacroAuthorizationExtractor<Adapters::Authorization, UserOrInternal>,
    extract::Query(query_params): extract::Query<SearchPaginationParams>,
    extract::Json(req): extract::Json<UnifiedSearchRequest>,
) -> Result<Json<SimpleSearchResponse>, SearchError> {
    let user = &authorization.authorization.user;

    tracing::info!(
        search_on = ?req.search_on,
        "simple_unified_search"
    );

    // CRM opt-in is wired through the unified `/search` endpoint only.
    let results = perform_unified_search(&ctx, user, false, query_params, req).await?;

    let results = results.hits.into_iter().map(|a| a.into()).collect();

    // Note: SimpleSearchResponse doesn't have a next_cursor field
    // The cursor is returned by the unified search endpoint (/search)
    Ok(Json(SimpleSearchResponse { results }))
}

#[cfg(test)]
mod test;
