//! A session that binds again on a runtime whose agent still runs keeps the
//! credential that agent holds, when it is still the session's.

use super::*;
use agent_client_protocol::schema::v1::LoadSessionResponse;
use agent_egress::domain::model::SessionToken;
use agent_runtime_protocol::domain::credential::{
    RuntimeCredentialStaleNotification, SESSION_CREDENTIAL_METHOD,
};
use serde_json::json;

/// An initialize answer for a runtime that loads sessions and, when
/// `presents` is set, answers `_session/credential`.
fn initialized(presents: bool) -> InitializeResponse {
    let mut capabilities = json!({"loadSession": true});
    if presents {
        capabilities["_meta"] = json!({"macro.dev/sessionCredential": true});
    }
    serde_json::from_value(json!({
        "protocolVersion": PROTOCOL_VERSION,
        "agentCapabilities": capabilities,
    }))
    .expect("a valid initialize answer")
}

/// Open an external session and run its first prompt on `runtime`, whose
/// agent initializes as [`initialized`] says.
async fn first_prompt(
    service: &TestHarness,
    runtimes: &Arc<RuntimeRegistry<ContainerSender>>,
    runtime: &ContainerMock,
    presents: bool,
) -> AgentSessionId {
    let session = service
        .open_external_session(open_external_request("/srv/agent"))
        .await
        .unwrap();
    runtimes.attach(harness_for_bot(session.bot_id), runtime.clone());
    let drive = async {
        let agent = runtime.agent();
        while agent.received_requests().is_empty() {
            runtime.sends_ready();
            tokio::task::yield_now().await;
        }
        agent.completes_initialize(initialized(presents));
        agent.wait_for_requests(2).await;
        agent.opens_session(NewSessionResponse::new("acp-test"));
        agent.completes_prompt().await;
    };
    let (result, ()) = tokio::join!(prompt(service, session.id, "first"), drive);
    result.expect("the first prompt runs");
    session.id
}

/// The id of the first request named `method` the agent received.
async fn requested(agent: &FakeAgent, method: &str) -> RequestId {
    loop {
        let found = agent
            .received_frames()
            .into_iter()
            .find_map(|frame| match frame {
                RawJsonRpcMessage::Request(request) if &*request.method == method => {
                    Some(request.id)
                }
                _ => None,
            });
        if let Some(id) = found {
            return id;
        }
        tokio::task::yield_now().await;
    }
}

/// The `Authorization` the `session/load` the agent received hands its MCP
/// servers.
fn loaded_authorization(agent: &FakeAgent) -> String {
    agent
        .received_requests()
        .into_iter()
        .find_map(|request| match request {
            ClientRequest::LoadSessionRequest(load) => {
                load.mcp_servers
                    .into_iter()
                    .find_map(|server| match server {
                        agent_client_protocol::schema::v1::McpServer::Http(http) => http
                            .headers
                            .into_iter()
                            .find(|header| header.name == "Authorization")
                            .map(|header| header.value),
                        _ => None,
                    })
            }
            _ => None,
        })
        .expect("the session was loaded with Macro's MCP servers")
}

/// Release the session's actor, then prompt it again: it binds on the same
/// connection, answering `_session/credential` with `token` when asked.
async fn rebind(
    service: &TestHarness,
    runtime: &ContainerMock,
    session: AgentSessionId,
    token: Option<&str>,
) {
    service.inner.sessions.close_session(session).await.unwrap();
    let drive = async {
        let agent = runtime.agent();
        if let Some(token) = token {
            let id = requested(&agent, SESSION_CREDENTIAL_METHOD).await;
            agent.sends_raw(RawJsonRpcMessage::response(id, Ok(json!({"token": token}))));
        }
        requested(&agent, "session/load").await;
        agent.loads_session(LoadSessionResponse::new());
        agent.completes_prompt().await;
    };
    let (result, ()) = tokio::join!(prompt(service, session, "again"), drive);
    result.expect("the prompt after the rebind runs");
}

#[tokio::test]
async fn a_rebind_keeps_the_credential_the_running_agent_holds() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let runtime = ContainerMock::default();
    let session = first_prompt(&service, &runtimes, &runtime, true).await;
    let kept = SessionToken::new("kept-token");
    repo.set_egress_token_hash(session, &kept.hash())
        .await
        .unwrap();

    rebind(&service, &runtime, session, Some(kept.as_str())).await;

    assert_eq!(
        service.inner.egress.provisioned().len(),
        1,
        "only the first bind minted a credential"
    );
    assert_eq!(
        repo.egress_token_hash(session).await.unwrap(),
        Some(kept.hash()),
        "the stored credential is untouched"
    );
    assert_eq!(loaded_authorization(&runtime.agent()), "Bearer kept-token");
}

#[tokio::test]
async fn a_credential_the_session_no_longer_has_is_replaced() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let runtime = ContainerMock::default();
    let session = first_prompt(&service, &runtimes, &runtime, true).await;

    rebind(&service, &runtime, session, Some("someone-elses-token")).await;

    assert_eq!(service.inner.egress.provisioned().len(), 2);
    assert_eq!(
        repo.egress_token_hash(session).await.unwrap().as_deref(),
        Some("test-token-hash")
    );
    assert_eq!(
        loaded_authorization(&runtime.agent()),
        "Bearer test-session-token"
    );
}

#[tokio::test]
async fn a_runtime_that_does_not_present_credentials_is_never_asked() {
    let (service, _repo, _containers, _announcer, runtimes) = harness();
    let runtime = ContainerMock::default();
    let session = first_prompt(&service, &runtimes, &runtime, false).await;

    rebind(&service, &runtime, session, None).await;

    assert_eq!(service.inner.egress.provisioned().len(), 2);
    assert!(
        !runtime
            .agent()
            .received_frames()
            .iter()
            .any(|frame| matches!(
                frame,
                RawJsonRpcMessage::Request(request) if &*request.method == SESSION_CREDENTIAL_METHOD
            ))
    );
}

#[tokio::test]
async fn a_reported_stale_credential_is_recorded_until_a_fresh_bind() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let runtime = ContainerMock::default();
    let session = first_prompt(&service, &runtimes, &runtime, true).await;

    runtime
        .agent()
        .sends_notification(RuntimeCredentialStaleNotification {
            session_id: SessionId::new("acp-test"),
            stale: true,
        });
    while !repo.get(session).await.unwrap().runtime_credential_stale {
        tokio::task::yield_now().await;
    }

    // A fresh credential is minted on the next bind: what the runtime said
    // about the one before no longer holds.
    rebind(&service, &runtime, session, Some("someone-elses-token")).await;
    assert!(!repo.get(session).await.unwrap().runtime_credential_stale);
}

#[tokio::test]
async fn a_reconnect_on_a_fresh_connection_keeps_the_credential_without_waiting_for_session_list() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let first = ContainerMock::default();
    let session = first_prompt(&service, &runtimes, &first, true).await;
    let bot_id = repo.get(session).await.unwrap().bot_id;
    let kept = SessionToken::new("kept-token");
    repo.set_egress_token_hash(session, &kept.hash())
        .await
        .unwrap();

    // A redial replaces the connection before any session/list runs: prompting
    // the session initializes the new connection, asks `_session/credential`,
    // and keeps the stored token without deadlocking on its own bind.
    let redialed = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), redialed.clone());
    service.inner.sessions.close_session(session).await.unwrap();

    let drive = async {
        let agent = redialed.agent();
        redialed.sends_ready();
        requested(&agent, "initialize").await;
        agent.completes_initialize(initialized(true));
        let id = requested(&agent, SESSION_CREDENTIAL_METHOD).await;
        agent.sends_raw(RawJsonRpcMessage::response(
            id,
            Ok(json!({"token": kept.as_str()})),
        ));
        requested(&agent, "session/load").await;
        agent.loads_session(LoadSessionResponse::new());
        agent.completes_prompt().await;
    };
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        tokio::join!(prompt(&service, session, "after redial"), drive)
    })
    .await
    .expect("reconnecting on a fresh connection must not stall on its own handshake");
    result.expect("the prompt after redial runs");

    assert_eq!(
        service.inner.egress.provisioned().len(),
        1,
        "only the first bind minted a credential"
    );
    assert_eq!(
        repo.egress_token_hash(session).await.unwrap(),
        Some(kept.hash()),
        "the stored credential is untouched"
    );
    assert_eq!(loaded_authorization(&redialed.agent()), "Bearer kept-token");
}
