use super::*;
use agent_harness::domain::error::{HarnessError, Result};
use agent_harness::domain::model::{CommandOutcome, HarnessCommand};
use agent_harness::domain::ports::{CommandForwarder as _, CommandTarget};
use agent_harness::outbound::forward::RedisCommandForwarder;
use agent_session::domain::model::AgentSessionId;
use std::sync::atomic::{AtomicUsize, Ordering};

struct RecordingHarness {
    calls: AtomicUsize,
    fails: bool,
}

impl ForwardedCommands for RecordingHarness {
    async fn execute_forwarded(
        &self,
        session_id: AgentSessionId,
        _command: HarnessCommand,
    ) -> Result<CommandOutcome> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fails {
            return Err(HarnessError::Disconnected(session_id));
        }
        Ok(CommandOutcome::Completed)
    }
}

fn redis_client() -> redis::Client {
    let url = macro_env_var::optional_read_env_var("REDIS_URI")
        .ok()
        .flatten()
        .unwrap_or_else(|| "redis://127.0.0.1:6379".to_owned());
    redis::Client::open(url).expect("valid Redis URL")
}

async fn ready(readiness: &mut tokio::sync::watch::Receiver<bool>) {
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        readiness.wait_for(|ready| *ready),
    )
    .await
    .expect("consumer becomes ready")
    .expect("readiness channel remains open");
}

async fn wait_for_calls(harness: &RecordingHarness, expected: usize) {
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while harness.calls.load(Ordering::SeqCst) != expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("command is processed");
}

fn harness(fails: bool) -> Arc<RecordingHarness> {
    Arc::new(RecordingHarness {
        calls: AtomicUsize::new(0),
        fails,
    })
}

fn harness_id() -> HarnessId {
    HarnessId::new_from_uuid(macro_uuid::generate_uuid_v7())
}

#[tokio::test]
async fn a_command_executes_on_exactly_one_responsible_replica() {
    let redis = redis_client();
    let origin = ReplicaId::mint();
    let peer = ReplicaId::mint();
    let origin_harness = harness(false);
    let peer_harness = harness(false);
    let (origin_ready, mut origin_readiness) = tokio::sync::watch::channel(false);
    let origin_consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        origin,
        Arc::new(|_| false),
        Arc::clone(&origin_harness),
        origin_ready,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    let (peer_ready, mut peer_readiness) = tokio::sync::watch::channel(false);
    let peer_consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        peer,
        Arc::new(|_| false),
        Arc::clone(&peer_harness),
        peer_ready,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    ready(&mut origin_readiness).await;
    ready(&mut peer_readiness).await;

    let outcome = RedisCommandForwarder::new(redis)
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(peer),
        )
        .await
        .unwrap();

    assert_eq!(outcome, CommandOutcome::Completed);
    wait_for_calls(&peer_harness, 1).await;
    assert_eq!(origin_harness.calls.load(Ordering::SeqCst), 0);
    origin_consumer.abort();
    peer_consumer.abort();
}

#[tokio::test]
async fn a_responsible_replicas_error_does_not_fail_the_publish() {
    let redis = redis_client();
    let replica = ReplicaId::mint();
    let harness = harness(true);
    let (ready_tx, mut readiness) = tokio::sync::watch::channel(false);
    let consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        replica,
        Arc::new(|_| false),
        Arc::clone(&harness),
        ready_tx,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    ready(&mut readiness).await;

    let outcome = RedisCommandForwarder::new(redis)
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(replica),
        )
        .await
        .expect("the command publishes");

    assert_eq!(outcome, CommandOutcome::Completed);
    wait_for_calls(&harness, 1).await;
    consumer.abort();
}

#[tokio::test]
async fn publishing_without_an_owner_still_succeeds() {
    let redis = redis_client();
    let harness = harness(false);
    let (ready_tx, mut readiness) = tokio::sync::watch::channel(false);
    let consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        ReplicaId::mint(),
        Arc::new(|_| false),
        Arc::clone(&harness),
        ready_tx,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    ready(&mut readiness).await;

    let target = harness_id();
    let outcome = RedisCommandForwarder::new(redis)
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Harness(target),
        )
        .await
        .expect("the command publishes");

    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(harness.calls.load(Ordering::SeqCst), 0);
    consumer.abort();
}

#[tokio::test]
async fn overlapping_harness_connections_execute_once() {
    let redis = redis_client();
    let first = harness(false);
    let second = harness(false);
    let target = harness_id();
    let (first_ready, mut first_readiness) = tokio::sync::watch::channel(false);
    let first_consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        ReplicaId::mint(),
        Arc::new(move |harness| harness == target),
        Arc::clone(&first),
        first_ready,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    let (second_ready, mut second_readiness) = tokio::sync::watch::channel(false);
    let second_consumer = tokio::spawn(consume_runtime_commands(
        redis.clone(),
        ReplicaId::mint(),
        Arc::new(move |harness| harness == target),
        Arc::clone(&second),
        second_ready,
        empty_models(redis.clone()),
        no_delivery(),
    ));
    ready(&mut first_readiness).await;
    ready(&mut second_readiness).await;

    RedisCommandForwarder::new(redis)
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Harness(target),
        )
        .await
        .unwrap();

    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while first.calls.load(Ordering::SeqCst) + second.calls.load(Ordering::SeqCst) != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("command is processed");
    assert_eq!(
        first.calls.load(Ordering::SeqCst) + second.calls.load(Ordering::SeqCst),
        1
    );
    first_consumer.abort();
    second_consumer.abort();
}

fn empty_models(redis: redis::Client) -> MacrodModels {
    MacrodModels::new(
        agent_harness::outbound::runtime_registry::RuntimeRegistry::new(),
        redis,
        std::time::Duration::from_secs(2),
    )
}

fn no_delivery() -> ComputerBusHandlers {
    ComputerBusHandlers {
        deliver_agent: Arc::new(|_| Box::pin(async {})),
        forward_guest_command: Arc::new(|_| Box::pin(async {})),
    }
}

const AGENT_COMPUTER: hosted_runtimes::domain::ids::ComputerId =
    hosted_runtimes::domain::ids::ComputerId::new_from_uuid(uuid::Uuid::from_u128(
        0x0193_0000_0000_7000_8000_0000_0000_00c1,
    ));

/// Issues Ada's environment and records each issue.
#[derive(Default)]
struct AdaAgent {
    issued: std::sync::Mutex<
        Vec<(
            hosted_runtimes::domain::ids::ComputerId,
            hosted_runtimes::domain::enrollment::EnrollmentGeneration,
        )>,
    >,
    /// How long the authentication service takes to answer.
    answers_after: std::time::Duration,
    /// Each redelivery issued.
    redelivered: std::sync::Mutex<
        Vec<(
            hosted_runtimes::domain::ids::ComputerId,
            hosted_runtimes::domain::enrollment::EnrollmentGeneration,
        )>,
    >,
}

impl AdaAgent {
    /// Ada's enrollment with `api_key`, after `answers_after`.
    fn enrollment(
        &self,
        api_key: &str,
    ) -> hosted_runtimes::domain::agent::AgentEnrollmentFuture<'_> {
        let answers_after = self.answers_after;
        let api_key = api_key.to_owned();
        Box::pin(async move {
            tokio::time::sleep(answers_after).await;
            let mut values = std::collections::BTreeMap::new();
            values.insert(
                hosted_runtimes::domain::agent::AgentEnvKey::new("MACRO_API_KEY").unwrap(),
                api_key,
            );
            Ok(Some(hosted_runtimes::domain::agent::AgentEnrollment {
                agent_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
                    "macro|ada@agents.macro.invalid".to_owned(),
                )
                .unwrap(),
                env: hosted_runtimes::domain::agent::AgentEnv::new(values).unwrap(),
                browser_network_key: Some(hosted_runtimes::domain::agent::AgentSecret::new(
                    "mbn_ada".to_owned(),
                )),
            }))
        })
    }
}

impl hosted_runtimes::domain::agent::AgentEnrollmentSource for AdaAgent {
    fn issue(
        &self,
        computer: hosted_runtimes::domain::ids::ComputerId,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
    ) -> hosted_runtimes::domain::agent::AgentEnrollmentFuture<'_> {
        self.issued.lock().unwrap().push((computer, generation));
        self.enrollment("mak_ada")
    }

    fn redeliver(
        &self,
        computer: hosted_runtimes::domain::ids::ComputerId,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration,
    ) -> hosted_runtimes::domain::agent::AgentEnrollmentFuture<'_> {
        self.redelivered
            .lock()
            .unwrap()
            .push((computer, generation));
        self.enrollment("mak_ada_redelivered")
    }
}

type Sent = Arc<
    std::sync::Mutex<
        Vec<(
            hosted_runtimes::domain::ids::ComputerId,
            teammate_guest_protocol::command::AgentCommand,
        )>,
    >,
>;

fn recording_send(sent: Sent) -> SendAgent {
    Arc::new(move |computer, enrollment| {
        sent.lock()
            .unwrap()
            .push((computer, enrollment.deliver_command()));
        Box::pin(async { true })
    })
}

/// The agent's environment `send` handed the guest.
fn environment_of(
    command: &teammate_guest_protocol::command::AgentCommand,
) -> std::collections::BTreeMap<String, String> {
    match command {
        teammate_guest_protocol::command::AgentCommand::Deliver { environment, .. } => {
            environment.0.clone()
        }
        teammate_guest_protocol::command::AgentCommand::Remove {} => {
            panic!("not a delivery")
        }
    }
}

/// The socket the guest holds open on this replica throughout a test.
fn dial() -> hosted_runtimes::domain::guest::GuestConnectionId {
    static DIAL: std::sync::LazyLock<hosted_runtimes::domain::guest::GuestConnectionId> =
        std::sync::LazyLock::new(hosted_runtimes::domain::guest::GuestConnectionId::generate);
    *DIAL
}

/// This replica holds the agent computer's socket.
fn holding() -> GuestConnectionOf {
    Arc::new(|computer| (computer == AGENT_COMPUTER).then_some(dial()))
}

fn hand_off() -> DeliverAgent {
    DeliverAgent::new(
        AGENT_COMPUTER,
        hosted_runtimes::domain::enrollment::EnrollmentGeneration::new(2),
    )
}

#[tokio::test]
async fn the_replica_holding_the_socket_issues_the_agent_and_sends_it_down() {
    let agents = Arc::new(AdaAgent::default());
    let sent = Sent::default();

    deliver_agent_to_guest(
        hand_off(),
        agents.clone(),
        Arc::default(),
        holding(),
        recording_send(Arc::clone(&sent)),
    )
    .await;

    assert_eq!(
        *agents.issued.lock().unwrap(),
        vec![(
            AGENT_COMPUTER,
            hosted_runtimes::domain::enrollment::EnrollmentGeneration::new(2)
        )]
    );
    // The browser network key goes to the browser network, never the agent.
    let sent = sent.lock().unwrap();
    let [(computer, command)] = sent.as_slice() else {
        panic!("expected one hand-off, got {sent:?}");
    };
    assert_eq!(*computer, AGENT_COMPUTER);
    assert_eq!(
        environment_of(command),
        [("MACRO_API_KEY".to_owned(), "mak_ada".to_owned())]
            .into_iter()
            .collect()
    );
}

#[tokio::test]
async fn the_agent_is_handed_the_setup_trace_its_hand_off_carried() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let traceparents = Arc::new(std::sync::Mutex::new(Vec::new()));
    let send: SendAgent = {
        let traceparents = Arc::clone(&traceparents);
        Arc::new(move |_computer, _enrollment| {
            // The guest command takes the span it is sent from.
            traceparents
                .lock()
                .unwrap()
                .push(hosted_runtimes::domain::telemetry::traceparent());
            Box::pin(async { true })
        })
    };
    let mut request = hand_off();
    request.trace_context = [(
        "traceparent".to_owned(),
        "00-11111111111111111111111111111111-2222222222222222-01".to_owned(),
    )]
    .into_iter()
    .collect();

    let _guard = tracing::subscriber::set_default(subscriber);
    deliver_agent_to_guest(
        request,
        Arc::new(AdaAgent::default()),
        Arc::default(),
        holding(),
        send,
    )
    .await;

    let traceparents = traceparents.lock().unwrap();
    let [Some(traceparent)] = traceparents.as_slice() else {
        panic!("expected one hand-off with a traceparent, got {traceparents:?}");
    };
    assert!(
        traceparent.starts_with("00-11111111111111111111111111111111-"),
        "{traceparent}"
    );
}

/// Each issue retires the agent's previous key, so a replica without the
/// socket must not issue.
#[tokio::test]
async fn a_replica_without_the_socket_issues_nothing() {
    let agents = Arc::new(AdaAgent::default());
    let sent = Sent::default();

    deliver_agent_to_guest(
        hand_off(),
        agents.clone(),
        Arc::default(),
        Arc::new(|_| None),
        recording_send(Arc::clone(&sent)),
    )
    .await;

    assert!(agents.issued.lock().unwrap().is_empty());
    assert!(sent.lock().unwrap().is_empty());
}

/// The bus carries ids only, and a hand-off is told apart from the other
/// runtime bus events.
#[test]
fn a_hand_off_on_the_bus_carries_no_credential_and_reads_back_as_one() {
    let wire = serde_json::to_value(hand_off()).unwrap();
    let mut keys: Vec<&str> = wire
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["deliver_agent_computer", "generation", "trace_context"]
    );

    let read: RuntimeBusEvent = serde_json::from_value(wire).unwrap();
    assert!(matches!(read, RuntimeBusEvent::DeliverAgent(request) if request == hand_off()));
}

#[test]
fn a_guest_command_on_the_bus_reads_back_as_one() {
    use teammate_guest_protocol::command::{GuestCommand, RuntimeCommand};
    use teammate_guest_protocol::frame::Envelope;

    let envelope = Envelope {
        id: uuid::Uuid::from_u128(0xd01),
        traceparent: None,
        deadline_ms: 60_000,
        command: GuestCommand::Runtime(RuntimeCommand::Status {}),
    };
    let wire = serde_json::to_value(crate::computers::guest::ForwardGuestCommand {
        guest_command_replica: uuid::Uuid::from_u128(7),
        guest_computer_id: hosted_runtimes::domain::ids::ComputerId::new_from_uuid(
            uuid::Uuid::from_u128(0xc01),
        ),
        guest_connection: uuid::Uuid::from_u128(8),
        envelope: envelope.clone(),
    })
    .unwrap();

    let read: RuntimeBusEvent = serde_json::from_value(wire).unwrap();
    assert!(matches!(read, RuntimeBusEvent::GuestCommand(request) if request.envelope == envelope));
}

/// A hand-off sent again (the lifecycle repeats it until the agent reports
/// online) re-sends what this replica issued: issuing again would rotate the
/// key the starting agent already holds.
#[tokio::test]
async fn a_repeated_hand_off_sends_the_same_environment_without_issuing_again() {
    let agents = Arc::new(AdaAgent::default());
    let issued = Arc::new(IssuedAgents::default());
    let sent = Sent::default();

    for _ in 0..2 {
        deliver_agent_to_guest(
            hand_off(),
            agents.clone(),
            Arc::clone(&issued),
            holding(),
            recording_send(Arc::clone(&sent)),
        )
        .await;
    }

    assert_eq!(agents.issued.lock().unwrap().len(), 1);
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
}

/// Two hand-offs for one enrollment in flight at once (the first and its
/// redelivery) issue once: a second issue would rotate the key the first sent.
#[tokio::test(start_paused = true)]
async fn hand_offs_racing_for_one_enrollment_issue_it_once() {
    let agents = Arc::new(AdaAgent {
        answers_after: std::time::Duration::from_secs(1),
        ..AdaAgent::default()
    });
    let issued = Arc::new(IssuedAgents::default());
    let sent = Sent::default();
    let deliver = || {
        deliver_agent_to_guest(
            hand_off(),
            agents.clone(),
            Arc::clone(&issued),
            holding(),
            recording_send(Arc::clone(&sent)),
        )
    };

    tokio::join!(deliver(), deliver());

    assert_eq!(agents.issued.lock().unwrap().len(), 1);
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
}

/// A guest redialing while its agent starts may have met another replica,
/// which issued and so revoked the key kept here: a new dial issues again.
#[tokio::test]
async fn a_hand_off_on_a_new_dial_issues_again() {
    let agents = Arc::new(AdaAgent::default());
    let issued = Arc::new(IssuedAgents::default());
    let sent = Sent::default();
    let redial = hosted_runtimes::domain::guest::GuestConnectionId::generate();

    for connection in [dial(), redial] {
        deliver_agent_to_guest(
            hand_off(),
            agents.clone(),
            Arc::clone(&issued),
            Arc::new(move |computer| (computer == AGENT_COMPUTER).then_some(connection)),
            recording_send(Arc::clone(&sent)),
        )
        .await;
    }

    assert_eq!(agents.issued.lock().unwrap().len(), 2);
    assert_eq!(sent.lock().unwrap().len(), 2);
}

fn redelivery_on_the_bus() -> RedeliverAgent {
    RedeliverAgent {
        redeliver_agent_computer: AGENT_COMPUTER,
        generation: hosted_runtimes::domain::enrollment::EnrollmentGeneration::new(2),
        trace_context: std::collections::HashMap::new(),
        redelivery: uuid::Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_00d1),
    }
}

fn redelivery() -> DeliverAgent {
    redelivery_on_the_bus().into()
}

/// An operator's redelivery always issues afresh for the running guest,
/// sends it, and keeps it in place of what was kept: a later hand-off on the
/// dial never sends the superseded key.
#[tokio::test]
async fn a_redelivery_issues_afresh_and_replaces_what_this_replica_kept() {
    let agents = Arc::new(AdaAgent::default());
    let issued = Arc::new(IssuedAgents::default());
    let sent = Sent::default();
    let deliver = |request| {
        deliver_agent_to_guest(
            request,
            agents.clone(),
            Arc::clone(&issued),
            holding(),
            recording_send(Arc::clone(&sent)),
        )
    };

    assert_eq!(deliver(hand_off()).await, Some(true));
    assert_eq!(deliver(redelivery()).await, Some(true));
    assert_eq!(deliver(hand_off()).await, Some(true));

    assert_eq!(agents.issued.lock().unwrap().len(), 1);
    assert_eq!(
        *agents.redelivered.lock().unwrap(),
        vec![(
            AGENT_COMPUTER,
            hosted_runtimes::domain::enrollment::EnrollmentGeneration::new(2)
        )]
    );
    let keys: Vec<String> = sent
        .lock()
        .unwrap()
        .iter()
        .map(|(_, command)| environment_of(command)["MACRO_API_KEY"].clone())
        .collect();
    assert_eq!(
        keys,
        ["mak_ada", "mak_ada_redelivered", "mak_ada_redelivered"]
    );
}

/// Only the replica holding the guest's socket issues and answers.
#[tokio::test]
async fn a_redelivery_on_a_replica_without_the_socket_issues_nothing_and_answers_nothing() {
    let agents = Arc::new(AdaAgent::default());

    let delivered = deliver_agent_to_guest(
        redelivery(),
        agents.clone(),
        Arc::default(),
        Arc::new(|_| None),
        recording_send(Sent::default()),
    )
    .await;

    assert_eq!(delivered, None);
    assert!(agents.redelivered.lock().unwrap().is_empty());
}

/// The guest did not install it: the holder answers that it was not delivered.
#[tokio::test]
async fn a_redelivery_the_socket_refuses_is_answered_as_not_delivered() {
    let delivered = deliver_agent_to_guest(
        redelivery(),
        Arc::new(AdaAgent::default()),
        Arc::default(),
        holding(),
        Arc::new(|_, _| Box::pin(async { false })),
    )
    .await;

    assert_eq!(delivered, Some(false));
}

/// A redelivery is its own bus event, which reads back as one and never as
/// a first-start hand-off (whose issue would revoke the agent's key at once).
#[test]
fn a_redelivery_on_the_bus_reads_back_as_one_and_never_as_a_hand_off() {
    let wire = serde_json::to_value(redelivery_on_the_bus()).unwrap();
    assert_eq!(wire["redelivery"], "01930000-0000-7000-8000-0000000000d1");
    assert!(serde_json::from_value::<DeliverAgent>(wire.clone()).is_err());

    let read: RuntimeBusEvent = serde_json::from_value(wire).unwrap();
    assert!(
        matches!(read, RuntimeBusEvent::RedeliverAgent(request) if request == redelivery_on_the_bus())
    );
}
