use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use chrono::Utc;
use {computer_screen_core::models::Driver, computer_screen_core::models::SessionId};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::computers::screen::tunnel::{GuestProgram, TunnelError};

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0));

/// A guest that answers telling the agent of a take-over as set, and records
/// each tell's advisory and record and each hand-back's record.
struct FakeGuest {
    /// What telling the agent answers (`TELL_SCRIPT`): empty fails.
    tell: &'static str,
    told: Mutex<Vec<(String, String)>>,
    released: Mutex<Vec<String>>,
    /// Woken on each hand-back's write.
    wrote_release: tokio::sync::Notify,
}

impl FakeGuest {
    fn telling(tell: &'static str) -> Arc<Self> {
        Arc::new(Self {
            tell,
            told: Mutex::new(Vec::new()),
            released: Mutex::new(Vec::new()),
            wrote_release: tokio::sync::Notify::new(),
        })
    }
}

impl GuestExec for FakeGuest {
    fn exec<'a>(
        &'a self,
        _computer: ComputerId,
        argv: &'a [&'a str],
    ) -> Pin<Box<dyn Future<Output = Result<GuestProgram, TunnelError>> + Send + 'a>> {
        Box::pin(async move {
            let arg = |index: usize| argv.get(index).copied().unwrap_or_default().to_owned();
            let answer = if argv.get(2) == Some(&TELL_SCRIPT) {
                self.told.lock().unwrap().push((arg(5), arg(6)));
                self.tell
            } else {
                if argv.get(2) == Some(&RELEASE_SCRIPT) {
                    self.released.lock().unwrap().push(arg(5));
                    self.wrote_release.notify_one();
                }
                ""
            };
            Ok(GuestProgram {
                stdin: Box::pin(tokio::io::sink()),
                stdout: Box::pin(std::io::Cursor::new(format!("{answer}\n").into_bytes())),
                exit: Box::pin(async { Ok(0) }),
            })
        })
    }
}

fn lease() -> Lease {
    Lease {
        computer_id: COMPUTER,
        session_id: SessionId::new(),
        driver: Driver {
            user_id: MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap(),
            name: Some("Alex Rivera".to_owned()),
        },
        agent_user_id: None,
        started_at: Utc::now(),
        expires_at: Utc::now(),
    }
}

/// The guest files over `guest`, with the shutdown that stops their worker.
fn files(guest: &Arc<FakeGuest>, tasks: &TaskTracker) -> (GuestFiles, CancellationToken) {
    let shutdown = CancellationToken::new();
    let guest = Guest {
        exec: guest.clone(),
    };
    (
        GuestFiles::new(Some(guest), tasks, shutdown.clone()),
        shutdown,
    )
}

#[tokio::test]
async fn the_agent_is_told_before_the_take_over_counts() {
    let guest = FakeGuest::telling("told");
    let tasks = TaskTracker::new();
    let lease = lease();
    let (files, _) = files(&guest, &tasks);

    assert_eq!(files.driving(&lease).await, Ok(()));

    let drive = lease.drive_id();
    assert_eq!(
        *guest.told.lock().unwrap(),
        [(
            format!(
                "human:{}:{}",
                drive.as_str(),
                lease.started_at.timestamp_millis()
            ),
            format!(
                r#"{{"driveId":"{}","driver":{{"name":"Alex Rivera"}},"takenAt":"{}"}}"#,
                drive.as_str(),
                lease
                    .started_at
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            ),
        )]
    );
}

#[tokio::test]
async fn a_computer_that_is_not_an_agents_has_nothing_to_tell() {
    let guest = FakeGuest::telling("absent");
    let tasks = TaskTracker::new();
    let (files, _) = files(&guest, &tasks);

    assert_eq!(files.driving(&lease()).await, Ok(()));
}

#[tokio::test]
async fn an_agent_that_cannot_be_told_refuses_the_take_over() {
    for answer in ["", "gated", "something else"] {
        let guest = FakeGuest::telling(answer);
        let tasks = TaskTracker::new();
        let (files, _) = files(&guest, &tasks);

        assert_eq!(
            files.driving(&lease()).await,
            Err(AgentNotPaused),
            "{answer:?}"
        );
    }
}

#[tokio::test]
async fn a_hand_back_writes_the_record_with_its_note_off_the_callers_path() {
    let guest = FakeGuest::telling("told");
    let tasks = TaskTracker::new();
    let (files, shutdown) = files(&guest, &tasks);
    let lease = lease();
    files.driving(&lease).await.unwrap();

    files.released(&lease, Some("done".to_owned())).await;
    tokio::time::timeout(Duration::from_secs(5), guest.wrote_release.notified())
        .await
        .expect("the hand-back's record was never written");
    let released = guest.released.lock().unwrap().clone();
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let [released] = released.as_slice() else {
        panic!("{released:?}");
    };
    let record: serde_json::Value = serde_json::from_str(released).unwrap();
    assert_eq!(record["driveId"], lease.drive_id().as_str());
    assert_eq!(record["note"], "done");
    assert!(record["returnedAt"].is_string());
}

/// The drive files as the agent's computer gets them: the display gate's
/// driver file, the record, then the advisory, and on hand-back the record
/// with the note, no advisory and no driver file. A computer that isn't an
/// agent's is left alone.
#[tokio::test]
async fn the_drive_files_land_where_the_agent_reads_them() {
    let state = std::env::temp_dir().join(format!("drive-test-{}", uuid::Uuid::now_v7()));
    let gate = state.join("display-gate");
    std::fs::create_dir_all(&gate).unwrap();
    let tell = |state: &std::path::Path| {
        std::process::Command::new("sh")
            .args(["-c", TELL_SCRIPT, "sh"])
            .arg(state)
            .args(["human:d1:1", r#"{"driveId":"d1"}"#])
            .arg(&gate)
            .output()
            .unwrap()
    };
    let read = |file: &str| std::fs::read_to_string(state.join(file)).unwrap();

    assert_eq!(String::from_utf8_lossy(&tell(&state).stdout).trim(), "told");
    // The display gate's file, out of the agent's view, comes first.
    assert!(gate.join("driver").exists());
    assert_eq!(read("screen-driver"), "human:d1:1\n");
    assert_eq!(read("screen-drive.json"), "{\"driveId\":\"d1\"}\n");

    let released = std::process::Command::new("sh")
        .args(["-c", RELEASE_SCRIPT, "sh"])
        .arg(&state)
        .args([r#"{"driveId":"d1","note":"done"}"#, "human:d1:"])
        .arg(&gate)
        .status()
        .unwrap();
    assert!(released.success());
    assert!(!state.join("screen-driver").exists());
    assert!(!gate.join("driver").exists());
    assert_eq!(
        read("screen-drive.json"),
        "{\"driveId\":\"d1\",\"note\":\"done\"}\n"
    );

    // A hand-back written after a newer take-over leaves that drive's files,
    // the display gate's among them.
    std::fs::write(state.join("screen-driver"), "human:d2:2\n").unwrap();
    std::fs::write(state.join("screen-drive.json"), "{\"driveId\":\"d2\"}\n").unwrap();
    std::fs::write(gate.join("driver"), "").unwrap();
    let late = std::process::Command::new("sh")
        .args(["-c", RELEASE_SCRIPT, "sh"])
        .arg(&state)
        .args([r#"{"driveId":"d1","note":"done"}"#, "human:d1:"])
        .arg(&gate)
        .status()
        .unwrap();
    assert!(late.success());
    assert_eq!(read("screen-driver"), "human:d2:2\n");
    assert_eq!(read("screen-drive.json"), "{\"driveId\":\"d2\"}\n");
    assert!(gate.join("driver").exists());

    assert_eq!(
        String::from_utf8_lossy(&tell(&state.join("absent")).stdout).trim(),
        "absent"
    );

    // An agent's computer whose gate can't be shut refuses the take-over and
    // tells the agent nothing.
    std::fs::remove_file(state.join("screen-driver")).unwrap();
    let ungated = std::process::Command::new("sh")
        .args(["-c", TELL_SCRIPT, "sh"])
        .arg(&state)
        .args(["human:d3:3", r#"{"driveId":"d3"}"#])
        .arg(state.join("no-gate"))
        .output()
        .unwrap();
    assert!(!ungated.status.success());
    assert!(!state.join("screen-driver").exists());
    std::fs::remove_dir_all(&state).unwrap();
}
