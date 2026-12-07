use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use computer_id::ComputerId;
use computer_types::{DeploymentEnvironment, EnrollmentGeneration};
use teammate_guest_protocol::command::{Capability, GuestOutcome, RuntimeOutcome};
use teammate_guest_protocol::frame::{
    Build, GuestFrame, HarnessFrame, Hello, HomeStatus, PROTOCOL_VERSION,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use super::agent::test::{FakeUnit, agent_environment};
use super::agent_home::home_status;
use super::agent_home::test::{
    FakeHomeManager, agent_home, config as agent_home_config, write_status,
};
use super::commands::test::{FIRST_ID, SECOND_ID, Scripted, VERSION, status};
use super::commands::{CAPABILITIES, Commands};
use super::enrollment::{EnrollmentSource, GuestEnrollment};
use super::hello::Machine;

use super::socket::socket_url;
use super::state::{Credential, StateDirectory, Stored, StoredDeployment};
use super::{Backoff, Daemon, Step, Timing, next_step};

const COMPUTER: &str = "0193f0c4-5b6a-7c00-8d2e-3f4a5b6c7d8e";
const SECRET: &str = "5f1c0e6a9b2d4c8e7f3a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b2c1d0e";
const CREDENTIAL: &str =
    "mgc_0123456789ab_abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd";
const NEWER_CREDENTIAL: &str =
    "mgc_ba9876543210_0000000000000000000000000000000000000000000000000000000000000000";

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(Uuid::parse_str(COMPUTER).unwrap())
}

fn enrollment_json(generation: u32, harness: &str) -> String {
    serde_json::json!({
        "computer_id": COMPUTER,
        "generation": generation,
        "pairing_id": "0193f0c4-5b6a-7c00-8d2e-000000000001",
        "device_secret": "mhds_device",
        "name": "Ada's computer",
        "deployment": {
            "environment": "dev",
            "agent_harness_url": harness,
            "document_storage_url": "https://storage.example.com",
            "app_url": "https://app.example.com",
            "egress_url": "https://egress.example.com",
            "telemetry_url": "https://telemetry.example.com/otlp",
            "runtime_bucket_url": "https://bucket.example.com/"
        },
        "role": "agent",
        "guest_secret": SECRET
    })
    .to_string()
}

fn enrollment(generation: u32) -> GuestEnrollment {
    GuestEnrollment::parse(&enrollment_json(generation, "https://harness.example.com"))
        .unwrap()
        .unwrap()
}

fn stored(generation: u32) -> Stored {
    Stored {
        generation: EnrollmentGeneration::new(generation),
        credential: Credential::parse(CREDENTIAL).unwrap(),
        deployment: StoredDeployment {
            computer_id: computer(),
            environment: DeploymentEnvironment::Develop,
            agent_harness_url: Url::parse("https://harness.example.com").unwrap(),
            telemetry_url: None,
        },
    }
}

#[test]
fn the_daemons_spans_carry_its_deployment_environment() {
    let resource = super::telemetry::resource(&enrollment(7).stored_deployment());
    assert_eq!(
        resource.get(&opentelemetry::Key::from_static_str(
            "deployment.environment"
        )),
        Some(opentelemetry::Value::from("dev"))
    );
    assert_eq!(
        resource.get(&opentelemetry::Key::from_static_str("service.name")),
        Some(opentelemetry::Value::from("teammate-guest"))
    );
    assert_eq!(
        resource.get(&opentelemetry::Key::from_static_str("computer_id")),
        Some(opentelemetry::Value::from(COMPUTER))
    );
}

#[test]
fn an_enrollment_without_its_environment_is_refused() {
    let mut raw: serde_json::Value =
        serde_json::from_str(&enrollment_json(7, "https://harness.example.com")).unwrap();
    raw["deployment"]
        .as_object_mut()
        .unwrap()
        .remove("environment");
    assert!(GuestEnrollment::parse(&raw.to_string()).is_err());
}

#[test]
fn reads_the_enrollment_fields_the_guest_uses() {
    let enrollment = enrollment(7);
    assert_eq!(enrollment.computer_id, computer());
    assert_eq!(enrollment.generation, EnrollmentGeneration::new(7));
    assert_eq!(enrollment.secret.expose(), SECRET);
    assert_eq!(
        enrollment.deployment.agent_harness_url.as_str(),
        "https://harness.example.com/"
    );
    assert_eq!(
        enrollment
            .deployment
            .telemetry_url
            .as_ref()
            .map(Url::as_str),
        Some("https://telemetry.example.com/otlp")
    );
    assert!(!format!("{enrollment:?}").contains(SECRET));
}

#[test]
fn a_claim_records_the_bundle_origin_or_removes_one_it_lacks() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("runtime-bucket-url");
    enrollment(7).record_bundle_origin(&path).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "https://bucket.example.com\n"
    );

    let mut raw: serde_json::Value =
        serde_json::from_str(&enrollment_json(8, "https://harness.example.com")).unwrap();
    raw["deployment"]
        .as_object_mut()
        .unwrap()
        .remove("runtime_bucket_url");
    let without = GuestEnrollment::parse(&raw.to_string()).unwrap().unwrap();
    without.record_bundle_origin(&path).unwrap();
    assert!(!path.exists());
    // Nothing staged is left behind.
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn an_enrollment_without_a_guest_secret_is_none() {
    let mut raw: serde_json::Value =
        serde_json::from_str(&enrollment_json(7, "https://harness.example.com")).unwrap();
    raw.as_object_mut().unwrap().remove("guest_secret");
    assert_eq!(GuestEnrollment::parse(&raw.to_string()).unwrap(), None);
}

#[test]
fn a_malformed_guest_secret_is_refused() {
    let raw = enrollment_json(7, "https://harness.example.com").replace(SECRET, "short");
    assert!(GuestEnrollment::parse(&raw).is_err());
}

#[test]
fn enrollment_sources_parse() {
    assert_eq!(
        "mmds".parse::<EnrollmentSource>().unwrap(),
        EnrollmentSource::Mmds
    );
    assert_eq!(
        "file:/run/macro/enrollment.json"
            .parse::<EnrollmentSource>()
            .unwrap(),
        EnrollmentSource::File(PathBuf::from("/run/macro/enrollment.json"))
    );
    assert!("file:".parse::<EnrollmentSource>().is_err());
    assert!("mmdsx".parse::<EnrollmentSource>().is_err());
    assert!(
        "/run/macro/enrollment.json"
            .parse::<EnrollmentSource>()
            .is_err()
    );
}

#[tokio::test]
async fn a_file_source_reads_none_until_the_host_writes_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("enrollment.json");
    let source = EnrollmentSource::File(path.clone());
    let mmds = super::enrollment::mmds_client().unwrap();

    assert_eq!(source.read(&mmds).await.unwrap(), None);
    std::fs::write(&path, "").unwrap();
    assert_eq!(source.read(&mmds).await.unwrap(), None);
    std::fs::write(&path, enrollment_json(3, "https://harness.example.com")).unwrap();
    let read = source.read(&mmds).await.unwrap().unwrap();
    assert_eq!(read.generation, EnrollmentGeneration::new(3));
}

#[test]
fn credentials_have_the_contract_shape() {
    assert!(Credential::parse(CREDENTIAL).is_ok());
    assert!(Credential::parse(&CREDENTIAL.replace("mgc_", "mhns_")).is_err());
    assert!(Credential::parse(&CREDENTIAL.to_uppercase()).is_err());
    assert!(Credential::parse(&format!("{CREDENTIAL}0")).is_err());
    assert!(Credential::parse("mgc_0123456789ab_abc").is_err());
    let credential = Credential::parse(CREDENTIAL).unwrap();
    assert!(!format!("{credential:?}").contains("abcdef"));
}

#[test]
fn the_state_stores_and_loads_a_claim_privately() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("teammate-guest");
    let state = StateDirectory::new(root.clone());
    assert_eq!(state.load().unwrap(), None);

    state.store(&stored(4)).unwrap();
    assert_eq!(state.load().unwrap(), Some(stored(4)));
    let mode = |name: &str| {
        std::fs::metadata(root.join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(
        std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(mode("credential"), 0o600);
    assert_eq!(mode("generation"), 0o600);
    assert_eq!(mode("deployment.json"), 0o600);
    assert_eq!(
        std::fs::read_to_string(root.join("credential")).unwrap(),
        format!("{CREDENTIAL}\n")
    );
    assert_eq!(
        std::fs::read_to_string(root.join("generation")).unwrap(),
        "4\n"
    );

    // A newer claim replaces it whole.
    let mut newer = stored(5);
    newer.credential = Credential::parse(NEWER_CREDENTIAL).unwrap();
    state.store(&newer).unwrap();
    assert_eq!(state.load().unwrap(), Some(newer));
}

#[test]
fn a_credential_without_its_generation_is_not_stored() {
    let directory = tempfile::tempdir().unwrap();
    let state = StateDirectory::new(directory.path().to_owned());
    state.store(&stored(4)).unwrap();
    std::fs::remove_file(directory.path().join("generation")).unwrap();
    assert_eq!(state.load().unwrap(), None);
}

#[test]
fn claims_only_for_a_newer_enrollment() {
    // Nothing stored: claim.
    assert!(
        matches!(next_step(Some(enrollment(1)), None, false), Step::Claim(claim) if claim.generation == EnrollmentGeneration::new(1))
    );
    // The stored credential is this generation's: reuse it, enrollment or not.
    assert!(
        matches!(next_step(Some(enrollment(2)), Some(stored(2)), false), Step::Reuse(reused) if reused == stored(2))
    );
    assert!(matches!(
        next_step(None, Some(stored(2)), false),
        Step::Reuse(_)
    ));
    // A newer enrollment (the computer was provisioned again): claim again.
    assert!(
        matches!(next_step(Some(enrollment(3)), Some(stored(2)), false), Step::Claim(claim) if claim.generation == EnrollmentGeneration::new(3))
    );
    // Revoked: claim only for a newer enrollment, else wait.
    assert!(matches!(
        next_step(Some(enrollment(2)), Some(stored(2)), true),
        Step::Wait
    ));
    assert!(matches!(next_step(None, Some(stored(2)), true), Step::Wait));
    assert!(matches!(
        next_step(Some(enrollment(3)), Some(stored(2)), true),
        Step::Claim(_)
    ));
    // Nothing at all: wait.
    assert!(matches!(next_step(None, None, false), Step::Wait));
}

#[test]
fn backoff_doubles_to_its_cap_with_jitter_in_the_upper_half() {
    let backoff = Backoff {
        first: Duration::from_secs(1),
        cap: Duration::from_secs(60),
    };
    assert_eq!(backoff.delay(0, 0.0), Duration::from_millis(500));
    assert_eq!(backoff.delay(0, 1.0), Duration::from_secs(1));
    assert_eq!(backoff.delay(3, 1.0), Duration::from_secs(8));
    assert_eq!(backoff.delay(3, 0.5), Duration::from_secs(6));
    assert_eq!(backoff.delay(6, 1.0), Duration::from_secs(60));
    assert_eq!(backoff.delay(6, 0.0), Duration::from_secs(30));
    assert_eq!(backoff.delay(u32::MAX, 1.0), Duration::from_secs(60));
    // A harness that says when to ask again is asked then, at most the cap.
    assert_eq!(
        backoff.retry_after(Some(Duration::from_secs(2))),
        Duration::from_secs(2)
    );
    assert_eq!(
        backoff.retry_after(Some(Duration::from_secs(600))),
        Duration::from_secs(60)
    );
    assert_eq!(backoff.retry_after(None), Duration::from_secs(1));
}

/// The machine in `directory`: its image file and the agent's home
/// (`agent/`, as `agent_home` lays it out).
fn machine(directory: &std::path::Path) -> Machine {
    Machine {
        image: directory.join("image"),
        revision: directory.join("revision"),
        home: agent_home_config(directory),
    }
}

#[test]
fn the_hello_reports_the_machine() {
    let directory = tempfile::tempdir().unwrap();
    let machine = machine(directory.path());

    let hello = machine.hello(EnrollmentGeneration::new(9), None);
    assert_eq!(
        hello,
        Hello {
            protocol: PROTOCOL_VERSION,
            // No revision file: an image built outside the flake.
            build: Build {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                commit: "unknown".to_owned(),
            },
            capabilities: vec![
                Capability::AgentDeliver,
                Capability::AgentRemove,
                Capability::RuntimeInstall,
                Capability::RuntimeUpdate,
                Capability::RuntimeStatus,
                Capability::HomeRebuild,
                Capability::ScreenTake,
                Capability::ScreenRelease,
                Capability::ScreenIdentify,
                Capability::ClipboardCheck,
                Capability::BrowserLease,
                Capability::BrowserNone,
            ]
            .into(),
            image: None,
            generation: 9,
            runtime: None,
            home: HomeStatus::NoGeneration,
        }
    );
    assert_eq!(hello.build.version, env!("CARGO_PKG_VERSION"));

    // The image's revision, clean or dirty; anything else is unknown.
    for (written, commit) in [
        (
            "0123456789abcdef0123456789abcdef01234567\n",
            "0123456789abcdef0123456789abcdef01234567",
        ),
        (
            "0123456789abcdef0123456789abcdef01234567-dirty\n",
            "0123456789abcdef0123456789abcdef01234567-dirty",
        ),
        ("not a revision\n", "unknown"),
        ("-dirty\n", "unknown"),
    ] {
        std::fs::write(&machine.revision, written).unwrap();
        let hello = machine.hello(EnrollmentGeneration::new(9), None);
        assert_eq!(hello.build.commit, commit, "{written:?}");
    }

    std::fs::write(&machine.image, "macro-box-firecracker:2026.12.05\n").unwrap();
    for (word, status) in [
        ("none", HomeStatus::NoGeneration),
        ("active", HomeStatus::Active),
        ("needs-switch", HomeStatus::NeedsSwitch),
        ("switch-failed", HomeStatus::SwitchFailed),
        ("confused", HomeStatus::NoGeneration),
    ] {
        write_status(directory.path(), word);
        let hello = machine.hello(EnrollmentGeneration::new(9), None);
        assert_eq!(hello.home, status);
        assert_eq!(
            hello.image.as_deref(),
            Some("macro-box-firecracker:2026.12.05")
        );
    }

    std::fs::write(&machine.image, "not an image; rm -rf /").unwrap();
    assert_eq!(
        machine.hello(EnrollmentGeneration::new(9), None).image,
        None
    );
}

/// The daemon is root and the agent writes its home: a status planted as a
/// symlink, or below a symlinked directory, is never followed.
#[test]
fn the_hello_never_follows_a_symlinked_home_status() {
    let directory = tempfile::tempdir().unwrap();
    let machine = machine(directory.path());
    let status = write_status(directory.path(), "none");
    let elsewhere = directory.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("status"), "active\n").unwrap();

    std::fs::remove_file(&status).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("status"), &status).unwrap();
    assert_eq!(
        machine.hello(EnrollmentGeneration::new(9), None).home,
        HomeStatus::NoGeneration
    );

    let state = status.parent().unwrap();
    std::fs::remove_dir_all(state).unwrap();
    std::os::unix::fs::symlink(&elsewhere, state).unwrap();
    assert_eq!(
        machine.hello(EnrollmentGeneration::new(9), None).home,
        HomeStatus::NoGeneration
    );
}

/// A FIFO with no writer would block a plain read forever: the hello is
/// still said, at once.
#[test]
fn a_fifo_for_a_home_status_never_blocks_the_hello() {
    let directory = tempfile::tempdir().unwrap();
    let machine = machine(directory.path());
    let status = write_status(directory.path(), "active");
    std::fs::remove_file(&status).unwrap();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &status,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o644),
        0,
    )
    .unwrap();

    let (said, hello) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = said.send(machine.hello(EnrollmentGeneration::new(9), None).home);
    });
    assert_eq!(
        hello.recv_timeout(Duration::from_secs(30)).unwrap(),
        HomeStatus::NoGeneration
    );
}

#[test]
fn an_oversized_home_status_is_read_only_so_far() {
    let directory = tempfile::tempdir().unwrap();
    let machine = machine(directory.path());
    let status = write_status(directory.path(), "active");
    std::fs::write(&status, "x".repeat(1 << 20)).unwrap();

    assert_eq!(home_status(&machine.home).unwrap().unwrap().len(), 64);
    assert_eq!(
        machine.hello(EnrollmentGeneration::new(9), None).home,
        HomeStatus::NoGeneration
    );
}

#[test]
#[cfg(target_os = "linux")]
fn the_hello_reads_the_home_status_where_the_unit_refuses_openat2() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_owned();
    std::thread::spawn(move || {
        super::agent_home::test::refuse_openat2_on_this_thread();
        let machine = machine(&path);
        write_status(&path, "needs-switch");
        assert_eq!(
            machine.hello(EnrollmentGeneration::new(9), None).home,
            HomeStatus::NeedsSwitch
        );
    })
    .join()
    .unwrap();
}

#[test]
fn the_socket_url_follows_the_harness_scheme() {
    assert_eq!(
        socket_url(&Url::parse("https://gateway.example.com/harness/").unwrap())
            .unwrap()
            .as_str(),
        "wss://gateway.example.com/harness/computers/guest/ws"
    );
    assert_eq!(
        socket_url(&Url::parse("http://127.0.0.1:8090").unwrap())
            .unwrap()
            .as_str(),
        "ws://127.0.0.1:8090/computers/guest/ws"
    );
}

/// What the fake harness saw.
#[derive(Debug)]
enum Seen {
    Claim {
        computer: String,
        body: serde_json::Value,
    },
    Hello {
        connection: u32,
        hello: Hello,
    },
    Outcome {
        connection: u32,
        id: Uuid,
        outcome: GuestOutcome,
    },
    Ping {
        connection: u32,
    },
}

/// The credentials the fake issues, one per claim: each revokes the one
/// before it, as a claim for the current generation does.
const ISSUED: [&str; 2] = [CREDENTIAL, NEWER_CREDENTIAL];

#[derive(Clone)]
struct FakeHarness {
    seen: mpsc::UnboundedSender<Seen>,
    claims: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    answered_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    connections: std::sync::Arc<std::sync::atomic::AtomicU32>,
    /// Replace the open connection (4409), from the second on.
    replace: std::sync::Arc<tokio::sync::Notify>,
}

impl FakeHarness {
    /// The credential the last claim issued; the socket takes no other.
    fn current(&self) -> Option<&'static str> {
        let claims = self.claims.load(std::sync::atomic::Ordering::SeqCst);
        claims.checked_sub(1).map(|last| ISSUED[last])
    }
}

async fn fake_claim(
    State(harness): State<FakeHarness>,
    Path(computer): Path<String>,
    axum::Json(body): axum::Json<serde_json::Value>,
) -> Response {
    harness.seen.send(Seen::Claim { computer, body }).unwrap();
    // The first claim finds the enrollment locked, as around first boot.
    if !harness
        .answered_busy
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return (StatusCode::SERVICE_UNAVAILABLE, [("retry-after", "2")]).into_response();
    }
    let claim = harness
        .claims
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    axum::Json(serde_json::json!({ "credential": ISSUED[claim] })).into_response()
}

async fn fake_socket(
    State(harness): State<FakeHarness>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let bearer = harness
        .current()
        .map(|credential| format!("Bearer {credential}"));
    if headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        != bearer.as_deref()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let connection = harness
        .connections
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    upgrade.on_upgrade(move |socket| serve_fake(socket, harness, connection))
}

async fn send_frame(socket: &mut WebSocket, frame: HarnessFrame) {
    let text = serde_json::to_string(&frame).unwrap();
    socket.send(Message::Text(text.into())).await.unwrap();
}

/// The first connection is replaced (4409) once it has pinged; later ones
/// when the test says. The second asks for the runtime's status and acks
/// nothing; the third acks that outcome and asks again.
async fn serve_fake(mut socket: WebSocket, harness: FakeHarness, connection: u32) {
    loop {
        let message = tokio::select! {
            message = socket.recv() => message,
            () = harness.replace.notified(), if connection >= 2 => {
                let close = Message::Close(Some(CloseFrame {
                    code: 4409,
                    reason: "replaced".into(),
                }));
                socket.send(close).await.unwrap();
                return;
            }
        };
        let Some(Ok(message)) = message else {
            return;
        };
        match message {
            Message::Text(text) => match serde_json::from_str(&text).unwrap() {
                GuestFrame::Hello { hello } => {
                    harness
                        .seen
                        .send(Seen::Hello { connection, hello })
                        .unwrap();
                    if connection == 2 {
                        let envelope = status(FIRST_ID);
                        send_frame(&mut socket, HarnessFrame::Command { envelope }).await;
                    }
                }
                GuestFrame::Outcome { id, outcome } => {
                    harness
                        .seen
                        .send(Seen::Outcome {
                            connection,
                            id,
                            outcome,
                        })
                        .unwrap();
                    if connection == 3 && id == Uuid::parse_str(FIRST_ID).unwrap() {
                        send_frame(&mut socket, HarnessFrame::Ack { id }).await;
                        let envelope = status(SECOND_ID);
                        send_frame(&mut socket, HarnessFrame::Command { envelope }).await;
                    }
                }
                frame => panic!("the guest sent {frame:?} unasked"),
            },
            Message::Ping(_) => {
                harness.seen.send(Seen::Ping { connection }).unwrap();
                if connection == 1 {
                    socket
                        .send(Message::Close(Some(CloseFrame {
                            code: 4409,
                            reason: "replaced".into(),
                        })))
                        .await
                        .unwrap();
                    return;
                }
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn claims_connects_says_hello_serves_commands_and_reconnects() {
    let (seen, mut events) = mpsc::unbounded_channel();
    let harness = FakeHarness {
        seen,
        claims: Default::default(),
        answered_busy: Default::default(),
        connections: Default::default(),
        replace: Default::default(),
    };
    let replace = harness.replace.clone();
    let app = axum::Router::new()
        .route("/computers/{computer}/guest/claim", post(fake_claim))
        .route("/computers/guest/ws", get(fake_socket))
        .with_state(harness);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let directory = tempfile::tempdir().unwrap();
    let enrollment = directory.path().join("enrollment.json");
    std::fs::write(
        &enrollment,
        enrollment_json(7, &format!("http://{address}")),
    )
    .unwrap();
    let machine = machine(directory.path());
    std::fs::write(&machine.image, "macro-box:test\n").unwrap();
    write_status(directory.path(), "active");
    // The transaction selected VERSION.
    let mut transaction = Scripted::new(Vec::new(), RuntimeOutcome::Selected { version: None });
    transaction.selected = Some(VERSION.to_owned());
    let state = directory.path().join("state");
    let timing = Timing {
        heartbeat: Duration::from_millis(50),
        silence: Duration::from_secs(30),
        dial: Duration::from_secs(5),
        backoff: Backoff {
            first: Duration::from_millis(10),
            cap: Duration::from_millis(50),
        },
    };
    let bundle_origin = directory.path().join("macrod/runtime-bucket-url");
    let browser = crate::guest::browser::test::browser(directory.path());
    let commands = Commands::new(
        transaction,
        agent_environment(directory.path(), FakeUnit::default()),
        agent_home(directory.path(), FakeHomeManager::default()),
        browser.network.clone(),
        std::sync::Arc::clone(&browser.events),
        StateDirectory::new(state.clone()),
    );
    let daemon = Daemon::new(
        EnrollmentSource::File(enrollment),
        StateDirectory::new(state.clone()),
        bundle_origin.clone(),
        machine,
        commands,
        timing,
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let running = tokio::spawn(daemon.run(cancel.clone()));

    // The next event that isn't a ping of an open connection.
    let mut next = async || loop {
        let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
            .await
            .unwrap()
            .unwrap();
        if !matches!(event, Seen::Ping { connection: 2.. }) {
            return event;
        }
    };

    // Busy (503, Retry-After 2 s): it asks again after the wait, at most
    // the cap (50 ms here), with the same body.
    let Seen::Claim { computer, body } = next().await else {
        panic!("the guest did not claim first");
    };
    assert_eq!(computer, COMPUTER);
    assert_eq!(
        body,
        serde_json::json!({ "generation": 7, "secret": SECRET })
    );
    let Seen::Claim { computer, body } = next().await else {
        panic!("the guest did not ask again after a busy claim");
    };
    assert_eq!(computer, COMPUTER);
    assert_eq!(
        body,
        serde_json::json!({ "generation": 7, "secret": SECRET })
    );

    let Seen::Hello {
        connection: 1,
        hello,
    } = next().await
    else {
        panic!("the guest's first connection did not say hello");
    };
    assert_eq!(hello.generation, 7);
    assert_eq!(hello.protocol, PROTOCOL_VERSION);
    assert_eq!(
        hello.build,
        Build {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: "unknown".to_owned(),
        }
    );
    assert_eq!(hello.image.as_deref(), Some("macro-box:test"));
    assert_eq!(hello.home, HomeStatus::Active);
    assert_eq!(hello.capabilities, CAPABILITIES.to_vec().into());
    assert_eq!(hello.runtime.as_deref(), Some(VERSION));
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode(&state.join("credential")) & 0o777, 0o600);
    // The claim recorded the bucket the runtime downloads from.
    assert_eq!(
        std::fs::read_to_string(&bundle_origin).unwrap(),
        "https://bucket.example.com\n"
    );
    assert_eq!(mode(&bundle_origin) & 0o777, 0o644);

    assert!(matches!(next().await, Seen::Ping { connection: 1 }));

    // Replaced (4409): it dials again with the stored credential, without
    // claiming again. That connection asks for the runtime's status.
    let Seen::Hello {
        connection: 2,
        hello,
    } = next().await
    else {
        panic!("the guest did not reconnect after 4409");
    };
    assert_eq!(hello.generation, 7);
    let selected = GuestOutcome::Runtime(RuntimeOutcome::Selected {
        version: Some(VERSION.to_owned()),
    });
    let Seen::Outcome {
        connection: 2,
        id,
        outcome,
    } = next().await
    else {
        panic!("the guest did not answer the status");
    };
    assert_eq!(id, Uuid::parse_str(FIRST_ID).unwrap());
    assert_eq!(outcome, selected);
    assert!(state.join(format!("outcomes/{FIRST_ID}.json")).exists());

    // Unacked, it is replayed right after the next hello. Acked there, the
    // file goes before the next command (frames are taken in order).
    replace.notify_one();
    let Seen::Hello { connection: 3, .. } = next().await else {
        panic!("the guest did not reconnect");
    };
    let Seen::Outcome {
        connection: 3,
        id,
        outcome,
    } = next().await
    else {
        panic!("the guest did not replay the unacked outcome");
    };
    assert_eq!(id, Uuid::parse_str(FIRST_ID).unwrap());
    assert_eq!(outcome, selected);
    let Seen::Outcome {
        connection: 3,
        id,
        outcome,
    } = next().await
    else {
        panic!("the guest did not answer the second status");
    };
    assert_eq!(id, Uuid::parse_str(SECOND_ID).unwrap());
    assert_eq!(outcome, selected);
    assert!(!state.join(format!("outcomes/{FIRST_ID}.json")).exists());

    // The credential is lost (as if the daemon died between the claim's
    // answer and its write): with the enrollment still there, it claims the
    // same generation again, and dials with the new credential. Only the
    // unacked outcome is replayed.
    std::fs::remove_dir_all(&state).unwrap();
    replace.notify_one();
    let Seen::Claim { body, .. } = next().await else {
        panic!("the guest did not claim again without a credential");
    };
    assert_eq!(
        body,
        serde_json::json!({ "generation": 7, "secret": SECRET })
    );
    let Seen::Hello {
        connection: 4,
        hello,
    } = next().await
    else {
        panic!("the guest did not dial with its new credential");
    };
    assert_eq!(hello.generation, 7);
    assert_eq!(
        std::fs::read_to_string(state.join("credential")).unwrap(),
        format!("{NEWER_CREDENTIAL}\n")
    );
    let Seen::Outcome {
        connection: 4, id, ..
    } = next().await
    else {
        panic!("the guest did not replay the unacked outcome");
    };
    assert_eq!(id, Uuid::parse_str(SECOND_ID).unwrap());

    cancel.cancel();
    running.await.unwrap();
}
