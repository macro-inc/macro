use super::*;
use crate::ports::ActorMcpTransport;
use serde_json::{Value, json};

#[derive(Default)]
struct ActorTransport(Mutex<Vec<Value>>);

#[async_trait::async_trait]
impl ActorMcpTransport for ActorTransport {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        request: Value,
    ) -> Result<Value, EgressError> {
        self.0.lock().unwrap().push(request.clone());
        if request["method"] == "tools/list" {
            Ok(
                json!({"tools":[{"name":"search","inputSchema":{"type":"object","properties":{"q":{"type":"string"}},"required":["q"]}}]}),
            )
        } else {
            Ok(json!({"content":[{"type":"text","text":"ok"}]}))
        }
    }
}

#[tokio::test]
async fn requester_credentials_are_used_and_actor_is_never_forwarded() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker.clone())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    let request = json_request(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"requester","q":"x"}}}"#,
    );
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("linear").unwrap(),
            )),
            request,
        )
        .await
        .unwrap();
    assert_eq!(
        body_json(response).await["result"]["content"][0]["text"],
        "ok"
    );
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        asker.to_string()
    );
    assert_eq!(
        transport.0.lock().unwrap()[0]["params"]["arguments"],
        json!({"q":"x"})
    );
    assert!(service.approvals.held.lock().unwrap().is_empty());
    assert!(!service.forward.was_called());
}

#[tokio::test]
async fn choosing_owner_still_holds_the_call_without_executing_it() {
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(
            MacroUserIdStr::try_from_email("asker@example.com").unwrap(),
        )),
        SpyCredentials::knowing(),
    )
    .with_actor_mcp(transport.clone());
    let request = json_request(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"owner","q":"x"}}}"#,
    );
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Macro),
            request,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::IM_USED);
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        owner().to_string()
    );
    assert_eq!(service.approvals.held.lock().unwrap().len(), 1);
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn missing_selection_and_missing_requester_never_resolve_credentials() {
    let transport = Arc::new(ActorTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    for arguments in [
        json!({}),
        json!({"acting_as":"requester"}),
        json!({"acting_as":"other@example.com"}),
    ] {
        let request = json_request(&json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":arguments}}).to_string());
        let response = service
            .proxy(
                &SessionToken::new("session"),
                EgressTarget::McpServer(McpDestination::Macro),
                request,
            )
            .await
            .unwrap();
        assert_eq!(body_json(response).await["result"]["isError"], true);
    }
    assert!(service.credentials.asked.lock().unwrap().is_empty());
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn missing_requester_connection_offers_connect_without_owner_fallback() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(asker.clone())),
        SpyCredentials::unconnected(),
    )
    .with_actor_mcp(transport.clone());
    let request = json_request(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"requester"}}}"#,
    );
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("linear").unwrap(),
            )),
            request,
        )
        .await
        .unwrap();
    let result = body_json(response).await;
    assert_eq!(result["result"]["isError"], true);
    assert!(
        result["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("<m-connect-app>")
    );
    assert_eq!(service.credentials.asked.lock().unwrap().len(), 1);
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        asker.to_string()
    );
    assert!(service.approvals.held.lock().unwrap().is_empty());
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn requester_app_nothing_serves_says_it_is_not_available_without_a_connect_button() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(asker.clone())),
        SpyCredentials::unavailable(),
    )
    .with_actor_mcp(transport.clone());
    let request = json_request(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"requester"}}}"#,
    );
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("linear").unwrap(),
            )),
            request,
        )
        .await
        .unwrap();
    let result = body_json(response).await;
    assert_eq!(result["result"]["isError"], true);
    let text = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("not available in Macro right now"), "{text}");
    assert!(!text.contains("m-connect-app"), "{text}");
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn deferred_mcp_catalog_requires_an_actor_without_changing_provider_arguments() {
    let transport = Arc::new(ActorTransport::default());
    let service =
        gated(prompted_by(Some(owner())), SpyCredentials::knowing()).with_actor_mcp(transport);
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Macro),
            json_request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
        )
        .await
        .unwrap();
    let result = body_json(response).await;
    assert_eq!(
        result["result"]["tools"][0]["inputSchema"]["required"],
        json!(["q", "acting_as"])
    );
}

struct TurnChanges(std::sync::atomic::AtomicUsize);

impl SessionAuthority for TurnChanges {
    async fn authorize(&self, _: &SessionToken) -> Result<SessionGrant, EgressError> {
        let StubSessions(Ok(mut grant)) = prompted_by(Some(asker())) else {
            unreachable!()
        };
        if self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            grant.prompter.as_mut().unwrap().action_id =
                agent_runtime_protocol_core::action::AgentActionId::from_uuid(
                    macro_uuid::Uuid::from_u128(1),
                );
        }
        Ok(grant)
    }

    async fn authorize_session(&self, _: AgentSessionId) -> Result<SessionGrant, EgressError> {
        self.authorize(&SessionToken::new("unused")).await
    }
}

struct Approve;
impl OwnerApprovals for Approve {
    async fn hold(&self, call: HeldCall) -> Result<ProxyResponse, EgressError> {
        (call.forward)(call.request).await
    }
    async fn withdraw(&self, _: AgentSessionId, _: &Value) -> Result<(), EgressError> {
        Ok(())
    }
    async fn hold_in_process(
        &self,
        _: crate::approval::InProcessCall,
    ) -> Result<agent_runtime_protocol_core::tool_approval::ToolApprovalStatus, EgressError> {
        Ok(agent_runtime_protocol_core::tool_approval::ToolApprovalStatus::Approved)
    }
}

#[tokio::test]
async fn an_owner_approval_cannot_execute_after_the_original_turn_is_superseded() {
    let service = EgressServiceImpl::new(
        TurnChanges(std::sync::atomic::AtomicUsize::new(0)),
        SpyCredentials::knowing(),
        SpyGithubTokens::default(),
        SpyForwarder::answering(&[]),
    )
    .with_owner_approvals(Approve)
    .with_actor_mcp(Arc::new(ActorTransport::default()));
    let response = service.proxy(&SessionToken::new("session"), EgressTarget::McpServer(McpDestination::Macro), json_request(r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"ListEmails","arguments":{"acting_as":"owner"}}}"#)).await.unwrap();
    assert_eq!(body_json(response).await["result"]["isError"], true);
    assert!(!service.forward.was_called());
}

/// Macro's own tools write as the agent the session row is bound to. A bot
/// the agent names in its arguments never reaches the credential.
#[tokio::test]
async fn macro_tools_are_attributed_to_the_sessions_agent_not_one_the_caller_names() {
    let StubSessions(Ok(mut grant)) = prompted_by(Some(asker())) else {
        unreachable!("granting grants");
    };
    grant.agent = BotId::TEST_B;
    let transport = Arc::new(ActorTransport::default());
    let service =
        gated(StubSessions(Ok(grant)), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let request = json_request(
        &json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"Comment","arguments":{
            "acting_as":"requester",
            "bot_id": BotId::TEST_A.to_string(),
            "agent_id": BotId::TEST_A.to_string(),
        }}})
        .to_string(),
    );

    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Macro),
            request,
        )
        .await
        .unwrap();

    assert_eq!(
        body_json(response).await["result"]["content"][0]["text"],
        "ok"
    );
    assert_eq!(*service.credentials.agents.lock().unwrap(), [BotId::TEST_B]);
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        asker().to_string()
    );
}

#[tokio::test]
async fn an_in_process_call_spends_the_settled_account_without_holding() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker.clone())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let result = service
        .exchange_as(
            &grant,
            &asker,
            &McpDestination::Connected(McpServerSlug::parse("linear").unwrap()),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"x"}}}),
        )
        .await
        .unwrap();

    assert_eq!(result, json!({"content":[{"type":"text","text":"ok"}]}));
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        asker.to_string()
    );
    assert_eq!(
        transport.0.lock().unwrap()[0]["params"]["arguments"],
        json!({"q":"x"})
    );
    assert!(service.approvals.held.lock().unwrap().is_empty());
    assert!(!service.forward.was_called());
}

#[tokio::test]
async fn an_in_process_listing_reads_the_owner_catalog_and_an_unconnected_call_offers_connect() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(asker.clone())),
        SpyCredentials::unconnected(),
    )
    .with_actor_mcp(transport.clone());
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();
    let linear = McpDestination::Connected(McpServerSlug::parse("linear").unwrap());

    let listing = service
        .exchange_as(
            &grant,
            &asker,
            &linear,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        )
        .await
        .unwrap();
    let call = service
        .exchange_as(
            &grant,
            &asker,
            &linear,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{}}}),
        )
        .await
        .unwrap();

    // Unconnected for the owner too, so the listing is the connect tool.
    assert_eq!(listing["tools"][0]["name"], crate::model::CONNECT_TOOL_NAME);
    assert_eq!(call["isError"], true);
    assert!(
        call["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("<m-connect-app>")
    );
    let asked = service.credentials.asked.lock().unwrap();
    assert_eq!(asked[0].0, owner().to_string());
    assert_eq!(asked[1].0, asker.to_string());
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_in_process_exchange_never_reaches_macro_or_preview() {
    let transport = Arc::new(ActorTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    for destination in [McpDestination::Macro, McpDestination::Preview] {
        let refused = service
            .exchange_as(
                &grant,
                &owner(),
                &destination,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
            )
            .await;
        assert!(matches!(refused, Err(EgressError::Unroutable(_))));
    }
    assert!(service.credentials.asked.lock().unwrap().is_empty());
    assert!(transport.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_in_process_owner_call_in_the_owners_turn_is_not_held() {
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(owner())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let result = service
        .exchange_as(
            &grant,
            &owner(),
            &McpDestination::Connected(McpServerSlug::parse("linear").unwrap()),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"x"}}}),
        )
        .await
        .unwrap();

    assert_eq!(result, json!({"content":[{"type":"text","text":"ok"}]}));
    assert!(service.approvals.held_in_process.lock().unwrap().is_empty());
    assert_eq!(transport.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_in_process_drive_write_in_the_owners_turn_runs_only_once_they_approve() {
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(owner())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();
    let drive = McpDestination::Connected(McpServerSlug::parse("google_drive").unwrap());
    let call = |name: &str| json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":{"fileId":"f"}}});

    let refused = service
        .exchange_as(&grant, &owner(), &drive, call("update_file"))
        .await
        .unwrap();
    assert_eq!(refused["isError"], true, "nobody approved it in time");
    assert!(
        transport.0.lock().unwrap().is_empty(),
        "nothing reached Drive"
    );

    *service.approvals.answer.lock().unwrap() =
        Some(agent_runtime_protocol_core::tool_approval::ToolApprovalStatus::Approved);
    service
        .exchange_as(&grant, &owner(), &drive, call("update_file"))
        .await
        .unwrap();
    service
        .exchange_as(&grant, &owner(), &drive, call("read_file_content"))
        .await
        .unwrap();

    let held = service.approvals.held_in_process.lock().unwrap();
    assert_eq!(held.len(), 2, "both writes asked, the read did not");
    assert!(held.iter().all(|call| call.tool_name == "update_file"));
    assert_eq!(held[0].prompter.acting_user(), Some(&owner()));
    assert_eq!(transport.0.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn an_in_process_owner_call_in_someone_elses_turn_runs_once_the_owner_approves() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker.clone())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    *service.approvals.answer.lock().unwrap() =
        Some(agent_runtime_protocol_core::tool_approval::ToolApprovalStatus::Approved);
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let result = service
        .exchange_as(
            &grant,
            &owner(),
            &McpDestination::Connected(McpServerSlug::parse("linear").unwrap()),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"x"}}}),
        )
        .await
        .unwrap();

    assert_eq!(result, json!({"content":[{"type":"text","text":"ok"}]}));
    let held = service.approvals.held_in_process.lock().unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].server_slug, "linear");
    assert_eq!(held[0].tool_name, "search");
    assert_eq!(held[0].arguments, json!({"q":"x"}));
    assert_eq!(held[0].owner, owner());
    assert_eq!(held[0].prompter.acting_user(), Some(&asker));
    assert_eq!(transport.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_in_process_owner_call_the_owner_declines_never_runs() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker)), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    *service.approvals.answer.lock().unwrap() =
        Some(agent_runtime_protocol_core::tool_approval::ToolApprovalStatus::Denied);
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let result = service
        .exchange_as(
            &grant,
            &owner(),
            &McpDestination::Connected(McpServerSlug::parse("linear").unwrap()),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"x"}}}),
        )
        .await
        .unwrap();

    assert_eq!(result["isError"], true);
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("declined this call")
    );
    assert_eq!(service.approvals.held_in_process.lock().unwrap().len(), 1);
    assert!(transport.0.lock().unwrap().is_empty());
}

/// Refuses every call the way an upstream under a burst does.
struct RateLimitedTransport;

#[async_trait::async_trait]
impl ActorMcpTransport for RateLimitedTransport {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        _: Value,
    ) -> Result<Value, EgressError> {
        Err(EgressError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(1)),
        })
    }
}

#[tokio::test]
async fn an_in_process_call_the_upstream_rate_limited_is_an_error_not_a_tool_result() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let service = gated(prompted_by(Some(asker.clone())), SpyCredentials::knowing())
        .with_actor_mcp(Arc::new(RateLimitedTransport));
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

    let result = service
        .exchange_as(
            &grant,
            &asker,
            &McpDestination::Connected(McpServerSlug::parse("github").unwrap()),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{}}}),
        )
        .await;

    match result {
        Err(EgressError::RateLimited { retry_after }) => {
            assert_eq!(retry_after, Some(std::time::Duration::from_secs(1)));
        }
        other => panic!("expected a rate limit, got {other:?}"),
    }
}

/// On the actor path, a tool call to an app the agent was not given answers
/// with a tool result saying so, and nothing reaches an upstream; a listing
/// of it is refused outright.
#[tokio::test]
async fn an_app_outside_the_agents_selection_is_refused_on_the_actor_path() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(asker.clone())),
        SpyCredentials::out_of_scope(),
    )
    .with_actor_mcp(transport.clone());
    let linear = || {
        EgressTarget::McpServer(McpDestination::Connected(
            McpServerSlug::parse("linear").unwrap(),
        ))
    };

    let call = service
        .proxy(
            &SessionToken::new("session"),
            linear(),
            json_request(
                r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"requester"}}}"#,
            ),
        )
        .await
        .unwrap();
    let call = body_json(call).await;
    assert_eq!(call["result"]["isError"], true);
    let text = call["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("This agent was not given"), "{text}");

    let listing = service
        .proxy(
            &SessionToken::new("session"),
            linear(),
            json_request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
        )
        .await
        .expect_err("refused");
    assert!(matches!(listing, EgressError::OutOfScope), "{listing:?}");

    assert!(transport.0.lock().unwrap().is_empty());
    assert!(!service.forward.was_called());
}

/// An app nobody has connected whose upstream addresses the owner anyway
/// lists its real tools through the actor transport, and a call of one is
/// answered with how to connect, never sent.
#[tokio::test]
async fn an_addressable_unconnected_app_lists_real_tools_and_refuses_a_call() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(
        prompted_by(Some(asker.clone())),
        SpyCredentials::addressable(),
    )
    .with_actor_mcp(transport.clone());
    let linear = || {
        EgressTarget::McpServer(McpDestination::Connected(
            McpServerSlug::parse("linear").unwrap(),
        ))
    };

    let listing = service
        .proxy(
            &SessionToken::new("session"),
            linear(),
            json_request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
        )
        .await
        .unwrap();
    let call = service
        .proxy(
            &SessionToken::new("session"),
            linear(),
            json_request(
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"acting_as":"requester","q":"x"}}}"#,
            ),
        )
        .await
        .unwrap();

    assert_eq!(
        body_json(listing).await["result"]["tools"][0]["name"],
        "search"
    );
    let call = body_json(call).await;
    assert_eq!(call["result"]["isError"], true);
    assert!(
        call["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("<m-connect-app>")
    );
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["method"], "tools/list");
    assert!(!service.forward.was_called());
}

/// The connect tool, listed before the owner connected the app, is answered
/// locally on the actor path too, once the app is connected: the app's
/// server has no such tool.
#[tokio::test]
async fn the_connect_tool_is_answered_locally_on_the_actor_path_once_connected() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker.clone())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    let linear = McpDestination::Connected(McpServerSlug::parse("linear").unwrap());
    let connect_tool = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": crate::model::CONNECT_TOOL_NAME,
            "arguments": {"acting_as": "requester"},
        },
    });

    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(linear.clone()),
            json_request(&connect_tool.to_string()),
        )
        .await
        .unwrap();
    let grant = service.session_grant(AgentSessionId::new()).await.unwrap();
    let in_process = service
        .exchange_as(&grant, &asker, &linear, connect_tool.clone())
        .await
        .unwrap();

    let response = body_json(response).await;
    assert_eq!(response["id"], 5);
    for result in [&response["result"], &in_process] {
        assert_eq!(result["isError"], true);
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("is connected now")
        );
    }
    assert!(transport.0.lock().unwrap().is_empty());
    assert!(!service.forward.was_called());
}

/// The program the `ExecuteCode` calls below run.
const PROGRAM: &str =
    "export async function main(_context: CodeContext) { return { data: { sum: 2 + 3 } }; }";

/// A Macro `ExecuteCode` call carrying `turn_id`, as every prompt tells the
/// model to send it.
fn execute_code(turn: impl Into<serde_json::Value>) -> ProxyRequest {
    json_request(
        &json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"ExecuteCode","arguments":{
            "acting_as": "requester",
            "turn_id": turn.into(),
            "source": PROGRAM,
        }}})
        .to_string(),
    )
}

/// The active turn of a grant `prompted_by` built.
fn active_turn(sessions: &StubSessions) -> String {
    let StubSessions(Ok(grant)) = sessions else {
        unreachable!("granting grants");
    };
    grant
        .prompter
        .as_ref()
        .map(|prompter| prompter.action_id.to_string())
        .expect("a prompted turn")
}

/// Macro's own `ExecuteCode` takes no `turn_id` and refuses unknown fields.
/// The active turn is dropped before the call goes on, in someone else's
/// turn (the actor's exchange) and in the owner's own (forwarded), where it
/// is sent in upper case: it is compared as a UUID.
#[tokio::test]
async fn macro_execute_code_runs_without_the_active_turn_it_was_sent() {
    let sessions = prompted_by(Some(asker()));
    let turn = active_turn(&sessions);
    let transport = Arc::new(ActorTransport::default());
    let service = gated(sessions, SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Macro),
            execute_code(turn.as_str()),
        )
        .await
        .unwrap();
    assert_eq!(
        body_json(response).await["result"]["content"][0]["text"],
        "ok"
    );
    assert_eq!(
        transport.0.lock().unwrap()[0]["params"]["arguments"],
        json!({"source": PROGRAM})
    );

    let sessions = prompted_by(Some(owner()));
    let turn = active_turn(&sessions);
    let service = gated(sessions, SpyCredentials::knowing())
        .with_actor_mcp(Arc::new(ActorTransport::default()));
    let response = service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Macro),
            execute_code(turn.to_uppercase()),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        service.forward.forwarded_json()["params"]["arguments"],
        json!({"source": PROGRAM})
    );
}

/// A turn other than the active one is refused as the session server
/// refuses it: no credential, no exchange, nothing forwarded.
#[tokio::test]
async fn macro_execute_code_for_a_turn_that_is_not_active_never_runs() {
    let stale = agent_runtime_protocol_core::action::AgentActionId::mint().to_string();
    for (sessions, turn) in [
        (prompted_by(Some(asker())), json!(stale)),
        (prompted_by(Some(owner())), json!("not a turn")),
        (prompted_by(Some(owner())), json!(7)),
        (StubSessions::granting_with(selected(&[])), json!(stale)),
    ] {
        let transport = Arc::new(ActorTransport::default());
        let service = gated(sessions, SpyCredentials::knowing()).with_actor_mcp(transport.clone());
        let response = service
            .proxy(
                &SessionToken::new("session"),
                EgressTarget::McpServer(McpDestination::Macro),
                execute_code(turn),
            )
            .await
            .unwrap();
        let result = &body_json(response).await["result"];
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["content"][0]["text"],
            crate::service::actor::STALE_TURN
        );
        assert!(service.credentials.asked.lock().unwrap().is_empty());
        assert!(transport.0.lock().unwrap().is_empty());
        assert!(!service.forward.was_called());
    }
}

/// Only Macro's own `ExecuteCode` is rewritten: a connected app's tool of
/// that name keeps every argument but the actor.
#[tokio::test]
async fn a_connected_apps_execute_code_keeps_its_turn_id() {
    let transport = Arc::new(ActorTransport::default());
    let service = gated(prompted_by(Some(asker())), SpyCredentials::knowing())
        .with_actor_mcp(transport.clone());
    service
        .proxy(
            &SessionToken::new("session"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("linear").unwrap(),
            )),
            execute_code("their own field"),
        )
        .await
        .unwrap();
    assert_eq!(
        transport.0.lock().unwrap()[0]["params"]["arguments"]["turn_id"],
        "their own field"
    );
}

/// Fails every call the way an unreachable upstream does.
struct UnreachableTransport;

#[async_trait::async_trait]
impl ActorMcpTransport for UnreachableTransport {
    async fn exchange(
        &self,
        _: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        _: Value,
    ) -> Result<Value, EgressError> {
        Err(EgressError::Upstream(rootcause::report!(
            "connection refused"
        )))
    }
}

/// An in-process call whose upstream fails tells the upstream's source, so
/// a cached session (Nango's) is dropped; a rate limit is the upstream
/// working, and tells it nothing.
#[tokio::test]
async fn an_in_process_call_that_fails_upstream_tells_its_source() {
    let asker = MacroUserIdStr::try_from_email("asker@example.com").unwrap();
    let call = || json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{}}});
    let github = McpDestination::Connected(McpServerSlug::parse("github").unwrap());
    let mut reports = Vec::new();
    for transport in [
        Arc::new(UnreachableTransport) as Arc<dyn ActorMcpTransport>,
        Arc::new(RateLimitedTransport),
    ] {
        let reported = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&reported);
        let credentials = SpyCredentials {
            on_failure: Some(integrations_core::models::UpstreamFailed::new(move || {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })),
            ..SpyCredentials::knowing()
        };
        let service =
            gated(prompted_by(Some(asker.clone())), credentials).with_actor_mcp(transport);
        let grant = service.session_grant(AgentSessionId::new()).await.unwrap();

        let _ = service.exchange_as(&grant, &asker, &github, call()).await;

        reports.push(reported.load(std::sync::atomic::Ordering::SeqCst));
    }

    assert_eq!(reports, [1, 0]);
}
