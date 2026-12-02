use std::convert::Infallible;

use computer_screen::domain::models::Driver;

use super::super::tunnel::TunnelExited;
use super::*;

#[tokio::test(start_paused = true)]
async fn an_awake_computer_is_not_announced_as_waking() {
    let mut told = false;
    let (woken, notice) = noticed_after(async { Woken::Up }, WAKING_NOTICE_AFTER, async {
        told = true;
        Ok::<(), Infallible>(())
    })
    .await;

    assert_eq!(woken, Woken::Up);
    assert!(notice.is_ok());
    assert!(!told, "an awake computer answers before the notice is due");
}

#[tokio::test(start_paused = true)]
async fn a_hibernated_computer_is_announced_once_and_then_awaited() {
    let mut told = 0;
    let (woken, notice) = noticed_after(
        async {
            // A restore and the runtime's dial.
            tokio::time::sleep(Duration::from_secs(4)).await;
            Woken::StillWaking
        },
        WAKING_NOTICE_AFTER,
        async {
            told += 1;
            Ok::<(), Infallible>(())
        },
    )
    .await;

    assert_eq!(woken, Woken::StillWaking);
    assert!(notice.is_ok());
    assert_eq!(told, 1);
}

#[test]
fn the_state_says_whether_the_computer_is_waking() {
    let state = ServerMessage::State {
        driver: None,
        lease_id: None,
        driving_here: false,
        agent_held: false,
        surface: Surface::Desktop,
        transport: Transport::Vnc,
        viewers: 1,
        waking: true,
        activity: None,
    };

    assert_eq!(
        serde_json::to_value(&state).unwrap(),
        serde_json::json!({
            "type": "state",
            "driver": null,
            "leaseId": null,
            "drivingHere": false,
            "agentHeld": false,
            "surface": "desktop",
            "transport": "vnc",
            "viewers": 1,
            "waking": true,
            "activity": null,
        })
    );
}

#[test]
fn a_viewer_leaving_or_the_fleet_saying_gone_needs_no_question() {
    assert_eq!(
        media_ending(Ok(MediaEnd::ViewerClosed)).unwrap().reason,
        EndReason::Stopped
    );
    assert_eq!(
        media_ending(Err(MediaError::Tunnel(TunnelError::ComputerOff)))
            .unwrap()
            .reason,
        EndReason::ComputerOff
    );
}

#[test]
fn a_stopped_computer_is_off_whatever_broke() {
    for stopped in [StoppedShort::GuestClosed, StoppedShort::TunnelFailed] {
        let ending = stopped_short_ending(stopped, Ok(ComputerPower::NotRunning));
        assert_eq!(ending.reason, EndReason::ComputerOff);
        assert_eq!(ending.error, None);
    }
}

#[test]
fn a_running_computer_whose_tunnel_failed_says_so() {
    for failure in [
        MediaError::Tunnel(TunnelError::MissingMarker),
        MediaError::Tunnel(TunnelError::Unreachable("host agent down".to_owned())),
        MediaError::Io(std::io::Error::other(TunnelExited::Code(1))),
    ] {
        let stopped = media_ending(Err(failure)).unwrap_err();
        assert_eq!(stopped, StoppedShort::TunnelFailed);
        let ending = stopped_short_ending(stopped, Ok(ComputerPower::Running));
        assert_eq!(ending.reason, EndReason::Error);
        // The fleet's own words stay in the log.
        assert_eq!(
            ending.error,
            Some((
                ErrorCode::TunnelFailed,
                "could not reach the computer's screen".to_owned()
            ))
        );
    }
}

#[test]
fn a_running_computer_whose_screen_closed_says_so() {
    let stopped = media_ending(Ok(MediaEnd::GuestClosed)).unwrap_err();
    let ending = stopped_short_ending(stopped, Ok(ComputerPower::Running));

    assert_eq!(ending.reason, EndReason::Error);
    assert_eq!(
        ending.error,
        Some((
            ErrorCode::SourceUnavailable,
            "the computer's screen closed".to_owned()
        ))
    );
}

#[test]
fn an_unknown_power_names_the_failure_rather_than_guess_off() {
    let ending = stopped_short_ending(
        StoppedShort::TunnelFailed,
        Err(TunnelError::Unreachable("database down".to_owned())),
    );

    assert_eq!(ending.reason, EndReason::Error);
}

fn lease_of(user: &str, session: SessionId) -> Lease {
    Lease {
        computer_id: ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0)),
        session_id: session,
        driver: Driver {
            user_id: MacroUserIdStr::try_from(format!("macro|{user}@example.com")).unwrap(),
            name: Some("Alice".to_owned()),
        },
        agent_user_id: None,
        started_at: chrono::Utc::now(),
        expires_at: chrono::Utc::now(),
    }
}

#[test]
fn a_tab_whose_lease_moved_to_another_tab_is_told_it_does_not_drive_here() {
    let first_tab = SessionId::new();
    let second_tab = SessionId::new();
    let moved = lease_of("alice", second_tab);

    assert!(!drives_here(Some(&moved), first_tab));
    assert!(drives_here(Some(&moved), second_tab));
    assert!(!drives_here(None, second_tab));
}

#[test]
fn any_tab_of_the_driver_may_hand_back_and_nobody_else() {
    let moved = lease_of("alice", SessionId::new());
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    let bob = MacroUserIdStr::try_from("macro|bob@example.com".to_owned()).unwrap();

    assert!(may_hand_back(Some(&moved), &alice));
    assert!(!may_hand_back(Some(&moved), &bob));
    assert!(!may_hand_back(None, &alice));
}

/// A guest port that accepts and then says nothing, ever.
struct SilentXvnc;

impl GuestTunnel for SilentXvnc {
    fn open(
        &self,
        _computer: ComputerId,
        _port: GuestPort,
        _role: TunnelRole,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<super::super::tunnel::GuestStream, TunnelError>> + Send + '_,
        >,
    > {
        Box::pin(async {
            let (harness_end, guest_end) = tokio::io::duplex(1024);
            // Held open, never written.
            std::mem::forget(guest_end);
            let (reader, writer) = tokio::io::split(harness_end);
            let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
            let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
            Ok(tokio::io::join(reader, writer))
        })
    }
}

#[tokio::test(start_paused = true)]
async fn an_xvnc_that_never_answers_gives_up_the_injector_in_time() {
    let computer = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0));

    let connected = tokio::time::timeout(
        INJECTOR_HANDSHAKE_TIMEOUT * 2,
        connect_injector(Arc::new(SilentXvnc), computer),
    )
    .await
    .expect("the handshake waited forever");

    assert!(connected.is_err());
}

mod over_the_wire {
    //! The socket's loop against a real WebSocket client, a fake Xvnc and
    //! the real lease in Postgres.

    use std::sync::atomic::{AtomicBool, Ordering};

    use axum::extract::WebSocketUpgrade;
    use computer_screen::outbound::lease_changes::PgLeaseChanges;
    use computer_screen::outbound::pg::PgScreenRepo;
    use futures::{SinkExt as _, StreamExt as _};
    use harness_id::HarnessId;
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use sqlx::PgPool;
    use team_agents::domain::activity::{ActivityKind, ActivityLine, ActivityStore as _};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::sync::Notify;
    use tokio_tungstenite::tungstenite::Message as ClientFrame;
    use tokio_util::task::TaskTracker;

    use super::*;
    use crate::computers::screen::access::{HarnessScreenAccess, MacroPeople};
    use crate::computers::screen::clipboard_secrets::ClearClipboard;
    use crate::computers::screen::guest_files::GuestFiles;
    use crate::computers::screen::media::VncMedia;
    use crate::computers::screen::tunnel::GuestStream;

    const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0));

    /// Xvnc's side of a handshake: version, security None, its result, and
    /// a 1920x1080 ServerInit at 32 bits per pixel with no name.
    fn greeting() -> Vec<u8> {
        let mut bytes = b"RFB 003.008\n".to_vec();
        bytes.extend_from_slice(&[1, 1, 0, 0, 0, 0, 7, 128, 4, 56]);
        bytes.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
        bytes.extend_from_slice(&0u32.to_be_bytes());
        bytes
    }

    /// An Xvnc that greets each connection and records what reaches it.
    #[derive(Default)]
    struct FakeXvnc {
        received: Mutex<Vec<u8>>,
        changed: Notify,
        /// What it sends right after its version.
        script: Mutex<Vec<u8>>,
    }

    impl FakeXvnc {
        fn received(&self) -> Vec<u8> {
            self.received.lock().unwrap().clone()
        }

        /// Wait until `marker` has reached the guest.
        async fn wait_for(&self, marker: &[u8]) {
            loop {
                let changed = self.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if self
                    .received()
                    .windows(marker.len())
                    .any(|window| window == marker)
                {
                    return;
                }
                changed.await;
            }
        }
    }

    struct FakeTunnel(Arc<FakeXvnc>);

    impl GuestTunnel for FakeTunnel {
        fn open(
            &self,
            _computer: ComputerId,
            _port: GuestPort,
            _role: TunnelRole,
        ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
            let xvnc = Arc::clone(&self.0);
            Box::pin(async move {
                let (harness_end, mut guest_end) = tokio::io::duplex(1 << 20);
                tokio::spawn(async move {
                    guest_end.write_all(&greeting()).await.unwrap();
                    let script = std::mem::take(&mut *xvnc.script.lock().unwrap());
                    let (guest_reader, mut guest_writer) = tokio::io::split(guest_end);
                    tokio::spawn(async move {
                        let _ = guest_writer.write_all(&script).await;
                        // Keep the stream open: the guest doesn't hang up.
                        std::future::pending::<()>().await;
                    });
                    let mut guest_end = guest_reader;
                    let mut buffer = [0u8; 4096];
                    loop {
                        match guest_end.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(read) => {
                                xvnc.received
                                    .lock()
                                    .unwrap()
                                    .extend_from_slice(&buffer[..read]);
                                xvnc.changed.notify_waiters();
                            }
                        }
                    }
                });
                let (reader, writer) = tokio::io::split(harness_end);
                let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
                let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
                Ok(tokio::io::join(reader, writer))
            })
        }
    }

    struct AwakeComputer;

    impl ScreenWaker for AwakeComputer {
        fn wake(
            &self,
            _harness: HarnessId,
        ) -> Pin<Box<dyn Future<Output = Result<Woken, TunnelError>> + Send + '_>> {
            Box::pin(async { Ok(Woken::Up) })
        }

        fn power(
            &self,
            _computer: ComputerId,
        ) -> Pin<Box<dyn Future<Output = Result<ComputerPower, TunnelError>> + Send + '_>> {
            Box::pin(async { Ok(ComputerPower::Running) })
        }

        fn awake(
            &self,
        ) -> Pin<
            Box<
                dyn Future<Output = Result<std::collections::HashSet<ComputerId>, TunnelError>>
                    + Send
                    + '_,
            >,
        > {
            Box::pin(async { Ok(std::collections::HashSet::from([COMPUTER])) })
        }
    }

    struct Rig {
        screens: Arc<Screens>,
        activity: Arc<ScreenActivity>,
        xvnc: Arc<FakeXvnc>,
        allowed: Arc<AtomicBool>,
        /// Access lookups fail instead of answering.
        lookups_fail: Arc<AtomicBool>,
        address: std::net::SocketAddr,
        journey: uuid::Uuid,
        finished: Arc<Notify>,
    }

    fn grant(user: &str, mode: Mode) -> ScreenGrant {
        ScreenGrant {
            harness_id: HarnessId::TEST_A,
            computer_id: COMPUTER,
            agent_user_id: Some(
                MacroUserIdStr::try_from("macro|scout@example.com".to_owned()).unwrap(),
            ),
            user_id: MacroUserIdStr::try_from(format!("macro|{user}@example.com")).unwrap(),
            transport: Transport::Vnc,
            surface: Surface::Desktop,
            mode,
        }
    }

    /// A socket route serving `grant`, as a redeemed ticket would.
    async fn rig(pool: PgPool, grant: ScreenGrant) -> Rig {
        rig_with(pool, grant, Options::default()).await
    }

    async fn rig_with_script(pool: PgPool, grant: ScreenGrant, script: Vec<u8>) -> Rig {
        rig_with(
            pool,
            grant,
            Options {
                script,
                ..Options::default()
            },
        )
        .await
    }

    /// How a rig's socket runs.
    struct Options {
        /// What the fake Xvnc sends after its greeting.
        script: Vec<u8>,
        reauthorize_every: Duration,
        idle: Idle,
        /// The guest in place of the fake Xvnc.
        tunnel: Option<Arc<dyn GuestTunnel>>,
    }

    impl Default for Options {
        fn default() -> Self {
            Self {
                script: Vec::new(),
                reauthorize_every: Duration::from_millis(100),
                idle: IDLE,
                tunnel: None,
            }
        }
    }

    async fn rig_with(pool: PgPool, grant: ScreenGrant, options: Options) -> Rig {
        let Options {
            script,
            reauthorize_every,
            idle,
            tunnel,
        } = options;
        let tasks = TaskTracker::new();
        let shutdown = CancellationToken::new();
        let activity = Arc::new(team_agents::domain::activity::ActivityFeed::new(
            team_agents::outbound::pg_activity::PgActivityStore::new(pool.clone()),
            team_agents::outbound::pg_activity::PgActivityChanges::listen(
                pool.clone(),
                &tasks,
                shutdown.clone(),
            )
            .await,
        ));
        let screens = Arc::new(computer_screen::domain::service::ScreenService::new(
            PgScreenRepo::new(pool.clone()),
            GuestFiles::new(None, &tasks, shutdown.clone()),
            PgLeaseChanges::listen(pool.clone(), &tasks, shutdown.clone()).await,
            HarnessScreenAccess::new(
                Arc::new(harnesses::domain::service::HarnessServiceImpl::new(
                    harnesses::outbound::pg_harness_repo::PgHarnessRepo::new(pool.clone()),
                    hosted_runtimes::outbound::pg::PgComputerAgents::new(pool.clone()),
                )),
                hosted_runtimes::domain::rollout::ComputerRollout::default(),
                hosted_runtimes::outbound::pg::PgComputerAgents::new(pool.clone()),
            ),
            MacroPeople::new(pool),
        ));
        let xvnc = Arc::new(FakeXvnc {
            script: Mutex::new(script),
            ..FakeXvnc::default()
        });
        let allowed = Arc::new(AtomicBool::new(true));
        let lookups_fail = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(Viewers::default());
        let journey = uuid::Uuid::new_v4();
        let finished = Arc::new(Notify::new());
        let route = {
            let finished = Arc::clone(&finished);
            let screens = Arc::clone(&screens);
            let activity = Arc::clone(&activity);
            let xvnc = Arc::clone(&xvnc);
            let allowed = Arc::clone(&allowed);
            let lookups_fail = Arc::clone(&lookups_fail);
            move |upgrade: WebSocketUpgrade| {
                let allowed = Arc::clone(&allowed);
                let lookups_fail = Arc::clone(&lookups_fail);
                let tunnel: Arc<dyn GuestTunnel> = match &tunnel {
                    Some(tunnel) => Arc::clone(tunnel),
                    None => Arc::new(FakeTunnel(Arc::clone(&xvnc))),
                };
                let deps = SocketDeps {
                    screens: Arc::clone(&screens),
                    activity: Arc::clone(&activity),
                    tunnel,
                    macrod_connection: Arc::new(|_| None),
                    waker: Arc::new(AwakeComputer),
                    media: Arc::new(VncMedia {
                        clipboard: Arc::new(ClearClipboard),
                    }),
                    viewers: Arc::clone(&viewers),
                    reauthorize: Arc::new(move || {
                        let allowed = allowed.load(Ordering::SeqCst);
                        let failing = lookups_fail.load(Ordering::SeqCst);
                        Box::pin(async move { (!failing).then_some(allowed) })
                    }),
                    reauthorize_every,
                    idle,
                    shutdown: CancellationToken::new(),
                };
                let grant = grant.clone();
                let finished = Arc::clone(&finished);
                async move {
                    let span =
                        session_span(&grant, None, Some((journey, std::num::NonZeroU32::MIN)));
                    upgrade.on_upgrade(move |socket| async move {
                        serve(socket, grant, deps, span).await;
                        finished.notify_one();
                    })
                }
            }
        };
        let app = axum::Router::new().route("/ws", axum::routing::get(route));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Rig {
            screens,
            activity,
            xvnc,
            allowed,
            lookups_fail,
            address,
            journey,
            finished,
        }
    }

    fn assert_relay_summary(journey: uuid::Uuid, expected_stage: &str, expected_reason: &str) {
        let spans = crate::test_spans::exported_spans()
            .exporter
            .get_finished_spans()
            .unwrap();
        let journey = journey.to_string();
        let matching: Vec<_> = spans
            .iter()
            .filter(|span| {
                span.name == "computer.screen.session"
                    && span.attributes.iter().any(|attribute| {
                        attribute.key.as_str() == "screen.journey.id"
                            && attribute.value.as_str() == journey
                    })
            })
            .collect();
        assert_eq!(matching.len(), 1);
        for (key, expected) in [
            ("screen.connect_generation", "1"),
            ("screen.relay.stage", expected_stage),
            ("screen.relay.close_reason", expected_reason),
        ] {
            let values: Vec<_> = matching[0]
                .attributes
                .iter()
                .filter(|attribute| attribute.key.as_str() == key)
                .map(|attribute| attribute.value.as_str())
                .collect();
            assert_eq!(values, [expected]);
        }
    }

    #[test]
    fn a_failed_upgrade_emits_one_relay_summary() {
        crate::test_spans::exported_spans();
        let journey = uuid::Uuid::new_v4();
        let span = session_span(
            &grant("viewer", Mode::View),
            None,
            Some((journey, std::num::NonZeroU32::MIN)),
        );
        upgrade_failed(span);
        assert_relay_summary(journey, "ticket_redeemed", "socket_error");
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_successful_socket_emits_one_relay_summary_after_stop(pool: PgPool) {
        crate::test_spans::exported_spans();
        let rig = rig(pool, grant("viewer", Mode::View)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        loop {
            if let ClientFrame::Binary(bytes) = client.next().await.unwrap().unwrap() {
                assert!(bytes.starts_with(b"RFB 003.008\n"));
                break;
            }
        }
        send(&mut client, serde_json::json!({"type": "stop"})).await;
        assert_eq!(control_of(&mut client, "ended").await["reason"], "stopped");
        tokio::time::timeout(Duration::from_secs(5), rig.finished.notified())
            .await
            .unwrap();
        assert_relay_summary(rig.journey, "first_socket_write", "canceled");
    }

    type Client = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

    async fn connect(rig: &Rig) -> Client {
        let (client, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws", rig.address))
            .await
            .unwrap();
        client
    }

    async fn send(client: &mut Client, message: serde_json::Value) {
        client
            .send(ClientFrame::text(message.to_string()))
            .await
            .unwrap();
    }

    /// The next control message, skipping media.
    async fn control(client: &mut Client) -> serde_json::Value {
        loop {
            match client.next().await.unwrap().unwrap() {
                ClientFrame::Text(text) => return serde_json::from_str(&text).unwrap(),
                ClientFrame::Binary(_) => {}
                other => panic!("unexpected frame {other:?}"),
            }
        }
    }

    async fn control_of(client: &mut Client, kind: &str) -> serde_json::Value {
        loop {
            let message = control(client).await;
            if message["type"] == kind {
                return message;
            }
        }
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_driver_takes_over_and_hands_back_with_a_note(pool: PgPool) {
        let rig = rig(pool.clone(), grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        let first = control_of(&mut client, "state").await;
        assert_eq!(first["driver"], serde_json::Value::Null);

        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        let driving = control_of(&mut client, "state").await;
        assert_eq!(driving["drivingHere"], true);
        assert_eq!(driving["agentHeld"], true);

        send(
            &mut client,
            serde_json::json!({ "type": "handBack", "note": "signed you in" }),
        )
        .await;
        // The take-over's own lease notification may come first.
        loop {
            let state = control_of(&mut client, "state").await;
            if state["driver"].is_null() {
                break;
            }
        }

        let drive = sqlx::query!("SELECT end_reason FROM computer_screen_drives")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(drive.end_reason.as_deref(), Some("handBack"));
        let notices = rig
            .screens
            .claim_notices(&MacroUserIdStr::try_from("macro|scout@example.com".to_owned()).unwrap())
            .await
            .unwrap();
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[1].notice.note.as_deref(), Some("signed you in"));
    }

    /// The agent's status line rides on every `state`, and a changed line
    /// sends a new one.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn the_agents_line_is_shown_and_sent_again_when_it_changes(pool: PgPool) {
        let owner = uuid::Uuid::from_u128(0x11);
        let scout = uuid::Uuid::from_u128(0x22);
        let team = uuid::Uuid::from_u128(0x33);
        sqlx::query!(
            r#"
            INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES ($1, 'owner@example.com', 'owner@example.com', 'cus_owner'),
                   ($2, 'scout@example.com', 'scout@example.com', 'cus_scout')
            "#,
            owner,
            scout,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO "User" (id, email, macro_user_id)
            VALUES ('macro|owner@example.com', 'owner@example.com', $1),
                   ('macro|scout@example.com', 'scout@example.com', $2)
            "#,
            owner,
            scout,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|owner@example.com')",
            team,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO team_agents (user_id, team_id, created_by, persona_seed, purchase_key)
            VALUES ('macro|scout@example.com', $1, 'macro|owner@example.com',
                    '{"name": "Scout", "job_description": "", "personality": ""}', 'invite-1')
            "#,
            team,
        )
        .execute(&pool)
        .await
        .unwrap();
        let store = team_agents::outbound::pg_activity::PgActivityStore::new(pool.clone());
        let scout = MacroUserIdStr::try_from("macro|scout@example.com".to_owned()).unwrap();
        store
            .write(
                &scout,
                &ActivityLine::try_new("Reading the inbox").unwrap(),
                ActivityKind::Working,
            )
            .await
            .unwrap();
        let rig = rig(pool, grant("alice", Mode::View)).await;
        let mut client = connect(&rig).await;

        let first = control_of(&mut client, "state").await;
        store
            .write(
                &scout,
                &ActivityLine::try_new("Solving a CAPTCHA").unwrap(),
                ActivityKind::Working,
            )
            .await
            .unwrap();

        assert_eq!(first["activity"]["line"], "Reading the inbox");
        assert_eq!(first["activity"]["kind"], "working");
        assert!(first["activity"]["at"].is_string());
        loop {
            let state = control_of(&mut client, "state").await;
            if state["activity"]["line"] == "Solving a CAPTCHA" {
                break;
            }
        }
    }

    /// The next `state` naming a driver, skipping the take-over's own
    /// lease notifications and states without one.
    async fn driven_state(client: &mut Client) -> serde_json::Value {
        loop {
            let state = control_of(client, "state").await;
            if !state["driver"].is_null() {
                return state;
            }
        }
    }

    /// A tab that missed a newer drive of the same person, and hands back
    /// the drive it knew, ends nothing: the newer drive goes on.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_stale_tab_cannot_hand_back_a_newer_drive(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let mut stale = connect(&rig).await;
        control_of(&mut stale, "state").await;
        send(&mut stale, serde_json::json!({ "type": "takeOver" })).await;
        let first_lease = driven_state(&mut stale).await["leaseId"].clone();
        rig.screens
            .hand_back(COMPUTER, grant("alice", Mode::Drive).user_id, None, None)
            .await
            .unwrap();
        let mut newer = connect(&rig).await;
        control_of(&mut newer, "state").await;
        send(&mut newer, serde_json::json!({ "type": "takeOver" })).await;
        let second_lease = driven_state(&mut newer).await["leaseId"].clone();
        assert_ne!(first_lease, second_lease);
        // The stale tab has seen the newer drive, so it may hand back.
        loop {
            if driven_state(&mut stale).await["leaseId"] == second_lease {
                break;
            }
        }

        send(
            &mut stale,
            serde_json::json!({ "type": "handBack", "leaseId": first_lease }),
        )
        .await;

        let refused = tokio::time::timeout(Duration::from_secs(5), control_of(&mut stale, "error"))
            .await
            .expect("the stale hand-back was taken");
        assert_eq!(refused["code"], "staleHandBack");
        let still = rig.screens.lease(COMPUTER).await.unwrap().unwrap();
        assert_eq!(
            serde_json::Value::String(still.drive_id().as_str().to_owned()),
            second_lease
        );
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_viewer_cannot_take_over_or_type(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::View)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(
            control_of(&mut client, "error").await["code"],
            "driveNotAllowed"
        );

        send(
            &mut client,
            serde_json::json!({ "type": "input", "event": { "kind": "text", "text": "rm -rf" } }),
        )
        .await;
        assert_eq!(control_of(&mut client, "error").await["code"], "notDriver");
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn raw_input_from_a_socket_that_does_not_drive_never_reaches_the_guest(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        // noVNC's handshake, a key press, then a frame request as a marker.
        let key_a = [4u8, 1, 0, 0, 0, 0, 0, 0x61];
        let marker = [3u8, 1, 0, 0, 0, 0, 0, 10, 0, 10];
        let mut frames: Vec<u8> = b"RFB 003.008\n".to_vec();
        frames.push(1); // security None
        frames.push(1); // ClientInit
        frames.extend_from_slice(&key_a);
        frames.extend_from_slice(&marker);
        client.send(ClientFrame::binary(frames)).await.unwrap();

        rig.xvnc.wait_for(&marker).await;
        assert!(
            !rig.xvnc
                .received()
                .windows(key_a.len())
                .any(|window| window == key_a),
            "a key reached the guest without the lease"
        );
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_driver_who_loses_access_is_ended_and_frees_the_agent(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);

        rig.allowed.store(false, Ordering::SeqCst);

        assert_eq!(
            control_of(&mut client, "ended").await["reason"],
            "accessRevoked"
        );
        assert_eq!(rig.screens.lease(COMPUTER).await.unwrap(), None);
    }

    /// A ServerCutText of `text` (RFC 6143 7.6.4).
    fn server_cut_text(text: &[u8]) -> Vec<u8> {
        let mut message = vec![3u8, 0, 0, 0];
        message.extend_from_slice(&(text.len() as u32).to_be_bytes());
        message.extend_from_slice(text);
        message
    }

    /// TigerVNC's extended clipboard: a negative length, then flags and a
    /// zlib-looking payload the relay must not touch.
    fn extended_cut_text(payload: &[u8]) -> Vec<u8> {
        let mut message = vec![3u8, 0, 0, 0];
        let length = -i32::try_from(payload.len() + 4).unwrap();
        message.extend_from_slice(&length.to_be_bytes());
        message.extend_from_slice(&0x1000_0001u32.to_be_bytes());
        message.extend_from_slice(payload);
        message
    }

    /// A viewer who only watches never gets the guest's clipboard: neither
    /// what the agent copies nor what the driver pastes. Large and extended
    /// cut texts are skipped whole, so what follows still arrives.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_viewer_who_only_watches_never_gets_the_guests_clipboard(pool: PgPool) {
        let plain_small: Vec<u8> = (0..100_000u32)
            .map(|index| b'a' + (index % 26) as u8)
            .collect();
        let plain_large: Vec<u8> = (0..2_000_000u32).map(|index| (index % 251) as u8).collect();
        let extended: Vec<u8> = (0..300_000u32)
            .map(|index| (index * 7 % 256) as u8)
            .collect();
        let mut script = server_cut_text(&plain_small);
        script.extend(server_cut_text(&plain_large));
        script.extend(extended_cut_text(&extended));
        script.push(2); // Bell
        let rig = rig_with_script(pool, grant("alice", Mode::View), script).await;
        let mut client = connect(&rig).await;

        let mut expected = greeting();
        expected.push(2);
        let mut received = Vec::new();
        while received.len() < expected.len() {
            match client.next().await.unwrap().unwrap() {
                ClientFrame::Binary(bytes) => received.extend_from_slice(&bytes),
                ClientFrame::Text(_) => {}
                other => panic!("unexpected frame {other:?}"),
            }
        }

        assert_eq!(received, expected, "the viewer got more than the screen");
    }

    /// A guest that greets, then sends screen data as fast as it can be read.
    struct FloodTunnel;

    impl GuestTunnel for FloodTunnel {
        fn open(
            &self,
            _computer: ComputerId,
            _port: GuestPort,
            _role: TunnelRole,
        ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
            Box::pin(async move {
                let (harness_end, guest_end) = tokio::io::duplex(1 << 16);
                let (mut guest_reader, mut guest_writer) = tokio::io::split(guest_end);
                tokio::spawn(async move {
                    let mut sink = [0u8; 4096];
                    while let Ok(read) = guest_reader.read(&mut sink).await {
                        if read == 0 {
                            return;
                        }
                    }
                });
                tokio::spawn(async move {
                    guest_writer.write_all(&greeting()).await.unwrap();
                    // One 128x128 Raw rectangle per update, without end.
                    let mut update = vec![0u8, 0, 0, 1, 0, 0, 0, 0, 0, 128, 0, 128, 0, 0, 0, 0];
                    update.resize(update.len() + 128 * 128 * 4, 0);
                    while guest_writer.write_all(&update).await.is_ok() {}
                });
                let (reader, writer) = tokio::io::split(harness_end);
                let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
                let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
                Ok(tokio::io::join(reader, writer))
            })
        }
    }

    /// A viewer on a slow link that keeps sending (frame requests, pointer
    /// moves) must not wedge its socket: access is still rechecked.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_slow_viewer_that_keeps_sending_does_not_wedge_the_socket(pool: PgPool) {
        let rig = rig(pool.clone(), grant("alice", Mode::View)).await;
        // Same rig, flooding guest.
        let allowed = Arc::new(AtomicBool::new(true));
        let screens = Arc::clone(&rig.screens);
        let activity = Arc::clone(&rig.activity);
        let route = {
            let allowed = Arc::clone(&allowed);
            move |upgrade: WebSocketUpgrade| {
                let allowed = Arc::clone(&allowed);
                let deps = SocketDeps {
                    screens: Arc::clone(&screens),
                    activity: Arc::clone(&activity),
                    tunnel: Arc::new(FloodTunnel),
                    macrod_connection: Arc::new(|_| None),
                    waker: Arc::new(AwakeComputer),
                    media: Arc::new(VncMedia {
                        clipboard: Arc::new(ClearClipboard),
                    }),
                    viewers: Arc::new(Viewers::default()),
                    reauthorize: Arc::new(move || {
                        let allowed = allowed.load(Ordering::SeqCst);
                        Box::pin(async move { Some(allowed) })
                    }),
                    reauthorize_every: Duration::from_millis(100),
                    idle: IDLE,
                    shutdown: CancellationToken::new(),
                };
                let grant = grant("alice", Mode::View);
                async move {
                    let span = session_span(&grant, None, None);
                    upgrade.on_upgrade(move |socket| serve(socket, grant, deps, span))
                }
            }
        };
        let app = axum::Router::new().route("/ws", axum::routing::get(route));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (client, _) = tokio_tungstenite::connect_async(format!("ws://{address}/ws"))
            .await
            .unwrap();
        let (mut writer, reader) = client.split();
        // A viewer that stops reading (a sleeping laptop, a hostile script).
        let _keep = reader;
        let mut hello: Vec<u8> = b"RFB 003.008\n".to_vec();
        hello.push(1);
        hello.push(1);
        writer.send(ClientFrame::binary(hello)).await.unwrap();
        let request = [3u8, 1, 0, 0, 0, 0, 0, 10, 0, 10];
        for _ in 0..50 {
            writer
                .send(ClientFrame::binary(request.to_vec()))
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        allowed.store(false, Ordering::SeqCst);

        let ended = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                // The socket's row may not be written yet on a busy machine.
                let reason =
                    sqlx::query_scalar!(r#"SELECT end_reason FROM computer_screen_sessions"#)
                        .fetch_optional(&pool)
                        .await
                        .unwrap()
                        .flatten();
                if let Some(reason) = reason {
                    return reason;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        assert_eq!(
            ended.expect("the socket never noticed it lost access: its loop is wedged"),
            "accessRevoked"
        );
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_socket_whose_access_cannot_be_checked_ends_after_three_tries(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::View)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        rig.lookups_fail.store(true, Ordering::SeqCst);

        assert_eq!(
            control_of(&mut client, "ended").await["reason"],
            "accessRevoked"
        );
    }

    /// A guest that greets and then never reads what the viewer sends.
    struct DeafGuest;

    impl GuestTunnel for DeafGuest {
        fn open(
            &self,
            _computer: ComputerId,
            _port: GuestPort,
            _role: TunnelRole,
        ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
            Box::pin(async move {
                let (harness_end, mut guest_end) = tokio::io::duplex(64);
                tokio::spawn(async move {
                    guest_end.write_all(&greeting()).await.unwrap();
                    // Held open, never read.
                    std::future::pending::<()>().await;
                    drop(guest_end);
                });
                let (reader, writer) = tokio::io::split(harness_end);
                let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
                let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
                Ok(tokio::io::join(reader, writer))
            })
        }
    }

    /// A viewer whose bytes fill the media's queue, because the guest stopped
    /// reading them, never stops the socket's own loop: access is still
    /// rechecked, well before the guest counts as stuck.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_full_input_queue_never_stalls_the_socket(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::View),
            Options {
                tunnel: Some(Arc::new(DeafGuest)),
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        let mut hello: Vec<u8> = b"RFB 003.008\n".to_vec();
        hello.extend([1, 1]);
        client.send(ClientFrame::binary(hello)).await.unwrap();
        for _ in 0..100 {
            client
                .send(ClientFrame::binary(vec![3u8, 1, 0, 0, 0, 0, 0, 10, 0, 10]))
                .await
                .unwrap();
        }

        rig.allowed.store(false, Ordering::SeqCst);

        let ended = tokio::time::timeout(SEND_TIMEOUT / 2, control_of(&mut client, "ended"))
            .await
            .expect("the socket's loop waited on the full input queue");
        assert_eq!(ended["reason"], "accessRevoked");
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_socket_whose_row_was_ended_as_lost_ends(pool: PgPool) {
        let rig = rig(pool.clone(), grant("alice", Mode::View)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        sqlx::query!("UPDATE computer_screen_sessions SET ended_at = now(), end_reason = 'lost'")
            .execute(&pool)
            .await
            .unwrap();

        let ended = tokio::time::timeout(Duration::from_secs(5), control_of(&mut client, "ended"))
            .await
            .expect("the socket kept streaming after its row was ended");
        assert_eq!(ended["reason"], "error");
    }

    /// A guest whose display answers the injector only once told to.
    struct HeldDisplay(Arc<Notify>);

    impl GuestTunnel for HeldDisplay {
        fn open(
            &self,
            _computer: ComputerId,
            _port: GuestPort,
            _role: TunnelRole,
        ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
            let answer = Arc::clone(&self.0);
            Box::pin(async move {
                let (harness_end, guest_end) = tokio::io::duplex(1 << 16);
                let (mut guest_reader, mut guest_writer) = tokio::io::split(guest_end);
                tokio::spawn(async move {
                    answer.notified().await;
                    guest_writer.write_all(&greeting()).await.unwrap();
                    std::future::pending::<()>().await;
                    drop(guest_writer);
                });
                tokio::spawn(async move {
                    let mut sink = [0u8; 4096];
                    while let Ok(read) = guest_reader.read(&mut sink).await {
                        if read == 0 {
                            return;
                        }
                    }
                });
                let (reader, writer) = tokio::io::split(harness_end);
                let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
                let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
                Ok(tokio::io::join(reader, writer))
            })
        }
    }

    /// A guest whose first tunnel (the media's) greets at once, and whose
    /// later ones (the injector's) say they opened and greet only once
    /// told to; it records what reaches those.
    #[derive(Default)]
    struct HeldInjector {
        opens: std::sync::atomic::AtomicUsize,
        opened: Notify,
        answer: Notify,
        received: Mutex<Vec<u8>>,
    }

    struct HeldInjectorTunnel(Arc<HeldInjector>);

    impl GuestTunnel for HeldInjectorTunnel {
        fn open(
            &self,
            _computer: ComputerId,
            _port: GuestPort,
            _role: TunnelRole,
        ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
            let guest = Arc::clone(&self.0);
            Box::pin(async move {
                let held = guest.opens.fetch_add(1, Ordering::SeqCst) > 0;
                let (harness_end, guest_end) = tokio::io::duplex(1 << 16);
                let (mut guest_reader, mut guest_writer) = tokio::io::split(guest_end);
                let answering = Arc::clone(&guest);
                tokio::spawn(async move {
                    if held {
                        answering.opened.notify_one();
                        answering.answer.notified().await;
                    }
                    guest_writer.write_all(&greeting()).await.unwrap();
                    std::future::pending::<()>().await;
                    drop(guest_writer);
                });
                tokio::spawn(async move {
                    let mut buffer = [0u8; 4096];
                    while let Ok(read) = guest_reader.read(&mut buffer).await {
                        if read == 0 {
                            return;
                        }
                        if held {
                            guest
                                .received
                                .lock()
                                .unwrap()
                                .extend_from_slice(&buffer[..read]);
                        }
                    }
                });
                let (reader, writer) = tokio::io::split(harness_end);
                let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
                let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
                Ok(tokio::io::join(reader, writer))
            })
        }
    }

    /// A drive that ends unpaused while the first typed input's injector
    /// connects: the socket reads the lease again, says how the drive ended,
    /// and drops the input; the key never reaches the guest.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_drive_lost_while_the_injector_connects_is_reported_and_types_nothing(pool: PgPool) {
        let guest = Arc::new(HeldInjector::default());
        let rig = rig_with(
            pool,
            grant("alice", Mode::Drive),
            Options {
                tunnel: Some(Arc::new(HeldInjectorTunnel(Arc::clone(&guest)))),
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
        let drive = rig
            .screens
            .lease(COMPUTER)
            .await
            .unwrap()
            .unwrap()
            .drive_id();

        send(
            &mut client,
            serde_json::json!({ "type": "input", "event": { "kind": "key", "keysym": 97, "down": true } }),
        )
        .await;
        guest.opened.notified().await;
        rig.screens.freeze_lost(COMPUTER, &drive).await.unwrap();
        guest.answer.notify_one();

        let first = tokio::time::timeout(Duration::from_secs(5), control_of(&mut client, "error"))
            .await
            .expect("the socket never said the drive ended");
        assert_eq!(first["code"], "agentNotPausable");
        assert_eq!(control_of(&mut client, "error").await["code"], "notDriver");
        let key = [4u8, 1, 0, 0, 0, 0, 0, 97];
        assert!(
            !guest
                .received
                .lock()
                .unwrap()
                .windows(key.len())
                .any(|window| window == key),
            "the key reached the guest"
        );
    }

    /// Alice's live drive from a socket of her own.
    async fn alice_drives(screens: &Screens) -> (SessionId, Lease) {
        let alice = grant("alice", Mode::Drive);
        let session = screens.open_session(&alice).await.unwrap();
        let TakeOver::Taken(lease) = screens.take_over(&alice, session).await.unwrap() else {
            panic!("alice could not take over");
        };
        (session, lease)
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn typed_input_waits_for_the_injector_only_within_the_drive(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let (session, lease) = alice_drives(&rig.screens).await;
        // The drive ends, on this socket's clock, long before the display
        // would answer.
        let (_drive, driving) = watch::channel(DrivingUntil(Some(
            tokio::time::Instant::now() + Duration::from_millis(300),
        )));
        let display = HeldDisplay(Arc::new(Notify::new()));
        let display: Arc<dyn GuestTunnel> = Arc::new(display);
        let typing = Typing {
            tunnel: &display,
            screens: &rig.screens,
            computer: COMPUTER,
            session,
        };
        let mut injector = None;
        let key = InputEvent::Key {
            keysym: 0x61,
            down: true,
        };

        let typed = tokio::time::timeout(
            INJECTOR_HANDSHAKE_TIMEOUT / 2,
            inject(&typing, &mut injector, &key, Some(&lease), &driving),
        )
        .await
        .expect("the connect outlived the drive");

        assert!(matches!(typed, Err(Injection::NotDriving)), "{typed:?}");
    }

    /// A drive that ends while the injector connects (handed back from
    /// another tab) lets the waiting input through neither: the loop can't
    /// see the change meanwhile, so the lease is read after the connect.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn typed_input_after_a_hand_back_during_the_connect_never_goes_in(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let (session, lease) = alice_drives(&rig.screens).await;
        let (_drive, driving) = watch::channel(DrivingUntil(Some(lapses_at(&lease))));
        let answer = Arc::new(Notify::new());
        let display = HeldDisplay(Arc::clone(&answer));
        let display: Arc<dyn GuestTunnel> = Arc::new(display);
        let typing = Typing {
            tunnel: &display,
            screens: &rig.screens,
            computer: COMPUTER,
            session,
        };
        let mut injector = None;
        let key = InputEvent::Key {
            keysym: 0x61,
            down: true,
        };

        let handed_back_meanwhile = async {
            rig.screens
                .hand_back(COMPUTER, grant("alice", Mode::Drive).user_id, None, None)
                .await
                .unwrap();
            answer.notify_one();
        };
        let (typed, ()) = tokio::join!(
            inject(&typing, &mut injector, &key, Some(&lease), &driving),
            handed_back_meanwhile
        );

        assert!(matches!(typed, Err(Injection::NotDriving)), "{typed:?}");
    }

    /// Idle limits short enough for a test.
    const QUICK_IDLE: Idle = Idle {
        after: Duration::from_millis(600),
        hidden_for: Duration::from_millis(200),
    };

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_tab_that_never_says_it_is_visible_is_closed_as_idle(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::View),
            Options {
                idle: QUICK_IDLE,
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;

        assert_eq!(control_of(&mut client, "ended").await["reason"], "idle");
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_visible_tab_stays_and_a_hidden_one_closes_soon_after(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::View),
            Options {
                idle: QUICK_IDLE,
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        // Past the idle limit while the viewer keeps saying it is visible.
        let started = tokio::time::Instant::now();
        while started.elapsed() < QUICK_IDLE.after * 2 {
            send(
                &mut client,
                serde_json::json!({ "type": "visibility", "visible": true }),
            )
            .await;
            tokio::time::sleep(QUICK_IDLE.after / 6).await;
        }
        send(
            &mut client,
            serde_json::json!({ "type": "visibility", "visible": false }),
        )
        .await;
        let hidden = tokio::time::Instant::now();

        assert_eq!(control_of(&mut client, "ended").await["reason"], "idle");
        assert!(
            hidden.elapsed() < QUICK_IDLE.after,
            "a hidden tab waited for the full idle limit"
        );
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_forgotten_take_over_hands_the_agent_back(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::Drive),
            Options {
                idle: QUICK_IDLE,
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
        send(
            &mut client,
            serde_json::json!({ "type": "visibility", "visible": false }),
        )
        .await;

        assert_eq!(control_of(&mut client, "ended").await["reason"], "idle");
        assert_eq!(rig.screens.lease(COMPUTER).await.unwrap(), None);
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_take_over_after_losing_access_ends_the_socket_at_once(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::Drive),
            Options {
                // No periodic recheck within the test.
                reauthorize_every: Duration::from_secs(3600),
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        rig.allowed.store(false, Ordering::SeqCst);

        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;

        assert_eq!(
            control_of(&mut client, "ended").await["reason"],
            "accessRevoked"
        );
        assert_eq!(rig.screens.lease(COMPUTER).await.unwrap(), None);
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_take_over_whose_access_cannot_be_checked_is_refused(pool: PgPool) {
        let rig = rig_with(
            pool,
            grant("alice", Mode::Drive),
            Options {
                reauthorize_every: Duration::from_secs(3600),
                ..Options::default()
            },
        )
        .await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        rig.lookups_fail.store(true, Ordering::SeqCst);

        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;

        assert_eq!(
            control_of(&mut client, "error").await["code"],
            "takeOverUnavailable"
        );
        assert_eq!(rig.screens.lease(COMPUTER).await.unwrap(), None);
        rig.lookups_fail.store(false, Ordering::SeqCst);
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
    }

    /// A driver whose agent couldn't be kept paused learns why the drive
    /// ended, so the viewer never claims the agent is paused.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_driver_whose_freeze_was_lost_is_told(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
        let lease = rig.screens.lease(COMPUTER).await.unwrap().unwrap();

        rig.screens
            .freeze_lost(COMPUTER, &lease.drive_id())
            .await
            .unwrap();

        assert_eq!(
            control_of(&mut client, "error").await["code"],
            "agentNotPausable"
        );
        assert_eq!(rig.screens.lease(COMPUTER).await.unwrap(), None);
    }

    /// The drive can end as unpaused before this socket hears the lease
    /// change: the driver's next renewal finds the lease gone, and the
    /// socket still says why.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_renewal_that_finds_the_drive_unpaused_tells_the_driver(pool: PgPool) {
        let rig = rig(pool.clone(), grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;
        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
        // The take-over's own lease notification, so no later one can end
        // the drive for this socket.
        assert_eq!(control_of(&mut client, "state").await["drivingHere"], true);
        // Ended as unpaused with no lease notification, as when the renewal
        // runs before the notification arrives.
        sqlx::query!("DELETE FROM computer_screen_driver_leases")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query!("UPDATE computer_screen_drives SET ended_at = now(), end_reason = 'unpaused'")
            .execute(&pool)
            .await
            .unwrap();

        // The next input past the renewal interval renews, and finds it gone.
        tokio::time::sleep(RENEW_EVERY + Duration::from_millis(500)).await;
        send(
            &mut client,
            serde_json::json!({ "type": "input", "event": { "kind": "key", "keysym": 97, "down": true } }),
        )
        .await;

        let told = tokio::time::timeout(Duration::from_secs(10), control_of(&mut client, "error"))
            .await
            .expect("the driver was never told the drive ended unpaused");
        assert_eq!(told["code"], "agentNotPausable");
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn viewers_see_who_drives_by_name_never_by_user_id(pool: PgPool) {
        let rig = rig(pool, grant("alice", Mode::Drive)).await;
        let mut client = connect(&rig).await;
        control_of(&mut client, "state").await;

        send(&mut client, serde_json::json!({ "type": "takeOver" })).await;
        let state = control_of(&mut client, "state").await;

        assert_eq!(state["driver"]["isYou"], true);
        assert!(state["driver"].get("userId").is_none(), "{state}");
        assert!(!state.to_string().contains("alice@example.com"), "{state}");
    }
}

/// A WebSocket whose viewer never takes a message.
struct NeverReady;

impl futures::Sink<Message> for NeverReady {
    type Error = axum::Error;

    fn poll_ready(
        self: Pin<&mut Self>,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Pending
    }

    fn start_send(self: Pin<&mut Self>, _item: Message) -> Result<(), Self::Error> {
        Ok(())
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Pending
    }

    fn poll_close(
        self: Pin<&mut Self>,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Pending
    }
}

#[tokio::test(start_paused = true)]
async fn a_viewer_that_takes_nothing_for_the_send_timeout_counts_as_gone() {
    let (outbox, _writer) = Outbox::start(
        NeverReady,
        Arc::new(RelayProgress::new(tracing::Span::none())),
    );
    outbox
        .push_control(Message::Text(Utf8Bytes::from_static("{}")))
        .unwrap();

    tokio::time::timeout(SEND_TIMEOUT * 2, outbox.stalled.cancelled())
        .await
        .expect("a viewer that took nothing was never given up");
}

/// A viewer that stopped reading, then reads again.
#[tokio::test(start_paused = true)]
async fn media_resumes_as_soon_as_a_stalled_viewer_reads_again() {
    use futures::{SinkExt as _, StreamExt as _};

    let (viewer, mut reads) = futures::channel::mpsc::channel::<Message>(0);
    let (outbox, _writer) = Outbox::start(
        viewer.sink_map_err(axum::Error::new),
        Arc::new(RelayProgress::new(tracing::Span::none())),
    );
    while outbox.has_room_for_media() {
        outbox
            .push_media(Message::Binary(axum::body::Bytes::from_static(b"frame")))
            .unwrap();
    }

    reads.next().await.unwrap();

    tokio::time::timeout(Duration::from_secs(1), outbox.room.notified())
        .await
        .expect("the media branch was never told the outbox has room");
    assert!(outbox.has_room_for_media());
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_control_messages_never_ends_a_slow_viewer() {
    let (outbox, _writer) = Outbox::start(
        NeverReady,
        Arc::new(RelayProgress::new(tracing::Span::none())),
    );
    while outbox.has_room_for_media() {
        outbox
            .push_media(Message::Binary(axum::body::Bytes::from_static(b"frame")))
            .unwrap();
    }

    // State on each lease change, errors: all still queue.
    for _ in 0..64 {
        outbox
            .push_control(Message::Text(Utf8Bytes::from_static("{}")))
            .unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn the_relay_counts_only_completed_binary_socket_writes() {
    let spans = crate::test_spans::exported_spans();
    let span = tracing::info_span!(
        "test.screen.socket_write",
        screen.relay.stage = Empty,
        screen.relay.close_reason = Empty,
    );
    let progress = Arc::new(RelayProgress::new(span));
    let (viewer, mut reads) = futures::channel::mpsc::channel::<Message>(0);
    let (outbox, writer) =
        Outbox::start(viewer.sink_map_err(axum::Error::new), Arc::clone(&progress));
    outbox
        .push_control(Message::Text(Utf8Bytes::from_static("{}")))
        .unwrap();
    outbox
        .push_media(Message::Binary(axum::body::Bytes::from_static(b"rfb")))
        .unwrap();
    drop(outbox);

    assert!(matches!(reads.next().await, Some(Message::Text(_))));
    assert!(matches!(reads.next().await, Some(Message::Binary(_))));
    assert!(reads.next().await.is_none());
    assert_eq!(writer.await.unwrap(), 3);
    drop(RelayOutcome {
        progress: &progress,
        reason: CloseReason::Eof,
    });
    drop(progress);

    let spans = spans.exporter.get_finished_spans().unwrap();
    let span = spans
        .iter()
        .find(|span| span.name == "test.screen.socket_write")
        .unwrap();
    assert!(span.attributes.iter().any(|attribute| {
        attribute.key.as_str() == "screen.relay.stage"
            && attribute.value.as_str() == "first_socket_write"
    }));
}
