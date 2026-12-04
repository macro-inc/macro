use super::*;
use crate::domain::model::OwnCaller;
use crate::domain::ports::ActorMcpTransport;
use serde_json::{Value, json};

/// Records each exchange's caller and request, and answers a listing with
/// one tool and a call with `ok`.
#[derive(Default)]
struct RecordingTransport(Mutex<Vec<(McpCaller, Value)>>);

#[async_trait::async_trait]
impl ActorMcpTransport for RecordingTransport {
    async fn exchange(
        &self,
        caller: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        request: Value,
    ) -> Result<Value, EgressError> {
        self.0.lock().unwrap().push((caller, request.clone()));
        if request["method"] == "tools/list" {
            Ok(json!({"tools":[{"name":"search","inputSchema":{"type":"object"}}]}))
        } else {
            Ok(json!({"content":[{"type":"text","text":"ok"}]}))
        }
    }
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("teammate@agents.macro.invalid").unwrap()
}

fn linear() -> McpDestination {
    McpDestination::Connected(McpServerSlug::parse("linear").unwrap())
}

fn call() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"x"}}})
}

#[tokio::test]
async fn an_account_calls_its_own_app_across_everything_it_connected() {
    let transport = Arc::new(RecordingTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());

    let result = service
        .exchange_own(&agent(), OwnCaller::Account, &linear(), call())
        .await
        .unwrap();

    assert_eq!(result, json!({"content":[{"type":"text","text":"ok"}]}));
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        agent().to_string()
    );
    assert_eq!(
        service.credentials.selections.lock().unwrap()[0],
        Selection::All
    );
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent[0].0, McpCaller::Account);
    assert_eq!(sent[0].1["params"]["arguments"], json!({"q":"x"}));
    assert!(service.approvals.held.lock().unwrap().is_empty());
    assert!(!service.forward.was_called());
}

#[tokio::test]
async fn an_artifact_page_calls_as_its_own_caller_in_the_viewers_account() {
    let transport = Arc::new(RecordingTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let artifact = uuid::Uuid::from_u128(7);

    service
        .exchange_own(&agent(), OwnCaller::Artifact(artifact), &linear(), call())
        .await
        .unwrap();

    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        agent().to_string()
    );
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent[0].0, McpCaller::Artifact { artifact });
}

#[tokio::test]
async fn an_account_lists_a_connect_tool_and_is_refused_a_call_for_an_app_it_has_not_connected() {
    let transport = Arc::new(RecordingTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::unconnected()).with_actor_mcp(transport.clone());

    let listing = service
        .exchange_own(
            &agent(),
            OwnCaller::Account,
            &linear(),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        )
        .await
        .unwrap();
    let refused = service
        .exchange_own(&agent(), OwnCaller::Account, &linear(), call())
        .await
        .unwrap();

    assert_eq!(
        listing["tools"][0]["name"],
        crate::domain::model::CONNECT_TOOL_NAME
    );
    assert_eq!(refused["isError"], true);
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_account_never_reaches_macro_or_preview() {
    let transport = Arc::new(RecordingTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());

    for destination in [McpDestination::Macro, McpDestination::Preview] {
        let refused = service
            .exchange_own(
                &agent(),
                OwnCaller::Account,
                &destination,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
            )
            .await;
        assert!(matches!(refused, Err(EgressError::Unroutable(_))));
    }
    assert!(service.credentials.asked.lock().unwrap().is_empty());
    assert!(transport.0.lock().unwrap().is_empty());
}

/// Refuses every call the way an upstream under a burst does.
struct RateLimited;

#[async_trait::async_trait]
impl ActorMcpTransport for RateLimited {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        _: Value,
    ) -> Result<Value, EgressError> {
        Err(EgressError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(2)),
        })
    }
}

#[tokio::test]
async fn an_accounts_rate_limited_call_is_an_error_for_the_caller_to_pace() {
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(Arc::new(RateLimited));

    let result = service
        .exchange_own(&agent(), OwnCaller::Account, &linear(), call())
        .await;

    match result {
        Err(EgressError::RateLimited { retry_after }) => {
            assert_eq!(retry_after, Some(std::time::Duration::from_secs(2)));
        }
        other => panic!("expected a rate limit, got {other:?}"),
    }
}
