//! The guest routes end to end over a real socket, on a store fake.

use std::time::Duration;

use futures::{SinkExt as _, StreamExt as _};
use hosted_runtimes_core::enrollment::EnrollmentGeneration;
use hosted_runtimes_core::guest::command::{
    CommandEvent, GuestPresence, RecordedFrame, RecordedOutcome, Sent, SentCommand,
};
use hosted_runtimes_core::guest::{
    ClaimVerdict, GuestClaim, GuestCredentialId, GuestIdentity, GuestStore,
};
use hosted_runtimes_core::runtime_update::RuntimeBundle;
use teammate_guest_protocol::command::{
    Capabilities, Capability, GuestCommand, GuestOutcome, HomeOutcome, RuntimeCommand,
    RuntimeOutcome, ScreenCommand, ScreenOutcome,
};
use teammate_guest_protocol::frame::{Build, HomeStatus, PROTOCOL_VERSION, Progress};
use teammate_guest_protocol::runtime::{
    GuestRuntimeOutcome, RuntimeRefusal, RuntimeUpdateProgress,
};
use tokio_tungstenite::tungstenite;
use uuid::Uuid;

use super::*;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));

#[derive(Debug, thiserror::Error)]
#[error("fake guest store failure")]
struct FakeError;

/// One live credential, a scripted claim verdict, and the presence rows.
struct FakeGuests {
    credential: GuestCredential,
    identity: GuestIdentity,
    verdict: ClaimVerdict,
    revoked: Arc<Mutex<bool>>,
    connections: Mutex<HashMap<ComputerId, GuestConnectionId>>,
}

impl GuestStore for FakeGuests {
    type Err = FakeError;

    async fn claim(&self, _claim: GuestClaim) -> Result<ClaimVerdict, FakeError> {
        Ok(self.verdict)
    }

    async fn authenticate(&self, hash: [u8; 32]) -> Result<Option<GuestIdentity>, FakeError> {
        let live = hash == self.credential.hash() && !*self.revoked.lock().unwrap();
        Ok(live.then_some(self.identity))
    }

    async fn revoked(
        &self,
        credentials: Vec<GuestCredentialId>,
    ) -> Result<Vec<GuestCredentialId>, FakeError> {
        if *self.revoked.lock().unwrap() {
            Ok(credentials)
        } else {
            Ok(Vec::new())
        }
    }

    async fn connected(&self, connection: GuestConnection) -> Result<(), FakeError> {
        self.connections
            .lock()
            .unwrap()
            .insert(connection.identity.computer_id, connection.id);
        Ok(())
    }

    async fn renew(
        &self,
        _replica: HarnessReplica,
        live: Vec<(ComputerId, GuestConnectionId)>,
    ) -> Result<Vec<GuestConnectionId>, FakeError> {
        let connections = self.connections.lock().unwrap();
        Ok(live
            .into_iter()
            .filter(|(computer, connection)| connections.get(computer) == Some(connection))
            .map(|(_, connection)| connection)
            .collect())
    }

    async fn disconnected(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
    ) -> Result<bool, FakeError> {
        let mut connections = self.connections.lock().unwrap();
        let current = connections.get(&computer_id) == Some(&connection);
        if current {
            connections.remove(&computer_id);
        }
        Ok(current)
    }
}

/// A sent command as the fake records it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CommandRow {
    outcome: Option<RecordedOutcome>,
    progressed: u32,
    acked: u32,
}

/// The commands sent to `COMPUTER`, by id, and the sockets whose presence
/// a command is sent to: the one held for `COMPUTER`, serving what the harness
/// sends as it connects (`screen.identify` and `browser.*`).
struct FakeCommands(Arc<Mutex<HashMap<Uuid, CommandRow>>>, Arc<GuestSockets>);

impl GuestCommandStore for FakeCommands {
    type Err = FakeError;

    async fn presence(&self, computer_id: ComputerId) -> Result<Option<GuestPresence>, FakeError> {
        Ok(self
            .1
            .connection_of(computer_id)
            .map(|connection| GuestPresence {
                replica: self.1.replica,
                connection,
                capabilities: vec![
                    Capability::ScreenIdentify,
                    Capability::BrowserLease,
                    Capability::BrowserNone,
                ],
            }))
    }

    async fn record_sent(&self, command: &SentCommand) -> Result<Sent, FakeError> {
        self.0
            .lock()
            .unwrap()
            .insert(command.id, CommandRow::default());
        Ok(Sent::Pending)
    }

    async fn outcome(&self, id: Uuid) -> Result<Option<RecordedOutcome>, FakeError> {
        Ok(self
            .0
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
        let mut rows = self.0.lock().unwrap();
        let Some(row) = rows.get_mut(&id).filter(|_| computer_id == COMPUTER) else {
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
        let mut rows = self.0.lock().unwrap();
        let Some(row) = rows.get_mut(&id).filter(|_| computer_id == COMPUTER) else {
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

    async fn record_ack(&self, _computer_id: ComputerId, id: Uuid) -> Result<(), FakeError> {
        if let Some(row) = self.0.lock().unwrap().get_mut(&id) {
            row.acked += 1;
        }
        Ok(())
    }

    async fn unsettled(
        &self,
        _computer_id: ComputerId,
        _capabilities: &[Capability],
    ) -> Result<bool, FakeError> {
        Ok(false)
    }
}

/// Keeps what is published, and forwards to the sockets it is given as the
/// runtime bus would to this replica; a command's waiters hear what is
/// published about it from when they subscribe.
#[derive(Default)]
struct FakeBus {
    published: Arc<Mutex<Vec<(Uuid, CommandEvent)>>>,
    sockets: Option<Arc<GuestSockets>>,
    waiters: Mutex<Vec<(Uuid, tokio::sync::mpsc::UnboundedSender<CommandEvent>)>>,
}

impl GuestCommandBus for FakeBus {
    type Err = FakeError;

    async fn forward(
        &self,
        computer_id: ComputerId,
        presence: &GuestPresence,
        envelope: Envelope,
    ) -> Result<(), FakeError> {
        if let Some(sockets) = &self.sockets {
            sockets.send(computer_id, presence.connection, envelope);
        }
        Ok(())
    }

    async fn subscribe(
        &self,
        id: Uuid,
    ) -> Result<futures::stream::BoxStream<'static, CommandEvent>, FakeError> {
        let (waiter, mut events) = tokio::sync::mpsc::unbounded_channel();
        self.waiters.lock().unwrap().push((id, waiter));
        Ok(futures::stream::poll_fn(move |cx| events.poll_recv(cx)).boxed())
    }

    async fn publish(&self, id: Uuid, event: &CommandEvent) -> Result<(), FakeError> {
        self.published.lock().unwrap().push((id, event.clone()));
        for (waiting, waiter) in self.waiters.lock().unwrap().iter() {
            if *waiting == id {
                // The waiter may have finished.
                let _ = waiter.send(event.clone());
            }
        }
        Ok(())
    }
}

/// What the computer lifecycle heard, in order.
#[derive(Default)]
struct RecordedPresence {
    heard: Mutex<Vec<(&'static str, ComputerId)>>,
    disconnected: tokio::sync::Notify,
}

impl GuestPresenceEvents for RecordedPresence {
    fn connected(&self, computer_id: ComputerId) -> futures::future::BoxFuture<'_, ()> {
        self.heard.lock().unwrap().push(("connected", computer_id));
        Box::pin(async {})
    }

    fn disconnected(&self, computer_id: ComputerId) -> futures::future::BoxFuture<'_, ()> {
        self.heard
            .lock()
            .unwrap()
            .push(("disconnected", computer_id));
        self.disconnected.notify_one();
        Box::pin(async {})
    }
}

struct Served {
    presence: Arc<RecordedPresence>,
    base: String,
    credential: String,
    routes: GuestRoutes<FakeGuests, FakeCommands, FakeBus>,
    revoked: Arc<Mutex<bool>>,
    commands: Arc<Mutex<HashMap<Uuid, CommandRow>>>,
    published: Arc<Mutex<Vec<(Uuid, CommandEvent)>>>,
    /// The computers whose harness was asked for, in order.
    harness_asked: Arc<Mutex<Vec<ComputerId>>>,
    /// The proxy pool a guest serving `browser.*` is pushed its lease from.
    browser: Arc<browser::test::FakeNetwork>,
}

/// `COMPUTER`'s harness.
const HARNESS: HarnessId =
    HarnessId::new_from_uuid(Uuid::from_u128(0x0197_0000_0000_7000_8000_0000_0000_0a01));

async fn serve(verdict: ClaimVerdict) -> Served {
    let credential = GuestCredential::generate();
    let raw = credential.expose().to_owned();
    let revoked = Arc::new(Mutex::new(false));
    let sockets = Arc::new(GuestSockets::new(HarnessReplica::from_uuid(
        Uuid::from_u128(7),
    )));
    let commands = FakeCommands(Arc::default(), Arc::clone(&sockets));
    let bus = FakeBus {
        sockets: Some(Arc::clone(&sockets)),
        ..FakeBus::default()
    };
    let rows = Arc::clone(&commands.0);
    let published = Arc::clone(&bus.published);
    let presence = Arc::new(RecordedPresence::default());
    let harness_asked = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::clone(&harness_asked);
    let browser = Arc::new(browser::test::FakeNetwork::default());
    *browser.lease.lock().unwrap() = browser::setting(browser::test::residential(None));
    let routes = GuestRoutes {
        commands: Arc::new(GuestCommandService::new(commands, bus)),
        guests: Arc::new(GuestService::new(FakeGuests {
            credential,
            identity: GuestIdentity {
                credential: GuestCredentialId::generate(),
                computer_id: COMPUTER,
                generation: EnrollmentGeneration::new(1),
            },
            verdict,
            revoked: Arc::clone(&revoked),
            connections: Mutex::new(HashMap::new()),
        })),
        sockets,
        claims: Arc::new(DialBudget::new(
            std::num::NonZeroU32::new(2).unwrap(),
            Duration::from_secs(60),
        )),
        dials: Arc::default(),
        timings: GuestTimings {
            hello_deadline: Duration::from_millis(300),
            heartbeat: Duration::from_millis(100),
            silence: Duration::from_secs(30),
        },
        presence: Some(Arc::clone(&presence) as Arc<dyn GuestPresenceEvents>),
        desired_runtime: None,
        harness_of: Some(Arc::new(move |computer_id| {
            asked.lock().unwrap().push(computer_id);
            Box::pin(async move { Ok((computer_id == COMPUTER).then_some(HARNESS)) })
        })),
        browser_network: Some(Arc::clone(&browser) as Arc<dyn GuestBrowserNetwork>),
        browser_rhythm: browser::BrowserRhythm::default(),
    };
    let app = router(routes.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    Served {
        presence,
        base: format!("127.0.0.1:{}", address.port()),
        credential: raw,
        routes,
        revoked,
        commands: rows,
        published,
        harness_asked,
        browser,
    }
}

type Client =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn dial_request(base: &str, bearer: Option<&str>) -> tungstenite::handshake::client::Request {
    use tungstenite::client::IntoClientRequest as _;
    let mut request = format!("ws://{base}/computers/guest/ws")
        .into_client_request()
        .unwrap();
    if let Some(bearer) = bearer {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    }
    request
}

async fn dial(served: &Served) -> Client {
    tokio_tungstenite::connect_async(dial_request(&served.base, Some(&served.credential)))
        .await
        .unwrap()
        .0
}

fn hello_frame(protocol: u16, generation: u64) -> tungstenite::Message {
    let frame = GuestFrame::Hello {
        hello: Hello {
            protocol,
            build: Build {
                version: "0.1.0".to_owned(),
                commit: "abc123".to_owned(),
            },
            // A newer daemon's capability rides along, unknown here.
            capabilities: Capabilities {
                known: vec![Capability::AgentDeliver],
                unknown: vec!["screenZoom".to_owned()],
            },
            image: None,
            generation,
            runtime: None,
            home: HomeStatus::Active,
        },
    };
    tungstenite::Message::text(serde_json::to_string(&frame).unwrap())
}

/// Read until the harness closes; the close code it sent.
async fn closed_with(client: &mut Client) -> u16 {
    loop {
        match client.next().await {
            Some(Ok(tungstenite::Message::Close(Some(frame)))) => return frame.code.into(),
            Some(Ok(tungstenite::Message::Close(None))) | None | Some(Err(_)) => {
                panic!("closed without a code")
            }
            Some(Ok(_)) => {}
        }
    }
}

/// Read until the harness pings.
async fn pinged(client: &mut Client) {
    loop {
        match client.next().await {
            Some(Ok(tungstenite::Message::Ping(_))) => return,
            Some(Ok(_)) => {}
            other => panic!("expected a ping, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_dial_without_a_live_credential_is_refused_before_the_upgrade() {
    let served = serve(ClaimVerdict::Granted).await;
    let other = GuestCredential::generate();
    for bearer in [None, Some("mhns_not_a_guest"), Some(other.expose())] {
        match tokio_tungstenite::connect_async(dial_request(&served.base, bearer)).await {
            Err(tungstenite::Error::Http(response)) => {
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_guest_that_says_hello_is_pinged_and_replaced_by_its_next_socket() {
    let spans = crate::test_spans::exported_spans();
    let served = serve(ClaimVerdict::Granted).await;
    let mut first = dial(&served).await;
    first.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut first).await;

    // The connect span ended with the admission, before the first ping.
    let connected = spans
        .exporter
        .get_finished_spans()
        .unwrap()
        .into_iter()
        .filter(|span| span.name == "teammates.guest.connect")
        .map(|span| {
            span.attributes
                .iter()
                .map(|attribute| (attribute.key.to_string(), attribute.value.to_string()))
                .collect::<HashMap<_, _>>()
        })
        .find(|attributes| {
            attributes.get("outcome").map(String::as_str) == Some("connected")
                && attributes.get("computer_id") == Some(&COMPUTER.to_string())
        })
        .expect("a connect span for the admitted socket");
    assert_eq!(connected["protocol"], PROTOCOL_VERSION.to_string());
    assert_eq!(connected["build.commit"], "abc123");
    assert_eq!(connected["capability_count"], "1");
    assert_eq!(connected["unknown_capability_count"], "1");
    assert_eq!(connected["unknown_capabilities"], "screenZoom");

    let recorded = served.routes.sockets.live();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].identity.computer_id, COMPUTER);

    let mut second = dial(&served).await;
    second.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    assert_eq!(closed_with(&mut first).await, 4409);
    pinged(&mut second).await;
    let live = served.routes.sockets.live();
    assert_eq!(live.len(), 1);
    assert_ne!(live[0].connection, recorded[0].connection);

    // The replaced socket's close was no disconnection of the computer;
    // the last socket's is.
    second.close(None).await.unwrap();
    tokio::time::timeout(
        Duration::from_secs(5),
        served.presence.disconnected.notified(),
    )
    .await
    .expect("the computer's disconnection");
    assert_eq!(
        *served.presence.heard.lock().unwrap(),
        [
            ("connected", COMPUTER),
            ("connected", COMPUTER),
            ("disconnected", COMPUTER)
        ]
    );
}

#[tokio::test]
async fn a_socket_whose_credential_is_revoked_is_closed_at_the_next_renewal() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut client).await;

    // Still held and recorded: a renewal closes nothing.
    renew(&served.routes.guests, &served.routes.sockets).await;
    assert_eq!(served.routes.sockets.live().len(), 1);

    *served.revoked.lock().unwrap() = true;
    renew(&served.routes.guests, &served.routes.sockets).await;
    assert_eq!(closed_with(&mut client).await, 4401);
    assert!(served.routes.sockets.live().is_empty());
}

#[tokio::test]
async fn a_hello_naming_another_generation_than_the_credentials_is_closed_as_revoked() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client.send(hello_frame(PROTOCOL_VERSION, 2)).await.unwrap();
    assert_eq!(closed_with(&mut client).await, 4401);
    assert!(served.routes.sockets.live().is_empty());
}

#[tokio::test]
async fn a_socket_without_this_protocols_hello_is_closed() {
    let served = serve(ClaimVerdict::Granted).await;

    let mut other_protocol = dial(&served).await;
    other_protocol
        .send(hello_frame(PROTOCOL_VERSION + 1, 1))
        .await
        .unwrap();
    assert_eq!(closed_with(&mut other_protocol).await, 4400);

    let mut not_hello = dial(&served).await;
    not_hello
        .send(tungstenite::Message::text(
            r#"{"frame":"event","event":{"event":"home","status":"active"}}"#,
        ))
        .await
        .unwrap();
    assert_eq!(closed_with(&mut not_hello).await, 4400);

    let mut silent = dial(&served).await;
    assert_eq!(closed_with(&mut silent).await, 4408);
    assert!(served.routes.sockets.live().is_empty());
}

/// Read until the harness sends a frame. Its pings never stop, so a frame that
/// is never sent fails the test here instead of hanging it.
async fn harness_frame(client: &mut Client) -> HarnessFrame {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match client.next().await {
                Some(Ok(tungstenite::Message::Text(text))) => {
                    return serde_json::from_str(text.as_str()).unwrap();
                }
                Some(Ok(tungstenite::Message::Ping(_))) => {}
                other => panic!("expected a frame, got {other:?}"),
            }
        }
    })
    .await
    .expect("a frame from the harness")
}

fn guest_frame(frame: &GuestFrame) -> tungstenite::Message {
    tungstenite::Message::text(serde_json::to_string(frame).unwrap())
}

#[tokio::test]
async fn a_forwarded_command_reaches_the_guest_and_its_outcome_is_recorded_then_acked() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut client).await;
    let connection = served.routes.sockets.live()[0].connection;

    // The sender recorded it before forwarding.
    let id = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0d01);
    served
        .commands
        .lock()
        .unwrap()
        .insert(id, CommandRow::default());
    let envelope = Envelope {
        id,
        traceparent: None,
        deadline_ms: 60_000,
        command: GuestCommand::Runtime(RuntimeCommand::Status {}),
    };
    // Another replica's command is not this one's to send.
    forward_command(
        &served.routes.sockets,
        &served.routes.commands,
        ForwardGuestCommand {
            guest_command_replica: Uuid::from_u128(8),
            guest_computer_id: COMPUTER,
            guest_connection: connection.as_uuid(),
            envelope: envelope.clone(),
        },
    )
    .await;
    forward_command(
        &served.routes.sockets,
        &served.routes.commands,
        ForwardGuestCommand {
            guest_command_replica: Uuid::from_u128(7),
            guest_computer_id: COMPUTER,
            guest_connection: connection.as_uuid(),
            envelope: envelope.clone(),
        },
    )
    .await;
    assert_eq!(
        harness_frame(&mut client).await,
        HarnessFrame::Command { envelope }
    );

    let outcome = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Applied {},
        from: None,
    });
    client
        .send(guest_frame(&GuestFrame::Progress {
            id,
            progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
        }))
        .await
        .unwrap();
    client
        .send(guest_frame(&GuestFrame::Outcome {
            id,
            outcome: outcome.clone(),
        }))
        .await
        .unwrap();
    assert_eq!(harness_frame(&mut client).await, HarnessFrame::Ack { id });
    // The guest replays it after a reconnect it thinks happened: acked again,
    // recorded once.
    client
        .send(guest_frame(&GuestFrame::Outcome {
            id,
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        }))
        .await
        .unwrap();
    assert_eq!(harness_frame(&mut client).await, HarnessFrame::Ack { id });

    assert_eq!(
        served.commands.lock().unwrap()[&id],
        CommandRow {
            outcome: Some(RecordedOutcome::Guest(outcome.clone())),
            progressed: 1,
            acked: 2,
        }
    );
    assert_eq!(
        *served.published.lock().unwrap(),
        vec![
            (
                id,
                CommandEvent::Progress {
                    progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
                }
            ),
            (id, CommandEvent::Outcome { outcome }),
        ]
    );
}

/// An agent computer runs no harnessd, so its guest is what tells the agent
/// its harness: on every connect of a guest serving `screen.identify`, and
/// never one that doesn't.
#[tokio::test]
async fn a_guest_serving_screen_identify_is_told_its_harness_on_connect() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut older = dial(&served).await;
    older.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut older).await;

    let mut client = dial(&served).await;
    client
        .send(guest_frame(&GuestFrame::Hello {
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                build: Build {
                    version: "0.1.0".to_owned(),
                    commit: "abc123".to_owned(),
                },
                capabilities: vec![Capability::AgentDeliver, Capability::ScreenIdentify].into(),
                image: None,
                generation: 1,
                runtime: Some("4".repeat(40)),
                home: HomeStatus::Active,
            },
        }))
        .await
        .unwrap();
    let HarnessFrame::Command { envelope } = harness_frame(&mut client).await else {
        panic!("expected a command");
    };
    assert_eq!(
        envelope.command,
        GuestCommand::Screen(ScreenCommand::Identify {
            harness_id: HARNESS.as_uuid(),
        })
    );
    client
        .send(guest_frame(&GuestFrame::Outcome {
            id: envelope.id,
            outcome: GuestOutcome::Screen(ScreenOutcome::Identified {}),
        }))
        .await
        .unwrap();
    assert_eq!(
        harness_frame(&mut client).await,
        HarnessFrame::Ack { id: envelope.id }
    );
    assert_eq!(
        served.commands.lock().unwrap()[&envelope.id].outcome,
        Some(RecordedOutcome::Guest(GuestOutcome::Screen(
            ScreenOutcome::Identified {}
        )))
    );
    // Only the guest that serves it was looked up for.
    assert_eq!(*served.harness_asked.lock().unwrap(), [COMPUTER]);
}

/// A guest serving `browser.*` is pushed its lease as it connects; what it
/// answers is the pool's observation, and its fallback events reach the pool.
#[tokio::test]
async fn a_guest_serving_browser_leases_is_pushed_its_lease_and_heard_when_it_falls_back() {
    use teammate_guest_protocol::browser::{
        BrowserCommand, BrowserFallback, BrowserOutcome, FallbackReason,
    };

    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client
        .send(guest_frame(&GuestFrame::Hello {
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                build: Build {
                    version: "0.1.0".to_owned(),
                    commit: "abc123".to_owned(),
                },
                capabilities: vec![Capability::BrowserLease, Capability::BrowserNone].into(),
                image: None,
                generation: 1,
                runtime: Some("4".repeat(40)),
                home: HomeStatus::Active,
            },
        }))
        .await
        .unwrap();
    let HarnessFrame::Command { envelope } = harness_frame(&mut client).await else {
        panic!("expected a command");
    };
    let GuestCommand::Browser(BrowserCommand::Lease { setting }) = &envelope.command else {
        panic!("expected a lease, got {:?}", envelope.command);
    };
    assert_eq!(
        (setting.proxy_id, setting.generation),
        (browser::test::PROXY, 3)
    );
    // Its sign-in is never recorded with the command.
    assert!(served.commands.lock().unwrap().contains_key(&envelope.id));
    client
        .send(guest_frame(&GuestFrame::Outcome {
            id: envelope.id,
            outcome: GuestOutcome::Browser(BrowserOutcome::Residential {}),
        }))
        .await
        .unwrap();
    assert_eq!(
        harness_frame(&mut client).await,
        HarnessFrame::Ack { id: envelope.id }
    );

    let fallback = BrowserFallback {
        reason: FallbackReason::ForwarderExited,
        id: Uuid::from_u128(0xf1),
        proxy_id: browser::test::PROXY,
        generation: 3,
    };
    let heard = served.browser.heard.notified();
    client
        .send(guest_frame(&GuestFrame::Event {
            event: GuestEvent::BrowserFallback { fallback },
        }))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), heard)
        .await
        .unwrap();
    assert_eq!(*served.browser.fell_back.lock().unwrap(), [fallback]);
    assert_eq!(
        served.browser.answered.lock().unwrap()[0],
        ((browser::test::PROXY, 3), BrowserOutcome::Residential {})
    );
}

#[tokio::test]
async fn a_command_for_a_socket_this_replica_no_longer_holds_is_undelivered() {
    let served = serve(ClaimVerdict::Granted).await;
    let id = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0d02);
    forward_command(
        &served.routes.sockets,
        &served.routes.commands,
        ForwardGuestCommand {
            guest_command_replica: Uuid::from_u128(7),
            guest_computer_id: COMPUTER,
            guest_connection: Uuid::from_u128(9),
            envelope: Envelope {
                id,
                traceparent: None,
                deadline_ms: 60_000,
                command: GuestCommand::Runtime(RuntimeCommand::Status {}),
            },
        },
    )
    .await;
    assert_eq!(
        *served.published.lock().unwrap(),
        vec![(id, CommandEvent::Undelivered {})]
    );
}

#[tokio::test]
async fn claims_answer_by_verdict_within_the_computers_budget() {
    let client = reqwest::Client::new();
    let body = serde_json::json!({ "generation": 1, "secret": "ab".repeat(32) });
    for (verdict, status) in [
        (ClaimVerdict::WrongSecret, StatusCode::UNAUTHORIZED),
        (ClaimVerdict::Superseded, StatusCode::GONE),
        (ClaimVerdict::Busy, StatusCode::SERVICE_UNAVAILABLE),
    ] {
        let served = serve(verdict).await;
        let response = client
            .post(format!(
                "http://{}/computers/{COMPUTER}/guest/claim",
                served.base
            ))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status.as_u16());
        if verdict == ClaimVerdict::Busy {
            assert_eq!(response.headers()["retry-after"], "2");
        }
    }

    let served = serve(ClaimVerdict::Granted).await;
    let url = format!("http://{}/computers/{COMPUTER}/guest/claim", served.base);
    let granted: serde_json::Value = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let credential = granted["credential"].as_str().unwrap();
    assert!(GuestCredential::parse(credential).is_ok());

    client.post(&url).json(&body).send().await.unwrap();
    let limited = client.post(&url).json(&body).send().await.unwrap();
    assert_eq!(limited.status().as_u16(), 429);
    assert!(limited.headers().contains_key("retry-after"));
}

/// A guest that answers every command at once with `outcome`, as a store
/// that already holds it.
struct AnsweredCommands {
    outcome: GuestOutcome,
    sent: Arc<Mutex<Vec<Capability>>>,
}

impl GuestCommandStore for AnsweredCommands {
    type Err = FakeError;

    async fn presence(&self, _computer_id: ComputerId) -> Result<Option<GuestPresence>, FakeError> {
        Ok(Some(GuestPresence {
            replica: HarnessReplica::from_uuid(Uuid::from_u128(7)),
            connection: GuestConnectionId::from_uuid(Uuid::from_u128(9)),
            capabilities: vec![Capability::RuntimeInstall, Capability::HomeRebuild],
        }))
    }

    async fn record_sent(&self, command: &SentCommand) -> Result<Sent, FakeError> {
        self.sent.lock().unwrap().push(command.capability);
        Ok(Sent::Finished(RecordedOutcome::Guest(self.outcome.clone())))
    }

    async fn outcome(&self, _id: Uuid) -> Result<Option<RecordedOutcome>, FakeError> {
        Ok(Some(RecordedOutcome::Guest(self.outcome.clone())))
    }

    async fn record_progress(
        &self,
        _computer_id: ComputerId,
        _id: Uuid,
    ) -> Result<Option<RecordedFrame>, FakeError> {
        Ok(None)
    }

    async fn record_outcome(
        &self,
        _computer_id: ComputerId,
        _id: Uuid,
        _outcome: &GuestOutcome,
    ) -> Result<Option<RecordedFrame>, FakeError> {
        Ok(None)
    }

    async fn record_ack(&self, _computer_id: ComputerId, _id: Uuid) -> Result<(), FakeError> {
        Ok(())
    }

    async fn unsettled(
        &self,
        _computer_id: ComputerId,
        _capabilities: &[Capability],
    ) -> Result<bool, FakeError> {
        Ok(false)
    }
}

/// The desired runtime 4.0.31, recording each install it hears of.
fn desired_release(installs: Arc<Mutex<Vec<(ComputerId, RunningRuntime)>>>) -> DesiredRuntime {
    DesiredRuntime {
        bundle: Arc::new(|| {
            Box::pin(async {
                Ok(Some(DesiredBundle {
                    release: semver::Version::new(4, 0, 31),
                    bundle: RuntimeBundle {
                        version: "4".repeat(40),
                        digest: "0b".repeat(32),
                        url: "https://teammate-runtime.s3.us-east-1.amazonaws.com/bundle"
                            .to_owned(),
                    },
                }))
            })
        }),
        installed: Arc::new(move |computer, running| {
            installs.lock().unwrap().push((computer, running));
            Box::pin(async { Ok(true) })
        }),
    }
}

/// A first install the guest applies is recorded as what the computer runs
/// (its bundle and release), so the release rollout doesn't send the same
/// bundle again; one it
/// refuses is not, and the next hand-off tries again.
#[tokio::test]
async fn an_applied_first_install_is_recorded_as_the_computers_release() {
    let installs = Arc::new(Mutex::new(Vec::new()));
    let desired = desired_release(Arc::clone(&installs));
    let finished = |result| GuestOutcome::Runtime(RuntimeOutcome::Finished { result, from: None });

    let sent = Arc::new(Mutex::new(Vec::new()));
    let refusing = GuestCommandService::new(
        AnsweredCommands {
            outcome: finished(GuestRuntimeOutcome::Refused {
                reason: RuntimeRefusal::AgentRunning,
            }),
            sent: Arc::clone(&sent),
        },
        FakeBus::default(),
    );
    let installed = tokio::sync::Mutex::new(false);
    assert!(!ensure_runtime(&refusing, COMPUTER, &installed, Some(&desired)).await);
    assert!(installs.lock().unwrap().is_empty());

    let applying = GuestCommandService::new(
        AnsweredCommands {
            outcome: finished(GuestRuntimeOutcome::Applied {}),
            sent: Arc::clone(&sent),
        },
        FakeBus::default(),
    );
    assert!(ensure_runtime(&applying, COMPUTER, &installed, Some(&desired)).await);
    assert_eq!(
        *installs.lock().unwrap(),
        vec![(
            COMPUTER,
            RunningRuntime {
                bundle: BundleIdentity {
                    commit: "4".repeat(40),
                    digest: "0b".repeat(32),
                },
                release: Some(semver::Version::new(4, 0, 31)),
            }
        )]
    );

    // Installed: no second install, nothing recorded again.
    assert!(ensure_runtime(&applying, COMPUTER, &installed, Some(&desired)).await);
    assert_eq!(installs.lock().unwrap().len(), 1);
    assert_eq!(
        *sent.lock().unwrap(),
        vec![Capability::RuntimeInstall, Capability::RuntimeInstall]
    );
}

/// A guest whose last switch failed is sent `home.rebuild`, once per
/// computer and image on a replica.
#[tokio::test]
async fn a_failed_switch_is_rebuilt_once_per_image() {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let commands = GuestCommandService::new(
        AnsweredCommands {
            outcome: GuestOutcome::Home(HomeOutcome::Rebuilt {}),
            sent: Arc::clone(&sent),
        },
        FakeBus::default(),
    );
    assert_eq!(
        rebuild_home(&commands, COMPUTER).await,
        Some(GuestOutcome::Home(HomeOutcome::Rebuilt {}))
    );
    assert_eq!(*sent.lock().unwrap(), vec![Capability::HomeRebuild]);

    let sockets = GuestSockets::new(HarnessReplica::from_uuid(Uuid::from_u128(7)));
    let image = Some("macro-box:1".to_owned());
    assert!(sockets.first_home_rebuild(COMPUTER, image.clone()));
    assert!(!sockets.first_home_rebuild(COMPUTER, image));
    assert!(sockets.first_home_rebuild(COMPUTER, Some("macro-box:2".to_owned())));
}

#[test]
fn unknown_capability_names_are_bounded_for_a_span() {
    let names: Vec<String> = (0..20)
        .map(|index| format!("{index}{}", "x".repeat(80)))
        .collect();
    let recorded = unknown_names(&names);
    assert_eq!(recorded.split(',').count(), MAX_UNKNOWN_NAMES);
    assert!(
        recorded
            .split(',')
            .all(|name| name.chars().count() == MAX_UNKNOWN_NAME_CHARS)
    );
}
