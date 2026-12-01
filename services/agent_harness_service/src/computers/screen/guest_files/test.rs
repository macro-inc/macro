use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use chrono::Utc;
use computer_screen::domain::models::{Driver, Paused, SessionId};
use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::computers::screen::tunnel::{ComputerPower, GuestProgram, TunnelError, Woken};

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0));

/// A guest whose pause helper answers each verb as told, and records the
/// `verb drive` requests it got.
struct FakeHelper {
    answers: Mutex<HashMap<&'static str, &'static str>>,
    asked: Mutex<Vec<String>>,
    /// What telling the agent answers (`TELL_SCRIPT`): empty fails.
    tell: Mutex<&'static str>,
    /// Each tell's advisory and record.
    told: Mutex<Vec<(String, String)>>,
}

impl FakeHelper {
    /// Freezes answer `freeze`, everything else what the helper says when it
    /// works.
    fn answering(freeze: &'static str) -> Self {
        Self {
            answers: Mutex::new(HashMap::from([
                ("freeze", freeze),
                ("keep", "frozen"),
                ("thaw", "running"),
            ])),
            asked: Mutex::new(Vec::new()),
            tell: Mutex::new(""),
            told: Mutex::new(Vec::new()),
        }
    }

    /// Telling the agent of a take-over answers `answer`.
    fn telling(self, answer: &'static str) -> Self {
        *self.tell.lock().unwrap() = answer;
        self
    }

    fn answer(&self, verb: &'static str, answer: &'static str) {
        self.answers.lock().unwrap().insert(verb, answer);
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl GuestExec for FakeHelper {
    fn exec<'a>(
        &'a self,
        _computer: ComputerId,
        argv: &'a [&'a str],
    ) -> Pin<Box<dyn Future<Output = Result<GuestProgram, TunnelError>> + Send + 'a>> {
        Box::pin(async move {
            let answer = if argv.get(2) == Some(&PAUSE_SCRIPT) {
                let verb = argv.get(4).copied().unwrap_or_default();
                let drive = argv.get(5).copied().unwrap_or_default();
                self.asked.lock().unwrap().push(format!("{verb} {drive}"));
                self.answers
                    .lock()
                    .unwrap()
                    .get(verb)
                    .copied()
                    .unwrap_or("refused")
            } else if argv.get(2) == Some(&TELL_SCRIPT) {
                self.told.lock().unwrap().push((
                    argv.get(5).copied().unwrap_or_default().to_owned(),
                    argv.get(6).copied().unwrap_or_default().to_owned(),
                ));
                *self.tell.lock().unwrap()
            } else {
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

/// Whether the computer runs, as set.
struct Power(Mutex<ComputerPower>);

impl ScreenWaker for Power {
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
        let power = *self.0.lock().unwrap();
        Box::pin(async move { Ok(power) })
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
        let power = *self.0.lock().unwrap();
        Box::pin(async move {
            Ok(match power {
                ComputerPower::Running => std::collections::HashSet::from([COMPUTER]),
                ComputerPower::NotRunning => std::collections::HashSet::new(),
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
            name: None,
        },
        agent_user_id: None,
        agent_frozen: true,
        started_at: Utc::now(),
        expires_at: Utc::now(),
    }
}

/// The guest files over `helper` on a computer whose power `power` says,
/// with the shutdown that stops their worker.
fn files(
    helper: &Arc<FakeHelper>,
    power: &Arc<Power>,
    tasks: &TaskTracker,
) -> (GuestFiles, CancellationToken) {
    let shutdown = CancellationToken::new();
    let guest = Guest {
        exec: helper.clone(),
        power: power.clone(),
    };
    (
        GuestFiles::new(Some(guest), tasks, shutdown.clone()),
        shutdown,
    )
}

fn running() -> Arc<Power> {
    Arc::new(Power(Mutex::new(ComputerPower::Running)))
}

/// Wait for every task `tasks` started, once the worker is told to stop.
async fn settle(tasks: &TaskTracker, shutdown: &CancellationToken) {
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[tokio::test]
async fn a_take_over_freezes_the_agent_for_its_drive() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    let tasks = TaskTracker::new();
    let lease = lease();

    let (files, _) = files(&helper, &running(), &tasks);

    assert_eq!(files.driving(&lease).await, Ok(Paused::Frozen));
    assert_eq!(
        helper.asked(),
        [format!("freeze {}", lease.drive_id().as_str())]
    );
}

#[tokio::test]
async fn an_agent_that_keeps_the_gate_is_told_before_the_take_over_counts_and_never_frozen() {
    let helper = Arc::new(FakeHelper::answering("frozen").telling("gated"));
    let tasks = TaskTracker::new();
    let mut lease = lease();
    lease.driver.name = Some("Alex Rivera".to_owned());

    let (files, _) = files(&helper, &running(), &tasks);

    assert_eq!(files.driving(&lease).await, Ok(Paused::ComputerUse));
    assert!(helper.asked().is_empty(), "nothing was frozen");
    let told = helper.told.lock().unwrap().clone();
    let drive = lease.drive_id();
    assert_eq!(
        told,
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
async fn an_agent_without_the_gate_is_told_and_frozen_as_before() {
    for tell in ["told", ""] {
        let helper = Arc::new(FakeHelper::answering("frozen").telling(tell));
        let tasks = TaskTracker::new();
        let lease = lease();
        let (files, _) = files(&helper, &running(), &tasks);

        assert_eq!(files.driving(&lease).await, Ok(Paused::Frozen), "{tell:?}");
        assert_eq!(
            helper.asked(),
            [format!("freeze {}", lease.drive_id().as_str())],
            "{tell:?}"
        );
    }
}

#[tokio::test]
async fn an_agent_that_cannot_be_frozen_refuses_the_take_over() {
    for answer in ["failed", "running", "superseded", "something else"] {
        let helper = Arc::new(FakeHelper::answering(answer));
        let tasks = TaskTracker::new();
        let (files, _) = files(&helper, &running(), &tasks);

        assert_eq!(
            files.driving(&lease()).await,
            Err(AgentNotPaused),
            "{answer}"
        );
    }
}

#[tokio::test]
async fn a_computer_without_a_running_agent_has_nothing_to_freeze() {
    let helper = Arc::new(FakeHelper::answering("idle"));
    let tasks = TaskTracker::new();
    let (files, _) = files(&helper, &running(), &tasks);

    assert_eq!(files.driving(&lease()).await, Ok(Paused::Frozen));
}

#[tokio::test]
async fn a_renewal_keeps_the_drive_frozen_in_the_guest() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    let tasks = TaskTracker::new();
    let (files, shutdown) = files(&helper, &running(), &tasks);
    let lease = lease();
    files.driving(&lease).await.unwrap();

    files.renewed(&lease).await;
    settle(&tasks, &shutdown).await;

    let drive = lease.drive_id();
    assert_eq!(
        helper.asked(),
        [
            format!("freeze {}", drive.as_str()),
            format!("keep {}", drive.as_str())
        ]
    );
}

#[tokio::test]
async fn a_hand_back_thaws_the_agent_for_its_drive() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    let tasks = TaskTracker::new();
    let (files, shutdown) = files(&helper, &running(), &tasks);
    let lease = lease();
    files.driving(&lease).await.unwrap();

    files.released(&lease, None).await;
    settle(&tasks, &shutdown).await;

    let drive = lease.drive_id();
    assert_eq!(
        helper.asked(),
        [
            format!("freeze {}", drive.as_str()),
            format!("thaw {}", drive.as_str())
        ]
    );
}

#[tokio::test]
async fn a_thaw_a_newer_drive_superseded_is_done() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    helper.answer("thaw", "superseded");
    let tasks = TaskTracker::new();
    let (files, _) = files(&helper, &running(), &tasks);

    assert_eq!(
        files.thaw(COMPUTER, &lease().drive_id()).await,
        Ok(Thawed::Superseded)
    );
}

#[tokio::test]
async fn a_hand_back_on_a_sleeping_computer_is_never_execd_into() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    let tasks = TaskTracker::new();
    let power = Arc::new(Power(Mutex::new(ComputerPower::NotRunning)));
    let (files, shutdown) = files(&helper, &power, &tasks);

    files.released(&lease(), None).await;
    settle(&tasks, &shutdown).await;

    assert!(helper.asked().is_empty());
    assert!(files.running(&[COMPUTER]).await.unwrap().is_empty());
}

/// The guest's timer fired during an exec outage, or the unit was thawed
/// or restarted (keep: thawed), a late freeze of an earlier drive took the
/// fence (keep: superseded), or the timer couldn't be re-armed (failed): the
/// drive is reported for the screen service to freeze again while it is
/// live, never frozen again here.
#[tokio::test]
async fn a_keep_that_finds_the_agent_unfrozen_reports_the_drive() {
    for kept in ["thawed", "superseded", "failed"] {
        let helper = Arc::new(FakeHelper::answering("frozen"));
        helper.answer("keep", kept);
        let tasks = TaskTracker::new();
        let (files, shutdown) = files(&helper, &running(), &tasks);
        let mut unfrozen = files.unfrozen_drives().unwrap();
        let lease = lease();
        files.driving(&lease).await.unwrap();

        files.renewed(&lease).await;
        settle(&tasks, &shutdown).await;

        let drive = lease.drive_id();
        assert_eq!(
            helper.asked(),
            [
                format!("freeze {}", drive.as_str()),
                format!("keep {}", drive.as_str())
            ],
            "{kept}"
        );
        assert_eq!(
            unfrozen.try_recv().unwrap(),
            UnfrozenDrive {
                computer_id: COMPUTER,
                drive: lease.drive_id()
            },
            "{kept}"
        );
    }
}

#[tokio::test]
async fn a_keep_that_finds_the_agent_frozen_reports_nothing() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    let tasks = TaskTracker::new();
    let (files, shutdown) = files(&helper, &running(), &tasks);
    let mut unfrozen = files.unfrozen_drives().unwrap();
    let lease = lease();

    files.renewed(&lease).await;
    settle(&tasks, &shutdown).await;

    assert!(unfrozen.try_recv().is_err());
}

/// The drive files as the agent's computer gets them: the record, then the
/// advisory, whether its runtime keeps the gate, and on hand-back the record
/// with the note and no advisory. A computer that isn't an agent's is left
/// alone.
#[tokio::test]
async fn the_drive_files_land_where_the_agent_reads_them() {
    let state = std::env::temp_dir().join(format!("drive-test-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&state).unwrap();
    let tell = |state: &std::path::Path| {
        std::process::Command::new("sh")
            .args(["-c", TELL_SCRIPT, "sh"])
            .arg(state)
            .args(["human:d1:1", r#"{"driveId":"d1"}"#])
            .output()
            .unwrap()
    };
    let read = |file: &str| std::fs::read_to_string(state.join(file)).unwrap();

    assert_eq!(String::from_utf8_lossy(&tell(&state).stdout).trim(), "told");
    assert_eq!(read("screen-driver"), "human:d1:1\n");
    assert_eq!(read("screen-drive.json"), "{\"driveId\":\"d1\"}\n");

    std::fs::write(state.join("screen-gate"), "1\n").unwrap();
    assert_eq!(
        String::from_utf8_lossy(&tell(&state).stdout).trim(),
        "gated"
    );
    // A gated agent was never frozen: a keep for it asks no helper.
    let kept = std::process::Command::new("sh")
        .args(["-c", PAUSE_SCRIPT, "sh", "keep", "d1"])
        .arg(&state)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&kept.stdout).trim(), "idle");

    let released = std::process::Command::new("sh")
        .args(["-c", RELEASE_SCRIPT, "sh"])
        .arg(&state)
        .arg(r#"{"driveId":"d1","note":"done"}"#)
        .status()
        .unwrap();
    assert!(released.success());
    assert!(!state.join("screen-driver").exists());
    assert_eq!(
        read("screen-drive.json"),
        "{\"driveId\":\"d1\",\"note\":\"done\"}\n"
    );

    assert_eq!(
        String::from_utf8_lossy(&tell(&state.join("absent")).stdout).trim(),
        "absent"
    );
    std::fs::remove_dir_all(&state).unwrap();
}

/// A computer whose image has no helper can't freeze an agent, and has
/// nothing to keep or thaw.
#[tokio::test]
async fn without_the_helper_only_a_freeze_fails() {
    let state = std::env::temp_dir().join(format!("pause-test-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&state).unwrap();
    for (verb, want) in [("freeze", "failed"), ("keep", "idle"), ("thaw", "idle")] {
        let output = tokio::process::Command::new("sh")
            .args(["-c", PAUSE_SCRIPT, "sh", verb, "aa"])
            .arg(&state)
            .output()
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            want,
            "{verb}"
        );
    }
    let output = tokio::process::Command::new("sh")
        .args(["-c", PAUSE_SCRIPT, "sh", "freeze", "aa", "/no/such/agent"])
        .output()
        .await
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "idle");
    std::fs::remove_dir_all(&state).unwrap();
}

#[tokio::test]
async fn a_thaw_the_guest_refuses_is_a_failure() {
    let helper = Arc::new(FakeHelper::answering("frozen"));
    helper.answer("thaw", "failed");
    let tasks = TaskTracker::new();
    let (files, _) = files(&helper, &running(), &tasks);

    assert_eq!(
        files.thaw(COMPUTER, &lease().drive_id()).await,
        Err(ThawFailed::Failed)
    );
}
