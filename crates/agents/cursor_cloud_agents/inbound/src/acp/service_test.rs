//! The session service driven through the served ACP transport: what a
//! client's load shows, folded as the web app folds it.

use std::path::Path;
use std::sync::Arc;

use agent_client_protocol::schema::v1::{
    ContentBlock, SessionId, SessionUpdate, StopReason, TextContent,
};
use cursor_cloud_agents_core::event::{CursorEvent, InteractionUpdate, ToolCallEvent, Truncation};
use cursor_cloud_agents_core::journal::{CursorJournal, JournalInput};
use cursor_cloud_agents_core::memory_journal::MemoryJournal;
use cursor_cloud_agents_core::model::{CursorAgentId, CursorRunId, RunListing, RunStatus};
use cursor_cloud_agents_core::ports::{NoArtifactStore, SessionNotifier as _};
use cursor_cloud_agents_core::service::CursorSessionService;
use cursor_cloud_agents_core::testing::{CursorCall, FakeCursor, FixedChooser, RecordingNotifier};

mod fold;

type Service = CursorSessionService<FakeCursor, RecordingNotifier, FixedChooser, NoArtifactStore>;

/// A service over the fakes, and the journal it writes, to read back.
fn service(
    repo: Option<cursor_cloud_agents_core::model::RepoUrl>,
) -> (
    Arc<Service>,
    FakeCursor,
    RecordingNotifier,
    Arc<MemoryJournal>,
) {
    let cursor = FakeCursor::new();
    let notifier = RecordingNotifier::new();
    let journal = Arc::new(MemoryJournal::default());
    let service = Arc::new(CursorSessionService::new(
        cursor.clone(),
        notifier.clone(),
        FixedChooser(repo.clone(), repo.is_some()),
        journal.clone(),
        NoArtifactStore,
    ));
    (service, cursor, notifier, journal)
}

/// Agent text chunks, in delivery order.
fn agent_texts(updates: &[(SessionId, SessionUpdate)]) -> Vec<String> {
    updates
        .iter()
        .filter_map(|(_, update)| match update {
            SessionUpdate::AgentMessageChunk(chunk) => match &chunk.content {
                ContentBlock::Text(text) => Some(text.text.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn finished(run: &str) -> CursorEvent {
    CursorEvent::Result {
        run_id: CursorRunId::new(run),
        status: RunStatus::Finished,
        text: None,
        duration_ms: Some(1),
        git: None,
    }
}

fn cancelled(run: &str) -> CursorEvent {
    CursorEvent::Result {
        run_id: CursorRunId::new(run),
        status: RunStatus::Cancelled,
        text: None,
        duration_ms: Some(1),
        git: None,
    }
}

#[tokio::test]
async fn standalone_recovery_does_not_require_a_host_channel() {
    crate::acp::AcpNotifier::new()
        .require_reload(&SessionId::new("standalone"))
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_newly_accepted_run_waits_behind_a_failed_older_backfill() {
    let (service, cursor, output, journal) = service(None);
    let id = service.new_session(Path::new(""), vec![]);
    service.set_agent_for_test(&id, CursorAgentId::new("agent"));
    let gate = cursor.script_create_gate();
    let task = tokio::spawn({
        let service = service.clone();
        let id = id.clone();
        async move { service.prompt(&id, "R2").await }
    });
    cursor
        .wait_for_calls(1, |c| matches!(c, CursorCall::CreateRun(..)))
        .await;
    cursor.script_run_listings(vec![
        RunListing {
            id: CursorRunId::new("run-fake-1"),
            status: RunStatus::Running,
        },
        RunListing {
            id: CursorRunId::new("R1"),
            status: RunStatus::Finished,
        },
    ]);
    let opened = CursorEvent::ToolCall(ToolCallEvent {
        call_id: "R1-tool".into(),
        name: "shell".into(),
        args: None,
        result: None,
        status: None,
        truncated: Truncation::default(),
    });
    let partial = cursor.script_stream();
    partial
        .send(CursorEvent::Interaction(InteractionUpdate::UserMessage {
            text: "R1 prompt".into(),
        }))
        .unwrap();
    partial.send(opened.clone()).unwrap();
    partial
        .send(CursorEvent::Error {
            code: None,
            message: "transport interrupted".into(),
        })
        .unwrap();
    drop(partial);
    gate.send(()).unwrap();
    assert!(
        task.await.unwrap().is_err(),
        "failed R1 prevents R2 ingestion"
    );
    assert!(
        !output.updates().iter().any(|(_, u)| matches!(
            u,
            SessionUpdate::AgentMessageChunk(_) | SessionUpdate::ToolCallUpdate(_)
        )),
        "R2 cannot emit text or close R1's still-open tool"
    );
    let entries = journal.read(&id).await.unwrap();
    assert!(
        entries
            .iter()
            .any(|e| e.run.as_ref() == Some(&CursorRunId::new("run-fake-1"))
                && matches!(e.input, JournalInput::PromptAccepted(_))),
        "R2 acceptance remains recoverable"
    );
    let pending = fold::replay(journal.clone(), id.clone()).await;
    assert_eq!(
        pending.len(),
        2,
        "queued R2 must not steal the incomplete R1 turn during load"
    );
    assert_eq!(
        pending[0].parts.first(),
        Some(&agent_fold::domain::model::MessagePart::Text {
            text: "R1 prompt".into()
        })
    );
    assert!(pending[1].stop.is_none());
    for (run, text, user) in [("R1", "older", true), ("run-fake-1", "newer", false)] {
        let tx = cursor.script_stream();
        if user {
            tx.send(CursorEvent::Interaction(InteractionUpdate::UserMessage {
                text: "R1 prompt".into(),
            }))
            .unwrap();
        }
        if user {
            tx.send(opened.clone()).unwrap();
            let mut completed = match opened.clone() {
                CursorEvent::ToolCall(call) => call,
                _ => unreachable!(),
            };
            completed.status = Some("completed".into());
            completed.result = Some(serde_json::json!("older tool finished"));
            tx.send(CursorEvent::ToolCall(completed)).unwrap();
        }
        tx.send(CursorEvent::Assistant { text: text.into() })
            .unwrap();
        tx.send(finished(run)).unwrap();
        tx.send(CursorEvent::Done).unwrap();
    }
    service.sync_foreign_runs().await;
    assert!(
        agent_texts(&output.updates()).is_empty(),
        "recovered runs are captured, never streamed"
    );
    assert_eq!(output.reloads(), vec![id.clone()]);
    let messages = fold::replay(journal.clone(), id.clone()).await;
    let text: Vec<_> = messages
        .iter()
        .map(|message| {
            message
                .parts
                .iter()
                .filter_map(|part| match part {
                    agent_fold::domain::model::MessagePart::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("")
        })
        .collect();
    assert_eq!(text, ["R1 prompt", "older", "R2", "newer"]);
    assert_eq!(messages[0].id, messages[1].id);
    assert_eq!(messages[2].id, messages[3].id);
    assert_ne!(messages[0].id, messages[2].id);
    assert_eq!(
        messages[1].stop,
        Some(agent_fold::domain::model::StopReason::EndTurn)
    );
    assert_eq!(
        messages[3].stop,
        Some(agent_fold::domain::model::StopReason::EndTurn)
    );
}

#[tokio::test]
async fn cancellation_during_pre_prompt_recovery_never_executes_the_pending_prompt() {
    let (service, cursor, output, journal) = service(None);
    let id = service.new_session(Path::new(""), vec![]);
    service.set_agent_for_test(&id, CursorAgentId::new("agent"));
    cursor.script_run_listings(vec![RunListing {
        id: CursorRunId::new("older"),
        status: RunStatus::Running,
    }]);
    let events = cursor.script_stream();
    let task = tokio::spawn({
        let service = service.clone();
        let id = id.clone();
        async move { service.prompt(&id, "must not execute").await }
    });
    events
        .send(CursorEvent::Interaction(InteractionUpdate::UserMessage {
            text: "old question".into(),
        }))
        .unwrap();
    loop {
        if journal
            .read(&id)
            .await
            .unwrap()
            .iter()
            .any(|entry| matches!(entry.input, JournalInput::Sse(_)))
        {
            break;
        }
        tokio::task::yield_now().await;
    }
    service.cancel(&id).await.unwrap();
    events
        .send(CursorEvent::Assistant {
            text: "old answer".into(),
        })
        .unwrap();
    events.send(finished("older")).unwrap();
    events.send(CursorEvent::Done).unwrap();
    assert_eq!(task.await.unwrap().unwrap(), StopReason::Cancelled);
    assert!(!cursor.calls().iter().any(|call| matches!(
        call,
        CursorCall::CreateAgent(..) | CursorCall::CreateRun(..)
    )));
    assert_eq!(output.reloads(), vec![id.clone()]);
    assert!(output.updates().is_empty());
    // The load shows the recovered older turn, then the aborted prompt as a
    // cancelled turn that never reached the provider.
    let messages = fold::replay(journal.clone(), id).await;
    let texts: Vec<String> = messages
        .iter()
        .map(|message| {
            message
                .parts
                .iter()
                .filter_map(|part| match part {
                    agent_fold::domain::model::MessagePart::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        })
        .collect();
    assert_eq!(
        texts,
        ["old question", "old answer", "must not execute", ""]
    );
    assert_eq!(messages[0].id, messages[1].id);
    assert_eq!(messages[2].id, messages[3].id);
    assert_eq!(
        messages[1].stop,
        Some(agent_fold::domain::model::StopReason::EndTurn)
    );
    assert_eq!(
        messages[3].stop,
        Some(agent_fold::domain::model::StopReason::Cancelled)
    );
}

#[tokio::test]
async fn actual_load_frames_restore_terminal_outcomes_and_leave_partial_tail_open() {
    use agent_fold::domain::model::StopReason as FoldStop;
    for (status, expected) in [
        (Some(RunStatus::Finished), Some(FoldStop::EndTurn)),
        (Some(RunStatus::Cancelled), Some(FoldStop::Cancelled)),
        (
            Some(RunStatus::Error),
            Some(FoldStop::Failed {
                message: "Agent run ended in Error".into(),
                notice: None,
            }),
        ),
        (None, None),
    ] {
        let (service, _, _, journal) = service(None);
        let id = service.new_session(Path::new(""), vec![]);
        let run = CursorRunId::new("run");
        service
            .journal_silently_for_test(
                &id,
                Some(&run),
                JournalInput::Prompt(vec![ContentBlock::Text(TextContent::new("question"))]),
            )
            .await
            .unwrap();
        service
            .journal_silently_for_test(
                &id,
                Some(&run),
                JournalInput::Sse(cursor_cloud_agents_core::testing::raw_record(
                    CursorEvent::Assistant {
                        text: "answer".into(),
                    },
                )),
            )
            .await
            .unwrap();
        if let Some(status) = status {
            service
                .journal_silently_for_test(
                    &id,
                    Some(&run),
                    JournalInput::Poll(
                        serde_json::json!({"status":status,"result":"answer"}).to_string(),
                    ),
                )
                .await
                .unwrap();
        }
        let messages = fold::replay(journal.clone(), id.clone()).await;
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].id, messages[1].id);
        assert_eq!(messages[1].stop, expected);
        if expected.is_none() {
            let continued = fold::replay_with_tail(
                journal.clone(),
                id,
                Some(vec![
                    CursorEvent::Assistant {
                        text: "answer".into(),
                    },
                    CursorEvent::Assistant {
                        text: " continued".into(),
                    },
                    finished("run"),
                    CursorEvent::Done,
                ]),
            )
            .await;
            assert_eq!(continued.len(), 2);
            assert_eq!(continued[1].stop, Some(FoldStop::EndTurn));
            assert_eq!(
                continued[1].parts.first(),
                Some(&agent_fold::domain::model::MessagePart::Text {
                    text: "answer continued".into()
                })
            );
        }
    }
}
