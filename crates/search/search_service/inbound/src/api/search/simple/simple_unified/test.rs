use super::*;
use crate::api::search::simple::test_support::{NoSummaries, UnreachableChannelNames};
use chrono::{TimeZone, Utc};
use entity_access_core::ports::NoOpEntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::EntityReference;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use search_service_core::adapters::test_support::{
    InternalSearchAuthorization, UnusedCrmSearch, internal_search_authorization,
};
use search_service_core::admission::{AdmissionRefusal, draw_search_allowance, take_search_turn};
use search_service_core::search_lanes::SearchLanes;
use search_service_core::unified_page::MAX_TERM_CHARS;
use search_service_core::unified_search::searched_entity_types;
use search_service_outbound::adapters::PgSearchAdapters;
use sqlx::types::Uuid;

type TestPgSearchAdapters = PgSearchAdapters<InternalSearchAuthorization, UnusedCrmSearch>;

/// Helper to create a timestamp for testing
fn ts(secs: i64) -> chrono::DateTime<Utc> {
    Utc.timestamp_opt(secs, 0).unwrap()
}

#[test]
fn channel_name_cursor_round_trips_through_the_unified_cursor() {
    let entity_id = Uuid::now_v7();
    let cursor = SearchCursor {
        chat_name_cursor: SearchCursorOption::Done,
        content_cursor: SearchCursorOption::Done,
        project_name_cursor: SearchCursorOption::Done,
        crm_company_cursor: SearchCursorOption::Done,
        channel_name_cursor: SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id,
            updated_at: ts(1000),
            hit_id: None,
        })),
        document_term_matching: None,
        query_time_millis: None,
    };

    let decoded = SearchCursor::decode(&cursor.encode().expect("encode")).expect("decode");

    assert!(
        !decoded.is_exhausted(),
        "a pending channel name cursor keeps the page alive"
    );
    let SearchCursorOption::NotDone(Some(channel_cursor)) = decoded.channel_name_cursor else {
        panic!("expected the channel name cursor to survive the round trip");
    };
    assert_eq!(channel_cursor.as_updated_at(), Some((entity_id, ts(1000))));
}

fn caller(origin: macro_authorization_core::models::CredentialOrigin) -> MacroUserAuthentication {
    let user_id = "macro|user@example.com";
    MacroUserAuthentication {
        origin,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(user_id.to_string())
            .expect("valid user id"),
        user_context: UserContext {
            user_id: user_id.to_string(),
            fusion_user_id: "fusion-user-id".to_string(),
            permissions: None,
            organization_id: None,
        },
    }
}

/// The span is what production traces keep of a search, so it holds the mode,
/// the sizes and the caller, and nothing the user typed or picked.
#[test]
fn the_unified_search_span_carries_the_mode_and_not_the_request() {
    use crate::api::search::span_capture::SpanFields;

    let (fields, _guard) = SpanFields::install();
    let chat_id = "0191b9a2-7c7e-7c3a-9d53-6f1f8b0d2a11";
    let mut req = UnifiedSearchRequest {
        query: "severance offer letter".to_string(),
        match_type: MatchType::Partial,
        filters: Default::default(),
        search_on: SearchOn::NameContent,
        include_crm: false,
        calendar_event_scope: Default::default(),
        term_matching: Default::default(),
        collapse: None,
        time_zone: None,
    };
    req.filters.chat_filters.chat_ids = vec![chat_id.to_string()];
    let query_params = SearchPaginationParams {
        page: None,
        page_size: Some(25),
        cursor: None,
    };

    let span = unified_search_span(
        &caller(macro_authorization_core::models::CredentialOrigin::Internal),
        &query_params,
        &req,
    );
    span.in_scope(|| {
        record_term_counts(&tracing::Span::current(), 3, 0);
        tracing::Span::current().record(
            "search.entity_types",
            searched_entity_types(
                &[
                    opensearch_types::OpenSearchEntityType::Emails,
                    opensearch_types::OpenSearchEntityType::Chats,
                ]
                .into(),
                &[
                    ("chats", true),
                    ("channels", false),
                    ("crm_companies", true),
                ],
            ),
        );
    });

    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.caller"], "internal");
    assert_eq!(span["search.caller_agent"], "false");
    assert_eq!(span["search.search_on"], "name_content");
    assert_eq!(span["search.match_type"], "partial");
    assert_eq!(span["search.page_size"], "25");
    assert_eq!(span["search.entity_types"], "chats,crm_companies,emails");
    assert_eq!(span["search.terms"], "3");
    assert_eq!(span["search.dropped_terms"], "0");
    assert_eq!(span["fusionauth_user_id"], "fusion-user-id");
    assert_eq!(
        span.keys().copied().collect::<Vec<_>>(),
        [
            "fusionauth_user_id",
            "search.caller",
            "search.caller_agent",
            "search.dropped_terms",
            "search.entity_types",
            "search.match_type",
            "search.page_size",
            "search.search_on",
            "search.terms",
        ]
    );
    for value in span.values() {
        assert!(!value.contains("severance"), "the query reached the span");
        assert!(!value.contains(chat_id), "a filter value reached the span");
        assert!(
            !value.contains('@'),
            "the email-form user id reached the span"
        );
    }
}

/// A search of one sender's mail records how it read it, under the names the
/// span declares, and never the address.
#[test]
fn the_unified_search_span_carries_how_a_sender_search_read_its_mail() {
    use crate::api::search::span_capture::SpanFields;
    use search_service_core::sender_narrowing::{SenderPath, SenderRounds, record_sender_rounds};

    let (fields, _guard) = SpanFields::install();
    let span = unified_search_span(
        &agent_of_caller(),
        &no_paging(),
        &search_request("from:ana@example.com"),
    );
    span.in_scope(|| {
        record_sender_rounds(
            &tracing::Span::current(),
            &SenderRounds {
                path: SenderPath::Narrowed,
                rounds: 2,
                allowlist_threads: 57,
                window_filled: Some(true),
            },
        );
    });

    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.sender_path"], "narrowed");
    assert_eq!(span["search.sender_rounds"], "2");
    assert_eq!(span["search.sender_allowlist_threads"], "57");
    assert_eq!(span["search.sender_window_filled"], "true");
    for value in span.values() {
        assert!(!value.contains("ana@"), "the address reached the span");
    }
}

/// A channel names read that runs out of time leaves channel names out of the
/// page, done, rather than failing the whole search, and the unified search
/// span records it.
#[tokio::test]
async fn a_timed_out_channel_names_read_drops_channel_names_and_says_so() {
    use crate::api::search::span_capture::SpanFields;
    use opensearch_client::search::unified::UnifiedChatSearchArgs;
    use search_service_core::names::{ChannelNamesRead, NameIndex, NameMatch, channel_name_page};
    use search_service_core::unified_page::SourcePage;
    use tracing::Instrument;

    struct TimesOut;

    impl NameIndex for TimesOut {
        type Error = ();

        async fn chat_names(
            &self,
            _: &MacroUserId<Lowercase<'_>>,
            _: &UnifiedChatSearchArgs,
            _: NameMatch<'_>,
            _: u32,
            _: Option<SearchMethodCursor>,
        ) -> Result<SourcePage, ()> {
            unreachable!("chat names are not read")
        }

        async fn channel_names(
            &self,
            _: &MacroUserId<Lowercase<'_>>,
            _: &item_filters::ChannelFilters,
            _: NameMatch<'_>,
            _: bool,
            _: u32,
            _: Option<SearchMethodCursor>,
        ) -> Result<ChannelNamesRead, ()> {
            Ok(ChannelNamesRead::TimedOut)
        }
    }

    let (fields, _guard) = SpanFields::install();
    let viewer = MacroUserId::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .lowercase();
    let span = unified_search_span(&agent_of_caller(), &no_paging(), &search_request("ana"));
    let page = channel_name_page(
        &TimesOut,
        &viewer,
        Some(&item_filters::ChannelFilters::default()),
        NameMatch {
            term: "ana",
            excluded_terms: &[],
        },
        false,
        10,
        SearchCursorOption::default(),
    )
    .instrument(span)
    .await
    .expect("a timed-out read is not an error");

    assert!(page.hits.is_empty());
    assert!(page.next.is_done());
    assert_eq!(
        fields.of("perform_unified_search")["search.channel_names_outcome"],
        "timed_out"
    );
}

#[test]
fn the_unified_search_span_carries_how_each_thread_set_was_read() {
    use crate::api::search::span_capture::SpanFields;
    use search_service_core::email_search::{SetPath, ThreadSet, record_set_paths};

    let (fields, _guard) = SpanFields::install();
    let span = unified_search_span(
        &agent_of_caller(),
        &no_paging(),
        &search_request("in:sent -in:drafts"),
    );
    span.in_scope(|| {
        record_set_paths(
            &tracing::Span::current(),
            &[
                (ThreadSet::Sent, SetPath::ReadFailed),
                (ThreadSet::Drafts, SetPath::Allowlist(4)),
                (ThreadSet::Sent, SetPath::Allowlist(9)),
            ],
        );
    });

    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.email_sent_path"], "read_failed");
    assert!(!span.contains_key("search.email_sent_allowlist_threads"));
    assert_eq!(span["search.email_drafts_path"], "allowlist");
    assert_eq!(span["search.email_drafts_allowlist_threads"], "4");
    assert!(!span.contains_key("search.email_calendar_path"));
}

/// A search of one thread set read a window at a time records how, under the
/// names the span declares.
#[test]
fn the_unified_search_span_carries_how_a_set_search_read_its_windows() {
    use crate::api::search::span_capture::SpanFields;
    use search_service_core::set_windows::{
        SetWindowPath, SetWindowRounds, WindowedSet, record_set_windows,
    };

    let (fields, _guard) = SpanFields::install();
    let span = unified_search_span(&agent_of_caller(), &no_paging(), &search_request("in:sent"));
    span.in_scope(|| {
        record_set_windows(
            &tracing::Span::current(),
            WindowedSet::Sent,
            &SetWindowRounds {
                path: SetWindowPath::Windowed,
                rounds: 2,
                window_threads: 510,
                window_filled: Some(true),
            },
        );
    });

    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.email_sent_path"], "windowed");
    assert_eq!(span["search.email_set_window_rounds"], "2");
    assert_eq!(span["search.email_set_window_threads"], "510");
    assert_eq!(span["search.email_set_window_filled"], "true");
    assert!(!span.contains_key("search.email_calendar_path"));
}

#[test]
fn the_unified_search_span_defaults_the_page_size() {
    use crate::api::search::span_capture::SpanFields;

    let (fields, _guard) = SpanFields::install();
    let req = UnifiedSearchRequest {
        query: "quarterly plan".to_string(),
        match_type: MatchType::Exact,
        filters: Default::default(),
        search_on: SearchOn::Content,
        include_crm: false,
        calendar_event_scope: Default::default(),
        term_matching: Default::default(),
        collapse: None,
        time_zone: None,
    };
    let query_params = SearchPaginationParams {
        page: None,
        page_size: None,
        cursor: None,
    };

    let _span = unified_search_span(
        &caller(macro_authorization_core::models::CredentialOrigin::Session),
        &query_params,
        &req,
    );

    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.caller"], "session");
    assert_eq!(span["search.page_size"], "10");
}

/// An internal caller without a FusionAuth id leaves the field off the span
/// rather than recording it empty.
#[test]
fn the_unified_search_span_leaves_out_a_missing_fusionauth_id() {
    use crate::api::search::span_capture::SpanFields;

    let (fields, _guard) = SpanFields::install();
    let mut user = caller(macro_authorization_core::models::CredentialOrigin::Internal);
    user.user_context.fusion_user_id = String::new();
    let req = UnifiedSearchRequest {
        query: "quarterly plan".to_string(),
        match_type: MatchType::Exact,
        filters: Default::default(),
        search_on: SearchOn::Content,
        include_crm: false,
        calendar_event_scope: Default::default(),
        term_matching: Default::default(),
        collapse: None,
        time_zone: None,
    };
    let query_params = SearchPaginationParams {
        page: None,
        page_size: None,
        cursor: None,
    };

    let _span = unified_search_span(&user, &query_params, &req);

    let span = fields.of("perform_unified_search");
    assert!(!span.contains_key("fusionauth_user_id"), "{span:?}");
    assert!(span.values().all(|value| !value.contains('@')), "{span:?}");
}

/// Opens `future`'s span by polling it once, then drops it.
fn open_span(future: impl std::future::Future) {
    let mut future = std::pin::pin!(future);
    let _ = std::future::Future::poll(
        future.as_mut(),
        &mut std::task::Context::from_waker(std::task::Waker::noop()),
    );
}

/// The spans that enrich and filter a search's hits leave out the searcher's
/// user id, an email address: the search's own span names them by their
/// FusionAuth id, and these spans belong to its trace.
#[tokio::test]
async fn the_enrich_and_filter_spans_leave_out_the_user_id() {
    use crate::api::search::simple::{
        simple_call_record, simple_channel, simple_chat, simple_document, simple_project,
    };
    use crate::api::search::span_capture::SpanFields;
    use crate::api::search::{
        calendar_event, call_record, channel, chat, document, email, enrich, project,
    };

    let (fields, _guard) = SpanFields::install();
    let ctx = unreachable_state(one_at_a_time());
    let user_id = "macro|searcher@example.com";

    open_span(calendar_event::enrich_calendar_events(
        &ctx,
        user_id,
        vec![],
    ));
    open_span(call_record::enrich_call_records(&ctx, user_id, vec![]));
    open_span(channel::enrich_channels(
        &ctx,
        user_id,
        vec![],
        Default::default(),
    ));
    open_span(channel::enrich_channel_messages(&ctx, user_id, vec![]));
    open_span(channel::enrich_channel_names(&ctx, user_id, vec![]));
    open_span(chat::enrich_chats(&ctx, user_id, vec![]));
    open_span(document::enrich_documents(&ctx, user_id, vec![], None));
    open_span(email::enrich_emails(&ctx, user_id, vec![]));
    open_span(project::enrich_projects(&ctx, user_id, vec![]));
    open_span(enrich::enrich_search_response(
        &ctx,
        user_id,
        vec![],
        opensearch_types::SearchEntityType::Emails,
        None,
    ));
    open_span(simple_call_record::filter_calls(
        &ctx,
        user_id,
        &Default::default(),
    ));
    open_span(simple_channel::filter_channels(
        &ctx,
        user_id,
        None,
        &Default::default(),
    ));
    open_span(simple_chat::filter_chats(
        &ctx,
        user_id,
        &Default::default(),
    ));
    open_span(simple_document::filter_documents(
        &ctx,
        user_id,
        &Default::default(),
    ));
    open_span(simple_project::filter_projects(
        &ctx,
        user_id,
        &Default::default(),
    ));

    for span in [
        "enrich_calendar_events",
        "enrich_call_records",
        "enrich_channels",
        "enrich_channel_messages",
        "enrich_channel_names",
        "enrich_chats",
        "enrich_documents",
        "enrich_emails",
        "enrich_projects",
        "enrich_search_response",
        "filter_calls",
        "filter_channels",
        "filter_chats",
        "filter_documents",
        "filter_projects",
    ] {
        let recorded = fields.of(span);
        assert!(!recorded.contains_key("user_id"), "{span}: {recorded:?}");
        assert!(
            recorded.values().all(|value| !value.contains('@')),
            "{span}: {recorded:?}"
        );
    }
}

// ============ Tests for the caller's turn (search lanes) ============

fn agent_of_caller() -> MacroUserAuthentication {
    MacroUserAuthentication {
        agent_id: Some(bot_id::BotId::new_from_uuid(Uuid::from_u128(0xA9E7))),
        ..caller(macro_authorization_core::models::CredentialOrigin::MacroApiJwt)
    }
}

fn one_at_a_time() -> SearchLanes {
    SearchLanes::new(search_service_core::search_lanes::LanePolicy {
        app_concurrency: 1,
        concurrency: 1,
        max_wait: std::time::Duration::from_secs(20),
    })
}

fn search_request(query: &str) -> UnifiedSearchRequest {
    UnifiedSearchRequest {
        query: query.to_string(),
        match_type: MatchType::Partial,
        filters: Default::default(),
        search_on: SearchOn::NameContent,
        include_crm: false,
        calendar_event_scope: Default::default(),
        term_matching: Default::default(),
        collapse: None,
        time_zone: None,
    }
}

fn no_paging() -> SearchPaginationParams {
    SearchPaginationParams {
        page: None,
        page_size: None,
        cursor: None,
    }
}

fn search_span() -> tracing::Span {
    unified_search_span(
        &agent_of_caller(),
        &no_paging(),
        &search_request("quarterly plan"),
    )
}

struct NoSessions;

impl agent_session_core::search::AgentSessionSearchMetadataService for NoSessions {
    fn search_metadata(
        &self,
        _ids: Vec<Uuid>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = agent_session_core::error::Result<
                        Vec<agent_session_core::search::AgentSessionSearchMetadata>,
                    >,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async { Ok(Vec::new()) })
    }
}

struct NoLabels;

impl calendar_events_core::ports::CalendarEventLabelReader for NoLabels {
    fn event_labels<'a>(
        &'a self,
        _requester_id: &'a str,
        _event_ids: &'a [Uuid],
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<
                        std::collections::HashMap<Uuid, calendar_events_core::labels::EventLabels>,
                        rootcause::Report,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn own_organizers<'a>(
        &'a self,
        _requester_id: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<calendar_events_core::models::OwnOrganizers, rootcause::Report>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(calendar_events_core::models::OwnOrganizers::default()) })
    }
}

/// Retains search's unreachable I/O adapters for the timing assertions,
/// with a no-op team-access service for requests that never search CRM.
#[derive(Clone)]
struct TestSearchAdapters(TestPgSearchAdapters);

impl SearchAdapters for TestSearchAdapters {
    type Authorization = InternalSearchAuthorization;
    type Crm = UnusedCrmSearch;
    type TeamAccess = NoOpEntityAccessService;
    type Emails = <TestPgSearchAdapters as SearchAdapters>::Emails;
    type Correspondents = <TestPgSearchAdapters as SearchAdapters>::Correspondents;
    type OperatorNames = <TestPgSearchAdapters as SearchAdapters>::OperatorNames;
    type EmailLinks = <TestPgSearchAdapters as SearchAdapters>::EmailLinks;
    type AgentSessions = <TestPgSearchAdapters as SearchAdapters>::AgentSessions;
    type Channels = <TestPgSearchAdapters as SearchAdapters>::Channels;
    type ChannelMessages = <TestPgSearchAdapters as SearchAdapters>::ChannelMessages;
    type IndexError = <TestPgSearchAdapters as SearchAdapters>::IndexError;
    type Content<'a> = <TestPgSearchAdapters as SearchAdapters>::Content<'a>;

    fn crm_search(&self) -> &Self::Crm {
        self.0.crm_search()
    }

    async fn entity_properties(
        &self,
        entity_refs: &[EntityReference],
        property_ids: &[Uuid],
        viewer: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<std::collections::HashMap<String, Vec<EntityPropertyWithDefinition>>> {
        self.0
            .entity_properties(entity_refs, property_ids, viewer)
            .await
    }

    fn emails(&self) -> Self::Emails {
        self.0.emails()
    }

    fn correspondents(&self) -> Self::Correspondents {
        self.0.correspondents()
    }

    fn operator_names(&self) -> Self::OperatorNames {
        self.0.operator_names()
    }

    fn email_links(&self) -> Self::EmailLinks {
        self.0.email_links()
    }

    fn agent_sessions(&self) -> Self::AgentSessions {
        self.0.agent_sessions()
    }

    fn channels(&self) -> Self::Channels {
        self.0.channels()
    }

    fn channel_messages(&self) -> Self::ChannelMessages {
        self.0.channel_messages()
    }

    fn content(&self) -> Self::Content<'_> {
        self.0.content()
    }
}

/// Handler state whose database and OpenSearch cannot be reached, so a
/// search that gets past its turn waits 25 s for a connection, longer than a
/// turn's longest wait, and then fails.
fn unreachable_state(lanes: SearchLanes) -> SearchHandlerState<TestSearchAdapters> {
    let acquire_timeout = std::time::Duration::from_secs(25);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(acquire_timeout)
        .connect_lazy("postgres://user:password@127.0.0.1:1/unreachable")
        .unwrap();
    let index = std::sync::Arc::new(
        opensearch_client::OpensearchClient::new(
            "http://127.0.0.1:1".to_string(),
            String::new(),
            String::new(),
        )
        .unwrap(),
    );
    SearchHandlerState {
        db: readonly_pool::ReadOnlyPool(pool.clone()),
        channel_names: std::sync::Arc::new(UnreachableChannelNames(Some(acquire_timeout))),
        opensearch_client: index.clone(),
        entity_access_service: std::sync::Arc::new(NoOpEntityAccessService),
        authorization_state: macro_authorization_inbound::MacroAuthorizationState::new(
            std::sync::Arc::new(internal_search_authorization("test-internal-key")),
        ),
        calendar_search_enabled: false,
        calendar_event_labels: std::sync::Arc::new(NoLabels),
        thread_summaries: std::sync::Arc::new(NoSummaries),
        term_matching_rollout: std::sync::Arc::new(
            search_service_outbound::term_matching::LocalTermMatching,
        ),
        search_lanes: std::sync::Arc::new(lanes),
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(Some(
            rate_limit_core::TokenBucketResult::Taken { remaining: 200 },
        ))),
        adapters: TestSearchAdapters(PgSearchAdapters {
            authorization: std::marker::PhantomData,
            crm: UnusedCrmSearch,
            db: readonly_pool::ReadOnlyPool(pool.clone()),
            opensearch_client: index,
            window_indexes: Default::default(),
            agent_session_search_metadata: std::sync::Arc::new(NoSessions),
            people_names: std::sync::Arc::new(NoPeople),
            calendar_event_labels: std::sync::Arc::new(NoLabels),
        }),
    }
}

/// A directory whose names name nobody.
struct NoPeople;

#[async_trait::async_trait]
impl search_service_core::operator_names::SearchPeopleNames for NoPeople {
    async fn people_named(
        &self,
        _: macro_user_id::user_id::MacroUserIdStr<'_>,
        _: &str,
        _: usize,
    ) -> Result<Vec<String>, rootcause::Report> {
        Ok(Vec::new())
    }
}

/// A unified search waits for its caller's turn before it reads anything,
/// and one still waiting at the deadline is refused as busy.
#[tokio::test(start_paused = true)]
async fn a_unified_search_waits_for_its_callers_turn_before_reading_anything() {
    let ctx = unreachable_state(one_at_a_time());
    let _running = ctx
        .search_lanes
        .take_turn(search_caller(&agent_of_caller()))
        .await
        .unwrap();

    let started = tokio::time::Instant::now();
    let refused = perform_unified_search(
        &ctx,
        &agent_of_caller(),
        true,
        no_paging(),
        search_request("quarterly plan"),
    )
    .await
    .map(|_| ());

    assert!(matches!(refused, Err(SearchError::Busy)), "{refused:?}");
    assert_eq!(started.elapsed(), std::time::Duration::from_secs(20));
}

/// A search holds its caller's turn while it reads, so the caller's next
/// search waits for it, here until the deadline.
#[tokio::test(start_paused = true)]
async fn a_search_holds_its_callers_turn_while_it_reads() {
    let ctx = std::sync::Arc::new(unreachable_state(one_at_a_time()));
    let mut reading = tokio::spawn({
        let ctx = std::sync::Arc::clone(&ctx);
        async move {
            perform_unified_search(
                &ctx,
                &agent_of_caller(),
                false,
                no_paging(),
                search_request("quarterly plan"),
            )
            .await
            .map(|_| ())
        }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(1), &mut reading)
            .await
            .is_err()
    );

    let next = perform_unified_search(
        &ctx,
        &agent_of_caller(),
        false,
        no_paging(),
        search_request("quarterly plan"),
    )
    .await
    .map(|_| ());

    assert!(matches!(next, Err(SearchError::Busy)), "{next:?}");
    assert!(!matches!(reading.await.unwrap(), Err(SearchError::Busy)));
}

/// A request that cannot be searched fails at once, even while its caller's
/// lane is full, rather than waiting its turn to be told so.
#[tokio::test(start_paused = true)]
async fn a_malformed_search_fails_at_once_while_its_callers_lane_is_full() {
    let ctx = unreachable_state(one_at_a_time());
    let _running = ctx
        .search_lanes
        .take_turn(search_caller(&agent_of_caller()))
        .await
        .unwrap();

    let started = tokio::time::Instant::now();
    let refused = perform_unified_search(
        &ctx,
        &agent_of_caller(),
        false,
        no_paging(),
        search_request("  "),
    )
    .await
    .map(|_| ());

    assert!(
        matches!(refused, Err(SearchError::EmptyQuery)),
        "{refused:?}"
    );
    assert_eq!(started.elapsed(), std::time::Duration::ZERO);

    let mut crm_filtered = search_request("quarterly plan");
    crm_filtered.filters.email_filters.crm_domains = vec!["example.com".to_string()];
    let refused =
        perform_unified_search(&ctx, &agent_of_caller(), false, no_paging(), crm_filtered)
            .await
            .map(|_| ());
    assert!(
        matches!(
            refused,
            Err(SearchError::UnsupportedEmailFilter("crm_domains"))
        ),
        "{refused:?}"
    );
    assert_eq!(started.elapsed(), std::time::Duration::ZERO);
}

/// A search records on its span which lane it waited in, how long, and how
/// the wait ended, so a queued search can be told apart from a slow one.
#[tokio::test(start_paused = true)]
async fn a_search_records_its_wait_for_the_callers_turn_on_its_span() {
    use crate::api::search::span_capture::SpanFields;

    let (fields, _guard) = SpanFields::install();
    let lanes = one_at_a_time();

    let running = take_search_turn(&lanes, search_caller(&agent_of_caller()))
        .instrument(search_span())
        .await
        .unwrap();
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.lane"], "agent");
    assert_eq!(span["search.lane_outcome"], "immediate");
    assert_eq!(span["search.lane_wait_ms"], "0");

    let refused = take_search_turn(&lanes, search_caller(&agent_of_caller()))
        .instrument(search_span())
        .await;
    assert!(matches!(refused, Err(AdmissionRefusal::Busy)));
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.lane_outcome"], "refused");
    assert_eq!(span["search.lane_wait_ms"], "20000");

    let mut waiting = tokio::spawn({
        let lanes = std::sync::Arc::new(lanes);
        async move {
            take_search_turn(&lanes, search_caller(&agent_of_caller()))
                .instrument(search_span())
                .await
                .map(|turn| turn.waited)
        }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(3), &mut waiting)
            .await
            .is_err()
    );
    drop(running);
    assert_eq!(
        waiting.await.unwrap().unwrap(),
        std::time::Duration::from_secs(3)
    );
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.lane_outcome"], "queued");
    assert_eq!(span["search.lane_wait_ms"], "3000");
}

/// The person's own app search never waits behind anything searching for
/// them: their agent, their routine, a service such as an agent's native
/// search tools, or their API key, each of which has a lane of its own.
#[tokio::test(start_paused = true)]
async fn a_persons_app_search_never_waits_behind_what_searches_for_them() {
    use macro_authorization_core::models::CredentialOrigin;

    let lanes = one_at_a_time();
    let routine = MacroUserAuthentication {
        routine_id: Some(Uuid::from_u128(0x2007)),
        artifact_id: None,
        ..caller(CredentialOrigin::MacroApiJwt)
    };
    let mut held = Vec::new();
    for program in [
        agent_of_caller(),
        routine,
        caller(CredentialOrigin::Internal),
        caller(CredentialOrigin::UserApiKey),
    ] {
        let turn = take_search_turn(&lanes, search_caller(&program))
            .await
            .unwrap();
        assert!(!turn.queued, "{:?} shares a lane", program.origin);
        held.push(turn);
    }

    let own = take_search_turn(&lanes, search_caller(&caller(CredentialOrigin::Session)))
        .await
        .unwrap();
    assert!(!own.queued);
}

/// A refused search is a 429 the caller can pace on, not a failure.
#[test]
fn a_refused_search_is_answered_too_many_requests_with_retry_after() {
    let response = axum::response::IntoResponse::into_response(SearchError::Busy);
    assert_eq!(response.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[axum::http::header::RETRY_AFTER], "1");
}

// ============ Tests for the API-key search allowance ============

/// A bucket that always answers the same, or fails as Redis down would, and
/// counts how often it was asked.
struct FixedBucket {
    answer: Option<rate_limit_core::TokenBucketResult>,
    takes: std::sync::atomic::AtomicUsize,
}

impl FixedBucket {
    fn answering(answer: Option<rate_limit_core::TokenBucketResult>) -> Self {
        FixedBucket {
            answer,
            takes: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl rate_limit_core::TokenBucketPort for FixedBucket {
    async fn take(
        &self,
        _key: rate_limit_core::RateLimitKey,
        _config: rate_limit_core::TokenBucketConfig,
    ) -> Result<rate_limit_core::TokenBucketResult, rootcause::Report> {
        self.takes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.answer.ok_or_else(|| {
            rootcause::Report::new(std::io::Error::other("connection refused")).into_dynamic()
        })
    }
}

/// An API key whose account used its allowance is refused at once, not after
/// waiting for its turn, and told when to retry.
#[tokio::test(start_paused = true)]
async fn an_api_key_search_past_its_accounts_allowance_is_refused_before_it_waits() {
    use macro_authorization_core::models::CredentialOrigin;

    let ctx = SearchHandlerState {
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(Some(
            rate_limit_core::TokenBucketResult::Empty {
                retry_after: std::time::Duration::from_millis(300),
            },
        ))),
        ..unreachable_state(one_at_a_time())
    };
    let api_key = caller(CredentialOrigin::UserApiKey);
    let _running = ctx
        .search_lanes
        .take_turn(search_caller(&api_key))
        .await
        .unwrap();

    let started = tokio::time::Instant::now();
    let refused = perform_unified_search(
        &ctx,
        &api_key,
        false,
        no_paging(),
        search_request("quarterly plan"),
    )
    .await
    .map(|_| ());

    assert!(
        matches!(
            refused,
            Err(SearchError::RateLimited {
                retry_after_seconds: 1
            })
        ),
        "{refused:?}"
    );
    assert_eq!(started.elapsed(), std::time::Duration::ZERO);
}

/// When the allowance cannot be read the API key searches anyway: here it
/// gets as far as waiting for its turn.
#[tokio::test(start_paused = true)]
async fn an_api_key_search_runs_when_its_allowance_cannot_be_read() {
    use macro_authorization_core::models::CredentialOrigin;

    let ctx = SearchHandlerState {
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(None)),
        ..unreachable_state(one_at_a_time())
    };
    let api_key = caller(CredentialOrigin::UserApiKey);
    let _running = ctx
        .search_lanes
        .take_turn(search_caller(&api_key))
        .await
        .unwrap();

    let refused = perform_unified_search(
        &ctx,
        &api_key,
        false,
        no_paging(),
        search_request("quarterly plan"),
    )
    .await
    .map(|_| ());

    assert!(matches!(refused, Err(SearchError::Busy)), "{refused:?}");
}

/// Only a user API key draws on the allowance: the app, agents, routines,
/// services, Macro API tokens and account managers never ask the bucket.
#[tokio::test(start_paused = true)]
async fn only_user_api_key_searches_draw_on_the_allowance() {
    use {
        macro_authorization_core::models::AccountManagerCredential,
        macro_authorization_core::models::CredentialOrigin,
    };

    let bucket = std::sync::Arc::new(FixedBucket::answering(Some(
        rate_limit_core::TokenBucketResult::Empty {
            retry_after: std::time::Duration::from_secs(1),
        },
    )));
    let ctx = SearchHandlerState {
        api_key_search_buckets: bucket.clone(),
        ..unreachable_state(one_at_a_time())
    };
    let routine = MacroUserAuthentication {
        routine_id: Some(Uuid::from_u128(0x2007)),
        artifact_id: None,
        ..caller(CredentialOrigin::MacroApiJwt)
    };
    let account_manager = caller(CredentialOrigin::AccountManager(AccountManagerCredential {
        grant_id: Uuid::from_u128(0x6A47),
        manager_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
            "macro|manager@example.com".to_string(),
        )
        .unwrap(),
        via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
        scopes: macro_authorization_core::models::ScopeSet::ALL,
    }));

    for searcher in [
        caller(CredentialOrigin::Session),
        agent_of_caller(),
        routine,
        caller(CredentialOrigin::Internal),
        caller(CredentialOrigin::MacroApiJwt),
        account_manager,
    ] {
        let _running = ctx
            .search_lanes
            .take_turn(search_caller(&searcher))
            .await
            .unwrap();
        let result = perform_unified_search(
            &ctx,
            &searcher,
            false,
            no_paging(),
            search_request("quarterly plan"),
        )
        .await
        .map(|_| ());
        assert!(
            matches!(result, Err(SearchError::Busy)),
            "{:?}: {result:?}",
            searcher.origin
        );
    }

    assert_eq!(bucket.takes.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// An API-key search records on its span whether it was limited, how many
/// searches its account had left and how long the bucket took, so limited
/// callers and a slow bucket can be found.
#[tokio::test(start_paused = true)]
async fn an_api_key_search_records_its_allowance_on_its_span() {
    use crate::api::search::span_capture::SpanFields;

    let (fields, _guard) = SpanFields::install();

    let unreadable = SearchHandlerState {
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(None)),
        ..unreachable_state(one_at_a_time())
    };
    let account = MacroUserId::parse_from_str("macro|user@example.com")
        .unwrap()
        .lowercase();
    draw_search_allowance(unreadable.api_key_search_buckets.as_ref(), &account)
        .instrument(search_span())
        .await
        .unwrap();
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.rate_limit"], "unavailable");
    assert!(!span.contains_key("search.rate_limit_remaining"));
    assert_eq!(span["search.rate_limit_wait_ms"], "0");

    let allowed = SearchHandlerState {
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(Some(
            rate_limit_core::TokenBucketResult::Taken { remaining: 199 },
        ))),
        ..unreachable_state(one_at_a_time())
    };
    draw_search_allowance(allowed.api_key_search_buckets.as_ref(), &account)
        .instrument(search_span())
        .await
        .unwrap();
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.rate_limit"], "allowed");
    assert_eq!(span["search.rate_limit_remaining"], "199");
    assert_eq!(span["search.rate_limit_wait_ms"], "0");

    let limited = SearchHandlerState {
        api_key_search_buckets: std::sync::Arc::new(FixedBucket::answering(Some(
            rate_limit_core::TokenBucketResult::Empty {
                retry_after: std::time::Duration::from_millis(1500),
            },
        ))),
        ..unreachable_state(one_at_a_time())
    };
    let refused = draw_search_allowance(limited.api_key_search_buckets.as_ref(), &account)
        .instrument(search_span())
        .await;
    assert!(
        matches!(
            refused,
            Err(AdmissionRefusal::RateLimited {
                retry_after_seconds: 2
            })
        ),
        "{refused:?}"
    );
    let span = fields.of("perform_unified_search");
    assert_eq!(span["search.rate_limit"], "limited");
    assert_eq!(span["search.rate_limit_remaining"], "0");
}

/// A limited search is a 429 that says when the account may search again.
#[test]
fn a_limited_search_is_answered_too_many_requests_with_its_retry_after() {
    let response = axum::response::IntoResponse::into_response(SearchError::RateLimited {
        retry_after_seconds: 3,
    });
    assert_eq!(response.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[axum::http::header::RETRY_AFTER], "3");
}

fn clock() -> QueryClock {
    QueryClock {
        now: chrono::DateTime::UNIX_EPOCH,
        zone: chrono_tz::Tz::UTC,
    }
}

fn every_kind() -> SearchEntityFilters {
    SearchEntityFilters::from(item_filters::EntityFilters::default())
}

#[test]
fn a_long_label_name_is_matched_whole_while_words_are_cut() {
    let name = "n".repeat(MAX_TERM_CHARS + 15);
    let word = "w".repeat(MAX_TERM_CHARS + 15);
    let subject = "s".repeat(MAX_TERM_CHARS + 15);
    let left_out = "x".repeat(MAX_TERM_CHARS + 15);
    let mut filters = every_kind();

    let LimitedTerms {
        terms, email_query, ..
    } = limited_terms(
        &mut filters,
        false,
        vec![
            format!("label:{name}"),
            word,
            format!("subject:{subject}"),
            format!("-{left_out}"),
        ],
        MatchType::Partial,
        clock(),
    )
    .expect("three terms are under the count cap");

    assert_eq!(filters.email_filters.label_names[0].name, name);
    assert_eq!(terms[0].chars().count(), MAX_TERM_CHARS);
    assert_eq!(filters.email_filters.text_matches.len(), 2);
    assert!(
        filters
            .email_filters
            .text_matches
            .iter()
            .all(|text_match| text_match.text.chars().count() == MAX_TERM_CHARS)
    );
    let reported = reported_filters(&email_query.expect("the search typed operators"));
    assert_eq!(reported.label_names, filters.email_filters.label_names);
    assert_eq!(reported.text_matches, filters.email_filters.text_matches);
}

#[test]
fn the_requests_own_text_conditions_count_toward_the_term_cap() {
    let with_conditions = |count: usize| {
        let mut filters = every_kind();
        filters.email_filters.text_matches = (0..count)
            .map(|i| item_filters::EmailTextMatch {
                part: item_filters::EmailTextPart::Subject,
                text: format!("t{i}"),
                exclude: false,
            })
            .collect();
        let terms = vec!["menu".to_string(), "from:ana".to_string()];
        limited_terms(&mut filters, false, terms, MatchType::Partial, clock())
    };

    assert!(with_conditions(MAX_SEARCH_TERMS - 2).is_ok());
    assert!(matches!(
        with_conditions(MAX_SEARCH_TERMS - 1),
        Err(SearchError::TooManyTerms)
    ));
}

#[test]
fn operators_count_toward_the_term_cap() {
    let terms: Vec<String> = (0..=MAX_SEARCH_TERMS)
        .map(|i| format!("subject:t{i}"))
        .collect();

    assert!(matches!(
        limited_terms(&mut every_kind(), false, terms, MatchType::Partial, clock()),
        Err(SearchError::TooManyTerms)
    ));
}

const SEARCHER: &str = "macro|searcher@example.com";
/// The id that leaves a kind out of a search.
const LEFT_OUT: &str = "00000000-0000-0000-0000-000000000000";

/// A search of every kind, agent sessions included, as the Search view sends.
fn every_kind_and_sessions() -> SearchEntityFilters {
    SearchEntityFilters::from(item_filters::EntityFilters {
        agent_session_filters: item_filters::AgentSessionFilters {
            include: true,
            ..Default::default()
        },
        ..Default::default()
    })
}

fn read(filters: &mut SearchEntityFilters, query: &str) -> Result<ReadQuery, SearchError> {
    read_query(
        filters,
        true,
        split_operator_terms(&[query.to_string()]),
        MatchType::Partial,
        clock(),
        SEARCHER,
    )
}

#[test]
fn typed_operators_leave_words_for_the_search_and_its_names() {
    let mut filters = every_kind_and_sessions();

    let read = read(&mut filters, "type:doc launch plan").unwrap();

    assert_eq!(read.terms, ["launch", "plan"]);
    assert_eq!(read.conditions.excluded_sub_types, ["task"]);
    assert!(!read.include_crm, "CRM companies can't meet an operator");
    assert_eq!(read.name_search_term("type:doc launch plan"), "launch plan");
}

#[test]
fn a_query_without_typed_operators_is_read_as_before() {
    let mut filters = every_kind_and_sessions();

    let read = read(&mut filters, "\"launch plan\" notes").unwrap();

    assert_eq!(read.terms, ["launch plan", "notes"]);
    assert!(read.include_crm);
    assert!(read.conditions.property_filters.is_empty());
    assert_eq!(
        read.name_search_term("\"launch plan\" notes"),
        "\"launch plan\" notes",
        "names match the query as typed"
    );
}

#[test]
fn a_term_typed_in_quotes_is_text_to_find_never_an_operator_or_a_minus() {
    let query = "launch \"from:me\" “type:doc” \"-plan\"";
    let mut filters = every_kind_and_sessions();

    let quoted = read(&mut filters, query).unwrap();

    assert_eq!(quoted.terms, ["launch", "from:me", "type:doc", "-plan"]);
    assert_eq!(quoted.typed.operators, 0);
    assert!(
        quoted.excluded_terms.is_empty(),
        "a quoted minus leaves nothing out"
    );
    assert_eq!(quoted.from_me, None);
    assert!(quoted.include_crm, "nothing was read as a condition");
    assert!(quoted.conditions.excluded_sub_types.is_empty());
    assert_eq!(quoted.name_search_term(query), query);

    let mut filters = every_kind_and_sessions();
    let mail = read(&mut filters, "\"subject:lunch\" “is:unread” launch").unwrap();

    assert_eq!(mail.terms, ["subject:lunch", "is:unread", "launch"]);
    assert!(filters.email_filters.text_matches.is_empty());
    assert_eq!(mail.from_me, None);

    let mut filters = every_kind_and_sessions();
    let alone = read(&mut filters, "\"-plan\"").unwrap();

    assert_eq!(
        alone.terms,
        ["-plan"],
        "a quoted minus alone is a word to find"
    );

    let mut filters = every_kind_and_sessions();
    let values = read(&mut filters, "from:\"Ana Lima\" launch -\"team lunch\"").unwrap();

    assert_eq!(values.terms, ["launch"]);
    assert_eq!(values.excluded_terms, ["team lunch"]);
}

#[test]
fn an_or_between_words_is_no_word_to_find_or_mark() {
    let mut filters = every_kind_and_sessions();

    let words = read(&mut filters, "tea OR coffee").unwrap();

    assert_eq!(words.terms, ["tea", "coffee"]);
    assert_eq!(
        words.channel_name_search_term("tea OR coffee"),
        "tea coffee",
        "channel names are matched word by word"
    );

    let mut filters = every_kind_and_sessions();
    let labels = read(&mut filters, "label:travel or label:receipts tea").unwrap();

    assert_eq!(labels.terms, ["tea"], "Mail's labels join nothing with OR");
}

#[test]
fn names_keep_an_or_between_words_as_their_phrase() {
    let mut filters = every_kind_and_sessions();
    let plain = read(&mut filters, "postgres or mysql").unwrap();

    assert_eq!(
        plain.name_search_term("postgres or mysql"),
        "postgres or mysql"
    );

    let query = "type:agent postgres or mysql -draft";
    let mut filters = every_kind_and_sessions();
    let typed = read(&mut filters, query).unwrap();

    assert_eq!(typed.terms, ["postgres", "mysql"]);
    assert_eq!(typed.name_search_term(query), "postgres or mysql");

    let query = "type:agent postgres - or mysql";
    let mut filters = every_kind_and_sessions();
    let wordless = read_query(
        &mut filters,
        true,
        drop_wordless_terms(
            split_operator_terms(&[query.to_string()]),
            MatchType::Partial,
        ),
        MatchType::Partial,
        clock(),
        SEARCHER,
    )
    .unwrap();

    assert_eq!(
        wordless.name_search_term(query),
        "postgres or mysql",
        "a term without a letter or digit stands between nothing"
    );

    let query = "tea from:me OR from:ana@example.com coffee";
    let mut filters = every_kind_and_sessions();
    let joined = read(&mut filters, query).unwrap();

    assert_eq!(
        joined.name_search_term(query),
        "tea coffee",
        "an OR joining two operators stands between no words"
    );
}

#[test]
fn an_or_alone_is_still_searched() {
    let mut filters = every_kind_and_sessions();

    let alone = read(&mut filters, "or").unwrap();

    assert_eq!(alone.terms, ["or"]);
    assert_eq!(alone.name_search_term("or"), "or");
    assert_eq!(alone.channel_name_search_term("or"), "or");
    assert_eq!(
        channel_name_search_term(&typed_terms(&["OR -".to_string()])),
        "OR -",
        "a term without a letter or digit is no word to find in its place"
    );

    let mut filters = every_kind_and_sessions();
    let beside_minus = read(&mut filters, "OR -draft").unwrap();

    assert_eq!(
        beside_minus.terms,
        ["OR"],
        "a minus word is no word to find"
    );
    assert_eq!(beside_minus.excluded_terms, ["draft"]);
}

#[test]
fn a_quoted_or_is_a_word_to_find_in_names_too() {
    let mut filters = every_kind_and_sessions();

    let words = read(&mut filters, "cloudflare \"OR\" webhook").unwrap();

    assert_eq!(words.terms, ["cloudflare", "OR", "webhook"]);
    assert_eq!(
        words.name_search_term("cloudflare \"OR\" webhook"),
        "cloudflare \"OR\" webhook",
        "names match the query as typed"
    );
    assert_eq!(
        words.channel_name_search_term("cloudflare \"OR\" webhook"),
        "cloudflare OR webhook"
    );

    let mut filters = every_kind_and_sessions();
    let typed = "type:channel cloudflare “or” webhook";
    let beside_operator = read(&mut filters, typed).unwrap();

    assert_eq!(beside_operator.terms, ["cloudflare", "or", "webhook"]);
    assert_eq!(
        beside_operator.name_search_term(typed),
        "cloudflare or webhook"
    );
    assert_eq!(
        beside_operator.channel_name_search_term(typed),
        "cloudflare or webhook",
        "the quoted word stays beside an operator too"
    );

    let mut filters = every_kind_and_sessions();
    let alone = read(&mut filters, "type:doc \"OR\"").unwrap();

    assert_eq!(
        alone.terms,
        ["OR"],
        "a quoted OR is the word an operator needs"
    );
}

#[test]
fn a_quoted_or_after_a_joining_or_stays_in_channel_names() {
    let mut filters = every_kind_and_sessions();
    let typed = "type:channel tea OR \"OR\" coffee";
    let joined = read(&mut filters, typed).unwrap();

    assert_eq!(joined.terms, ["tea", "OR", "coffee"]);
    assert_eq!(joined.channel_name_search_term(typed), "tea OR coffee");

    let mut filters = every_kind_and_sessions();
    let typed = "tea OR \"OR\" -draft";
    let minus = read(&mut filters, typed).unwrap();

    assert_eq!(minus.channel_name_search_term(typed), "tea OR");

    let mut filters = every_kind_and_sessions();
    let long = "a".repeat(MAX_TERM_CHARS + 5);
    let typed = format!("type:channel \"OR\" {long}");
    let cut = read(&mut filters, &typed).unwrap();

    assert_eq!(
        cut.channel_name_search_term(&typed),
        format!("OR {}", "a".repeat(MAX_TERM_CHARS)),
        "a word cut to length can't be found as typed, and the quoted OR stays"
    );
}

#[test]
fn a_phrase_keeps_its_or_in_channel_names() {
    let mut filters = every_kind_and_sessions();

    let phrase = read(&mut filters, "\"tea or coffee\"").unwrap();

    assert_eq!(phrase.terms, ["tea or coffee"]);
    assert_eq!(
        phrase.channel_name_search_term("\"tea or coffee\""),
        "tea or coffee"
    );
}

#[test]
fn query_syntax_keeps_its_or() {
    let mut filters = every_kind_and_sessions();

    let read = read_query(
        &mut filters,
        true,
        split_operator_terms(&["tea OR \"green tea\"".to_string()]),
        MatchType::Query,
        clock(),
        SEARCHER,
    )
    .unwrap();

    assert_eq!(read.terms, ["tea", "OR", "green tea"]);
    assert_eq!(
        read.name_search_term("tea OR \"green tea\""),
        "tea OR \"green tea\""
    );
}

#[test]
fn task_operators_become_property_filters() {
    let mut filters = every_kind_and_sessions();

    let read = read(&mut filters, "status:in_progress assignee:me launch").unwrap();

    let definitions: Vec<&str> = read
        .conditions
        .property_filters
        .iter()
        .map(|filter| filter.definition_id.as_str())
        .collect();
    assert_eq!(
        definitions,
        [
            "00000001-0000-0000-0000-000000000002",
            "00000001-0000-0000-0000-000000000001"
        ]
    );
    assert_eq!(read.conditions.property_filters[1].values, [SEARCHER]);
}

#[test]
fn operators_alone_need_a_word_unless_they_search_email_alone() {
    let refused = read(
        &mut every_kind_and_sessions(),
        "type:task status:in_progress",
    );
    assert!(matches!(refused, Err(SearchError::OperatorsNeedAWord)));

    let email = read(&mut every_kind_and_sessions(), "type:email is:unread").unwrap();
    assert!(email.terms.is_empty());
    assert!(email.email_query.is_some());

    let read_before = read(&mut every_kind_and_sessions(), "is:unread").unwrap();
    assert!(
        read_before.terms.is_empty(),
        "email operators alone still search"
    );
}

#[test]
fn an_in_name_alone_searches_the_mail_it_reaches() {
    let mut filters = every_kind_and_sessions();
    let read = read(&mut filters, "in:travel").unwrap();
    assert!(read.terms.is_empty());
    assert!(filters.should_include_emails);
    assert!(
        !filters.should_include_channels && !filters.should_include_call_records,
        "channels and calls need a word or a sender"
    );
}

#[test]
fn a_sender_alone_lists_what_they_sent_and_said_beside_their_mail() {
    for query in ["from:me", "from:ana@example.com", "from:me -draft"] {
        let mut filters = every_kind_and_sessions();
        let read = read(&mut filters, query).unwrap();
        assert!(read.terms.is_empty(), "{query}");
        assert!(filters.should_include_emails, "{query}");
        assert!(
            filters.should_include_channels && filters.should_include_call_records,
            "{query}: a sender lists their messages and calls"
        );
    }

    for query in ["type:channel from:me", "from:me in:#launch"] {
        let mut filters = every_kind_and_sessions();
        let read = read(&mut filters, query).unwrap();
        assert!(read.terms.is_empty(), "{query}");
        assert!(filters.should_include_channels, "{query}");
        assert!(!filters.should_include_emails, "{query}: no mail here");
    }
}

#[test]
fn a_minus_sender_alone_lists_the_rest_as_a_sender_alone_lists_theirs() {
    for query in [
        "-from:me",
        "-FROM:me",
        "-from:ana@example.com",
        "-from:me OR -from:ana@example.com",
    ] {
        let mut filters = every_kind_and_sessions();
        let read = read(&mut filters, query).unwrap();
        assert!(read.terms.is_empty(), "{query}");
        assert!(read.excluded_terms.is_empty(), "{query}: no word left out");
        assert!(
            filters.should_include_emails
                && filters.should_include_channels
                && filters.should_include_call_records
                && filters.should_include_calendar_events,
            "{query}"
        );
        assert!(read.conditions.names_senders, "{query}");
    }
    let mine_left_out = read(&mut every_kind_and_sessions(), "-from:me").unwrap();
    assert_eq!(
        mine_left_out.from_me,
        Some(false),
        "mail from none of the caller's inboxes"
    );

    for query in [
        "-from:me type:calendar",
        "type:channel -from:me",
        "type:call -from:me",
    ] {
        let mut filters = every_kind_and_sessions();
        let one_kind = read(&mut filters, query).unwrap();
        assert!(one_kind.terms.is_empty(), "{query}");
        assert!(!filters.should_include_emails, "{query}");
    }

    for query in ["-author:me type:doc", "-assignee:me type:task"] {
        let needs_a_word = read(&mut every_kind_and_sessions(), query);
        assert!(
            matches!(needs_a_word, Err(SearchError::OperatorsNeedAWord)),
            "{query}: documents need a word, as without the minus"
        );
    }
}

#[test]
fn from_me_read_by_either_reader_asks_for_the_callers_own_mail() {
    for query in [
        "from:me launch",
        "from:me subject:launch",
        "type:email from:me launch",
    ] {
        let read = read(&mut every_kind_and_sessions(), query).unwrap();
        assert_eq!(read.from_me, Some(true), "{query}");
    }

    let mut filters = every_kind_and_sessions();
    let read = read(&mut filters, "from:me -from:me launch").unwrap();
    assert_eq!(read.from_me, None);
    assert!(!filters.should_include_emails, "no mail is both");
}

fn joined(me: bool, addresses: &[&str]) -> crate::api::search::search_operators::MailFrom {
    crate::api::search::search_operators::MailFrom {
        me,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    }
}

#[test]
fn me_or_an_address_beside_a_type_asks_for_mail_from_either() {
    let mut filters = every_kind_and_sessions();
    let query = read(
        &mut filters,
        "from:ana@example.com OR from:me type:email launch",
    )
    .unwrap();
    assert!(filters.should_include_emails);
    assert_eq!(query.terms, ["launch"]);
    assert_eq!(query.from_me, None);
    assert_eq!(
        query.conditions.mail_from,
        [joined(true, &["ana@example.com"])]
    );

    let mut filters = every_kind_and_sessions();
    let query = read(
        &mut filters,
        "from:ana@example.com OR from:me newer_than:30d launch",
    )
    .unwrap();
    assert!(filters.should_include_emails);
    assert!(
        !filters.should_include_channels,
        "the date keeps the search to mail"
    );
    assert_eq!(query.terms, ["launch"]);
    assert_eq!(
        query.conditions.mail_from,
        [joined(true, &["ana@example.com"])]
    );
}

#[test]
fn me_or_an_address_asks_for_mail_from_either_in_a_search_of_email_and_documents() {
    let mut filters = every_kind_and_sessions();
    filters.should_include_chats = false;
    filters.should_include_agent_sessions = false;
    filters.should_include_channels = false;
    filters.should_include_call_records = false;
    filters.should_include_projects = false;
    filters.should_include_calendar_events = false;
    let query = read(&mut filters, "from:ana@example.com OR from:me launch").unwrap();
    assert!(filters.should_include_emails);
    assert_eq!(query.terms, ["launch"]);
    assert_eq!(query.from_me, None);
    assert_eq!(
        query.conditions.mail_from,
        [joined(true, &["ana@example.com"])]
    );
}

#[test]
fn a_minus_from_joined_by_or_beside_a_type_leaves_no_or_for_the_email_search() {
    let mut filters = every_kind_and_sessions();
    let query = read(
        &mut filters,
        "type:email -from:ana@example.com OR -from:me launch",
    )
    .unwrap();
    assert!(filters.should_include_emails);
    assert_eq!(query.terms, ["launch"]);
    assert_eq!(query.from_me, Some(false));

    let mut filters = every_kind_and_sessions();
    let query = read(&mut filters, "type:email -from:ana@example.com OR -from:me").unwrap();
    assert!(filters.should_include_emails, "operators alone search mail");
    assert!(query.terms.is_empty());

    let mut filters = every_kind_and_sessions();
    read(
        &mut filters,
        "type:email from:me -from:ana@example.com OR -from:me launch",
    )
    .unwrap();
    assert!(
        !filters.should_include_emails,
        "no mail is from me and not from me"
    );
}

#[test]
fn mails_own_from_me_beside_senders_joined_by_or_reaches_the_email_search() {
    for (text, from_me) in [
        (
            "type:email from:me from:ana@example.com OR from:me launch",
            Some(true),
        ),
        (
            "type:email from:me from:ana@example.com OR from:bo@example.com launch",
            Some(true),
        ),
        (
            "type:email -from:me from:ana@example.com OR from:me launch",
            Some(false),
        ),
        (
            "from:ana@example.com OR from:me -from:me launch",
            Some(false),
        ),
        (
            "type:email from:ana@example.com OR from:me -from:me launch",
            Some(false),
        ),
    ] {
        let mut filters = every_kind_and_sessions();
        let query = read(&mut filters, text).unwrap();
        assert!(
            filters.should_include_emails,
            "{text}: the caller's own addresses decide which mail meets both"
        );
        assert_eq!(query.from_me, from_me, "{text}");
        assert_eq!(query.conditions.mail_from.len(), 1, "{text}");
    }
}

#[test]
fn in_hash_in_a_mail_search_is_the_email_label_operator() {
    let mut filters = SearchEntityFilters::from(item_filters::EntityFilters {
        channel_filters: item_filters::ChannelFilters {
            channel_ids: vec![LEFT_OUT.to_string()],
            ..Default::default()
        },
        call_filters: item_filters::CallFilters {
            call_ids: vec![LEFT_OUT.to_string()],
            ..Default::default()
        },
        ..Default::default()
    });

    let read = read(&mut filters, "in:#travel").unwrap();

    assert_eq!(read.typed.operators, 0);
    let email_query = read.email_query.expect("the email operators read it");
    assert_eq!(email_query.filters.label_names[0].name, "#travel");
}

#[test]
fn a_minus_word_or_phrase_leaves_out_what_holds_it_in_every_kind() {
    let mut filters = every_kind_and_sessions();
    let query = "budget -draft -\"team lunch\"";

    let read = read(&mut filters, query).unwrap();

    assert_eq!(read.terms, ["budget"]);
    assert_eq!(read.excluded_terms, ["draft", "team lunch"]);
    assert!(
        read.email_query.is_none(),
        "a word left out says nothing of email"
    );
    assert!(read.include_crm);
    assert!(filters.should_include_documents);
    assert!(filters.should_include_emails);
    assert!(filters.should_include_channels);
    assert!(filters.should_include_chats);
    assert_eq!(read.name_search_term(query), "budget");
}

#[test]
fn a_minus_inside_a_word_or_doubled_stays_part_of_the_word() {
    let read = read(&mut every_kind_and_sessions(), "e-mail --force").unwrap();

    assert_eq!(read.terms, ["e-mail", "--force"]);
    assert!(read.excluded_terms.is_empty());
}

#[test]
fn minus_words_alone_need_a_word_unless_they_search_email_alone() {
    let alone = read(&mut every_kind_and_sessions(), "-draft");
    assert!(matches!(alone, Err(SearchError::OperatorsNeedAWord)));

    let beside_a_kind = read(&mut every_kind_and_sessions(), "type:doc -draft");
    assert!(matches!(
        beside_a_kind,
        Err(SearchError::OperatorsNeedAWord)
    ));

    let email = read(&mut every_kind_and_sessions(), "type:email -draft").unwrap();
    assert!(email.terms.is_empty());
    assert!(
        email.excluded_terms.is_empty(),
        "Mail's operators read the word"
    );
    let email_query = email.email_query.expect("a search of email alone");
    assert_eq!(
        email_query.filters.text_matches,
        [item_filters::EmailTextMatch {
            part: item_filters::EmailTextPart::Any,
            text: "draft".to_string(),
            exclude: true,
        }]
    );
}

#[test]
fn a_minus_word_beside_an_operator_leaves_out_of_the_kinds_it_keeps() {
    let mut filters = every_kind_and_sessions();

    let read = read(&mut filters, "type:doc budget -draft").unwrap();

    assert_eq!(read.terms, ["budget"]);
    assert_eq!(read.excluded_terms, ["draft"]);
    assert!(filters.should_include_documents);
    assert!(!filters.should_include_emails);
    assert_eq!(read.name_search_term("type:doc budget -draft"), "budget");
}

#[test]
fn a_regexp_search_reads_a_minus_as_syntax() {
    let read = read_query(
        &mut every_kind_and_sessions(),
        true,
        split_operator_terms(&["budget -draft".to_string()]),
        MatchType::Regexp,
        clock(),
        SEARCHER,
    )
    .unwrap();

    assert_eq!(read.terms, ["budget", "-draft"]);
    assert!(read.excluded_terms.is_empty());
}

#[test]
fn a_left_out_word_is_cut_and_counted_as_terms_are() {
    let long = "x".repeat(MAX_TERM_CHARS + 5);
    let read = read(&mut every_kind_and_sessions(), &format!("budget -{long}")).unwrap();
    assert_eq!(read.excluded_terms[0].chars().count(), MAX_TERM_CHARS);

    let with_conditions = |count: usize| {
        let mut filters = every_kind();
        filters.email_filters.text_matches = (0..count)
            .map(|i| item_filters::EmailTextMatch {
                part: item_filters::EmailTextPart::Subject,
                text: format!("t{i}"),
                exclude: false,
            })
            .collect();
        let terms = vec!["menu".to_string(), "-draft".to_string()];
        limited_terms(&mut filters, false, terms, MatchType::Partial, clock())
    };
    assert!(with_conditions(MAX_SEARCH_TERMS - 2).is_ok());
    assert!(matches!(
        with_conditions(MAX_SEARCH_TERMS - 1),
        Err(SearchError::TooManyTerms)
    ));
}

/// A manager whose grant reaches only documents searches documents and
/// projects, never mail, channels, events or the kinds no grant reaches; a
/// person's own credentials search everything.
#[test]
fn an_account_manager_searches_only_the_kinds_its_grant_reaches() {
    use crate::api::search::caller::reaches;
    use opensearch_types::SearchEntityType::*;
    use {
        macro_authorization_core::models::AccountManagerCredential,
        macro_authorization_core::models::AccountManagerScope,
        macro_authorization_core::models::CredentialOrigin,
        macro_authorization_core::models::ScopeSet,
    };

    let manager = caller(CredentialOrigin::AccountManager(AccountManagerCredential {
        grant_id: Uuid::from_u128(0x6A47),
        manager_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
            "macro|manager@example.com".to_string(),
        )
        .unwrap(),
        scopes: ScopeSet::of(&[AccountManagerScope::Documents]),
        via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
    }));
    let person = caller(CredentialOrigin::UserApiKey);

    for (kind, reached) in [
        (Documents, true),
        (Projects, true),
        (Emails, false),
        (Channels, false),
        (CalendarEvents, false),
        (Chats, false),
        (CallRecords, false),
        (AgentSessions, false),
        (CrmCompanies, false),
    ] {
        assert_eq!(reaches(&manager, &kind), reached, "{kind:?}");
        assert!(reaches(&person, &kind), "{kind:?}");
    }
}
