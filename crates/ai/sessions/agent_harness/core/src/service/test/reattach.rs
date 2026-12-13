//! A runtime that dials in again reports the sessions its agents still serve,
//! and the harness loads them without anyone prompting.

use super::*;
use agent_client_protocol::schema::v1::LoadSessionResponse;
use agent_session_core::connection::ListedSession;

/// A session the runtime had opened before its connection dropped. Its ACP
/// session id is its own id, which is how [`MirrorBindings`] resolves it.
async fn native_session(
    service: &TestHarness,
    repo: &InMemoryAgentSessionRepo,
    bot_id: BotId,
) -> AgentSessionId {
    let mut request = open_external_request("/srv/agent");
    request.bot_id = bot_id;
    let session = service.open_external_session(request).await.unwrap();
    repo.set_acp_session_id(session.id, SessionId::new(session.id.to_string()))
        .await
        .unwrap();
    session.id
}

/// Initialize the connection for an agent that can load sessions.
async fn initializes_loading(runtime: &ContainerMock) {
    let agent = runtime.agent();
    runtime.sends_ready();
    agent.wait_for_requests(1).await;
    agent.completes_initialize(
        InitializeResponse::new(PROTOCOL_VERSION)
            .agent_capabilities(AgentCapabilities::new().load_session(true)),
    );
}

/// The ACP sessions the harness asked this agent to load, in order.
fn loaded(agent: &FakeAgent) -> Vec<String> {
    agent
        .received_requests()
        .into_iter()
        .filter_map(|request| match request {
            ClientRequest::LoadSessionRequest(load) => Some(load.session_id.to_string()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_redial_loads_a_live_session_without_a_prompt() {
    let (service, repo, containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    let agent = runtime.agent();
    assert_eq!(loaded(&agent), [session.to_string()]);
    assert!(prompts(&agent).is_empty(), "reattaching never prompts");
    assert_eq!(containers.spawned(), 0);
    assert_eq!(containers.resumed(), 0);

    // The runtime reports the same session again, as a retry would: the
    // attached session keeps its actor and nothing reaches the agent.
    service
        .reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        )
        .await;
    assert_eq!(agent.received_requests().len(), 2);
}

/// A redial evicts the old socket at once, but the session's actor on it
/// leaves only once its `disconnected` frame is stored. A dial that lands in
/// that window still finds the session attached - to the displaced socket.
/// It must wait for the old actor and bind the session to the new connection,
/// or the new socket drops every frame the agent sends for it.
#[tokio::test(start_paused = true)]
async fn a_redial_rebinds_a_session_still_leaving_the_displaced_socket() {
    let ((service, repo, _containers, _announcer, runtimes), mut turns) =
        harness_with_signals(PromptContextMock::default(), PromptComposerMock::default());
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let listed = || {
        vec![ListedSession {
            id: SessionId::new(session.to_string()),
            updated_at: None,
        }]
    };
    let first = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), first.clone());
    let drive = async {
        initializes_loading(&first).await;
        let agent = first.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(harness_for_bot(bot_id), listed(), tracing::Span::none()),
        drive
    );
    assert_eq!(loaded(&first.agent()), [session.to_string()]);

    // The runtime redials while the store is slow: the old actor is stuck
    // writing its goodbye, still attached.
    let mut disconnects = repo.hold_disconnects();
    let second = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), second.clone());
    disconnects.parked(1).await;

    let reattach =
        service.reattach_live_sessions(harness_for_bot(bot_id), listed(), tracing::Span::none());
    tokio::pin!(reattach);
    // Paused time advances only once every task is waiting, so this fires
    // when the dial can make no more progress on its own.
    tokio::select! {
        report = &mut reattach => panic!(
            "the dial counted the session restored while it was still on the displaced socket: {report:?}"
        ),
        () = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
    }
    disconnects.release();
    let drive = async {
        initializes_loading(&second).await;
        let agent = second.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (report, ()) = tokio::join!(reattach, drive);
    assert_eq!(report.eager, 1, "{report:?}");
    assert_eq!(loaded(&second.agent()), [session.to_string()]);

    // The new socket carries the session's frames: a prompt reaches the agent
    // without another load, and what the agent says lands in the session.
    let agent = second.agent();
    let reply = async {
        agent.wait_for_requests(3).await;
        agent.sends_raw(
            RawJsonRpcMessage::notification(
                "session/update".to_owned(),
                serde_json::json!({
                    "sessionId": session.to_string(),
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "content": {"type": "text", "text": "Still here."}
                    }
                }),
            )
            .expect("notification params are an object"),
        );
        agent.completes_prompt().await;
    };
    let (prompted, ()) = tokio::join!(prompt(&service, session, "are you there?"), reply);
    prompted.expect("the prompt dispatches on the new connection");
    turns.settled(session).await;
    assert_eq!(
        prompts(&agent),
        [vec![ContentBlock::from("are you there?")]]
    );
    assert_eq!(loaded(&agent), [session.to_string()], "loaded once");
    let log = repo.list_by_session(session).await.unwrap();
    assert!(
        log.iter()
            .any(|stored| serde_json::to_string(&stored.entry.content)
                .unwrap()
                .contains("Still here.")),
        "the agent's reply on the new socket is in the session's log"
    );
}

#[tokio::test]
async fn a_redial_loads_every_live_session_but_not_archived_or_unknown_ones() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let first = native_session(&service, &repo, bot_id).await;
    let second = native_session(&service, &repo, bot_id).await;
    let archived = native_session(&service, &repo, bot_id).await;
    agent_session_core::ports::AgentSessionRepo::set_archived(&repo, archived, true)
        .await
        .unwrap();
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(3).await;
        for frame in agent.received_frames() {
            if let RawJsonRpcMessage::Request(request) = frame
                && request.method.as_ref() == "session/load"
            {
                agent.sends_reply(request.id, LoadSessionResponse::new());
            }
        }
    };
    tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![
                ListedSession {
                    id: SessionId::new(first.to_string()),
                    updated_at: None,
                },
                ListedSession {
                    id: SessionId::new(second.to_string()),
                    updated_at: None,
                },
                ListedSession {
                    id: SessionId::new(archived.to_string()),
                    updated_at: None,
                },
                ListedSession {
                    id: SessionId::new(AgentSessionId::new().to_string()),
                    updated_at: None,
                },
            ],
            tracing::Span::none(),
        ),
        drive
    );

    let mut loaded = loaded(&runtime.agent());
    loaded.sort();
    let mut expected = vec![first.to_string(), second.to_string()];
    expected.sort();
    assert_eq!(loaded, expected);
}

#[tokio::test]
async fn a_live_session_on_a_runtime_that_is_gone_is_left_for_the_next_dial() {
    let (service, repo, _containers, _announcer, _runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;

    // The report raced the connection's end: nothing is attached and the
    // session stays reattachable when the runtime dials again.
    let report = service
        .reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        )
        .await;
    assert_eq!(
        report.abandoned, 1,
        "a dial gives up once its runtime is gone"
    );
    assert!(
        agent_session_core::service::AgentSessionService::attached_mcp_servers(
            &service.inner.sessions,
            session
        )
        .is_none()
    );
}

/// A harness whose runtime registry lists each dial's sessions, as in
/// production, with the reports the service would consume.
fn listing_harness() -> (
    TestHarness,
    InMemoryAgentSessionRepo,
    Arc<RuntimeRegistry<ContainerSender>>,
    mpsc::UnboundedReceiver<crate::runtime_registry::LiveRuntimeSessions>,
) {
    let repo = InMemoryAgentSessionRepo::new();
    let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
    let (live_sessions, reports) = mpsc::unbounded_channel();
    let runtimes = RuntimeRegistry::reporting_live_sessions(live_sessions);
    let service = AgentHarnessService::new(
        None,
        AgentSessionServiceImpl::new(
            repo.clone(),
            FoldedMessageService::new(repo.clone()),
            FollowersAtPublish::new(repo.clone()),
            NoOpAgentSessionNameGenerator,
            turn_observer.clone(),
            Arc::new(RecordingLifecyclePublisher::new()),
            ReplicaId::mint(),
        ),
        MockContainerManager::new(),
        AnnouncerMock::new(),
        TestConnections::new(MirrorBindings::default(), Arc::clone(&runtimes)),
        PromptContextMock::default(),
        PromptComposerMock::default(),
        EgressProvisionerMock::new(),
        NoPeers,
        KindDefaultPolicies,
        HarnessDefaultCodingAgents,
        HarnessDefaults::new(SessionDefaults {
            bot_id: BotId::TEST_A,
            model: "claude".to_owned(),
            harness: "opencode".to_owned(),
            repo_url: SessionRepository::parse("https://github.com/macro-inc/macro"),
        }),
        RecordingLifecyclePublisher::new(),
        crate::pending::PendingCommands::new(),
        NotifierMock::new(),
    )
    .with_session_funding(admitting_funding());
    turn_observer.bind(NoOpTurnObserver);
    (service, repo, runtimes, reports)
}

/// An adapter that lists every session it has ever stored, the way
/// `@agentclientprotocol/claude-agent-acp` 0.73.0 answers `session/list`:
/// Macro's sessions on this harness, archived ones, another harness's, ones
/// Macro never created, and ids that are not Macro's at all. Only the live,
/// unarchived sessions bound to the dialing harness are restored.
#[tokio::test]
async fn a_dial_restores_only_this_harness_tracked_sessions_from_an_agent_that_lists_everything() {
    let (service, repo, runtimes, mut reports) = listing_harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let other_bot = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let tracked = native_session(&service, &repo, bot_id).await;
    let archived = native_session(&service, &repo, bot_id).await;
    agent_session_core::ports::AgentSessionRepo::set_archived(&repo, archived, true)
        .await
        .unwrap();
    let elsewhere = native_session(&service, &repo, other_bot).await;
    let untracked = AgentSessionId::new();
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());
    runtime.sends_ready();

    let agent = runtime.agent();
    agent.wait_for_requests(1).await;
    agent.completes_initialize(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new()
                .load_session(true)
                .session_capabilities(
                    SessionCapabilities::new()
                        .resume(SessionResumeCapabilities::new())
                        .list(agent_client_protocol::schema::v1::SessionListCapabilities::new()),
                ),
        ),
    );
    agent.wait_for_requests(2).await;
    let Some(RawJsonRpcMessage::Request(list)) = agent.received_frames().into_iter().nth(1) else {
        panic!("expected session/list after initialize");
    };
    assert_eq!(list.method.as_ref(), "session/list");
    agent.sends_reply(
        list.id,
        serde_json::json!({"sessions": [
            {"sessionId": tracked.to_string(), "cwd": "/srv/agent", "title": "Fix the build", "updatedAt": "2026-11-02T10:00:00Z"},
            {"sessionId": archived.to_string(), "cwd": "/srv/agent", "title": "Old work", "updatedAt": "2026-10-01T10:00:00Z"},
            {"sessionId": elsewhere.to_string(), "cwd": "/srv/agent", "title": "Other laptop", "updatedAt": "2026-11-01T10:00:00Z"},
            {"sessionId": untracked.to_string(), "cwd": "/home/operator", "title": "Started in a terminal", "updatedAt": "2026-11-02T09:00:00Z"},
            {"sessionId": "claude-local-7f3a", "cwd": "/home/operator/scratch", "title": "Not Macro's", "updatedAt": "2026-10-20T09:00:00Z"},
        ]}),
    );
    let report = reports.recv().await.expect("the dial reports its listing");
    assert_eq!(report.acp_sessions.len(), 5);

    let drive = async {
        agent.wait_for_requests(3).await;
        agent.resumes_session(ResumeSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(report.harness, report.acp_sessions, report.span,),
        drive
    );

    let requests = agent.received_requests();
    assert_eq!(
        requests.len(),
        3,
        "only one session is restored: {requests:?}"
    );
    assert!(matches!(
        &requests[2],
        ClientRequest::ResumeSessionRequest(request) if request.session_id.to_string() == tracked.to_string()
    ));
    assert!(prompts(&agent).is_empty(), "restoring never prompts");
}

#[tokio::test]
async fn a_redial_delivers_the_prompt_queued_behind_the_turn_the_drop_interrupted() {
    let ((service, repo, _containers, _announcer, runtimes), turns) =
        harness_with_signals(PromptContextMock::default(), PromptComposerMock::default());
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let first = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), first.clone());

    let drive = async {
        initializes_loading(&first).await;
        let agent = first.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (result, ()) = tokio::join!(prompt(&service, session, "fix the failing test"), drive);
    result.expect("the first prompt binds the session");
    let queued = prompt(&service, session, "and now the docs")
        .await
        .expect("a prompt behind a running turn is accepted");
    assert!(matches!(queued, CommandOutcome::Queued));

    // The connection drops mid-turn: the turn is lost, the queued prompt is
    // not, and nobody prompts the session again.
    let published = turns.lifecycle().len();
    first.disconnects();
    turns.lifecycle_published(published + 1).await;
    assert!(matches!(
        turns.lifecycle().last(),
        Some(AgentSessionLifecycleEvent::Stopped(_))
    ));

    // Untouched for days, but its queue still holds work: a dial restores it.
    repo.set_modified_at(session, chrono::Utc::now() - chrono::Duration::days(2));
    let second = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), second.clone());
    let drive = async {
        initializes_loading(&second).await;
        let agent = second.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(
        prompts(&second.agent()),
        [vec![ContentBlock::from("and now the docs")]]
    );
}

#[tokio::test]
async fn a_redial_restores_recent_sessions_and_leaves_idle_ones_to_their_next_prompt() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let recent = native_session(&service, &repo, bot_id).await;
    let idle = native_session(&service, &repo, bot_id).await;
    repo.set_modified_at(idle, chrono::Utc::now() - chrono::Duration::days(9));
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![
                ListedSession {
                    id: SessionId::new(recent.to_string()),
                    updated_at: None,
                },
                ListedSession {
                    id: SessionId::new(idle.to_string()),
                    updated_at: None,
                },
            ],
            tracing::Span::none(),
        ),
        drive
    );
    assert_eq!((report.eager, report.lazy), (1, 1), "{report:?}");

    let agent = runtime.agent();
    assert_eq!(loaded(&agent), [recent.to_string()]);
    assert!(
        agent_session_core::service::AgentSessionService::attached_mcp_servers(
            &service.inner.sessions,
            idle
        )
        .is_none(),
        "an idle session is not restored at dial time"
    );

    // The idle session's next prompt restores it on the same connection.
    let drive = async {
        agent.wait_for_requests(3).await;
        agent.loads_session(LoadSessionResponse::new());
        agent.wait_for_requests(4).await;
    };
    let (result, ()) = tokio::join!(prompt(&service, idle, "pick this back up"), drive);
    result.expect("the prompt restores the idle session");
    assert_eq!(loaded(&agent), [recent.to_string(), idle.to_string()]);
    assert_eq!(
        prompts(&agent),
        [vec![ContentBlock::from("pick this back up")]]
    );
}

#[tokio::test]
async fn a_redial_restores_only_a_few_sessions_at_a_time() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let limit = super::super::reattach::REATTACH_CONCURRENCY;
    let total = limit + 4;
    let mut sessions = Vec::new();
    for _ in 0..total {
        sessions.push(native_session(&service, &repo, bot_id).await);
    }
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(1 + limit).await;
        assert_eq!(
            agent.received_requests().len(),
            1 + limit,
            "the next restore waits for a permit"
        );
        let mut answered = Vec::new();
        while answered.len() < total {
            agent.wait_for_requests(1 + answered.len() + 1).await;
            for frame in agent.received_frames() {
                if let RawJsonRpcMessage::Request(request) = frame
                    && request.method.as_ref() == "session/load"
                    && !answered.contains(&request.id)
                {
                    answered.push(request.id.clone());
                    agent.sends_reply(request.id, LoadSessionResponse::new());
                }
            }
            assert!(agent.received_requests().len() <= 1 + answered.len() + limit);
        }
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            sessions
                .iter()
                .map(|session| ListedSession {
                    id: SessionId::new(session.to_string()),
                    updated_at: None,
                })
                .collect(),
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(report.eager, total);
    let mut loaded = loaded(&runtime.agent());
    loaded.sort();
    let mut expected: Vec<String> = sessions.iter().map(ToString::to_string).collect();
    expected.sort();
    assert_eq!(loaded, expected);
}

#[tokio::test]
async fn a_redial_cancels_the_harness_previous_dial() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let limit = super::super::reattach::REATTACH_CONCURRENCY;
    let total = limit + 1;
    let mut sessions = Vec::new();
    for _ in 0..total {
        sessions.push(native_session(&service, &repo, bot_id).await);
    }
    let listed: Vec<ListedSession> = sessions
        .iter()
        .map(|session| ListedSession {
            id: SessionId::new(session.to_string()),
            updated_at: None,
        })
        .collect();
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let first = tokio::spawn({
        let service = service.clone();
        let listed = listed.clone();
        async move {
            service
                .reattach_live_sessions(harness_for_bot(bot_id), listed, tracing::Span::none())
                .await
        }
    });
    initializes_loading(&runtime).await;
    let agent = runtime.agent();
    agent.wait_for_requests(1 + limit).await;

    // The runtime dials again before any restore finished. Joined with the
    // answers so the new dial has taken over before any restore completes.
    let answer_loads = async {
        let mut answered = Vec::new();
        while answered.len() < total {
            agent.wait_for_requests(1 + answered.len() + 1).await;
            for frame in agent.received_frames() {
                if let RawJsonRpcMessage::Request(request) = frame
                    && request.method.as_ref() == "session/load"
                    && !answered.contains(&request.id)
                {
                    answered.push(request.id.clone());
                    agent.sends_reply(request.id, LoadSessionResponse::new());
                }
            }
        }
    };
    let (second, ()) = tokio::join!(
        service.reattach_live_sessions(harness_for_bot(bot_id), listed, tracing::Span::none()),
        answer_loads
    );
    let first = first.await.expect("the first dial's task");

    // The restores the first dial had running finish under their permits;
    // it starts nothing more.
    assert_eq!(
        (first.eager, first.abandoned),
        (limit, 1),
        "the first dial stops starting restores: {first:?}"
    );
    assert_eq!(
        second.eager, total,
        "the second dial restores all: {second:?}"
    );
    let mut loaded = loaded(&agent);
    loaded.sort();
    let mut expected: Vec<String> = sessions.iter().map(ToString::to_string).collect();
    expected.sort();
    assert_eq!(loaded, expected, "each session is loaded once");
}

#[tokio::test(start_paused = true)]
async fn a_redial_retries_a_session_whose_restore_failed() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        let Some(RawJsonRpcMessage::Request(load)) = agent.received_frames().into_iter().nth(1)
        else {
            panic!("expected session/load after initialize");
        };
        agent.sends_error(load.id, agent_client_protocol::Error::internal_error());
        agent.wait_for_requests(3).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(report.eager, 1, "{report:?}");
    assert_eq!(report.retries, 1);
    assert_eq!(
        loaded(&runtime.agent()),
        [session.to_string(), session.to_string()]
    );
}

#[tokio::test]
async fn a_redial_does_not_retry_a_session_its_runtime_no_longer_serves() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let other_bot = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    // The session's bot is bound to a harness that is not connected; the
    // dialing runtime serves another bot.
    let session = native_session(&service, &repo, bot_id).await;
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(other_bot), runtime);

    let report = service
        .reattach_live_sessions(
            harness_for_bot(other_bot),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        )
        .await;

    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(report.retries, 0, "retrying cannot help");
}

#[tokio::test]
async fn a_redial_dispatches_the_queue_an_earlier_attach_failed_to_load() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());
    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    // As if that attach had succeeded and loading its durable queue had not.
    service.inner.hydrated.remove(&session);
    let waiting = crate::queue::QueuedEntry {
        action_id: AgentActionId::mint(),
        action: AgentAction::prompt("and now the docs"),
        actor: Some(sender()),
        announce: None,
        context: None,
        announced: None,
        client: None,
        prompter: agent_session_core::model::PrompterKind::User,
        created_at: chrono::Utc::now(),
    };
    repo.replace_queued_actions(session, &[waiting.to_stored().unwrap()])
        .await
        .unwrap();

    let drive = async { runtime.agent().wait_for_requests(3).await };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(report.eager, 1, "{report:?}");
    assert_eq!(
        prompts(&runtime.agent()),
        [vec![ContentBlock::from("and now the docs")]]
    );
}

#[tokio::test]
async fn a_redial_restores_a_session_whose_turn_the_drop_interrupted_however_old() {
    let ((service, repo, _containers, _announcer, runtimes), turns) =
        harness_with_signals(PromptContextMock::default(), PromptComposerMock::default());
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session = native_session(&service, &repo, bot_id).await;
    let first = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), first.clone());
    let drive = async {
        initializes_loading(&first).await;
        let agent = first.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
        agent.wait_for_requests(3).await;
    };
    let (result, ()) = tokio::join!(prompt(&service, session, "refactor the parser"), drive);
    result.expect("the prompt starts a turn");

    // The socket drops mid-turn, for real: the session records its
    // disconnect, and nobody here remembers the turn.
    let published = turns.lifecycle().len();
    first.disconnects();
    turns.lifecycle_published(published + 1).await;
    assert!(!service.inner.busy.is_pending(session));
    // The turn started long before the drop.
    repo.set_modified_at(session, chrono::Utc::now() - chrono::Duration::hours(3));

    let second = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), second.clone());
    let drive = async {
        initializes_loading(&second).await;
        let agent = second.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(report.eager, 1, "{report:?}");
    assert_eq!(loaded(&second.agent()), [session.to_string()]);
}

#[tokio::test]
async fn a_redial_restores_a_session_its_runtime_saw_active_recently() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let worked_locally = native_session(&service, &repo, bot_id).await;
    let untouched = native_session(&service, &repo, bot_id).await;
    // Neither was prompted from Macro for days; the runtime says someone
    // worked in one of them minutes ago, in its terminal.
    let days_ago = chrono::Utc::now() - chrono::Duration::days(3);
    repo.set_modified_at(worked_locally, days_ago);
    repo.set_modified_at(untouched, days_ago);
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![
                ListedSession {
                    id: SessionId::new(worked_locally.to_string()),
                    updated_at: Some(chrono::Utc::now() - chrono::Duration::minutes(5)),
                },
                ListedSession {
                    id: SessionId::new(untouched.to_string()),
                    updated_at: Some(days_ago),
                },
            ],
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!((report.eager, report.lazy), (1, 1), "{report:?}");
    assert_eq!(loaded(&runtime.agent()), [worked_locally.to_string()]);
}

#[tokio::test]
async fn a_dormant_listed_session_costs_the_dial_nothing() {
    // The dormant session exists nowhere and no runtime is connected: any
    // per-session lookup would fail it or abandon it instead of counting it.
    let dormant = AgentSessionId::new();
    let service = harness_sharing_repo_with_bindings(
        InMemoryAgentSessionRepo::new(),
        MirrorBindings {
            dormant: vec![dormant],
            ..MirrorBindings::default()
        },
    );

    let report = service
        .reattach_live_sessions(
            harness_id::HarnessId::new_from_uuid(macro_uuid::generate_uuid_v7()),
            vec![ListedSession {
                id: SessionId::new(dormant.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        )
        .await;

    assert_eq!(
        report,
        super::super::reattach::ReattachReport {
            dormant: 1,
            ..Default::default()
        }
    );
}

/// Answer every `session/load` the agent receives until `total` are
/// answered.
async fn answer_loads(agent: &FakeAgent, total: usize) {
    let mut answered = Vec::new();
    while answered.len() < total {
        agent
            .wait_for_method_requests("session/load", answered.len() + 1)
            .await;
        for frame in agent.received_frames() {
            if let RawJsonRpcMessage::Request(request) = frame
                && request.method.as_ref() == "session/load"
                && !answered.contains(&request.id)
            {
                answered.push(request.id.clone());
                agent.sends_reply(request.id, LoadSessionResponse::new());
            }
        }
    }
}

#[tokio::test]
async fn a_redial_restores_only_the_most_recent_sessions_up_to_its_cap() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let cap = super::super::reattach::MAX_EAGER_PER_DIAL;
    let total = cap + 10;
    // All active in the last hour, the first most recently.
    let mut sessions = Vec::new();
    for minutes in 0..total {
        let session = native_session(&service, &repo, bot_id).await;
        repo.set_modified_at(
            session,
            chrono::Utc::now() - chrono::Duration::seconds(30 * i64::try_from(minutes).unwrap()),
        );
        sessions.push(session);
    }
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        answer_loads(&runtime.agent(), cap).await;
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            sessions
                .iter()
                .map(|session| ListedSession {
                    id: SessionId::new(session.to_string()),
                    updated_at: None,
                })
                .collect(),
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(
        (report.eager, report.lazy, report.capped, report.required),
        (cap, 10, 10, 0),
        "{report:?}"
    );
    let agent = runtime.agent();
    let mut restored = loaded(&agent);
    restored.sort();
    let mut most_recent: Vec<String> = sessions[..cap].iter().map(ToString::to_string).collect();
    most_recent.sort();
    assert_eq!(
        restored, most_recent,
        "the most recent sessions are restored"
    );

    // The oldest one, left lazy by the cap, binds on its next prompt.
    let oldest = sessions[total - 1];
    let requests = agent.received_requests().len();
    let drive = async {
        agent.wait_for_requests(requests + 1).await;
        agent.loads_session(LoadSessionResponse::new());
        agent.wait_for_requests(requests + 2).await;
    };
    let (result, ()) = tokio::join!(prompt(&service, oldest, "pick this back up"), drive);
    result.expect("the prompt restores the capped session");
    assert_eq!(
        loaded(&agent).last(),
        Some(&oldest.to_string()),
        "the prompt loads the capped session"
    );
    assert_eq!(
        prompts(&agent),
        [vec![ContentBlock::from("pick this back up")]]
    );
}

#[tokio::test]
async fn a_harness_that_keeps_redialing_restores_fewer_sessions_each_dial() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let [first_cap, second_cap, third_cap] = super::super::reattach::EAGER_AFTER_REDIALS;
    let total = second_cap + 5;
    assert!(total <= first_cap);
    let mut sessions = Vec::new();
    for _ in 0..total {
        sessions.push(native_session(&service, &repo, bot_id).await);
    }
    let listed: Vec<ListedSession> = sessions
        .iter()
        .map(|session| ListedSession {
            id: SessionId::new(session.to_string()),
            updated_at: None,
        })
        .collect();
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        answer_loads(&runtime.agent(), total).await;
    };
    let (first, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            listed.clone(),
            tracing::Span::none()
        ),
        drive
    );
    assert_eq!((first.eager, first.capped), (total, 0), "{first:?}");

    // Dialing again minutes later means the last connection dropped: a
    // restore burst on a socket that keeps dropping only feeds the loop.
    let second = service
        .reattach_live_sessions(
            harness_for_bot(bot_id),
            listed.clone(),
            tracing::Span::none(),
        )
        .await;
    assert_eq!(
        (second.eager, second.capped),
        (second_cap, total - second_cap),
        "{second:?}"
    );
    let third = service
        .reattach_live_sessions(harness_for_bot(bot_id), listed, tracing::Span::none())
        .await;
    assert_eq!(
        (third.eager, third.capped),
        (third_cap, total - third_cap),
        "{third:?}"
    );
}

#[test]
fn a_harness_eager_cap_recovers_once_its_dials_are_a_window_apart() {
    use super::super::reattach::{EAGER_AFTER_REDIALS, REDIAL_WINDOW, RecentDials};
    let dials = RecentDials::default();
    let harness = harness_for_bot(BotId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let other = harness_for_bot(BotId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let start = tokio::time::Instant::now();
    let minute = std::time::Duration::from_secs(60);

    assert_eq!(dials.eager_cap(harness, start), EAGER_AFTER_REDIALS[0]);
    assert_eq!(
        dials.eager_cap(harness, start + minute),
        EAGER_AFTER_REDIALS[1]
    );
    assert_eq!(
        dials.eager_cap(harness, start + 2 * minute),
        EAGER_AFTER_REDIALS[2]
    );
    assert_eq!(
        dials.eager_cap(harness, start + 3 * minute),
        EAGER_AFTER_REDIALS[2]
    );
    // Another harness's dials are its own.
    assert_eq!(
        dials.eager_cap(other, start + 3 * minute),
        EAGER_AFTER_REDIALS[0]
    );
    // A dial a whole window after the last one is a fresh start.
    let later = start + 3 * minute + REDIAL_WINDOW;
    assert_eq!(dials.eager_cap(harness, later), EAGER_AFTER_REDIALS[0]);
}

#[tokio::test]
async fn a_redial_restores_every_session_with_waiting_work_past_its_cap() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let cap = super::super::reattach::MAX_EAGER_PER_DIAL;
    let days_ago = chrono::Utc::now() - chrono::Duration::days(2);
    // Untouched for days, but each still holds a queued prompt.
    let mut waiting = Vec::new();
    for _ in 0..cap + 2 {
        let session = native_session(&service, &repo, bot_id).await;
        repo.set_modified_at(session, days_ago);
        let entry = crate::queue::QueuedEntry {
            action_id: AgentActionId::mint(),
            action: AgentAction::prompt("and now the docs"),
            actor: Some(sender()),
            announce: None,
            context: None,
            client: None,
            prompter: agent_session_core::model::PrompterKind::User,
            announced: None,
            created_at: chrono::Utc::now(),
        };
        repo.replace_queued_actions(session, &[entry.to_stored().unwrap()])
            .await
            .unwrap();
        waiting.push(session);
    }
    // Active a minute ago, but the waiting work already fills the cap.
    let recent = native_session(&service, &repo, bot_id).await;
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let drive = async {
        initializes_loading(&runtime).await;
        answer_loads(&runtime.agent(), waiting.len()).await;
    };
    let (report, ()) = tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            waiting
                .iter()
                .chain([&recent])
                .map(|session| ListedSession {
                    id: SessionId::new(session.to_string()),
                    updated_at: None,
                })
                .collect(),
            tracing::Span::none(),
        ),
        drive
    );

    assert_eq!(
        (report.eager, report.lazy, report.capped, report.required),
        (cap + 2, 1, 1, cap + 2),
        "{report:?}"
    );
    let mut loaded = loaded(&runtime.agent());
    loaded.sort();
    let mut expected: Vec<String> = waiting.iter().map(ToString::to_string).collect();
    expected.sort();
    assert_eq!(
        loaded, expected,
        "every session with waiting work is restored"
    );
}

#[tokio::test]
async fn adopting_an_external_session_persists_acp_id_and_name_and_hydrates_history_via_session_load()
 {
    let (service, repo, containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let mut request = open_external_request("/srv/adopted");
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:local-session-1"));
    request.name = Some("Investigate payment webhook".to_owned());

    // Even when the runtime advertises BOTH `session/resume` and `session/load`,
    // adopting an existing local session must send `session/load` (never
    // `session/new` or `session/resume`) so full prior transcript history
    // replays into Macro's empty log before `open_external_session` returns.
    let drive = async {
        let agent = runtime.agent();
        runtime.sends_ready();
        agent.wait_for_requests(1).await;
        agent.completes_initialize(
            InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
                AgentCapabilities::new()
                    .load_session(true)
                    .session_capabilities(
                        SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
                    ),
            ),
        );
        agent.wait_for_requests(2).await;
        agent.sends_raw(
            RawJsonRpcMessage::notification(
                "session/update".to_owned(),
                serde_json::json!({
                    "sessionId": "adopted:local-session-1",
                    "update": {
                        "sessionUpdate": "user_message_chunk",
                        "content": {"type": "text", "text": "Why are webhooks retrying?"}
                    }
                }),
            )
            .expect("notification params are an object"),
        );
        agent.sends_raw(
            RawJsonRpcMessage::notification(
                "session/update".to_owned(),
                serde_json::json!({
                    "sessionId": "adopted:local-session-1",
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "content": {"type": "text", "text": "Found a 504 timeout on the handler."}
                    }
                }),
            )
            .expect("notification params are an object"),
        );
        agent.loads_session(LoadSessionResponse::new());
    };

    let (opened, ()) = tokio::join!(service.open_external_session(request), drive);
    let session = opened.expect("adopt open should succeed");

    assert_eq!(
        session.acp_session_id.as_ref().map(ToString::to_string),
        Some("adopted:local-session-1".to_owned())
    );
    assert_eq!(session.name, "Investigate payment webhook");
    assert_eq!(containers.spawned(), 0);
    assert_eq!(containers.resumed(), 0);

    let agent = runtime.agent();
    assert_eq!(loaded(&agent), ["adopted:local-session-1"]);
    assert!(
        agent.received_requests().iter().all(|req| !matches!(
            req,
            ClientRequest::NewSessionRequest(_) | ClientRequest::ResumeSessionRequest(_)
        )),
        "adopting must issue session/load, never session/new or session/resume: {:?}",
        agent.received_requests()
    );

    // History updates replayed during `session/load` are already flushed to
    // storage before `open_external_session` returns.
    let log = repo.list_by_session(session.id).await.unwrap();
    let serialized = serde_json::to_string(
        &log.iter()
            .map(|entry| &entry.entry.content)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(
        serialized.contains("Why are webhooks retrying?"),
        "replayed user turn must be in log: {serialized}"
    );
    assert!(
        serialized.contains("Found a 504 timeout on the handler."),
        "replayed agent turn must be in log: {serialized}"
    );
}

#[tokio::test]
async fn adopting_cleans_up_when_runtime_refuses_session_load() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let session_id = AgentSessionId::new();
    let mut request = open_external_request("/srv/adopted");
    request.id = Some(session_id);
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:missing"));

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.refuses_session(agent_client_protocol::Error::invalid_params());
    };

    let (result, ()) = tokio::join!(service.open_external_session(request), drive);
    let error = result.expect_err("refused session/load must fail adopt");
    assert!(
        matches!(error, AgentSessionError::Handshake(_)),
        "expected Handshake error, got: {error:?}"
    );
    assert!(
        repo.get(session_id).await.is_err(),
        "failed adopt must not leave an orphan session row"
    );
}

#[tokio::test]
async fn adopting_when_runtime_is_disconnected_fails_cleanly_without_orphans() {
    let (service, repo, _containers, _announcer, _runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session_id = AgentSessionId::new();
    let mut request = open_external_request("/srv/adopted");
    request.id = Some(session_id);
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:offline"));

    let error = service
        .open_external_session(request)
        .await
        .expect_err("offline runtime must fail adopt");
    assert!(
        matches!(error, AgentSessionError::RuntimeUnavailable(_)),
        "expected RuntimeUnavailable, got: {error:?}"
    );
    assert!(
        repo.get(session_id).await.is_err(),
        "failed adopt must not leave an orphan session row"
    );
}

#[tokio::test(start_paused = true)]
async fn adopting_times_out_and_cleans_up_when_runtime_never_answers_session_load() {
    let (service, repo, _containers, _announcer, runtimes) = harness();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());

    let session_id = AgentSessionId::new();
    let mut request = open_external_request("/srv/adopted");
    request.id = Some(session_id);
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:stalled"));

    // Runtime completes initialize and receives `session/load`, then stalls forever.
    let drive = async {
        initializes_loading(&runtime).await;
        runtime.agent().wait_for_requests(2).await;
    };

    let (result, ()) = tokio::join!(service.open_external_session(request), drive);
    let error = result.expect_err("stalled session/load must time out");
    assert!(
        matches!(error, AgentSessionError::Handshake(ref msg) if msg.contains("timed out")),
        "expected Handshake timeout error, got: {error:?}"
    );
    assert!(
        agent_session_core::service::AgentSessionService::attached_mcp_servers(
            &service.inner.sessions,
            session_id
        )
        .is_none(),
        "timed-out adopt must close the local session actor"
    );
    assert!(
        repo.get(session_id).await.is_err(),
        "timed-out adopt must not leave an orphan session row"
    );
}

/// Synchronous peer forwarder mirroring `RpcCommandForwarder` +
/// `CommandForwardingServer`: routes `CommandTarget::Harness` to the peer
/// replica holding the WebSocket, or returns `HarnessError::Disconnected` when
/// no replica holds it.
struct PeerReplicaForwarder {
    peer: TestHarness,
    peer_runtimes: Arc<RuntimeRegistry<ContainerSender>>,
}

impl crate::ports::CommandForwarder for PeerReplicaForwarder {
    async fn forward(
        &self,
        session: AgentSessionId,
        command: HarnessCommand,
        target: crate::ports::CommandTarget,
    ) -> crate::error::Result<CommandOutcome> {
        use crate::service::ForwardedCommands as _;
        match target {
            crate::ports::CommandTarget::Harness(harness)
                if self.peer_runtimes.is_connected(harness) =>
            {
                self.peer.execute_forwarded(session, command).await
            }
            crate::ports::CommandTarget::Harness(_) => Err(HarnessError::Disconnected(session)),
            crate::ports::CommandTarget::Replica(_) => {
                self.peer.execute_forwarded(session, command).await
            }
        }
    }
}

fn replica_pair() -> (
    TestHarness,
    TestHarness,
    InMemoryAgentSessionRepo,
    Arc<RuntimeRegistry<ContainerSender>>,
) {
    let repo = InMemoryAgentSessionRepo::new();
    let runtimes_b = RuntimeRegistry::new();
    let replica_b = {
        let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
        let service = AgentHarnessService::new(
            None,
            AgentSessionServiceImpl::new(
                repo.clone(),
                FoldedMessageService::new(repo.clone()),
                FollowersAtPublish::new(repo.clone()),
                NoOpAgentSessionNameGenerator,
                turn_observer.clone(),
                Arc::new(RecordingLifecyclePublisher::new()),
                ReplicaId::mint(),
            ),
            MockContainerManager::new(),
            AnnouncerMock::new(),
            TestConnections::new(MirrorBindings::default(), Arc::clone(&runtimes_b)),
            PromptContextMock::default(),
            PromptComposerMock::default(),
            EgressProvisionerMock::new(),
            NoPeers,
            KindDefaultPolicies,
            HarnessDefaultCodingAgents,
            HarnessDefaults::new(SessionDefaults {
                bot_id: BotId::TEST_A,
                model: "claude".to_owned(),
                harness: "opencode".to_owned(),
                repo_url: SessionRepository::parse("https://github.com/macro-inc/macro"),
            }),
            RecordingLifecyclePublisher::new(),
            crate::pending::PendingCommands::new(),
            NotifierMock::new(),
        )
        .with_session_funding(admitting_funding());
        turn_observer.bind(NoOpTurnObserver);
        service
    };

    let runtimes_a = RuntimeRegistry::new();
    let replica_a = {
        let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
        let service = AgentHarnessService::new(
            None,
            AgentSessionServiceImpl::new(
                repo.clone(),
                FoldedMessageService::new(repo.clone()),
                FollowersAtPublish::new(repo.clone()),
                NoOpAgentSessionNameGenerator,
                turn_observer.clone(),
                Arc::new(RecordingLifecyclePublisher::new()),
                ReplicaId::mint(),
            ),
            MockContainerManager::new(),
            AnnouncerMock::new(),
            TestConnections::new(MirrorBindings::default(), Arc::clone(&runtimes_a)),
            PromptContextMock::default(),
            PromptComposerMock::default(),
            EgressProvisionerMock::new(),
            PeerReplicaForwarder {
                peer: replica_b.clone(),
                peer_runtimes: Arc::clone(&runtimes_b),
            },
            KindDefaultPolicies,
            HarnessDefaultCodingAgents,
            HarnessDefaults::new(SessionDefaults {
                bot_id: BotId::TEST_A,
                model: "claude".to_owned(),
                harness: "opencode".to_owned(),
                repo_url: SessionRepository::parse("https://github.com/macro-inc/macro"),
            }),
            RecordingLifecyclePublisher::new(),
            crate::pending::PendingCommands::new(),
            NotifierMock::new(),
        )
        .with_session_funding(admitting_funding());
        turn_observer.bind(NoOpTurnObserver);
        service
    };

    (replica_a, replica_b, repo, runtimes_b)
}

#[tokio::test]
async fn adopting_forwards_attach_adopted_across_replicas_and_hydrates_history() {
    let (replica_a, _replica_b, repo, runtimes_b) = replica_pair();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let runtime = ContainerMock::default();
    // Only Replica B holds the runtime WebSocket; Replica A serves the HTTP open.
    runtimes_b.attach(harness_for_bot(bot_id), runtime.clone());

    let mut request = open_external_request("/srv/adopted-remote");
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:remote-1"));
    request.name = Some("Remote adopted session".to_owned());

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.sends_raw(
            RawJsonRpcMessage::notification(
                "session/update".to_owned(),
                serde_json::json!({
                    "sessionId": "adopted:remote-1",
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "content": {"type": "text", "text": "Replayed from peer replica."}
                    }
                }),
            )
            .expect("notification params are an object"),
        );
        agent.loads_session(LoadSessionResponse::new());
    };

    let (opened, ()) = tokio::join!(replica_a.open_external_session(request), drive);
    let session = opened.expect("cross-replica adopt must succeed");
    assert_eq!(session.name, "Remote adopted session");
    assert_eq!(loaded(&runtime.agent()), ["adopted:remote-1"]);

    let log = repo.list_by_session(session.id).await.unwrap();
    let serialized = serde_json::to_string(
        &log.iter()
            .map(|entry| &entry.entry.content)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(
        serialized.contains("Replayed from peer replica."),
        "history replayed on peer replica must be durable before open returns: {serialized}"
    );
}

#[tokio::test]
async fn adopting_across_replicas_closes_remote_actor_and_deletes_row_on_refusal() {
    let (replica_a, replica_b, repo, runtimes_b) = replica_pair();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let runtime = ContainerMock::default();
    runtimes_b.attach(harness_for_bot(bot_id), runtime.clone());

    let session_id = AgentSessionId::new();
    let mut request = open_external_request("/srv/adopted-remote");
    request.id = Some(session_id);
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:remote-missing"));

    let drive = async {
        initializes_loading(&runtime).await;
        let agent = runtime.agent();
        agent.wait_for_requests(2).await;
        agent.refuses_session(agent_client_protocol::Error::invalid_params());
    };

    let (result, ()) = tokio::join!(replica_a.open_external_session(request), drive);
    let error = result.expect_err("remote session/load refusal must fail adopt");
    assert!(
        matches!(error, AgentSessionError::Handshake(_)),
        "expected Handshake, got {error:?}"
    );
    assert!(
        agent_session_core::service::AgentSessionService::attached_mcp_servers(
            &replica_b.inner.sessions,
            session_id
        )
        .is_none(),
        "remote replica must close its session actor on attach_adopted failure"
    );
    assert!(
        repo.get(session_id).await.is_err(),
        "HTTP replica must delete the session row on remote attach_adopted failure"
    );
}

#[tokio::test]
async fn adopting_with_forwarding_peer_offline_fails_with_runtime_unavailable_and_no_orphans() {
    let (replica_a, _replica_b, repo, _runtimes_b) = replica_pair();
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let session_id = AgentSessionId::new();
    let mut request = open_external_request("/srv/adopted-offline");
    request.id = Some(session_id);
    request.bot_id = bot_id;
    request.acp_session_id = Some(SessionId::new("adopted:offline-peer"));

    let error = replica_a
        .open_external_session(request)
        .await
        .expect_err("offline forwarded harness must fail adopt");
    assert!(
        matches!(error, AgentSessionError::RuntimeUnavailable(_)),
        "expected RuntimeUnavailable, got {error:?}"
    );
    assert!(
        repo.get(session_id).await.is_err(),
        "offline forwarded adopt must not leave an orphan session row"
    );
}
