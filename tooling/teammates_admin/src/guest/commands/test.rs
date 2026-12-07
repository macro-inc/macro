use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use teammate_guest_protocol::browser::{BrowserCommand, BrowserOutcome, FallbackReason};
use teammate_guest_protocol::command::{
    AgentCommand, AgentOutcome, ClipboardCommand, ClipboardOutcome, Environment, GuestCommand,
    GuestOutcome, HandBack, HomeCommand, HomeOutcome, RuntimeCommand, RuntimeOutcome,
    ScreenCommand, ScreenDrive, ScreenOutcome,
};
use teammate_guest_protocol::frame::{Envelope, GuestEvent, GuestFrame, Progress};
use teammate_guest_protocol::runtime::{
    GuestRuntimeOutcome, RuntimeBundle, RuntimeRefusal, RuntimeUpdateProgress,
};
use tokio::sync::{Notify, mpsc};
use uuid::Uuid;

use super::Commands;
use crate::guest::agent::test::{FakeUnit, agent_environment};
use crate::guest::agent_home::test::{FakeHomeManager, agent_home};
use crate::guest::browser::test::{Answer, Browser, browser, setting};
use crate::guest::runtime::RuntimeTransaction;
use crate::guest::state::StateDirectory;

/// The bundle the runtime tests ask for.
pub(in crate::guest) const VERSION: &str = "0123456789abcdef0123456789abcdef01234567";
const PREVIOUS: &str = "fedcba9876543210fedcba9876543210fedcba98";
const DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(in crate::guest) const FIRST_ID: &str = "0193f0c4-5b6a-7c00-8d2e-00000000a001";
pub(in crate::guest) const SECOND_ID: &str = "0193f0c4-5b6a-7c00-8d2e-00000000a002";
const THIRD_ID: &str = "0193f0c4-5b6a-7c00-8d2e-00000000a003";

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: VERSION.to_owned(),
        digest: DIGEST.to_owned(),
        url: format!(
            "https://bucket.s3.us-east-1.amazonaws.com/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=abc"
        ),
    }
}

fn update(id: &str, deadline_ms: u64) -> Envelope {
    Envelope {
        id: Uuid::parse_str(id).unwrap(),
        traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".to_owned()),
        deadline_ms,
        command: GuestCommand::Runtime(RuntimeCommand::Update { bundle: bundle() }),
    }
}

fn install(id: &str) -> Envelope {
    Envelope {
        id: Uuid::parse_str(id).unwrap(),
        traceparent: None,
        deadline_ms: 60_000,
        command: GuestCommand::Runtime(RuntimeCommand::Install { bundle: bundle() }),
    }
}

pub(in crate::guest) fn status(id: &str) -> Envelope {
    Envelope {
        id: Uuid::parse_str(id).unwrap(),
        traceparent: None,
        deadline_ms: 10_000,
        command: GuestCommand::Runtime(RuntimeCommand::Status {}),
    }
}

/// A transaction that reports `steps`, waits at `gate` (when set) after
/// the first, and ends in `outcome`; it counts its runs.
pub(in crate::guest) struct Scripted {
    pub selected: Option<String>,
    pub steps: Vec<RuntimeUpdateProgress>,
    pub outcome: RuntimeOutcome,
    pub gate: Option<Arc<Notify>>,
    pub runs: Arc<AtomicU32>,
    pub requests: Arc<Mutex<Vec<RuntimeBundle>>>,
}

impl Scripted {
    pub fn new(steps: Vec<RuntimeUpdateProgress>, outcome: RuntimeOutcome) -> Self {
        Self {
            selected: None,
            steps,
            outcome,
            gate: None,
            runs: Arc::default(),
            requests: Arc::default(),
        }
    }
}

impl RuntimeTransaction for Scripted {
    fn selected(&self) -> Option<String> {
        self.selected.clone()
    }

    async fn update(
        &self,
        bundle: &RuntimeBundle,
        progress: mpsc::UnboundedSender<RuntimeUpdateProgress>,
    ) -> RuntimeOutcome {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.requests.lock().unwrap().push(bundle.clone());
        for (index, step) in self.steps.iter().enumerate() {
            let _ = progress.send(step.clone());
            if index == 0
                && let Some(gate) = &self.gate
            {
                gate.notified().await;
            }
        }
        self.outcome.clone()
    }

    async fn install(&self, bundle: &RuntimeBundle) -> RuntimeOutcome {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.requests.lock().unwrap().push(bundle.clone());
        self.outcome.clone()
    }
}

/// Commands over a scripted transaction, attached to a connection.
struct Computer {
    directory: tempfile::TempDir,
    commands: Arc<Commands<Scripted>>,
    frames: mpsc::UnboundedReceiver<GuestFrame>,
    runs: Arc<AtomicU32>,
    home_manager: FakeHomeManager,
    browser: Browser,
}

impl Computer {
    fn new(transaction: Scripted) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let runs = transaction.runs.clone();
        let home_manager = FakeHomeManager::default();
        let browser = browser(directory.path());
        let commands = Arc::new(Commands::new(
            transaction,
            agent_environment(directory.path(), FakeUnit::default()),
            agent_home(directory.path(), home_manager.clone()),
            browser.network.clone(),
            Arc::clone(&browser.events),
            StateDirectory::new(directory.path().join("state")),
        ));
        let (sender, frames) = mpsc::unbounded_channel();
        commands.attach(sender);
        Self {
            directory,
            commands,
            frames,
            runs,
            home_manager,
            browser,
        }
    }

    async fn next(&mut self) -> GuestFrame {
        tokio::time::timeout(Duration::from_secs(10), self.frames.recv())
            .await
            .unwrap()
            .unwrap()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }
}

fn applied(from: Option<&str>) -> RuntimeOutcome {
    RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Applied {},
        from: from.map(str::to_owned),
    }
}

#[tokio::test]
async fn an_applied_update_reports_its_steps_then_its_outcome() {
    let steps = vec![
        RuntimeUpdateProgress::Replacing {
            from: PREVIOUS.to_owned(),
        },
        RuntimeUpdateProgress::Fenced {},
        RuntimeUpdateProgress::Restarted {},
    ];
    let transaction = Scripted::new(steps.clone(), applied(Some(PREVIOUS)));
    let requests = transaction.requests.clone();
    let mut computer = Computer::new(transaction);
    let id = Uuid::parse_str(FIRST_ID).unwrap();
    computer.commands.receive(update(FIRST_ID, 60_000));

    for expected in steps {
        assert_eq!(
            computer.next().await,
            GuestFrame::Progress {
                id,
                progress: Progress::Runtime(expected),
            }
        );
    }
    let outcome = GuestOutcome::Runtime(applied(Some(PREVIOUS)));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id,
            outcome: outcome.clone(),
        }
    );

    // The transaction got the bundle, and the outcome is kept, root's alone.
    assert_eq!(*requests.lock().unwrap(), [bundle()]);
    let stored = computer.path(&format!("state/outcomes/{FIRST_ID}.json"));
    assert_eq!(
        serde_json::from_slice::<GuestOutcome>(&std::fs::read(&stored).unwrap()).unwrap(),
        outcome
    );
    assert_eq!(
        std::fs::metadata(&stored).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(computer.path("state/outcomes"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
}

#[tokio::test]
async fn an_install_runs_once_and_reports_its_outcome() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    computer.commands.receive(install(FIRST_ID));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Runtime(applied(None)),
        }
    );
    assert_eq!(computer.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_malformed_bundle_runs_nothing() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let malformed = RuntimeBundle {
        url: "https://bucket.example.com/elsewhere".to_owned(),
        ..bundle()
    };
    let refused = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Refused {
            reason: RuntimeRefusal::MalformedRequest,
        },
        from: None,
    });
    for (id, command) in [
        (
            FIRST_ID,
            RuntimeCommand::Update {
                bundle: malformed.clone(),
            },
        ),
        (SECOND_ID, RuntimeCommand::Install { bundle: malformed }),
    ] {
        let mut envelope = update(id, 60_000);
        envelope.command = GuestCommand::Runtime(command);
        computer.commands.receive(envelope);
        assert_eq!(
            computer.next().await,
            GuestFrame::Outcome {
                id: Uuid::parse_str(id).unwrap(),
                outcome: refused.clone(),
            }
        );
    }
    assert_eq!(computer.runs.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_second_runtime_command_is_busy_and_a_repeat_gets_progress_not_a_second_run() {
    let gate = Arc::new(Notify::new());
    let mut transaction = Scripted::new(
        vec![
            RuntimeUpdateProgress::Replacing {
                from: "image".to_owned(),
            },
            RuntimeUpdateProgress::Fenced {},
        ],
        applied(Some("image")),
    );
    transaction.gate = Some(gate.clone());
    let mut computer = Computer::new(transaction);
    let first = Uuid::parse_str(FIRST_ID).unwrap();
    let second = Uuid::parse_str(SECOND_ID).unwrap();
    let replacing = GuestFrame::Progress {
        id: first,
        progress: Progress::Runtime(RuntimeUpdateProgress::Replacing {
            from: "image".to_owned(),
        }),
    };

    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, replacing);

    // Another update, or an install, while it waits: busy, nothing run.
    computer.commands.receive(update(SECOND_ID, 60_000));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: second,
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        }
    );
    computer.commands.receive(install(THIRD_ID));
    assert!(matches!(
        computer.next().await,
        GuestFrame::Outcome {
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
            ..
        }
    ));
    // The same id again: its latest progress.
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, replacing);
    // A new connection gets it too, and the unacked busy outcomes.
    let (sender, mut replayed) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), replacing);
    assert!(matches!(
        replayed.try_recv().unwrap(),
        GuestFrame::Outcome { id, .. } if id == second
    ));
    let (sender, frames) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    computer.frames = frames;
    while computer.frames.try_recv().is_ok() {}
    // A status is not long: served while the update runs.
    computer
        .commands
        .receive(status("0193f0c4-5b6a-7c00-8d2e-00000000a004"));
    assert!(matches!(
        computer.next().await,
        GuestFrame::Outcome {
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Selected { version: None }),
            ..
        }
    ));

    gate.notify_one();
    let fenced = GuestFrame::Progress {
        id: first,
        progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
    };
    assert_eq!(computer.next().await, fenced);
    let applied = GuestFrame::Outcome {
        id: first,
        outcome: GuestOutcome::Runtime(applied(Some("image"))),
    };
    assert_eq!(computer.next().await, applied);

    // Finished, the same id again gets its outcome, and runs nothing.
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, applied);
    assert_eq!(computer.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn outcomes_are_replayed_after_each_hello_until_acked() {
    // Its deadline passed long before it finished: reported all the same.
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let id = Uuid::parse_str(FIRST_ID).unwrap();
    computer.commands.receive(update(FIRST_ID, 0));
    let outcome = GuestFrame::Outcome {
        id,
        outcome: GuestOutcome::Runtime(applied(None)),
    };
    assert_eq!(computer.next().await, outcome);

    // A new connection gets it again first.
    let (sender, mut replayed) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), outcome);
    assert!(replayed.try_recv().is_err());

    // So does a daemon that restarted.
    let restarted = Commands::new(
        Scripted::new(Vec::new(), applied(None)),
        agent_environment(computer.directory.path(), FakeUnit::default()),
        agent_home(computer.directory.path(), FakeHomeManager::default()),
        computer.browser.network.clone(),
        Arc::clone(&computer.browser.events),
        StateDirectory::new(computer.path("state")),
    );
    let (sender, mut replayed) = mpsc::unbounded_channel();
    restarted.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), outcome);

    // Acked: gone from disk, not replayed, and a late repeat runs nothing.
    computer.commands.ack(id);
    assert!(
        !computer
            .path(&format!("state/outcomes/{FIRST_ID}.json"))
            .exists()
    );
    let (sender, mut replayed) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    assert!(replayed.try_recv().is_err());
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert!(replayed.try_recv().is_err());
    assert_eq!(computer.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_deliver_installs_the_environment_and_a_remove_takes_it_away() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let deliver = Envelope {
        id: Uuid::parse_str(FIRST_ID).unwrap(),
        traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".to_owned()),
        deadline_ms: 60_000,
        command: GuestCommand::Agent(AgentCommand::Deliver {
            environment: Environment(BTreeMap::from([(
                "MACRO_API_KEY".to_owned(),
                "mak_secret".to_owned(),
            )])),
        }),
    };
    let delivered = GuestFrame::Outcome {
        id: deliver.id,
        outcome: GuestOutcome::Agent(AgentOutcome::Delivered {}),
    };

    computer.commands.receive(deliver.clone());
    assert_eq!(computer.next().await, delivered);
    assert_eq!(
        std::fs::read_to_string(computer.path("agent.env")).unwrap(),
        "MACRO_API_KEY=\"mak_secret\"\n"
    );
    // The kept outcome is a kind, never what was installed.
    let stored =
        std::fs::read_to_string(computer.path(&format!("state/outcomes/{FIRST_ID}.json"))).unwrap();
    assert!(!stored.contains("secret"), "{stored}");

    // A repeat gets the outcome and installs nothing again.
    std::fs::remove_file(computer.path("agent.env")).unwrap();
    computer.commands.receive(deliver);
    assert_eq!(computer.next().await, delivered);
    assert!(!computer.path("agent.env").exists());

    computer.commands.receive(Envelope {
        id: Uuid::parse_str(SECOND_ID).unwrap(),
        traceparent: None,
        deadline_ms: 60_000,
        command: GuestCommand::Agent(AgentCommand::Remove {}),
    });
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(SECOND_ID).unwrap(),
            outcome: GuestOutcome::Agent(AgentOutcome::Removed {}),
        }
    );
    assert!(!computer.path("agent.env").exists());
}

/// A lease's outcome is a kind, never the sign-in; a fallback goes out as an
/// event before it, and a removed agent's network is unpublished.
#[tokio::test]
async fn a_browser_lease_answers_a_kind_and_its_fallback_is_an_event() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    computer.commands.receive(envelope(
        FIRST_ID,
        GuestCommand::Browser(BrowserCommand::Lease {
            setting: Box::new(setting(3)),
        }),
    ));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Browser(BrowserOutcome::Residential {}),
        }
    );
    let stored =
        std::fs::read_to_string(computer.path(&format!("state/outcomes/{FIRST_ID}.json"))).unwrap();
    assert!(!stored.contains("pool-"), "{stored}");

    *computer.browser.forwarder.answer.lock().unwrap() = Answer::PoolDown;
    computer.commands.receive(envelope(
        SECOND_ID,
        GuestCommand::Browser(BrowserCommand::Lease {
            setting: Box::new(setting(4)),
        }),
    ));
    let GuestFrame::Event {
        event: GuestEvent::BrowserFallback { fallback },
    } = computer.next().await
    else {
        panic!("not a fallback event");
    };
    assert_eq!(fallback.reason, FallbackReason::ProbeFailed);
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(SECOND_ID).unwrap(),
            outcome: GuestOutcome::Browser(BrowserOutcome::Fallback { fallback }),
        }
    );

    computer.commands.receive(envelope(
        THIRD_ID,
        GuestCommand::Agent(AgentCommand::Remove {}),
    ));
    computer.next().await;
    assert!(!computer.browser.config.published.exists());
}

fn envelope(id: &str, command: GuestCommand) -> Envelope {
    Envelope {
        id: Uuid::parse_str(id).unwrap(),
        traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".to_owned()),
        deadline_ms: 15_000,
        command,
    }
}

#[tokio::test]
async fn a_take_over_and_its_hand_back_write_the_drive_files() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let drive = ScreenDrive {
        id: "0123456789abcdef01234567".to_owned(),
        driver: Some("Driver Name".to_owned()),
        taken_at_ms: 1_764_892_800_000,
    };
    computer.commands.receive(envelope(
        FIRST_ID,
        GuestCommand::Screen(ScreenCommand::Take {
            drive: drive.clone(),
        }),
    ));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Screen(ScreenOutcome::Taken {}),
        }
    );
    assert!(computer.path("gate/driver").exists());
    assert!(computer.path("agent/state/screen-driver").exists());

    computer.commands.receive(envelope(
        SECOND_ID,
        GuestCommand::Screen(ScreenCommand::Release {
            drive,
            hand_back: HandBack {
                returned_at_ms: 1_764_892_860_000,
                note: Some("hand-back note".to_owned()),
            },
        }),
    ));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(SECOND_ID).unwrap(),
            outcome: GuestOutcome::Screen(ScreenOutcome::Released {}),
        }
    );
    assert!(!computer.path("gate/driver").exists());
    assert!(!computer.path("agent/state/screen-driver").exists());
    // The stored outcome is a kind: neither the name nor the note.
    let stored =
        std::fs::read_to_string(computer.path(&format!("state/outcomes/{SECOND_ID}.json")))
            .unwrap();
    assert!(
        !stored.contains("Driver Name") && !stored.contains("hand-back note"),
        "{stored}"
    );
}

#[tokio::test]
async fn an_identify_writes_the_agents_harness_id() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    computer.commands.receive(envelope(
        FIRST_ID,
        GuestCommand::Screen(ScreenCommand::Identify {
            harness_id: Uuid::parse_str("01970000-0000-7000-8000-000000000a01").unwrap(),
        }),
    ));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Screen(ScreenOutcome::Identified {}),
        }
    );
    assert_eq!(
        std::fs::read_to_string(computer.path("agent/state/harness-id")).unwrap(),
        "01970000-0000-7000-8000-000000000a01\n"
    );
}

#[tokio::test]
async fn a_clipboard_check_answers_from_the_marks() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let marks = computer.path("agent/state/shared/clipboard-secrets");
    std::fs::create_dir_all(&marks).unwrap();
    std::fs::write(marks.join("1"), "999999999999\n").unwrap();
    computer.commands.receive(envelope(
        FIRST_ID,
        GuestCommand::Clipboard(ClipboardCommand::Check {}),
    ));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Clipboard(ClipboardOutcome::Secret {}),
        }
    );
}

#[tokio::test]
async fn a_home_rebuild_runs_the_images_rebuild_once() {
    let mut computer = Computer::new(Scripted::new(Vec::new(), applied(None)));
    let status = computer.path("agent/.local/state/macro-home/status");
    std::fs::create_dir_all(status.parent().unwrap()).unwrap();
    std::fs::write(&status, "switch-failed\n").unwrap();
    *computer.home_manager.writes.lock().unwrap() = Some((status, "active"));
    let rebuild = envelope(FIRST_ID, GuestCommand::Home(HomeCommand::Rebuild {}));
    computer.commands.receive(rebuild.clone());
    let outcome = GuestFrame::Outcome {
        id: Uuid::parse_str(FIRST_ID).unwrap(),
        outcome: GuestOutcome::Home(HomeOutcome::Rebuilt {}),
    };
    assert_eq!(computer.next().await, outcome);
    // A repeat of the id answers its outcome and runs nothing.
    computer.commands.receive(rebuild);
    assert_eq!(computer.next().await, outcome);
    assert_eq!(computer.home_manager.runs.load(Ordering::SeqCst), 1);
}
