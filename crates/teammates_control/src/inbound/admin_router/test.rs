//! `POST /internal/admin` over a recording area: every command round-trips
//! through JSON and reaches its area, only a caller with the operator key is
//! served, and errors keep their status.

use std::sync::Mutex;

use axum::body::Body;
use axum::http::{Request, header};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::image_admin::{Actor as By, ImageFamily, ImagesOutcome, SourceSha};
use hosted_runtimes::domain::image_upgrade::{ImageFile, ImageFileName, ImageVersion, Sha256};
use hosted_runtimes::domain::runtime_admin::{
    RuntimeChoice, RuntimeCommand, RuntimeCommandKind, RuntimeOutcome,
};
use hosted_runtimes::domain::runtime_update::AbandonReason;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use semver::Version;
use strum::IntoEnumIterator;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::domain::areas::agents::{
    AgentCommand, AgentCommandKind, AgentOutcome, AgentRead, AgentRef, AgentsOf, CreationReason,
    ExpectedAgent, RemovalReason,
};
use crate::domain::areas::computers::{
    ComputerCommand, ComputerCommandKind, ComputerOutcome, ComputerSearch, Teammate, WakeFound,
};
use crate::domain::areas::hosts::{HostCommand, HostCommandKind, HostOutcome, HostSettings};
use crate::domain::areas::images::{ImagesCommand, ImagesCommandKind};
use crate::domain::areas::mail::{MailCommand, MailCommandKind, MailOutcome};
use crate::domain::areas::proxies::{
    ProxyCommand, ProxyCommandKind, ProxyCounts, ProxyLines, ProxyOutcome,
};
use crate::domain::{
    AdminAudit, AdminCommandKind, AgentsArea, AuditRecord, ComputersArea, ControlPlane, HostsArea,
    ImagesArea, MailArea, ProxiesArea, RuntimeArea,
};

const OPERATOR_KEY: &str = "operator-key";

/// An audit log that keeps every record.
#[derive(Default)]
struct RecordingAudit(Mutex<Vec<AuditRecord>>);

impl AdminAudit for Arc<RecordingAudit> {
    type Err = std::convert::Infallible;

    async fn record(&self, record: AuditRecord) -> Result<(), Self::Err> {
        self.0.lock().unwrap().push(record);
        Ok(())
    }

    async fn first_done(
        &self,
        _area: &'static str,
        _command: &'static str,
        _target: &str,
    ) -> Result<Option<crate::domain::AuditedRequest>, Self::Err> {
        Ok(None)
    }
}

/// Records each images command; answers with no releases.
#[derive(Default)]
struct RecordingImages {
    received: Mutex<Vec<ImagesCommand>>,
}

impl ImagesArea for Arc<RecordingImages> {
    async fn run(&self, command: ImagesCommand) -> Result<ImagesOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(ImagesOutcome::Releases {
            releases: Vec::new(),
        })
    }
}

/// Records each images command; answers with no releases.
#[derive(Default)]
struct RecordingImages {
    received: Mutex<Vec<ImagesCommand>>,
}

impl ImagesArea for Arc<RecordingImages> {
    async fn run(&self, command: ImagesCommand) -> Result<ImagesOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(ImagesOutcome::Releases {
            releases: Vec::new(),
        })
    }
}

/// Records each runtime command; answers with `answer`.
struct RecordingRuntime {
    received: Mutex<Vec<RuntimeCommand>>,
    answer: Result<RuntimeOutcome, AdminError>,
}

impl RuntimeArea for Arc<RecordingRuntime> {
    async fn run(&self, command: RuntimeCommand) -> Result<RuntimeOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        self.answer.clone()
    }
}

/// Records each mail command; answers that nothing was released.
#[derive(Default)]
struct RecordingMail {
    received: Mutex<Vec<MailCommand>>,
}

impl MailArea for Arc<RecordingMail> {
    async fn run(&self, command: MailCommand) -> Result<MailOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(MailOutcome::NothingToRelease)
    }
}

/// Records each hosts command; answers with no hosts.
#[derive(Default)]
struct RecordingHosts {
    received: Mutex<Vec<HostCommand>>,
}

impl HostsArea for Arc<RecordingHosts> {
    async fn run(&self, command: HostCommand) -> Result<HostOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(HostOutcome::Hosts { hosts: Vec::new() })
    }
}

/// Records each computers command; answers with what a wake found.
#[derive(Default)]
struct RecordingComputers {
    received: Mutex<Vec<ComputerCommand>>,
}

impl ComputersArea for Arc<RecordingComputers> {
    async fn run(&self, command: ComputerCommand) -> Result<ComputerOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(ComputerOutcome::Wake {
            found: WakeFound::Awake,
        })
    }
}

/// Records each proxies command; answers with the pool's counts.
#[derive(Default)]
struct RecordingProxies {
    received: Mutex<Vec<ProxyCommand>>,
}

fn pool_counts() -> ProxyCounts {
    ProxyCounts {
        usable: 3,
        leased: 1,
        free: 2,
        bad: 0,
        lapsed: 0,
        waiting: 0,
        waiting_asking: 0,
    }
}

impl ProxiesArea for Arc<RecordingProxies> {
    async fn run(&self, command: ProxyCommand) -> Result<ProxyOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(ProxyOutcome::Counts {
            counts: pool_counts(),
        })
    }
}

/// Records each agents command; answers with no agents.
#[derive(Default)]
struct RecordingAgents {
    received: Mutex<Vec<AgentCommand>>,
}

impl AgentsArea for Arc<RecordingAgents> {
    async fn run(&self, command: AgentCommand) -> Result<AgentOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        Ok(AgentOutcome::Agents { agents: Vec::new() })
    }
}

/// Every built area's recorder, behind one router.
struct Recording {
    runtime: Arc<RecordingRuntime>,
    hosts: Arc<RecordingHosts>,
    computers: Arc<RecordingComputers>,
    proxies: Arc<RecordingProxies>,
    agents: Arc<RecordingAgents>,
    mail: Arc<RecordingMail>,
    images: Arc<RecordingImages>,
    router: Router,
}

fn recording(answer: Result<RuntimeOutcome, AdminError>) -> Recording {
    let runtime = Arc::new(RecordingRuntime {
        received: Mutex::new(Vec::new()),
        answer,
    });
    let hosts = Arc::new(RecordingHosts::default());
    let computers = Arc::new(RecordingComputers::default());
    let proxies = Arc::new(RecordingProxies::default());
    let agents = Arc::new(RecordingAgents::default());
    let mail = Arc::new(RecordingMail::default());
    let images = Arc::new(RecordingImages::default());
    let router = router(AdminRouterState {
        control_plane: Arc::new(
            ControlPlane::new(Arc::new(RecordingAudit::default()), Arc::clone(&runtime))
                .with_hosts(Arc::clone(&hosts))
                .with_computers(Arc::clone(&computers))
                .with_proxies(Arc::clone(&proxies))
                .with_agents(Arc::clone(&agents))
                .with_mail(Arc::clone(&mail))
                .with_images(Arc::clone(&images)),
        ),
        operator_key: OperatorKey::new(OPERATOR_KEY.to_owned()),
    });
    Recording {
        runtime,
        hosts,
        computers,
        proxies,
        agents,
        mail,
        images,
        router,
    }
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned()
}

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(1))
}

/// One example of each runtime command. A new command fails to compile
/// here until it has one.
fn runtime_example(kind: RuntimeCommandKind) -> RuntimeCommand {
    match kind {
        RuntimeCommandKind::Desired => RuntimeCommand::Desired {},
        RuntimeCommandKind::SetDesired => RuntimeCommand::SetDesired {
            choice: RuntimeChoice::Version {
                version: Version::new(3, 0, 148),
            },
            expected: Some(Version::new(3, 0, 147)),
        },
        RuntimeCommandKind::Update => RuntimeCommand::Update {
            computer: computer(),
            bundle: serde_json::from_value(serde_json::json!({
                "version": "a".repeat(40),
                "digest": "b".repeat(64),
                "url": "https://bucket.example.com/bundle",
            }))
            .unwrap(),
            confirm: computer(),
        },
        RuntimeCommandKind::Status => RuntimeCommand::Status {
            id: Uuid::from_u128(7),
        },
        RuntimeCommandKind::Abandon => RuntimeCommand::Abandon {
            id: Uuid::from_u128(7),
            reason: AbandonReason::Recreate,
            confirm: Uuid::from_u128(7),
        },
        RuntimeCommandKind::ClearHold => RuntimeCommand::ClearHold {
            id: Uuid::from_u128(7),
            confirm: Uuid::from_u128(7),
        },
    }
}

fn image_version(version: &str) -> ImageVersion {
    ImageVersion::try_new(version).unwrap()
}

/// One example of each images command. A new command fails to compile
/// here until it has one.
fn images_example(kind: ImagesCommandKind) -> ImagesCommand {
    let by = By::try_new("https://github.com/macro-inc/macro/actions/runs/1").unwrap();
    match kind {
        ImagesCommandKind::Status => ImagesCommand::Status {},
        ImagesCommandKind::Releases => ImagesCommand::Releases {},
        ImagesCommandKind::Publish => ImagesCommand::Publish {
            version: image_version("macro-box-agent/2026-12-04a"),
            source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
            files: [
                ImageFileName::Vmlinux,
                ImageFileName::RootfsExt4,
                ImageFileName::BootArgs,
            ]
            .into_iter()
            .map(|name| ImageFile {
                name,
                sha256: Sha256::try_new(&"d".repeat(64)).unwrap(),
                bytes: 1024,
            })
            .collect(),
            by,
        },
        ImagesCommandKind::SetDesired => ImagesCommand::SetDesired {
            family: ImageFamily::Agent,
            version: image_version("macro-box-agent/2026-12-04a"),
            expected: Some(image_version("macro-box-agent/2026-12-03e")),
            by,
        },
    }
}

fn image_version(version: &str) -> ImageVersion {
    ImageVersion::try_new(version).unwrap()
}

/// One example of each images command. A new command fails to compile
/// here until it has one.
fn images_example(kind: ImagesCommandKind) -> ImagesCommand {
    let by = By::try_new("https://github.com/macro-inc/macro/actions/runs/1").unwrap();
    match kind {
        ImagesCommandKind::Status => ImagesCommand::Status {},
        ImagesCommandKind::Releases => ImagesCommand::Releases {},
        ImagesCommandKind::Publish => ImagesCommand::Publish {
            version: image_version("macro-box-agent/2026-12-04a"),
            source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
            files: [
                ImageFileName::Vmlinux,
                ImageFileName::RootfsExt4,
                ImageFileName::BootArgs,
            ]
            .into_iter()
            .map(|name| ImageFile {
                name,
                sha256: Sha256::try_new(&"d".repeat(64)).unwrap(),
                bytes: 1024,
            })
            .collect(),
            by,
        },
        ImagesCommandKind::SetDesired => ImagesCommand::SetDesired {
            family: ImageFamily::Agent,
            version: image_version("macro-box-agent/2026-12-04a"),
            expected: Some(image_version("macro-box-agent/2026-12-03e")),
            by,
        },
    }
}

/// A host's settings as the operator reads them.
fn host_settings(admitting: bool) -> HostSettings {
    HostSettings {
        admitting,
        max_concurrent_starts: 8,
        cpu_allocation_percent: 600,
        ram_allocation_percent: 400,
        reserved_vcpus: 2,
        reserved_memory_gib: 16,
        oversell_factor: 2,
        memory_low_watermark_percent: 70,
        memory_high_watermark_percent: 80,
        memory_hard_ceiling_percent: 90,
        start_resident_memory_mib: 1536,
        minimum_idle_seconds: 900,
        memory_report_freshness_seconds: 30,
    }
}

/// One example of each hosts command.
fn hosts_example(kind: HostCommandKind) -> HostCommand {
    match kind {
        HostCommandKind::List => HostCommand::List {},
        HostCommandKind::Register => HostCommand::Register {
            name: "firecracker-prod-1".to_owned(),
            endpoint: "https://10.0.0.7:8444".to_owned(),
            server_certificate_pem: "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----"
                .to_owned(),
        },
        HostCommandKind::Edit => HostCommand::Edit {
            host: "firecracker-prod-1".to_owned(),
            expected: host_settings(false),
            settings: host_settings(true),
            confirm: "firecracker-prod-1".to_owned(),
            dry_run: false,
        },
    }
}

/// One example of each computers command.
fn computers_example(kind: ComputerCommandKind) -> ComputerCommand {
    let agent = "macro|agent@agents.example.com".to_owned();
    match kind {
        ComputerCommandKind::List => ComputerCommand::List {
            search: ComputerSearch::default(),
        },
        ComputerCommandKind::Show => ComputerCommand::Show {
            computer: computer(),
        },
        ComputerCommandKind::Moves => ComputerCommand::Moves {
            computer: computer(),
        },
        ComputerCommandKind::Move => ComputerCommand::Move {
            computer: computer(),
            to_host: serde_json::from_value(serde_json::json!(Uuid::from_u128(2))).unwrap(),
            confirm: computer(),
        },
        ComputerCommandKind::Retry => ComputerCommand::Retry {
            computer: computer(),
            confirm: computer(),
        },
        ComputerCommandKind::Redeliver => ComputerCommand::Redeliver {
            teammate: Teammate::Agent {
                user_id: agent.clone(),
            },
            confirm: agent,
        },
        ComputerCommandKind::Wake => ComputerCommand::Wake { user_id: agent },
    }
}

/// One example of each proxies command.
fn proxies_example(kind: ProxyCommandKind) -> ProxyCommand {
    match kind {
        ProxyCommandKind::Import => ProxyCommand::Import {
            country: serde_json::from_value(serde_json::json!("US")).unwrap(),
            scheme: serde_json::from_value(serde_json::json!("http")).unwrap(),
            expires: None,
            lines: ProxyLines::new(vec!["10.0.0.1:12323:user:password".to_owned()]),
            dry_run: false,
        },
        ProxyCommandKind::Status => ProxyCommand::Status {},
        ProxyCommandKind::Drain => ProxyCommand::Drain {},
    }
}

/// One example of each agents command.
fn agents_example(kind: AgentCommandKind) -> AgentCommand {
    let agent = AgentRef::Computer {
        computer: computer(),
    };
    match kind {
        AgentCommandKind::List => AgentCommand::List {
            of: AgentsOf::Team {
                team: Uuid::from_u128(5),
            },
        },
        AgentCommandKind::Show => AgentCommand::Show { agent },
        AgentCommandKind::Remove => AgentCommand::Remove {
            confirm: agent.typed(),
            agent,
            expected: ExpectedAgent::Read {
                read: AgentRead {
                    status: serde_json::from_value(serde_json::json!("running")).unwrap(),
                    computer: Some(computer()),
                },
            },
            reason: RemovalReason::SeatEnded,
            dry_run: true,
        },
        AgentCommandKind::Create => AgentCommand::Create {
            owner: "macro|owner@example.com".to_owned(),
            team: Some(Uuid::from_u128(5)),
            name: "Ada".to_owned(),
            job_description: String::new(),
            reason: CreationReason::Recreate,
            purchase_key: "operator-1".to_owned(),
            confirm: "macro|owner@example.com".to_owned(),
            dry_run: true,
        },
        AgentCommandKind::Restart => AgentCommand::Restart {
            confirm: agent.typed(),
            agent,
        },
    }
}

/// One example of each command of every area. A new area or command
/// fails to compile here until it has one.
fn examples() -> Vec<AdminCommand> {
    AdminCommandKind::iter()
        .flat_map(|area| match area {
            AdminCommandKind::Runtime => RuntimeCommandKind::iter()
                .map(runtime_example)
                .map(AdminCommand::Runtime)
                .collect::<Vec<_>>(),
            AdminCommandKind::Images => ImagesCommandKind::iter()
                .map(images_example)
                .map(AdminCommand::Images)
                .collect(),
            AdminCommandKind::Hosts => HostCommandKind::iter()
                .map(hosts_example)
                .map(AdminCommand::Hosts)
                .collect(),
            AdminCommandKind::Computers => ComputerCommandKind::iter()
                .map(computers_example)
                .map(AdminCommand::Computers)
                .collect(),
            AdminCommandKind::Proxies => ProxyCommandKind::iter()
                .map(proxies_example)
                .map(AdminCommand::Proxies)
                .collect(),
            AdminCommandKind::Mail => MailCommandKind::iter()
                .map(|kind| match kind {
                    MailCommandKind::List => MailCommand::List {},
                    MailCommandKind::Release => MailCommand::Release {
                        agent: agent(),
                        confirm: agent(),
                    },
                    MailCommandKind::DeleteOrphan => MailCommand::DeleteOrphan {
                        mailbox: "inbox-1".to_owned(),
                        confirm: "inbox-1".to_owned(),
                    },
                })
                .map(AdminCommand::Mail)
                .collect(),
            AdminCommandKind::Agents => AgentCommandKind::iter()
                .map(agents_example)
                .map(AdminCommand::Agents)
                .collect(),
        })
        .collect()
}

fn post(body: String, key: &str) -> Request<Body> {
    Request::post(ADMIN_PATH)
        .header(OPERATOR_KEY_HEADER, key)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn every_command_round_trips_and_reaches_its_area() {
    let Recording {
        runtime,
        hosts,
        computers,
        proxies,
        agents,
        mail,
        images,
        router,
    } = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    for command in examples() {
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<AdminCommand>(&json).unwrap(),
            command,
            "{json}"
        );

        let (status, body) = send(&router, post(json, OPERATOR_KEY)).await;

        match command {
            AdminCommand::Runtime(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Runtime(RuntimeOutcome::Desired { desired: None })
                );
                assert_eq!(runtime.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Images(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Images(ImagesOutcome::Releases {
                        releases: Vec::new()
                    })
                );
                assert_eq!(images.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Hosts(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Hosts(HostOutcome::Hosts { hosts: Vec::new() })
                );
                assert_eq!(hosts.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Computers(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Computers(ComputerOutcome::Wake {
                        found: WakeFound::Awake
                    })
                );
                assert_eq!(computers.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Proxies(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Proxies(ProxyOutcome::Counts {
                        counts: pool_counts()
                    })
                );
                assert_eq!(proxies.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Agents(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Agents(AgentOutcome::Agents { agents: Vec::new() })
                );
                assert_eq!(agents.received.lock().unwrap().pop(), Some(sent));
            }
            AdminCommand::Mail(sent) => {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert_eq!(
                    serde_json::from_value::<AdminOutcome>(body).unwrap(),
                    AdminOutcome::Mail(MailOutcome::NothingToRelease)
                );
                assert_eq!(mail.received.lock().unwrap().pop(), Some(sent));
            }
        }
    }
}

#[tokio::test]
async fn a_command_is_flat_json_tagged_by_area_and_command() {
    let Recording {
        runtime, router, ..
    } = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({
                "area": "runtime",
                "command": "setDesired",
                "choice": { "kind": "newest" },
                "expected": "3.0.147",
            })
            .to_string(),
            OPERATOR_KEY,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "area": "runtime", "outcome": "desired", "desired": null })
    );
    assert_eq!(
        runtime.received.lock().unwrap().pop(),
        Some(RuntimeCommand::SetDesired {
            choice: RuntimeChoice::Newest,
            expected: Some(Version::new(3, 0, 147)),
        })
    );
}

#[tokio::test]
async fn an_unknown_field_or_command_is_refused_before_any_area() {
    let Recording {
        runtime,
        hosts,
        mail,
        router,
        ..
    } = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    for body in [
        serde_json::json!({ "area": "runtime", "command": "desired", "confim": "x" }),
        serde_json::json!({ "area": "hosts", "command": "list", "host": "x" }),
        serde_json::json!({ "area": "proxies", "command": "drain", "lines": [] }),
        serde_json::json!({ "area": "computers", "command": "wake", "userId": "macro|a@b.c", "cause": "x" }),
        serde_json::json!({ "area": "runtime", "command": "promote" }),
        serde_json::json!({ "area": "channels", "command": "list" }),
        serde_json::json!({ "area": "runtime", "command": "status", "id": Uuid::from_u128(7), "ide": "x" }),
        serde_json::json!({ "area": "mail", "command": "list", "mailbox": "x" }),
        serde_json::json!({ "area": "mail", "command": "release", "agent": "not-an-id", "confirm": "not-an-id" }),
    ] {
        let (status, answer) = send(&router, post(body.to_string(), OPERATOR_KEY)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer["error"], "invalid");
    }
    assert!(runtime.received.lock().unwrap().is_empty());
    assert!(hosts.received.lock().unwrap().is_empty());
    assert!(mail.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_a_caller_with_the_operator_key_is_served() {
    let Recording {
        runtime, router, ..
    } = recording(Ok(RuntimeOutcome::Desired { desired: None }));
    let body = serde_json::json!({ "area": "runtime", "command": "desired" }).to_string();

    for request in [
        post(body.clone(), "wrong-key"),
        post(body.clone(), ""),
        Request::post(ADMIN_PATH)
            .header("x-internal-auth-key", OPERATOR_KEY)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.clone()))
            .unwrap(),
    ] {
        let (status, answer) = send(&router, request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer["error"], "unauthorized");
    }
    assert!(runtime.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_run_id_that_is_no_number_is_refused() {
    let Recording {
        runtime, router, ..
    } = recording(Ok(RuntimeOutcome::Desired { desired: None }));
    let mut request = post(
        serde_json::json!({ "area": "runtime", "command": "desired" }).to_string(),
        OPERATOR_KEY,
    );
    request
        .headers_mut()
        .insert(GITHUB_RUN_HEADER, "run-7".parse().unwrap());

    let (status, _) = send(&router, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(runtime.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_area_error_keeps_its_kind_and_status() {
    let Recording { router, .. } = recording(Err(AdminError::Conflict {
        message: "the desired runtime changed since it was read: it is now 3.0.148".to_owned(),
    }));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({ "area": "runtime", "command": "desired" }).to_string(),
            OPERATOR_KEY,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        serde_json::from_value::<AdminError>(body).unwrap(),
        AdminError::Conflict {
            message: "the desired runtime changed since it was read: it is now 3.0.148".to_owned(),
        }
    );
}

#[tokio::test]
async fn a_busy_area_is_a_conflict_of_its_own_kind() {
    let busy = AdminError::Busy {
        message: "a runtime update or recovery is holding the agent's computer; try again shortly"
            .to_owned(),
    };
    let Recording { router, .. } = recording(Err(busy.clone()));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({ "area": "runtime", "command": "desired" }).to_string(),
            OPERATOR_KEY,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "busy");
    assert_eq!(serde_json::from_value::<AdminError>(body).unwrap(), busy);
}

#[test]
fn the_openapi_description_names_the_command_outcome_and_error() {
    use utoipa::OpenApi;

    let description = AdminApi::openapi().to_json().unwrap();
    for name in [
        "AdminCommand",
        "AdminOutcome",
        "AdminError",
        "/internal/admin",
    ] {
        assert!(description.contains(name), "{name}");
    }
}

#[tokio::test]
async fn an_images_command_is_flat_json_and_checked_before_its_area() {
    let Recording { images, router, .. } = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({
                "area": "images",
                "command": "setDesired",
                "family": "agent",
                "version": "macro-box-agent/2026-12-04a",
                "expected": null,
                "by": "operator",
            })
            .to_string(),
            OPERATOR_KEY,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        images.received.lock().unwrap().pop(),
        Some(ImagesCommand::SetDesired {
            family: ImageFamily::Agent,
            version: image_version("macro-box-agent/2026-12-04a"),
            expected: None,
            by: By::try_new("operator").unwrap(),
        })
    );

    for body in [
        serde_json::json!({ "area": "images", "command": "setDesired", "family": "agent",
            "version": "macro-box-agent/latest", "expected": null, "by": "operator" }),
        serde_json::json!({ "area": "images", "command": "publish",
            "version": "macro-box/2026-12-04a", "sourceSha": "main", "files": [], "by": "ci" }),
        serde_json::json!({ "area": "images", "command": "setDesired", "family": "gpu",
            "version": "macro-box/2026-12-04a", "expected": null, "by": "operator" }),
        serde_json::json!({ "area": "images", "command": "status", "family": "agent" }),
    ] {
        let (status, answer) = send(&router, post(body.to_string(), OPERATOR_KEY)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer["error"], "invalid");
    }
    assert!(images.received.lock().unwrap().is_empty());
}

/// Every command with a `dryRun` field reports it to the audit, so no
/// dry run is logged as a real change.
#[test]
fn every_dry_run_field_reaches_the_audit() {
    let mut dry_runs = 0;
    for command in examples() {
        let json = serde_json::to_value(&command).unwrap();
        let field = json.get("dryRun").and_then(serde_json::Value::as_bool);
        assert_eq!(command.dry_run(), field.unwrap_or(false), "{json}");
        dry_runs += usize::from(command.dry_run());
    }
    assert!(dry_runs > 0, "no example is a dry run");
}
