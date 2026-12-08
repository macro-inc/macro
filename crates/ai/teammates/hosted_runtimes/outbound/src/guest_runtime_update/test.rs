use std::sync::Mutex;

use teammate_guest_protocol::runtime::{GuestRuntimeOutcome, RuntimeRefusal};

use hosted_runtimes_core::runtime_update::RuntimeUpdateResult;

use super::*;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));
const UPDATE: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0e01);

/// Answers every command with scripted progress, then a scripted outcome.
struct FakeCommands {
    progress: Vec<Progress>,
    outcome: Mutex<Option<Result<GuestOutcome, GuestCommandError>>>,
    sent: Mutex<Vec<(ComputerId, Envelope)>>,
    unsettled: bool,
}

impl GuestCommands for FakeCommands {
    async fn send(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> Result<GuestOutcome, GuestCommandError> {
        self.sent.lock().unwrap().push((computer_id, envelope));
        for step in &self.progress {
            progress.send(step.clone()).unwrap();
        }
        self.outcome.lock().unwrap().take().unwrap()
    }

    async fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> Result<bool, GuestCommandError> {
        assert_eq!(computer_id, COMPUTER);
        assert_eq!(
            capabilities,
            [Capability::RuntimeUpdate, Capability::RuntimeInstall]
        );
        Ok(self.unsettled)
    }
}

fn commands(
    progress: Vec<Progress>,
    outcome: Result<GuestOutcome, GuestCommandError>,
) -> GuestSocketRuntimeUpdate<FakeCommands> {
    GuestSocketRuntimeUpdate::new(FakeCommands {
        progress,
        outcome: Mutex::new(Some(outcome)),
        sent: Mutex::new(Vec::new()),
        unsettled: false,
    })
}

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: "a".repeat(40),
        digest: "b".repeat(64),
        url: "https://bundles.example/agent-runtime-bundles/x/runtime.tar.zst".to_owned(),
    }
}

#[tokio::test]
async fn an_update_sends_runtime_update_under_its_id_and_reports_steps_and_the_result() {
    let update = commands(
        vec![
            Progress::Runtime(RuntimeUpdateProgress::Replacing {
                from: "image".to_owned(),
            }),
            Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
            Progress::Runtime(RuntimeUpdateProgress::Restarted {}),
        ],
        Ok(GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::RolledBack {},
            from: Some("image".to_owned()),
        })),
    );
    let (progress, mut reported) = tokio::sync::mpsc::unbounded_channel();

    let report = update
        .update_guest_runtime(COMPUTER, UPDATE, &bundle(), progress)
        .await
        .unwrap();
    assert_eq!(
        report,
        GuestRuntimeUpdateReport {
            result: RuntimeUpdateOutcome::RolledBack.into(),
            from_version: Some("image".to_owned()),
        }
    );
    let mut steps = Vec::new();
    while let Some(step) = reported.recv().await {
        steps.push(step);
    }
    assert_eq!(
        steps,
        vec![
            RuntimeUpdateProgress::Replacing {
                from: "image".to_owned()
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
        ]
    );
    let sent = update.commands.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, COMPUTER);
    assert_eq!(sent[0].1.id, UPDATE);
    assert_eq!(sent[0].1.deadline_ms, 900_000);
    assert_eq!(
        sent[0].1.command,
        GuestCommand::Runtime(RuntimeCommand::Update { bundle: bundle() })
    );
}

#[tokio::test]
async fn busy_unsupported_and_expired_end_the_update_and_a_lost_outcome_is_unknown() {
    for (outcome, expected) in [
        (
            Ok(GuestOutcome::Runtime(RuntimeOutcome::Busy {})),
            RuntimeUpdateOutcome::Busy.into(),
        ),
        (
            Err(GuestCommandError::Unsupported(Capability::RuntimeUpdate)),
            RuntimeUpdateOutcome::Refused.into(),
        ),
        // A retry whose command expired ends the update.
        (
            Err(GuestCommandError::Expired),
            RuntimeUpdateOutcome::Expired.into(),
        ),
        // The guest's refusal keeps its reason.
        (
            Ok(GuestOutcome::Runtime(RuntimeOutcome::Finished {
                result: GuestRuntimeOutcome::Refused {
                    reason: RuntimeRefusal::AgentInactive,
                },
                from: None,
            })),
            RuntimeUpdateResult {
                outcome: RuntimeUpdateOutcome::Refused,
                refusal: Some(RuntimeRefusal::AgentInactive),
            },
        ),
    ] {
        let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();
        let report = commands(Vec::new(), outcome)
            .update_guest_runtime(COMPUTER, UPDATE, &bundle(), progress)
            .await
            .unwrap();
        assert_eq!(
            report,
            GuestRuntimeUpdateReport {
                result: expected,
                from_version: None,
            }
        );
    }

    for outcome in [
        Err(GuestCommandError::TimedOut),
        Err(GuestCommandError::NotConnected),
        Ok(GuestOutcome::Runtime(RuntimeOutcome::Selected {
            version: None,
        })),
    ] {
        let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();
        assert!(
            commands(Vec::new(), outcome)
                .update_guest_runtime(COMPUTER, UPDATE, &bundle(), progress)
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn a_runtime_command_without_an_outcome_holds_settlement() {
    let mut update = commands(
        Vec::new(),
        Ok(GuestOutcome::Runtime(RuntimeOutcome::Busy {})),
    );
    assert!(update.runtime_update_settled(COMPUTER).await.is_ok());
    update.commands.unsettled = true;
    assert!(matches!(
        update.runtime_update_settled(COMPUTER).await,
        Err(GuestSocketUpdateError::RecoveryPending)
    ));
}
