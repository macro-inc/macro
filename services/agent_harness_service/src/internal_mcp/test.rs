use super::*;
use agent_egress_core::model::SessionToken;
use axum::http::StatusCode;

#[expect(dead_code, reason = "Only refused arguments are read")]
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MisfitInput {
    count: u64,
    cadence: MisfitCadence,
}

#[derive(Debug, serde::Deserialize)]
enum MisfitCadence {
    Weekly,
    Daily,
}

/// rmcp logs the error a call returns, so a withheld call's misfit
/// arguments say what the input wanted, never what they held.
#[tokio::test]
async fn misfit_arguments_of_a_withheld_call_are_not_quoted() {
    let secret = "the private supplier list";
    let cases = [
        (
            serde_json::json!({ "count": secret, "cadence": "Weekly" }),
            "invalid type, expected u64",
        ),
        (
            serde_json::json!({ "count": 1, "cadence": secret }),
            "unknown variant, expected `Weekly` or `Daily`",
        ),
        (
            serde_json::json!({ "count": 1, "cadence": "Weekly", secret: 1 }),
            "unknown field, expected `count` or `cadence`",
        ),
        (serde_json::json!({ "count": 1 }), "missing field `cadence`"),
        // A key that imitates serde's separator still gets serde's list.
        (
            serde_json::json!({ "count": 1, "cadence": "Weekly", "x, expected the private supplier list": 1 }),
            "unknown field, expected `count` or `cadence`",
        ),
    ];
    for (arguments, wanted) in cases {
        let misfit = || serde_json::from_value::<MisfitInput>(arguments.clone()).unwrap_err();
        let shown = invalid_arguments(misfit()).message;
        let withheld =
            genai_telemetry::withhold_content(async { invalid_arguments(misfit()).message }).await;
        assert!(!withheld.contains("private"), "{withheld}");
        assert!(withheld.contains(wanted), "{withheld}");
        // Outside the scope serde's message is kept as it was.
        assert_eq!(
            shown,
            ai_toolset::ToolSetError::Deserialization(misfit()).to_string()
        );
    }
    // A custom message says only its kind.
    let custom = || <serde_json::Error as serde::de::Error>::custom(secret);
    let withheld =
        genai_telemetry::withhold_content(async { invalid_arguments(custom()).message }).await;
    assert!(!withheld.contains("private"), "{withheld}");
    assert!(withheld.contains("a Data error"), "{withheld}");
    assert!(invalid_arguments(custom()).message.contains(secret));
    // Messages in serde's shape whose list or description isn't serde's say
    // only their kind: the value could be in it.
    for (imitation, kind) in [
        (
            <serde_json::Error as serde::de::Error>::custom(
                "invalid type: string, expected \"the private supplier list\"",
            ),
            "invalid type",
        ),
        (
            <serde_json::Error as serde::de::Error>::unknown_field(
                "note, expected the private supplier list",
                &[],
            ),
            "unknown field",
        ),
        (
            <serde_json::Error as serde::de::Error>::unknown_variant(
                "note, expected the private supplier list",
                &[],
            ),
            "unknown variant",
        ),
    ] {
        let withheld =
            genai_telemetry::withhold_content(async { invalid_arguments(imitation).message }).await;
        assert!(!withheld.contains("private"), "{withheld}");
        assert!(withheld.contains(kind), "{withheld}");
    }
}

#[test]
fn task_tools_accept_only_a_task() {
    let tools = toolset();
    for name in ["link_task", "task_pull_requests"] {
        let tool = tools.tools.get(name).unwrap();
        assert_eq!(tool.input_schema["additionalProperties"], false, "{name}");
        assert_eq!(
            tool.input_schema["required"],
            serde_json::json!(["task"]),
            "{name}"
        );
    }
    assert!(
        tools.tools["task_pull_requests"]
            .annotations
            .kind
            .read_only_hint()
    );
}

#[test]
fn tool_schema_accepts_only_a_url() {
    let tools = toolset();
    let tool = tools.tools.get("set_pull_request").unwrap();
    assert_eq!(tool.input_schema["additionalProperties"], false);
    assert_eq!(tool.input_schema["required"], serde_json::json!(["url"]));
    assert_eq!(
        tool.input_schema["properties"].as_object().unwrap().len(),
        1
    );
}

use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;
use {
    agent_session_core::model::AgentSessionId, agent_session_core::model::SessionStatus,
    agent_session_core::ports::AgentSessionLogRepo, agent_session_core::ports::AgentSessionRepo,
    agent_session_core::pull_request::SessionPullRequestService,
    agent_session_core::session_project::LinkedProject,
    agent_session_core::session_project::SessionProjectError,
    agent_session_core::session_project::SessionProjects,
    agent_session_core::session_task::LinkedTask,
    agent_session_core::session_task::PullRequestState,
    agent_session_core::session_task::SessionTaskError,
    agent_session_core::session_task::SessionTasks,
    agent_session_core::session_task::TaskPullRequest,
    agent_session_core::session_task::TaskPullRequests,
    agent_session_core::testing::InMemoryAgentSessionRepo,
    agent_session_core::testing::RecordingRealtime,
    agent_session_core::testing::test_agent_session,
};

type BoxFuture<'a, T> = std::pin::Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Answers the project tool with a fixed project and records which session linked what.
#[derive(Clone, Default)]
struct FixedProjects {
    linked: Arc<std::sync::Mutex<Vec<(AgentSessionId, String)>>>,
}

impl SessionProjects for FixedProjects {
    fn link_project<'a>(
        &'a self,
        session: AgentSessionId,
        _owner: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
        project: &'a str,
    ) -> BoxFuture<'a, Result<LinkedProject, SessionProjectError>> {
        self.linked
            .lock()
            .unwrap()
            .push((session, project.to_owned()));
        Box::pin(async move {
            Ok(LinkedProject {
                project_id: uuid::Uuid::nil(),
                name: "Launch".into(),
                url: "https://macro.com/app/initiative/00000000-0000-0000-0000-000000000000".into(),
                mention: "<m-document-mention></m-document-mention>".into(),
            })
        })
    }
}

/// Answers task tools with fixed values and records which session linked what.
#[derive(Clone, Default)]
struct FixedTasks {
    linked: Arc<std::sync::Mutex<Vec<(AgentSessionId, String)>>>,
}

impl SessionTasks for FixedTasks {
    fn link_task<'a>(
        &'a self,
        session: AgentSessionId,
        _owner: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
        task: &'a str,
    ) -> BoxFuture<'a, Result<LinkedTask, SessionTaskError>> {
        self.linked.lock().unwrap().push((session, task.to_owned()));
        Box::pin(async move {
            Ok(LinkedTask {
                task_id: task.to_owned(),
                title: "Fix the thing".into(),
                url: format!("https://macro.com/app/task/{task}"),
                reference: "ENG-42".into(),
                mention: format!(
                    r#"<m-document-mention>{{"documentId":"{task}","blockName":"task","documentName":"Fix the thing","blockParams":{{}},"collapsed":false}}</m-document-mention>"#
                ),
                pull_request: None,
            })
        })
    }

    fn task_pull_requests<'a>(
        &'a self,
        _owner: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
        task: &'a str,
    ) -> BoxFuture<'a, Result<TaskPullRequests, SessionTaskError>> {
        Box::pin(async move {
            Ok(TaskPullRequests {
                task_id: task.to_owned(),
                pull_requests: vec![TaskPullRequest {
                    url: "https://github.com/org/repo/pull/1".into(),
                    title: Some("Fix the thing".into()),
                    state: Some(PullRequestState::Open),
                }],
            })
        })
    }

    fn link_session_pull_request<'a>(
        &'a self,
        _session: AgentSessionId,
        _owner: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> BoxFuture<'a, Result<(), SessionTaskError>> {
        Box::pin(async { Ok(()) })
    }
}

async fn rpc(
    app: Router,
    token: Option<&str>,
    method: &str,
    params: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    rpc_host(app, token, method, params, "localhost").await
}

async fn rpc_host(
    app: Router,
    token: Option<&str>,
    method: &str,
    mut params: serde_json::Value,
    host: &str,
) -> (StatusCode, serde_json::Value) {
    if method == "tools/call"
        && !matches!(
            params["name"].as_str(),
            Some("DescribeCodeTools" | "ReadCodeDocs")
        )
        && params["arguments"].get("acting_as").is_none()
    {
        params["arguments"]["acting_as"] = serde_json::json!("owner");
    }
    let mut request = Request::builder()
        .method("POST")
        .uri("/mcp/internal")
        .header("host", host)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .oneshot(
            request
                .body(Body::from(
                    serde_json::json!({
                        "jsonrpc": "2.0", "id": 1, "method": method, "params": params,
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn each_harness_gets_only_internal_tools_and_writes_only_its_session() {
    for harness in ["cursor", "claude-code", "macrod"] {
        let repo = InMemoryAgentSessionRepo::new();
        let mut session = test_agent_session(AgentSessionId::new());
        session.harness = harness.into();
        session.repo_url = Some("git@github.com:org/repo.git".into());
        repo.insert_session(session.clone());
        let other = test_agent_session(AgentSessionId::new());
        repo.insert_session(other.clone());
        repo.set_egress_token_hash(session.id, &SessionToken::new("secret").hash())
            .await
            .unwrap();
        let tasks = FixedTasks::default();
        let projects = FixedProjects::default();
        let app = router(
            Arc::new(repo.clone()),
            configured_hosts(&[
                "http://agent-harness-service:8102",
                "http://localhost:31327",
                "http://10.210.0.1:31327",
            ])
            .unwrap(),
            InternalTools {
                service: Arc::new(SessionPullRequestService::new(
                    repo.clone(),
                    RecordingRealtime::new(),
                    Arc::new(tasks.clone()),
                )),
                tasks: Arc::new(tasks.clone()),
                projects: Arc::new(projects.clone()),
                code_mode: None,
                cognition: None,
                reviews: Arc::new(OnceLock::new()),
                gate: Arc::new(agent_inmem_core::tool_gate::UngatedNativeTools),
                app_url: "https://macro.com".into(),
            },
        );
        for (host, expected) in [
            ("10.210.0.1:31327", StatusCode::OK),
            ("unconfigured.test", StatusCode::FORBIDDEN),
        ] {
            assert_eq!(rpc_host(app.clone(), Some("secret"), "initialize", serde_json::json!({
                "protocolVersion":"2025-03-26", "capabilities":{}, "clientInfo":{"name":"test","version":"1"}
            }), host).await.0, expected);
        }
        assert_eq!(
            rpc(app.clone(), None, "tools/list", serde_json::json!({}))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            rpc(
                app.clone(),
                Some("wrong"),
                "tools/list",
                serde_json::json!({})
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        let (status, initialized) = rpc(
            app.clone(),
            Some("secret"),
            "initialize",
            serde_json::json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1.0.0" },
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{initialized}");
        let instructions = initialized["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("macro_internal.set_pull_request"));
        assert!(instructions.contains("register its URL"));
        assert!(instructions.contains(agent_prompts::pull_requests::READY_PULL_REQUEST));
        assert!(instructions.contains("submit it with macro_internal.DecideReview"));
        assert!(instructions.contains("Should I kick it off?"));
        // A plan still being made gets no offer: a yes then approves nothing.
        assert!(instructions.contains("After presenting an import plan that is ready, ask"));
        assert!(instructions.contains(
            "While it is still being made, do not ask: say they approve it on the card once it is ready."
        ));
        let (status, listed) = rpc(
            app.clone(),
            Some("secret"),
            "tools/list",
            serde_json::json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let mut names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "DecideReview",
                "GetReview",
                "PresentReview",
                "link_project",
                "link_task",
                "set_pull_request",
                "task_pull_requests"
            ]
        );
        let description = |name: &str| {
            listed["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .and_then(|tool| tool["description"].as_str())
                .unwrap()
                .to_owned()
        };
        assert!(description("PresentReview").contains("Should I kick it off?"));
        assert!(description("DecideReview").contains("Should I kick it off?"));
        assert!(description("DecideReview").contains("not ready yet"));
        let read_review = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "GetReview")
            .unwrap();
        assert_eq!(read_review["annotations"]["readOnlyHint"], true);
        // The presentation tool is advertised without code mode, but startup
        // wiring must be complete before a call can create a saved review.
        let (_, unavailable) = rpc(
            app.clone(),
            Some("secret"),
            "tools/call",
            serde_json::json!({
                "name": "PresentReview", "arguments": {
                    "kind": "email", "title": "Draft", "drafts": [{"subject":"Review", "body":"Draft body", "to":[{"email":"preview@example.test"}]}]
                },
            }),
        )
        .await;
        assert_eq!(
            unavailable["error"]["message"],
            "Review service is unavailable"
        );
        let (_, linked) = rpc(
            app.clone(),
            Some("secret"),
            "tools/call",
            serde_json::json!({
                "name": "link_task", "arguments": {"task": "MACRO-abc"},
            }),
        )
        .await;
        assert_ne!(linked["result"]["isError"], true, "{linked}");
        let linked: serde_json::Value =
            serde_json::from_str(linked["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            linked,
            serde_json::json!({
                "task_id": "MACRO-abc",
                "title": "Fix the thing",
                "url": "https://macro.com/app/task/MACRO-abc",
                "reference": "ENG-42",
                "mention": "<m-document-mention>{\"documentId\":\"MACRO-abc\",\"blockName\":\"task\",\"documentName\":\"Fix the thing\",\"blockParams\":{},\"collapsed\":false}</m-document-mention>",
                "pull_request": null,
            })
        );
        assert_eq!(
            *tasks.linked.lock().unwrap(),
            [(session.id, "MACRO-abc".to_owned())]
        );
        let (_, linked_project) = rpc(
            app.clone(),
            Some("secret"),
            "tools/call",
            serde_json::json!({
                "name": "link_project",
                "arguments": {"project": "https://macro.com/app/initiative/0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e6f"},
            }),
        )
        .await;
        assert_ne!(
            linked_project["result"]["isError"], true,
            "{linked_project}"
        );
        assert_eq!(
            *projects.linked.lock().unwrap(),
            [(
                session.id,
                "https://macro.com/app/initiative/0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e6f".to_owned()
            )]
        );
        let (_, pull_requests) = rpc(
            app.clone(),
            Some("secret"),
            "tools/call",
            serde_json::json!({
                "name": "task_pull_requests", "arguments": {"task": "MACRO-abc"},
            }),
        )
        .await;
        let pull_requests: serde_json::Value = serde_json::from_str(
            pull_requests["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            pull_requests,
            serde_json::json!({
                "task_id": "MACRO-abc",
                "pull_requests": [{
                    "url": "https://github.com/org/repo/pull/1",
                    "title": "Fix the thing",
                    "state": "open",
                }],
            })
        );
        let (_, bad) = rpc(app.clone(), Some("secret"), "tools/call", serde_json::json!({
            "name": "set_pull_request", "arguments": {"url": "https://github.com/org/repo/pull/1", "session": other.id.as_uuid()},
        })).await;
        assert!(bad.get("error").is_some(), "{bad}");
        let (_, called) = rpc(app.clone(), Some("secret"), "tools/call", serde_json::json!({
            "name": "set_pull_request", "arguments": {"url": "https://github.com/org/repo/pull/1"},
        })).await;
        assert!(called.get("error").is_none(), "{called}");
        assert_ne!(called["result"]["isError"], true, "{called}");
        let output: serde_json::Value =
            serde_json::from_str(called["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            output,
            serde_json::json!({
                "pull_request_url": "https://github.com/org/repo/pull/1",
                "session_url": format!("https://macro.com/app/agent/{}", session.id),
            })
        );
        assert_eq!(
            repo.get(session.id)
                .await
                .unwrap()
                .pull_request_url
                .as_deref(),
            Some("https://github.com/org/repo/pull/1")
        );
        assert_eq!(repo.get(other.id).await.unwrap().pull_request_url, None);
        assert!(repo.list_by_session(session.id).await.unwrap().is_empty());
        assert!(repo.list_by_session(other.id).await.unwrap().is_empty());
        repo.set_egress_token_hash(session.id, &SessionToken::new("rotated").hash())
            .await
            .unwrap();
        assert_eq!(
            rpc(
                app.clone(),
                Some("secret"),
                "tools/list",
                serde_json::json!({})
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        session.status = SessionStatus::Disconnected;
        repo.insert_session(session);
        assert_eq!(
            rpc(app, Some("rotated"), "tools/list", serde_json::json!({}))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
}

mod acting_as;
mod code_mode;
mod trace;

#[test]
fn code_results_send_pixels_as_images_and_keep_the_receipt_structured() {
    let receipt = serde_json::json!({
        "executionId": "e",
        "status": "succeeded",
        "result": {"data": 1, "reviews": [], "images": [{"id": "render-1"}]},
        "modelMedia": [{"type": "image", "mediaType": "image/png", "data": "iVBORw0KGgo="}],
    });
    let result = code_result(receipt.clone());
    assert_eq!(result.structured_content, Some(receipt));
    let text = result.content[0].as_text().unwrap();
    assert!(!text.text.contains("iVBORw0KGgo"), "{}", text.text);
    let image = result.content[1].as_image().unwrap();
    assert_eq!(
        (image.data.as_str(), image.mime_type.as_str()),
        ("iVBORw0KGgo=", "image/png")
    );
    assert_eq!(result.content.len(), 2);
}
