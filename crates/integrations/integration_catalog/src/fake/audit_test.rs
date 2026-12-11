//! Every call through the services is recorded once, with who served it,
//! and the record holds no email, credential or body.

use super::*;
use ai_toolset::ToolSet;
use integrations_core::models::{ApiRequest, McpHandle};
use integrations_core::served::{Actor, CallStatus, Endpoint};
use integrations_core::service::{ApiConnectionsService, McpConnectionsService};
use mcp_toolset::McpServer;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

/// What a record must never hold: the owner's email, the body or query
/// sent, the body answered, a credential.
fn assert_holds_nothing_private(call: &integrations_core::served::ServedCall) {
    let text = format!("{call:?}");
    for private in [
        "owner@example.com",
        "secret-query",
        "secret-answer",
        "fake-token",
    ] {
        assert!(!text.contains(private), "{private} in {text}");
    }
}

#[tokio::test]
async fn one_api_call_is_one_record_of_who_served_it() {
    let owner = user();
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &owner,
            FakeConnection::app("google_drive")
                .answering(http::StatusCode::CREATED, "secret-answer"),
        );
    let connectors = fake.build();
    let handle = connectors
        .connection(
            &owner,
            &app("google_drive"),
            Actor::Import {
                job: "import-1".to_owned(),
            },
        )
        .await
        .unwrap()
        .unwrap();

    connectors
        .call(
            &handle,
            ApiRequest {
                method: http::Method::POST,
                url: "https://www.googleapis.com/drive/v3/files/abc?q=secret-query".to_owned(),
                headers: http::HeaderMap::new(),
                body: Some(serde_json::json!({"q": "secret-query"})),
            },
        )
        .await
        .unwrap();

    let calls = fake.audited_calls();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.owner, integrations_core::served::OwnerRef::of(&owner));
    assert_eq!(
        call.actor,
        Actor::Import {
            job: "import-1".to_owned()
        }
    );
    assert_eq!(call.integration, Some(app("google_drive")));
    assert_eq!(call.endpoint, Endpoint::Api);
    assert_eq!(call.by.source, crate::fake::HOSTED);
    assert_eq!(call.by.app.as_str(), "google_drive");
    assert_eq!(call.method, "POST");
    assert_eq!(call.path, "/drive/{}/{}/{}");
    assert_eq!(call.status, CallStatus::Http(201));
    assert_holds_nothing_private(call);
}

#[tokio::test]
async fn a_failed_api_call_is_recorded_too() {
    let owner = user();
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &owner,
            FakeConnection::app("google_drive").downloading_no_bytes(),
        );
    let connectors = fake.build();
    let handle = connectors
        .connection(&owner, &app("google_drive"), Actor::User)
        .await
        .unwrap()
        .unwrap();

    let refused = connectors
        .call_bytes(
            &handle,
            ApiRequest {
                method: http::Method::GET,
                url: "https://www.googleapis.com/drive/v3/files/abc".to_owned(),
                headers: http::HeaderMap::new(),
                body: None,
            },
            1024,
        )
        .await;

    assert!(refused.is_err());
    let calls = fake.audited_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].status, CallStatus::Failed);
    assert_eq!(calls[0].actor, Actor::User);
}

#[tokio::test]
async fn each_tool_call_through_a_toolset_is_one_record() {
    let owner = user();
    let fake = FakeConnectors::new()
        .with_catalog_app("notion")
        .with_connection(
            &owner,
            FakeConnection::app("notion")
                .named("Notion")
                .with_tools(&["search"]),
        );
    let connectors = fake.build();
    let connections = connectors.connections(&owner, Actor::User).await.unwrap();
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    let tools = connectors.toolset(&handles).await;

    for _ in 0..2 {
        ToolSet::<()>::dispatch_tool_call(
            &tools,
            (),
            ai_toolset::RequestContext::new(owner.clone()),
            "mcp__Notion__search",
            &serde_json::json!({"query": "secret-query"}),
        )
        .await
        .unwrap()
        .unwrap();
    }
    // A tool no server has reached nobody.
    let _ = ToolSet::<()>::dispatch_tool_call(
        &tools,
        (),
        ai_toolset::RequestContext::new(owner.clone()),
        "mcp__Notion__missing",
        &serde_json::json!({}),
    )
    .await;

    let calls = fake.audited_calls();
    assert_eq!(calls.len(), 2);
    let call = &calls[0];
    assert_eq!(call.actor, Actor::User);
    assert_eq!(call.integration, Some(app("notion")));
    assert_eq!(call.endpoint, Endpoint::Mcp);
    assert_eq!(call.method, "tools/call");
    assert_eq!(call.path, "search");
    assert_eq!(call.status, CallStatus::Ok);
    assert_eq!(call.by.app.as_str(), "notion");
    assert_holds_nothing_private(call);
}

/// Two servers registered under one name: each tool call is recorded as
/// served by the server that answered it.
#[tokio::test]
async fn a_tool_call_is_recorded_for_its_own_server_when_two_share_a_name() {
    let owner = user();
    let fake = FakeConnectors::new()
        .with_catalog_app("notion")
        .with_catalog_app("linear")
        .with_connection(
            &owner,
            FakeConnection::app("notion")
                .named("Work")
                .with_tools(&["search"]),
        )
        .with_connection(
            &owner,
            FakeConnection::app("linear")
                .named("Work")
                .with_tools(&["issues"]),
        );
    let connectors = fake.build();
    let connections = connectors.connections(&owner, Actor::User).await.unwrap();
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    let tools = connectors.toolset(&handles).await;

    for tool in ["mcp__Work__search", "mcp__Work__issues"] {
        ToolSet::<()>::dispatch_tool_call(
            &tools,
            (),
            ai_toolset::RequestContext::new(owner.clone()),
            tool,
            &serde_json::json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    }

    let calls = fake.audited_calls();
    let served: Vec<(&str, Option<&str>)> = calls
        .iter()
        .map(|call| {
            (
                call.path.as_str(),
                call.integration.as_ref().map(|app| app.as_str()),
            )
        })
        .collect();
    assert_eq!(
        served,
        [("search", Some("notion")), ("issues", Some("linear"))]
    );
}
