use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use teammate_guest_protocol::command::{
    GuestCommand, GuestOutcome, RuntimeCommand, RuntimeOutcome,
};
use teammate_guest_protocol::frame::{Envelope, GuestFrame, Progress};
use teammate_guest_protocol::runtime::{
    GuestRuntimeOutcome, RuntimeBundle, RuntimePhase, RuntimeUpdateProgress,
};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::Commands;
use crate::guest::runtime::{RuntimeTransaction as _, UpdaterLine, UpdaterScript, updater_line};
use crate::guest::state::StateDirectory;

/// The bundle the runtime tests ask for.
pub(in crate::guest) const VERSION: &str = "0123456789abcdef0123456789abcdef01234567";
const PREVIOUS: &str = "fedcba9876543210fedcba9876543210fedcba98";
const DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(in crate::guest) const FIRST_ID: &str = "0193f0c4-5b6a-7c00-8d2e-00000000a001";
pub(in crate::guest) const SECOND_ID: &str = "0193f0c4-5b6a-7c00-8d2e-00000000a002";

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

pub(in crate::guest) fn status(id: &str) -> Envelope {
    Envelope {
        id: Uuid::parse_str(id).unwrap(),
        traceparent: None,
        deadline_ms: 10_000,
        command: GuestCommand::Runtime(RuntimeCommand::Status {}),
    }
}

/// A computer whose updater is `test-runtime-update`, told to print
/// `output` and exit `exit` on submit, with its status settled.
struct Computer {
    directory: tempfile::TempDir,
    commands: Arc<Commands<UpdaterScript>>,
    frames: mpsc::UnboundedReceiver<GuestFrame>,
}

impl Computer {
    fn new(output: &str, exit: i32) -> Self {
        let directory = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/guest/test-runtime-update"),
            directory.path().join("updater"),
        )
        .unwrap();
        std::fs::write(directory.path().join("status-exit"), "0\n").unwrap();
        std::fs::write(directory.path().join("output"), output).unwrap();
        std::fs::write(directory.path().join("exit"), format!("{exit}\n")).unwrap();
        std::fs::create_dir(directory.path().join("bundles")).unwrap();
        let commands = Arc::new(Commands::new(
            UpdaterScript::new(
                directory.path().join("updater"),
                directory.path().join("bundles"),
            ),
            StateDirectory::new(directory.path().join("state")),
        ));
        let (sender, frames) = mpsc::unbounded_channel();
        commands.attach(sender);
        Self {
            directory,
            commands,
            frames,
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

#[test]
fn reads_the_updater_lines_and_ignores_the_rest() {
    let from_version = format!("macro-agent-runtime-from={PREVIOUS}");
    for (line, parsed) in [
        (
            "macro-agent-runtime-phase=drain_wait:start",
            UpdaterLine::PhaseStart(RuntimePhase::DrainWait),
        ),
        (
            "macro-agent-runtime-phase=restart_ready:end",
            UpdaterLine::PhaseEnd(RuntimePhase::RestartReady),
        ),
        ("macro-agent-runtime-from=image", UpdaterLine::From("image")),
        (from_version.as_str(), UpdaterLine::From(PREVIOUS)),
        (
            "macro-agent-runtime-reason=bundle digest mismatch",
            UpdaterLine::Reason("bundle digest mismatch"),
        ),
        (
            "macro-agent-runtime-result=0",
            UpdaterLine::Result(GuestRuntimeOutcome::Applied),
        ),
        (
            "macro-agent-runtime-result=1",
            UpdaterLine::Result(GuestRuntimeOutcome::Refused),
        ),
        (
            "macro-agent-runtime-result=2",
            UpdaterLine::Result(GuestRuntimeOutcome::RolledBack),
        ),
        (
            "macro-agent-runtime-result=3",
            UpdaterLine::Result(GuestRuntimeOutcome::RollbackFailed),
        ),
        (
            "macro-agent-runtime-result=5",
            UpdaterLine::Result(GuestRuntimeOutcome::Busy),
        ),
        (
            "macro-agent-runtime-result=6",
            UpdaterLine::Result(GuestRuntimeOutcome::Incompatible),
        ),
        // Malformed or unknown: ignored.
        ("macro-agent-runtime-result=4", UpdaterLine::Other),
        ("macro-agent-runtime-result=10", UpdaterLine::Other),
        ("macro-agent-runtime-phase=warp:start", UpdaterLine::Other),
        (
            "macro-agent-runtime-phase=download:middle",
            UpdaterLine::Other,
        ),
        ("macro-agent-runtime-from=main", UpdaterLine::Other),
        ("macro-agent-runtime-from=image ", UpdaterLine::Other),
        ("macro-agent-runtime-reason=", UpdaterLine::Other),
        (
            "restarting macro-agent.service with runtime",
            UpdaterLine::Other,
        ),
        ("", UpdaterLine::Other),
    ] {
        assert_eq!(updater_line(line), parsed, "{line:?}");
    }
}

#[test]
fn the_selection_is_the_updaters_symlink() {
    let directory = tempfile::tempdir().unwrap();
    let script = UpdaterScript::new(directory.path().join("updater"), directory.path().into());
    assert_eq!(script.selected(), None);

    std::os::unix::fs::symlink(VERSION, directory.path().join("current")).unwrap();
    assert_eq!(script.selected().as_deref(), Some(VERSION));

    std::fs::remove_file(directory.path().join("current")).unwrap();
    std::os::unix::fs::symlink("../etc", directory.path().join("current")).unwrap();
    assert_eq!(script.selected(), None);
}

#[tokio::test]
async fn an_applied_update_reports_its_steps_then_its_outcome() {
    let mut computer = Computer::new(
        &format!(
            "macro-agent-runtime-from={PREVIOUS}\n\
             macro-agent-runtime-phase=download:start\n\
             macro-agent-runtime-phase=download:end\n\
             macro-agent-runtime-phase=drain_wait:start\n\
             macro-agent-runtime-phase=drain_wait:end\n\
             restarting macro-agent.service with runtime {VERSION}:{DIGEST}\n\
             macro-agent-runtime-phase=restart_ready:start\n\
             macro-agent-runtime-phase=restart_ready:end\n\
             macro-agent-runtime-result=0\n"
        ),
        0,
    );
    let id = Uuid::parse_str(FIRST_ID).unwrap();
    computer.commands.receive(update(FIRST_ID, 60_000));

    for expected in [
        RuntimeUpdateProgress::Replacing {
            from: PREVIOUS.to_owned(),
        },
        RuntimeUpdateProgress::Fenced {},
        RuntimeUpdateProgress::Restarted {},
    ] {
        assert_eq!(
            computer.next().await,
            GuestFrame::Progress {
                id,
                progress: Progress::Runtime(expected),
            }
        );
    }
    let outcome = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Applied,
        from: Some(PREVIOUS.to_owned()),
    });
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id,
            outcome: outcome.clone(),
        }
    );

    // The bundle went on stdin, and the outcome is kept, root's alone.
    let request: RuntimeBundle =
        serde_json::from_slice(&std::fs::read(computer.path("request")).unwrap()).unwrap();
    assert_eq!(request, bundle());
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
async fn refused_and_rolled_back_updates_report_what_the_updater_said() {
    for (output, exit, result, from) in [
        (
            "macro-agent-runtime-from=image\n\
             macro-agent-runtime-reason=baseline agent is inactive\n\
             macro-agent-runtime-result=1\n"
                .to_owned(),
            1,
            GuestRuntimeOutcome::Refused,
            "image",
        ),
        // Malformed lines between are ignored.
        (
            format!(
                "macro-agent-runtime-from={PREVIOUS}\n\
                 macro-agent-runtime-from=main\n\
                 macro-agent-runtime-phase=warp:start\n\
                 macro-agent-runtime-phase=restart_ready:start\n\
                 macro-agent-runtime-reason=candidate did not become ready\n\
                 macro-agent-runtime-phase=rollback:start\n\
                 macro-agent-runtime-phase=rollback:end\n\
                 macro-agent-runtime-result=4\n\
                 macro-agent-runtime-result=2\n"
            ),
            2,
            GuestRuntimeOutcome::RolledBack,
            PREVIOUS,
        ),
        (
            "macro-agent-runtime-from=image\n\
             macro-agent-runtime-phase=drain_wait:start\n\
             macro-agent-runtime-reason=active work did not drain\n\
             macro-agent-runtime-result=5\n"
                .to_owned(),
            5,
            GuestRuntimeOutcome::Busy,
            "image",
        ),
    ] {
        let mut computer = Computer::new(&output, exit);
        let id = Uuid::parse_str(FIRST_ID).unwrap();
        computer.commands.receive(update(FIRST_ID, 60_000));
        let outcome = loop {
            match computer.next().await {
                GuestFrame::Outcome { outcome, .. } => break outcome,
                GuestFrame::Progress {
                    id: progress_id,
                    progress: Progress::Runtime(_),
                } => assert_eq!(progress_id, id),
                frame => panic!("unexpected {frame:?}"),
            }
        };
        assert_eq!(
            outcome,
            GuestOutcome::Runtime(RuntimeOutcome::Finished {
                result,
                from: Some(from.to_owned()),
            })
        );
    }
}

#[tokio::test]
async fn an_update_without_its_result_last_waits_for_recovery_and_reads_the_selection() {
    // A result followed by more output was not the run's last word: the run
    // was interrupted. Recovery has settled (status exits 0), and the
    // previous runtime is selected.
    let mut computer = Computer::new(
        "macro-agent-runtime-from=image\n\
         macro-agent-runtime-result=0\n\
         Job for macro-agent-runtime-update.service failed\n",
        1,
    );
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert!(matches!(computer.next().await, GuestFrame::Progress { .. }));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Finished {
                result: GuestRuntimeOutcome::RolledBack,
                from: Some("image".to_owned()),
            }),
        }
    );
}

#[tokio::test]
async fn no_updater_is_refused() {
    // The updater exits 127, as `env` does for a program that isn't there.
    let mut computer = Computer::new("", 127);
    computer.commands.receive(update(FIRST_ID, 60_000));
    let refused = GuestFrame::Outcome {
        id: Uuid::parse_str(FIRST_ID).unwrap(),
        outcome: GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::Refused,
            from: None,
        }),
    };
    assert_eq!(computer.next().await, refused);

    // No updater at all.
    let mut computer = Computer::new("", 0);
    std::fs::remove_file(computer.path("updater")).unwrap();
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, refused);
}

#[tokio::test]
async fn a_malformed_bundle_or_a_pending_transaction_runs_nothing() {
    let mut computer = Computer::new("macro-agent-runtime-result=0\n", 0);
    let mut malformed = update(FIRST_ID, 60_000);
    malformed.command = GuestCommand::Runtime(RuntimeCommand::Update {
        bundle: RuntimeBundle {
            url: "https://bucket.example.com/elsewhere".to_owned(),
            ..bundle()
        },
    });
    computer.commands.receive(malformed);
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(FIRST_ID).unwrap(),
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Finished {
                result: GuestRuntimeOutcome::Refused,
                from: None,
            }),
        }
    );

    // The updater holds another transaction (status exits 4): busy.
    std::fs::write(computer.path("status-exit"), "4\n").unwrap();
    computer.commands.receive(update(SECOND_ID, 60_000));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str(SECOND_ID).unwrap(),
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        }
    );
    assert!(!computer.path("request").exists());

    // The run printed nothing and failed (another took systemd-run's unit
    // between the check and the submit): busy, not a guessed rollback.
    std::fs::write(computer.path("status-exit"), "0\n").unwrap();
    std::fs::write(computer.path("output"), "").unwrap();
    std::fs::write(computer.path("exit"), "1\n").unwrap();
    computer
        .commands
        .receive(update("0193f0c4-5b6a-7c00-8d2e-00000000a003", 60_000));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: Uuid::parse_str("0193f0c4-5b6a-7c00-8d2e-00000000a003").unwrap(),
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        }
    );
}

#[tokio::test]
async fn a_second_update_is_busy_and_a_repeat_gets_progress_not_a_second_run() {
    let mut computer = Computer::new(
        "macro-agent-runtime-from=image\n\
         macro-agent-runtime-phase=drain_wait:start\n\
         gate\n\
         macro-agent-runtime-phase=drain_wait:end\n\
         macro-agent-runtime-result=0\n",
        0,
    );
    let fifo = std::process::Command::new("mkfifo")
        .arg(computer.path("gate"))
        .status()
        .unwrap();
    assert!(fifo.success());
    let first = Uuid::parse_str(FIRST_ID).unwrap();
    let second = Uuid::parse_str(SECOND_ID).unwrap();
    let fenced = GuestFrame::Progress {
        id: first,
        progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
    };

    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(
        computer.next().await,
        GuestFrame::Progress {
            id: first,
            progress: Progress::Runtime(RuntimeUpdateProgress::Replacing {
                from: "image".to_owned(),
            }),
        }
    );
    assert_eq!(computer.next().await, fenced);

    // Another update while it waits on the gate: busy, nothing run.
    computer.commands.receive(update(SECOND_ID, 60_000));
    assert_eq!(
        computer.next().await,
        GuestFrame::Outcome {
            id: second,
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        }
    );
    // The same id again: its latest progress.
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, fenced);
    // A new connection gets it too, and the unacked busy outcome.
    let (sender, mut replayed) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), fenced);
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
        .receive(status("0193f0c4-5b6a-7c00-8d2e-00000000a003"));
    assert!(matches!(
        computer.next().await,
        GuestFrame::Outcome {
            outcome: GuestOutcome::Runtime(RuntimeOutcome::Selected { version: None }),
            ..
        }
    ));

    let gate = computer.path("gate");
    tokio::task::spawn_blocking(move || std::fs::write(gate, "go\n"))
        .await
        .unwrap()
        .unwrap();
    let applied = GuestFrame::Outcome {
        id: first,
        outcome: GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::Applied,
            from: Some("image".to_owned()),
        }),
    };
    assert_eq!(computer.next().await, applied);

    // Finished, the same id again gets its outcome, and runs nothing.
    std::fs::remove_file(computer.path("request")).unwrap();
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert_eq!(computer.next().await, applied);
    assert!(!computer.path("request").exists());
}

#[tokio::test]
async fn outcomes_are_replayed_after_each_hello_until_acked() {
    // Its deadline passed long before it finished: reported all the same.
    let mut computer = Computer::new("macro-agent-runtime-result=0\n", 0);
    let id = Uuid::parse_str(FIRST_ID).unwrap();
    computer.commands.receive(update(FIRST_ID, 0));
    let applied = GuestFrame::Outcome {
        id,
        outcome: GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::Applied,
            from: None,
        }),
    };
    assert_eq!(computer.next().await, applied);

    // A new connection gets it again first.
    let (sender, mut replayed) = mpsc::unbounded_channel();
    computer.commands.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), applied);
    assert!(replayed.try_recv().is_err());

    // So does a daemon that restarted.
    let restarted = Commands::new(
        UpdaterScript::new(computer.path("updater"), computer.path("bundles")),
        StateDirectory::new(computer.path("state")),
    );
    let (sender, mut replayed) = mpsc::unbounded_channel();
    restarted.attach(sender);
    assert_eq!(replayed.try_recv().unwrap(), applied);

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
    std::fs::remove_file(computer.path("request")).unwrap();
    computer.commands.receive(update(FIRST_ID, 60_000));
    assert!(replayed.try_recv().is_err());
    assert!(!computer.path("request").exists());
}
