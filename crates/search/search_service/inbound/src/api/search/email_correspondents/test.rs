use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{self, FromRequestParts as _, State};
use axum::http::Request;
use entity_access_core::ports::NoOpEntityAccessService;
use macro_authorization_inbound::MacroAuthorizationExtractor;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentAggregationResult,
    EmailCorrespondentBucket,
};
use properties_types::EntityReference;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use rate_limit_core::{RateLimitKey, TokenBucketConfig, TokenBucketResult};
use rootcause::Report;
use search_service_core::access::SearchInbox;
use search_service_core::adapters::SearchAdapters;
use search_service_core::adapters::test_support::{
    InternalSearchAuthorization, UnusedCrmSearch, internal_search_authorization,
};
use search_service_core::email_correspondents::{
    CorrespondentContactName, EmailCorrespondentSource,
};
use search_service_core::operator_names::SearchPeopleNames;
use search_service_core::search_allowance::SearchTokenBuckets;
use search_service_core::search_lanes::{LanePolicy, SearchLanes};
use search_service_outbound::adapters::PgSearchAdapters;
use search_types::email::{
    EmailCorrespondentOperator, EmailCorrespondentSuggestion, EmailCorrespondentSuggestionsRequest,
};
use uuid::Uuid;

use crate::api::context::SearchHandlerState;
use crate::api::search::simple::test_support::{NoSummaries, RecordingChannelNames};
use crate::api::search::span_capture::SpanFields;

const INTERNAL_KEY: &str = "test-internal-key";

type BasePgAdapters = PgSearchAdapters<InternalSearchAuthorization, UnusedCrmSearch>;

#[derive(Clone, Default)]
struct MemoryCorrespondentSource {
    inboxes_by_user: HashMap<String, Vec<SearchInbox>>,
    buckets_by_link: HashMap<Uuid, Vec<EmailCorrespondentBucket>>,
    names_by_link: HashMap<Uuid, Vec<(String, String)>>,
}

impl EmailCorrespondentSource for MemoryCorrespondentSource {
    async fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<SearchInbox>, Report> {
        Ok(self
            .inboxes_by_user
            .get(user.as_ref())
            .cloned()
            .unwrap_or_default())
    }

    async fn correspondent_buckets(
        &self,
        args: EmailCorrespondentAggregationArgs,
    ) -> Result<EmailCorrespondentAggregationResult, Report> {
        let mut out = Vec::new();
        for link_str in &args.link_ids {
            if let Ok(link_id) = Uuid::parse_str(link_str)
                && let Some(buckets) = self.buckets_by_link.get(&link_id)
            {
                out.extend(buckets.iter().cloned());
            }
        }
        Ok(EmailCorrespondentAggregationResult {
            buckets: out,
            timed_out: false,
        })
    }

    async fn contact_names(
        &self,
        link_ids: &[Uuid],
        emails: &[String],
    ) -> Result<Vec<CorrespondentContactName>, Report> {
        let wanted: std::collections::HashSet<String> =
            emails.iter().map(|e| e.to_lowercase()).collect();
        let mut out = Vec::new();
        for link_id in link_ids {
            if let Some(entries) = self.names_by_link.get(link_id) {
                for (email, name) in entries {
                    if wanted.contains(&email.to_lowercase()) {
                        out.push(CorrespondentContactName {
                            link_id: *link_id,
                            email: email.to_lowercase(),
                            name: name.clone(),
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}

#[derive(Clone)]
struct TestAdapters {
    base: BasePgAdapters,
    correspondents: MemoryCorrespondentSource,
}

impl SearchAdapters for TestAdapters {
    type Authorization = InternalSearchAuthorization;
    type Crm = UnusedCrmSearch;
    type TeamAccess = NoOpEntityAccessService;
    type Emails = <BasePgAdapters as SearchAdapters>::Emails;
    type Correspondents = MemoryCorrespondentSource;
    type OperatorNames = <BasePgAdapters as SearchAdapters>::OperatorNames;
    type EmailLinks = <BasePgAdapters as SearchAdapters>::EmailLinks;
    type AgentSessions = <BasePgAdapters as SearchAdapters>::AgentSessions;
    type Channels = <BasePgAdapters as SearchAdapters>::Channels;
    type ChannelMessages = <BasePgAdapters as SearchAdapters>::ChannelMessages;
    type IndexError = <BasePgAdapters as SearchAdapters>::IndexError;
    type Content<'a> = <BasePgAdapters as SearchAdapters>::Content<'a>;

    fn crm_search(&self) -> &Self::Crm {
        self.base.crm_search()
    }

    async fn entity_properties(
        &self,
        entity_refs: &[EntityReference],
        property_ids: &[Uuid],
        viewer: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<HashMap<String, Vec<EntityPropertyWithDefinition>>> {
        self.base
            .entity_properties(entity_refs, property_ids, viewer)
            .await
    }

    fn emails(&self) -> Self::Emails {
        self.base.emails()
    }

    fn correspondents(&self) -> Self::Correspondents {
        self.correspondents.clone()
    }

    fn operator_names(&self) -> Self::OperatorNames {
        self.base.operator_names()
    }

    fn email_links(&self) -> Self::EmailLinks {
        self.base.email_links()
    }

    fn agent_sessions(&self) -> Self::AgentSessions {
        self.base.agent_sessions()
    }

    fn channels(&self) -> Self::Channels {
        self.base.channels()
    }

    fn channel_messages(&self) -> Self::ChannelMessages {
        self.base.channel_messages()
    }

    fn content(&self) -> Self::Content<'_> {
        self.base.content()
    }
}

struct NoLabels;

impl calendar_events_core::ports::CalendarEventLabelReader for NoLabels {
    fn event_labels<'a>(
        &'a self,
        _: &'a str,
        _: &'a [Uuid],
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<
                        HashMap<Uuid, calendar_events_core::labels::EventLabels>,
                        Report,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(HashMap::new()) })
    }

    fn own_organizers<'a>(
        &'a self,
        _: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<calendar_events_core::models::OwnOrganizers, Report>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(calendar_events_core::models::OwnOrganizers::default()) })
    }
}

struct NoPeople;

#[async_trait::async_trait]
impl SearchPeopleNames for NoPeople {
    async fn people_named(
        &self,
        _: MacroUserIdStr<'_>,
        _: &str,
        _: usize,
    ) -> Result<Vec<String>, Report> {
        Ok(Vec::new())
    }
}

struct NoSessions;

impl agent_session_core::search::AgentSessionSearchMetadataService for NoSessions {
    fn search_metadata(
        &self,
        _: Vec<Uuid>,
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

struct AllowBuckets;

#[async_trait::async_trait]
impl SearchTokenBuckets for AllowBuckets {
    async fn take(
        &self,
        _: RateLimitKey,
        _: TokenBucketConfig,
    ) -> Result<TokenBucketResult, Report> {
        Ok(TokenBucketResult::Taken { remaining: 200 })
    }
}

fn build_state(correspondents: MemoryCorrespondentSource) -> SearchHandlerState<TestAdapters> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://user:password@127.0.0.1:1/unreachable")
        .expect("lazy pool");
    let index = Arc::new(
        opensearch_client::OpensearchClient::new(
            "http://127.0.0.1:1".to_string(),
            String::new(),
            String::new(),
        )
        .expect("opensearch client"),
    );
    SearchHandlerState {
        db: readonly_pool::ReadOnlyPool(pool.clone()),
        channel_names: Arc::new(RecordingChannelNames::default()),
        opensearch_client: index.clone(),
        entity_access_service: Arc::new(NoOpEntityAccessService),
        authorization_state: macro_authorization_inbound::MacroAuthorizationState::new(Arc::new(
            internal_search_authorization(INTERNAL_KEY),
        )),
        calendar_search_enabled: false,
        calendar_event_labels: Arc::new(NoLabels),
        term_matching_rollout: Arc::new(search_service_outbound::term_matching::LocalTermMatching),
        search_lanes: Arc::new(SearchLanes::new(LanePolicy {
            app_concurrency: 4,
            concurrency: 4,
            max_wait: std::time::Duration::from_secs(5),
        })),
        api_key_search_buckets: Arc::new(AllowBuckets),
        thread_summaries: Arc::new(NoSummaries),
        adapters: TestAdapters {
            base: PgSearchAdapters {
                authorization: std::marker::PhantomData,
                crm: UnusedCrmSearch,
                db: readonly_pool::ReadOnlyPool(pool),
                opensearch_client: index,
                window_indexes: Default::default(),
                agent_session_search_metadata: Arc::new(NoSessions),
                people_names: Arc::new(NoPeople),
                calendar_event_labels: Arc::new(NoLabels),
            },
            correspondents,
        },
    }
}

#[tokio::test]
async fn route_isolates_links_and_records_safe_span_attributes() {
    let alice_link = Uuid::from_u128(1);
    let bob_link = Uuid::from_u128(2);

    let mut source = MemoryCorrespondentSource::default();
    source.inboxes_by_user.insert(
        "macro|alice@example.com".to_string(),
        vec![SearchInbox {
            link_id: alice_link,
            deleting: false,
        }],
    );
    source.inboxes_by_user.insert(
        "macro|bob@example.com".to_string(),
        vec![SearchInbox {
            link_id: bob_link,
            deleting: false,
        }],
    );
    source.buckets_by_link.insert(
        alice_link,
        vec![EmailCorrespondentBucket {
            email: "receipts@secret-vendor.example.com".to_string(),
            doc_count: 6,
            latest_sent_at_millis: Some(1_000),
        }],
    );
    source.buckets_by_link.insert(
        bob_link,
        vec![EmailCorrespondentBucket {
            email: "updates@secret-vendor.example.com".to_string(),
            doc_count: 99,
            latest_sent_at_millis: Some(9_000),
        }],
    );
    source.names_by_link.insert(
        alice_link,
        vec![(
            "receipts@secret-vendor.example.com".to_string(),
            "Vendor Receipts".to_string(),
        )],
    );

    let state = build_state(source);
    let _router: axum::Router = crate::api::router().with_state(state.clone());
    let (spans, _guard) = SpanFields::install();

    let (mut parts, ()) = Request::post("/email/correspondents")
        .header(
            macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
            INTERNAL_KEY,
        )
        .header(
            macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
            "macro|alice@example.com",
        )
        .body(())
        .expect("request")
        .into_parts();
    let auth = MacroAuthorizationExtractor::from_request_parts(&mut parts, &state)
        .await
        .expect("authorized");

    let extract::Json(response) = super::handler(
        State(state),
        auth,
        extract::Json(EmailCorrespondentSuggestionsRequest {
            operator: EmailCorrespondentOperator::From,
            query: "secret-vendor".to_string(),
            limit: Some(10),
        }),
    )
    .await
    .expect("200 response");

    assert_eq!(
        response.results,
        vec![EmailCorrespondentSuggestion {
            email: "receipts@secret-vendor.example.com".to_string(),
            name: Some("Vendor Receipts".to_string()),
        }]
    );

    let core_span = spans.of("search.suggest_email_correspondents");
    assert_eq!(
        core_span.get("search.operator").map(String::as_str),
        Some("from")
    );
    assert_eq!(
        core_span.get("search.link_count").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        core_span.get("search.bucket_count").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        core_span.get("search.result_count").map(String::as_str),
        Some("1")
    );
    assert!(core_span.contains_key("search.links_ms"));
    assert!(core_span.contains_key("search.opensearch_ms"));
    assert!(core_span.contains_key("search.contacts_ms"));

    for span_name in [
        "search.email_correspondents_http",
        "search.suggest_email_correspondents",
    ] {
        for (field, value) in spans.of(span_name) {
            for forbidden in ["secret-vendor", "receipts@", "alice@", "Vendor Receipts"] {
                assert!(
                    !value.contains(forbidden),
                    "span {span_name}.{field} leaked sensitive text {forbidden:?}: {value}"
                );
            }
        }
    }
}
