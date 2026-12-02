//! Each exchange with a connected app's server is one outbound span with what
//! a reader needs to explain a slow or failed call, and nothing of its content.

use super::*;
use crate::domain::ports::ActorMcpTransport;
use crate::test_spans::{self, Fields};
use serde_json::{Value, json};

/// How the upstream answers a call.
#[derive(Clone)]
enum Answer {
    Result(Value),
    Fails,
    RateLimited,
}

struct AnsweringTransport(Answer);

#[async_trait::async_trait]
impl ActorMcpTransport for AnsweringTransport {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        _: Value,
    ) -> Result<Value, EgressError> {
        match self.0.clone() {
            Answer::Result(value) => Ok(value),
            Answer::Fails => Err(EgressError::Upstream(rootcause::report!(
                "HTTP 502 Bad Gateway"
            ))),
            Answer::RateLimited => Err(EgressError::RateLimited {
                retry_after: Some(std::time::Duration::from_secs(1)),
            }),
        }
    }
}

async fn exchange(answer: Answer, destination: McpDestination) -> Fields {
    test_spans::install();
    let service = gated(prompted_by(Some(owner())), SpyCredentials::knowing())
        .with_actor_mcp(Arc::new(AnsweringTransport(answer)));
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();
    let _ = service
        .exchange_as(
            &grant,
            &owner(),
            &destination,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"secret words"}}}),
        )
        .await;
    let session = grant.session.to_string();
    let mut closed: Vec<Fields> = test_spans::spans()
        .into_iter()
        .filter(|span| {
            span.name == "connected_app.mcp_exchange"
                && span.closed
                && span.fields.get("agent_session_id") == Some(&session)
        })
        .map(|span| span.fields)
        .collect();
    assert_eq!(closed.len(), 1, "one span per exchange: {closed:?}");
    closed.remove(0)
}

#[tokio::test]
async fn an_exchange_records_where_it_went_how_big_and_how_it_ended() {
    let linear = McpDestination::Connected(McpServerSlug::parse("linear").unwrap());
    let ok = exchange(
        Answer::Result(json!({"content":[{"type":"text","text":"ok"}]})),
        linear.clone(),
    )
    .await;
    assert_eq!(ok["otel.kind"], "client");
    assert_eq!(ok["server.address"], "mcp.example.com");
    assert_eq!(ok["app.kind"], "connected");
    assert_eq!(ok["app.key"], "linear");
    assert_eq!(ok["mcp.method"], "tools/call");
    assert_eq!(ok["mcp.outcome"], "ok");
    assert_ne!(ok["mcp.request_bytes"], "0");
    assert_ne!(ok["mcp.response_bytes"], "0");
    assert!(
        ok.values().all(|value| !value.contains("secret words")),
        "no arguments on the span: {ok:?}"
    );

    let refused = exchange(
        Answer::Result(json!({"content":[{"type":"text","text":"no"}],"isError":true})),
        linear.clone(),
    )
    .await;
    assert_eq!(refused["mcp.outcome"], "tool_error");

    let failed = exchange(Answer::Fails, linear.clone()).await;
    assert_eq!(failed["mcp.outcome"], "upstream_error");
    assert_eq!(failed["otel.status_code"], "ERROR");

    let paced = exchange(Answer::RateLimited, linear).await;
    assert_eq!(paced["mcp.outcome"], "rate_limited");
    assert_eq!(paced["otel.status_code"], "ERROR");

    let key = CustomMcpServerKey::parse("c491e4f2db62532ac6bc94f43fb214cf").unwrap();
    let custom = exchange(
        Answer::Result(json!({"content":[]})),
        McpDestination::Custom(key),
    )
    .await;
    assert_eq!(custom["app.kind"], "custom");
    assert_eq!(custom["app.key"], "c491e4f2db62532ac6bc94f43fb214cf");
}
