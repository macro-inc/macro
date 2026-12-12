//! An integration served from several endpoints, reached as one server.

use super::*;
use crate::ports::ActorMcpTransport;
use crate::service::actor::{RATE_LIMITED, UNKNOWN_OUTCOME};
use crate::service::fanout::{ROUTES_TTL, Route, merge};
use serde_json::{Value, json};

/// What each endpoint of the test integration lists.
fn listed_by(endpoint: &str) -> Value {
    let tools: &[&str] = match endpoint {
        "drive" => &["search", "trash_file"],
        "docs" => &["search", "get_document"],
        "sheets" => &["append_rows"],
        _ => &[],
    };
    json!({"tools": tools
        .iter()
        .map(|name| json!({"name": name, "inputSchema": {"type": "object"}}))
        .collect::<Vec<_>>()})
}

/// How an endpoint's upstream fails.
#[derive(Clone, Copy)]
enum Failure {
    /// HTTP 429.
    RateLimited,
    /// Any other failure (a 502).
    Fails,
}

impl Failure {
    fn error(self) -> EgressError {
        match self {
            Self::RateLimited => EgressError::RateLimited {
                retry_after: Some(std::time::Duration::from_secs(1)),
            },
            Self::Fails => EgressError::Upstream(rootcause::report!("HTTP 502 Bad Gateway")),
        }
    }
}

/// Answers each endpoint's listing from [`listed_by`] and a call with the
/// endpoint and tool it reached, recording each exchange. A listing by an
/// endpoint in `failing_listings` fails, and so does every call when
/// `calls_fail` is set.
#[derive(Default)]
struct Endpoints {
    exchanges: Mutex<Vec<(String, Value)>>,
    failing_listings: Vec<&'static str>,
    calls_fail: Option<Failure>,
}

impl Endpoints {
    fn listings(&self) -> usize {
        self.exchanges
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, request)| request["method"] == "tools/list")
            .count()
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.exchanges
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, request)| request["method"] == "tools/call")
            .map(|(endpoint, request)| {
                (
                    endpoint.clone(),
                    request["params"]["name"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

#[async_trait::async_trait]
impl ActorMcpTransport for Endpoints {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        upstream: UpstreamCall,
        request: Value,
    ) -> Result<Value, EgressError> {
        let endpoint = upstream.endpoint().unwrap_or_default().to_owned();
        self.exchanges
            .lock()
            .unwrap()
            .push((endpoint.clone(), request.clone()));
        if request["method"] == "tools/list" {
            if self.failing_listings.contains(&endpoint.as_str()) {
                return Err(Failure::Fails.error());
            }
            return Ok(listed_by(&endpoint));
        }
        if let Some(failure) = self.calls_fail {
            return Err(failure.error());
        }
        let tool = request["params"]["name"].as_str().unwrap_or_default();
        Ok(json!({"content": [{"type": "text", "text": format!("{endpoint}:{tool}")}]}))
    }
}

/// The owner's Google, served from its Drive, Docs and Sheets servers.
struct FannedCredentials;

fn endpoint_call(name: &str) -> UpstreamCall {
    UpstreamCall::bearer(
        Url::parse(&format!(
            "https://connect.example.com/proxy/google/mcp/{name}"
        ))
        .unwrap(),
        BearerToken::new("grant-token"),
    )
    .unwrap()
    .at_endpoint(Some(name.to_owned()))
}

impl McpCredentials for FannedCredentials {
    async fn resolve(
        &self,
        _: &MacroUserIdStr<'static>,
        _: McpCaller,
        _: &Selection,
        _: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        Ok(McpResolution::Connected(
            endpoint_call("drive").with_endpoints(vec![
                endpoint_call("drive"),
                endpoint_call("docs"),
                endpoint_call("sheets"),
            ]),
        ))
    }
}

type Fanned = EgressServiceImpl<
    StubSessions,
    FannedCredentials,
    SpyGithubTokens,
    SpyForwarder,
    RecordingApprovals,
>;

fn fanned(prompter: Option<MacroUserIdStr<'static>>) -> (Fanned, Arc<Endpoints>) {
    fanned_to(prompter, Endpoints::default())
}

fn fanned_to(
    prompter: Option<MacroUserIdStr<'static>>,
    endpoints: Endpoints,
) -> (Fanned, Arc<Endpoints>) {
    let endpoints = Arc::new(endpoints);
    let service = EgressServiceImpl::new(
        prompted_by(prompter),
        FannedCredentials,
        SpyGithubTokens::default(),
        SpyForwarder::answering(&[]),
    )
    .with_owner_approvals(RecordingApprovals::default())
    .with_actor_mcp(endpoints.clone());
    (service, endpoints)
}

fn google() -> McpDestination {
    McpDestination::Connected(McpServerSlug::parse("google").unwrap())
}

fn tool_call(name: &str) -> String {
    json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":name,"arguments":{"acting_as":"owner"}}})
        .to_string()
}

fn listed_names(listing: &Value) -> Vec<&str> {
    listing["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_name_one_endpoint_lists_is_kept_and_a_shared_one_is_named_per_endpoint() {
    let merged = merge(vec![
        ("drive".into(), listed_by("drive")),
        ("docs".into(), listed_by("docs")),
        ("sheets".into(), listed_by("sheets")),
    ]);
    assert_eq!(
        listed_names(&merged.listing),
        [
            "drive_search",
            "trash_file",
            "docs_search",
            "get_document",
            "append_rows"
        ]
    );
    assert_eq!(
        merged.routes["docs_search"],
        Route {
            endpoint: "docs".into(),
            tool: "search".into()
        }
    );
    assert_eq!(merged.routes["trash_file"].endpoint, "drive");
}

#[test]
fn a_namespaced_name_already_taken_keeps_the_first() {
    let merged = merge(vec![
        ("drive".into(), json!({"tools": [{"name": "search"}]})),
        (
            "docs".into(),
            json!({"tools": [{"name": "search"}, {"name": "drive_search"}]}),
        ),
    ]);
    assert_eq!(
        listed_names(&merged.listing),
        ["drive_search", "docs_search"]
    );
    assert_eq!(merged.routes["drive_search"].endpoint, "drive");
}

#[tokio::test]
async fn a_sandbox_lists_every_endpoints_tools_as_one_server() {
    let (service, endpoints) = fanned(Some(owner()));
    let token = SessionToken::new("token");
    let target = EgressTarget::McpServer(google());

    let initialized = service
        .proxy(
            &token,
            target.clone(),
            json_request(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
        )
        .await
        .unwrap();
    assert_eq!(
        body_json(initialized).await["result"]["capabilities"],
        json!({"tools": {}})
    );

    let listed = service
        .proxy(
            &token,
            target,
            json_request(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
        )
        .await
        .unwrap();
    let listed = body_json(listed).await;
    assert_eq!(
        listed_names(&listed["result"]),
        [
            "drive_search",
            "trash_file",
            "docs_search",
            "get_document",
            "append_rows"
        ]
    );
    assert_eq!(endpoints.listings(), 3);
    assert!(!service.forward.was_called(), "nothing is forwarded raw");
}

#[tokio::test]
async fn a_call_goes_to_the_endpoint_that_listed_its_tool() {
    let (service, endpoints) = fanned(Some(owner()));
    let token = SessionToken::new("token");

    for name in ["docs_search", "append_rows", "get_document"] {
        let answered = service
            .proxy(
                &token,
                EgressTarget::McpServer(google()),
                json_request(&tool_call(name)),
            )
            .await
            .unwrap();
        assert_eq!(body_json(answered).await["id"], 7);
    }

    assert_eq!(
        endpoints.calls(),
        [
            ("docs".to_owned(), "search".to_owned()),
            ("sheets".to_owned(), "append_rows".to_owned()),
            ("docs".to_owned(), "get_document".to_owned()),
        ]
    );
    assert_eq!(
        endpoints.listings(),
        3,
        "listed once, on the first call, then routed from memory"
    );
    assert!(service.approvals.held.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_drive_write_reached_through_the_integration_is_held_for_the_owner() {
    let (service, endpoints) = fanned(Some(owner()));
    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            json_request(&tool_call("trash_file")),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::IM_USED, "the hold answered");
    let held = service.approvals.held.lock().unwrap();
    let [(slug, _, call, _)] = held.as_slice() else {
        panic!("one call was held");
    };
    assert_eq!(
        (slug.as_str(), call.name.as_str()),
        ("google", "trash_file")
    );
    assert!(endpoints.calls().is_empty(), "nothing ran before approval");
}

/// A path naming the legacy product (`/mcp/google_drive`) reaches the
/// integration, so a Drive write through it is held the same way.
#[tokio::test]
async fn a_drive_write_under_the_legacy_slug_is_held_for_the_owner() {
    let (service, endpoints) = fanned(Some(owner()));
    let legacy = McpDestination::Connected(McpServerSlug::parse("google_drive").unwrap());
    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(legacy),
            json_request(&tool_call("trash_file")),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::IM_USED, "the hold answered");
    let held = service.approvals.held.lock().unwrap();
    let [(slug, _, call, _)] = held.as_slice() else {
        panic!("one call was held");
    };
    assert_eq!(
        (slug.as_str(), call.name.as_str()),
        ("google", "trash_file")
    );
    assert!(endpoints.calls().is_empty(), "nothing ran before approval");
}

#[tokio::test]
async fn another_endpoints_write_in_the_owners_turn_is_not_held() {
    let (service, endpoints) = fanned(Some(owner()));
    service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            json_request(&tool_call("append_rows")),
        )
        .await
        .unwrap();
    assert!(service.approvals.held.lock().unwrap().is_empty());
    assert_eq!(endpoints.calls().len(), 1);
}

#[tokio::test]
async fn a_tool_no_endpoint_lists_is_answered_without_running_anything() {
    let (service, endpoints) = fanned(Some(owner()));
    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            json_request(&tool_call("search")),
        )
        .await
        .unwrap();
    assert_eq!(body_json(response).await["result"]["isError"], true);
    assert!(endpoints.calls().is_empty());
}

#[tokio::test]
async fn the_event_stream_of_a_fanned_integration_is_refused() {
    let (service, _) = fanned(Some(owner()));
    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            request(Method::GET, &[]),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(!service.forward.was_called());
}

#[tokio::test]
async fn code_mode_lists_and_calls_across_endpoints_holding_a_drive_write() {
    let (service, endpoints) = fanned(Some(owner()));
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let listing = service
        .exchange_as(
            &grant,
            &owner(),
            &google(),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        )
        .await
        .unwrap();
    assert_eq!(listed_names(&listing).len(), 5);

    let result = service
        .exchange_as(
            &grant,
            &owner(),
            &google(),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"drive_search","arguments":{}}}),
        )
        .await
        .unwrap();
    assert_eq!(result["content"][0]["text"], "drive:search");

    let refused = service
        .exchange_as(
            &grant,
            &owner(),
            &google(),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"trash_file","arguments":{}}}),
        )
        .await
        .unwrap();
    assert_eq!(refused["isError"], true, "nobody approved it in time");
    let held = service.approvals.held_in_process.lock().unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].server_slug, "google");
    assert_eq!(
        endpoints.calls(),
        [("drive".to_owned(), "search".to_owned())]
    );
}

#[tokio::test]
async fn an_account_calls_across_its_integrations_endpoints() {
    let (service, endpoints) = fanned(None);
    let result = service
        .exchange_own(
            &owner(),
            &google(),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_document","arguments":{}}}),
        )
        .await
        .unwrap();
    assert_eq!(result["content"][0]["text"], "docs:get_document");
    assert_eq!(endpoints.listings(), 3);
}

fn list_tools() -> ProxyRequest {
    json_request(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
}

#[tokio::test]
async fn an_endpoint_whose_listing_fails_leaves_only_its_tools_out() {
    let (service, endpoints) = fanned_to(
        Some(owner()),
        Endpoints {
            failing_listings: vec!["drive"],
            ..Endpoints::default()
        },
    );
    let listed = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            list_tools(),
        )
        .await
        .unwrap();
    assert_eq!(
        listed_names(&body_json(listed).await["result"]),
        ["search", "get_document", "append_rows"],
        "Docs' search is the only one left, so it keeps its own name"
    );
    assert_eq!(endpoints.listings(), 3);
}

#[tokio::test]
async fn a_listing_fails_only_when_every_endpoints_does() {
    let (service, endpoints) = fanned_to(
        Some(owner()),
        Endpoints {
            failing_listings: vec!["drive", "docs", "sheets"],
            ..Endpoints::default()
        },
    );
    let listed = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            list_tools(),
        )
        .await;
    assert!(
        matches!(listed, Err(EgressError::Upstream(_))),
        "the endpoints' failure, not an empty listing"
    );
    assert_eq!(endpoints.listings(), 3);
}

/// A sandbox's `tools/call` of Sheets' `append_rows` when every call fails as
/// `failure`, answered as the JSON-RPC response it reads.
async fn failed_call(failure: Failure) -> (Value, Arc<Endpoints>) {
    let (service, endpoints) = fanned_to(
        Some(owner()),
        Endpoints {
            calls_fail: Some(failure),
            ..Endpoints::default()
        },
    );
    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(google()),
            json_request(&tool_call("append_rows")),
        )
        .await
        .unwrap();
    (body_json(response).await, endpoints)
}

#[tokio::test]
async fn a_rate_limited_call_says_so_and_is_not_retried() {
    let (answered, endpoints) = failed_call(Failure::RateLimited).await;
    assert_eq!(answered["id"], 7);
    assert_eq!(answered["result"]["isError"], true);
    assert_eq!(answered["result"]["content"][0]["text"], RATE_LIMITED);
    assert_eq!(
        endpoints.calls(),
        [("sheets".to_owned(), "append_rows".to_owned())],
        "sent once"
    );
}

#[tokio::test]
async fn a_failed_call_has_an_unknown_outcome_and_is_logged() {
    let logged = super::telemetry::closed_exchanges();
    let (answered, endpoints) = failed_call(Failure::Fails).await;
    assert_eq!(answered["id"], 7);
    assert_eq!(answered["result"]["isError"], true);
    assert_eq!(answered["result"]["content"][0]["text"], UNKNOWN_OUTCOME);
    assert_eq!(endpoints.calls().len(), 1, "sent once");
    assert!(
        logged
            .warnings
            .lock()
            .unwrap()
            .iter()
            .any(|message| message == "a fanned integration's call failed"),
        "the failure is logged"
    );
}

#[tokio::test(start_paused = true)]
async fn a_call_after_the_routes_expire_lists_again_first() {
    let (service, endpoints) = fanned(Some(owner()));
    let call = || async {
        let answered = service
            .proxy(
                &SessionToken::new("token"),
                EgressTarget::McpServer(google()),
                json_request(&tool_call("append_rows")),
            )
            .await
            .unwrap();
        assert_eq!(
            body_json(answered).await["result"]["content"][0]["text"],
            "sheets:append_rows"
        );
    };

    call().await;
    assert_eq!(endpoints.listings(), 3, "the first call lists");

    tokio::time::advance(ROUTES_TTL - std::time::Duration::from_secs(1)).await;
    call().await;
    assert_eq!(endpoints.listings(), 3, "routes still current");

    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    call().await;
    assert_eq!(endpoints.listings(), 6, "expired routes are listed again");
    assert_eq!(endpoints.calls().len(), 3);
}
