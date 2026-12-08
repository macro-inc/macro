use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use teammate_guest_protocol::command::{GuestCommand, RuntimeCommand};
use teammate_guest_protocol::runtime::{GuestRuntimeOutcome, RuntimeBundle, RuntimeUpdateProgress};

use super::*;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));
const OTHER_COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c02));
const COMMAND: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0d01);

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    computer_id: ComputerId,
    capability: Capability,
    outcome: Option<RecordedOutcome>,
    progressed: u32,
    acked: u32,
}

/// What the store holds, shared with the bus so a forward can play the guest.
#[derive(Default)]
struct Shared {
    presence: Mutex<Option<GuestPresence>>,
    rows: Mutex<HashMap<Uuid, Row>>,
}

struct FakeStore(Arc<Shared>);

impl GuestCommandStore for FakeStore {
    type Err = FakeError;

    async fn presence(&self, _computer_id: ComputerId) -> Result<Option<GuestPresence>, FakeError> {
        Ok(self.0.presence.lock().unwrap().clone())
    }

    async fn record_sent(&self, command: &SentCommand) -> Result<Sent, FakeError> {
        let mut rows = self.0.rows.lock().unwrap();
        let row = rows.entry(command.id).or_insert(Row {
            computer_id: command.computer_id,
            capability: command.capability,
            outcome: None,
            progressed: 0,
            acked: 0,
        });
        if row.computer_id != command.computer_id || row.capability != command.capability {
            return Ok(Sent::Mismatch);
        }
        Ok(match &row.outcome {
            Some(outcome) => Sent::Finished(outcome.clone()),
            None => Sent::Pending,
        })
    }

    async fn outcome(&self, id: Uuid) -> Result<Option<RecordedOutcome>, FakeError> {
        Ok(self
            .0
            .rows
            .lock()
            .unwrap()
            .get(&id)
            .and_then(|row| row.outcome.clone()))
    }

    async fn record_progress(
        &self,
        computer_id: ComputerId,
        id: Uuid,
    ) -> Result<Option<RecordedFrame>, FakeError> {
        let mut rows = self.0.rows.lock().unwrap();
        let Some(row) = rows
            .get_mut(&id)
            .filter(|row| row.computer_id == computer_id)
        else {
            return Ok(None);
        };
        row.progressed += 1;
        Ok(Some(RecordedFrame {
            first: true,
            traceparent: None,
        }))
    }

    async fn record_outcome(
        &self,
        computer_id: ComputerId,
        id: Uuid,
        outcome: &GuestOutcome,
    ) -> Result<Option<RecordedFrame>, FakeError> {
        let mut rows = self.0.rows.lock().unwrap();
        let Some(row) = rows
            .get_mut(&id)
            .filter(|row| row.computer_id == computer_id)
        else {
            return Ok(None);
        };
        let first = row.outcome.is_none();
        if first {
            row.outcome = Some(RecordedOutcome::Guest(outcome.clone()));
        }
        Ok(Some(RecordedFrame {
            first,
            traceparent: None,
        }))
    }

    async fn record_ack(&self, computer_id: ComputerId, id: Uuid) -> Result<(), FakeError> {
        if let Some(row) = self
            .0
            .rows
            .lock()
            .unwrap()
            .get_mut(&id)
            .filter(|row| row.computer_id == computer_id)
        {
            row.acked += 1;
        }
        Ok(())
    }

    async fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> Result<bool, FakeError> {
        Ok(self.0.rows.lock().unwrap().values().any(|row| {
            row.computer_id == computer_id
                && row.outcome.is_none()
                && capabilities.contains(&row.capability)
        }))
    }
}

/// What a forward does in place of a guest: here, record an outcome straight
/// into the store, as another replica would.
type OnForward = Box<dyn Fn(&Shared, &Envelope) + Send + Sync>;

struct FakeBus {
    shared: Arc<Shared>,
    /// The streams successive subscriptions get; then one that never ends.
    subscriptions: Mutex<VecDeque<BoxStream<'static, CommandEvent>>>,
    forwarded: Arc<Mutex<Vec<Envelope>>>,
    published: Arc<Mutex<Vec<(Uuid, CommandEvent)>>>,
    on_forward: Option<OnForward>,
}

impl GuestCommandBus for FakeBus {
    type Err = FakeError;

    async fn forward(
        &self,
        computer_id: ComputerId,
        presence: &GuestPresence,
        envelope: Envelope,
    ) -> Result<(), FakeError> {
        assert_eq!(computer_id, COMPUTER);
        assert_eq!(
            presence.replica,
            HarnessReplica::from_uuid(Uuid::from_u128(7))
        );
        if let Some(on_forward) = &self.on_forward {
            on_forward(&self.shared, &envelope);
        }
        self.forwarded.lock().unwrap().push(envelope);
        Ok(())
    }

    async fn subscribe(&self, _id: Uuid) -> Result<BoxStream<'static, CommandEvent>, FakeError> {
        Ok(self
            .subscriptions
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| futures::stream::pending().boxed()))
    }

    async fn publish(&self, id: Uuid, event: &CommandEvent) -> Result<(), FakeError> {
        self.published.lock().unwrap().push((id, event.clone()));
        Ok(())
    }
}

struct Harness {
    service: GuestCommandService<FakeStore, FakeBus>,
    shared: Arc<Shared>,
    forwarded: Arc<Mutex<Vec<Envelope>>>,
    published: Arc<Mutex<Vec<(Uuid, CommandEvent)>>>,
}

fn harness(
    capabilities: Vec<Capability>,
    subscriptions: Vec<BoxStream<'static, CommandEvent>>,
    on_forward: Option<OnForward>,
) -> Harness {
    let shared = Arc::new(Shared::default());
    *shared.presence.lock().unwrap() = Some(GuestPresence {
        replica: HarnessReplica::from_uuid(Uuid::from_u128(7)),
        connection: GuestConnectionId::from_uuid(Uuid::from_u128(8)),
        capabilities,
    });
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let published = Arc::new(Mutex::new(Vec::new()));
    Harness {
        service: GuestCommandService::new(
            FakeStore(Arc::clone(&shared)),
            FakeBus {
                shared: Arc::clone(&shared),
                subscriptions: Mutex::new(subscriptions.into()),
                forwarded: Arc::clone(&forwarded),
                published: Arc::clone(&published),
                on_forward,
            },
        ),
        shared,
        forwarded,
        published,
    }
}

fn update_envelope() -> Envelope {
    Envelope {
        id: COMMAND,
        traceparent: None,
        deadline_ms: 60_000,
        command: GuestCommand::Runtime(RuntimeCommand::Update {
            bundle: RuntimeBundle {
                version: "a".repeat(40),
                digest: "b".repeat(64),
                url: "https://bundles.example/agent-runtime-bundles/x/runtime.tar.zst".to_owned(),
            },
        }),
    }
}

fn applied() -> GuestOutcome {
    GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Applied {},
        from: Some("c".repeat(40)),
    })
}

fn pending_row() -> Row {
    Row {
        computer_id: COMPUTER,
        capability: Capability::RuntimeUpdate,
        outcome: None,
        progressed: 0,
        acked: 0,
    }
}

#[tokio::test]
async fn a_command_the_guests_hello_did_not_list_is_refused_and_never_recorded() {
    let harness = harness(vec![Capability::AgentDeliver], Vec::new(), None);
    let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();

    let refused = harness
        .service
        .send(COMPUTER, update_envelope(), progress.clone())
        .await;
    assert!(matches!(
        refused,
        Err(GuestCommandError::Unsupported(Capability::RuntimeUpdate))
    ));

    *harness.shared.presence.lock().unwrap() = None;
    let absent = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await;
    assert!(matches!(absent, Err(GuestCommandError::NotConnected)));

    assert!(harness.shared.rows.lock().unwrap().is_empty());
    assert!(harness.forwarded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_waiter_hears_progress_and_the_outcome_and_a_retry_finds_it_recorded() {
    let events = futures::stream::iter([
        CommandEvent::Progress {
            progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
        },
        CommandEvent::Outcome { outcome: applied() },
    ])
    .chain(futures::stream::pending())
    .boxed();
    // The guest's outcome lands in the row as the bus delivers it.
    let harness = harness(
        vec![Capability::RuntimeUpdate],
        vec![events],
        Some(Box::new(|shared: &Shared, envelope: &Envelope| {
            shared
                .rows
                .lock()
                .unwrap()
                .get_mut(&envelope.id)
                .unwrap()
                .outcome = Some(RecordedOutcome::Guest(applied()));
        })),
    );
    let (progress, mut reported) = tokio::sync::mpsc::unbounded_channel();

    let outcome = harness
        .service
        .send(COMPUTER, update_envelope(), progress.clone())
        .await
        .unwrap();
    assert_eq!(outcome, applied());
    assert_eq!(
        reported.recv().await,
        Some(Progress::Runtime(RuntimeUpdateProgress::Fenced {}))
    );
    let forwarded = harness.forwarded.lock().unwrap().clone();
    assert_eq!(forwarded.len(), 1);
    assert_eq!(forwarded[0].id, COMMAND);
    assert_eq!(forwarded[0].command, update_envelope().command);

    // The same id again: the recorded outcome, nothing sent.
    let again = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await
        .unwrap();
    assert_eq!(again, applied());
    assert_eq!(harness.forwarded.lock().unwrap().len(), 1);
    assert!(
        !harness
            .service
            .unsettled(COMPUTER, &[Capability::RuntimeUpdate])
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_waiter_reads_an_outcome_that_landed_while_it_was_not_subscribed() {
    // The first subscription is lost at once; the outcome lands meanwhile,
    // so no stream ever carries it.
    let harness = harness(
        vec![Capability::RuntimeUpdate],
        vec![futures::stream::empty().boxed()],
        Some(Box::new(|shared: &Shared, envelope: &Envelope| {
            shared
                .rows
                .lock()
                .unwrap()
                .get_mut(&envelope.id)
                .unwrap()
                .outcome = Some(RecordedOutcome::Guest(applied()));
        })),
    );
    let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();

    let outcome = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await
        .unwrap();
    assert_eq!(outcome, applied());
    // Resubscribing reads the row; it never sends the command again.
    assert_eq!(harness.forwarded.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_waiter_gives_up_at_the_deadline_and_the_command_stays_unsettled() {
    let harness = harness(vec![Capability::RuntimeUpdate], Vec::new(), None);
    let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();

    let waited = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await;
    assert!(matches!(waited, Err(GuestCommandError::TimedOut)));
    assert!(
        harness
            .service
            .unsettled(COMPUTER, &[Capability::RuntimeUpdate])
            .await
            .unwrap()
    );
    assert!(
        !harness
            .service
            .unsettled(COMPUTER, &[Capability::HomeRebuild])
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn an_id_sent_as_another_command_is_refused() {
    let harness = harness(
        vec![Capability::RuntimeStatus, Capability::RuntimeUpdate],
        Vec::new(),
        None,
    );
    harness.shared.rows.lock().unwrap().insert(
        COMMAND,
        Row {
            capability: Capability::RuntimeStatus,
            ..pending_row()
        },
    );
    let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();

    let reused = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await;
    assert!(matches!(reused, Err(GuestCommandError::IdReused)));
    assert!(harness.forwarded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_outcome_is_recorded_once_and_published_once() {
    let harness = harness(vec![Capability::RuntimeUpdate], Vec::new(), None);
    harness
        .shared
        .rows
        .lock()
        .unwrap()
        .insert(COMMAND, pending_row());
    let rolled_back = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::RolledBack {},
        from: None,
    });

    harness
        .service
        .progressed(
            COMPUTER,
            COMMAND,
            Progress::Runtime(RuntimeUpdateProgress::Restarted {}),
        )
        .await
        .unwrap();
    harness
        .service
        .finished(COMPUTER, COMMAND, applied())
        .await
        .unwrap();
    harness.service.acked(COMPUTER, COMMAND).await.unwrap();
    // A replay after a reconnect, even one that says otherwise, keeps the
    // first and may be acked again.
    harness
        .service
        .finished(COMPUTER, COMMAND, rolled_back.clone())
        .await
        .unwrap();
    harness.service.acked(COMPUTER, COMMAND).await.unwrap();
    // Another computer's frame for this id is no command of its own.
    harness
        .service
        .finished(OTHER_COMPUTER, COMMAND, rolled_back)
        .await
        .unwrap();

    let row = harness.shared.rows.lock().unwrap()[&COMMAND].clone();
    assert_eq!(
        row,
        Row {
            outcome: Some(RecordedOutcome::Guest(applied())),
            progressed: 1,
            acked: 2,
            ..pending_row()
        }
    );
    assert_eq!(
        *harness.published.lock().unwrap(),
        vec![
            (
                COMMAND,
                CommandEvent::Progress {
                    progress: Progress::Runtime(RuntimeUpdateProgress::Restarted {}),
                }
            ),
            (COMMAND, CommandEvent::Outcome { outcome: applied() }),
        ]
    );
}

#[tokio::test]
async fn a_retry_of_an_expired_command_is_expired_and_a_late_outcome_is_not_kept() {
    let harness = harness(vec![Capability::RuntimeUpdate], Vec::new(), None);
    harness.shared.rows.lock().unwrap().insert(
        COMMAND,
        Row {
            outcome: Some(RecordedOutcome::Expired),
            ..pending_row()
        },
    );
    let (progress, _reported) = tokio::sync::mpsc::unbounded_channel();

    let retried = harness
        .service
        .send(COMPUTER, update_envelope(), progress)
        .await;
    assert!(matches!(retried, Err(GuestCommandError::Expired)));
    assert!(harness.forwarded.lock().unwrap().is_empty());

    // The guest's outcome after the expiry is acked, but neither kept nor
    // published.
    harness
        .service
        .finished(COMPUTER, COMMAND, applied())
        .await
        .unwrap();
    harness.service.acked(COMPUTER, COMMAND).await.unwrap();
    assert_eq!(
        harness.shared.rows.lock().unwrap()[&COMMAND],
        Row {
            outcome: Some(RecordedOutcome::Expired),
            acked: 1,
            ..pending_row()
        }
    );
    assert!(harness.published.lock().unwrap().is_empty());
}
