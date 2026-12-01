//! Files the harness keeps in the agent's home on its computer, written over
//! the fleet's exec as `macro`: whether a person drives the screen
//! (`state/screen-driver`, `human:<driveId>:<takenAtMs>`), the latest drive
//! (`state/screen-drive.json`: the driver's display name, when, and on
//! hand-back the note) and the computer's harness id (`state/harness-id`).
//!
//! A take-over pauses only the agent's computer use. Before it counts,
//! [`GuestFiles`] writes the two drive files on its path; an agent whose
//! runtime keeps the gate (`state/screen-gate`, written by
//! `packages/teammate/behavior/capabilities/screen`) refuses its own desktop
//! and browser steps while a person drives, reacts to the take-over and
//! hand-back as events, and keeps running otherwise. Its Bash can still
//! reach the display past that gate until the display is reached only
//! through a broker (a follow-up).
//!
//! An agent without the gate (an older runtime) is frozen whole, as before:
//! the guest's root-owned pause helper (`nix/macro-box/files/macro-agent-pause`)
//! freezes its unit for a drive before the take-over starts, keeps it frozen
//! on each renewal (the guest thaws it on its own otherwise), and thaws it
//! for that drive after; the guest fences every request by drive, so a late
//! thaw never undoes a newer freeze.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use computer_screen::domain::models::{AgentNotPaused, DriveId, Lease, Paused, ThawFailed, Thawed};
use computer_screen::domain::ports::DriverSignal;
use futures::StreamExt as _;
use harness_id::HarnessId;
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::ports::GUEST_USER;
use tokio::io::AsyncReadExt as _;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

use super::tunnel::{GuestExec, ScreenWaker, TunnelError};

/// The agent's state directory, under its home.
const STATE_DIRECTORY: &str = "agent/state";
/// What the driver file (`screen-driver`) starts with.
const DRIVER_CONTENTS: &str = "human";
/// The computer's harness id.
const HARNESS_ID_FILE: &str = "harness-id";
/// How long one write may take before it is given up.
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
/// Driver files written at once, to different computers: a few
/// unreachable ones don't hold up the rest.
const CONCURRENT_WRITES: usize = 8;

/// Write `$2` and a newline to `$1` atomically, unless it already says
/// that. A guest without the agent's state directory (a computer that is
/// not an agent's) is left alone.
const WRITE_SCRIPT: &str = r#"dir=$(dirname "$1"); [ -d "$dir" ] || exit 0; [ "$(cat "$1" 2>/dev/null)" = "$2" ] && exit 0; printf '%s\n' "$2" > "$1.tmp" && mv -f "$1.tmp" "$1""#;
/// Tell the agent in `$1` (its state directory) that a person drives: the
/// record `$3` (`screen-drive.json`), then the advisory `$2`
/// (`screen-driver`), each atomically. Says `gated` when the agent's
/// runtime keeps the gate (`screen-gate`), `told` when it doesn't, and
/// `absent` for a guest without the directory (not an agent's computer).
const TELL_SCRIPT: &str = r#"dir=$1; [ -d "$dir" ] || { echo absent; exit 0; }; printf '%s\n' "$3" > "$dir/screen-drive.json.tmp" && mv -f "$dir/screen-drive.json.tmp" "$dir/screen-drive.json" && printf '%s\n' "$2" > "$dir/screen-driver.tmp" && mv -f "$dir/screen-driver.tmp" "$dir/screen-driver" || exit 1; if [ -s "$dir/screen-gate" ]; then echo gated; else echo told; fi"#;
/// Tell the agent in `$1` the drive ended: its record `$2` (with the
/// hand-back), then remove the advisory.
const RELEASE_SCRIPT: &str = r#"dir=$1; [ -d "$dir" ] || exit 0; printf '%s\n' "$2" > "$dir/screen-drive.json.tmp" && mv -f "$dir/screen-drive.json.tmp" "$dir/screen-drive.json"; rm -f "$dir/screen-driver""#;
/// Ask the pause helper to `$1` (freeze, keep or thaw) the agent for drive
/// `$2`. A computer with no helper can't freeze anything: a freeze fails on
/// an agent's computer (an image from before the helper) and is idle on any
/// other, and a keep or thaw there has nothing to do.
///
/// An agent that keeps the gate (`screen-gate` in `$3`) was never frozen,
/// so a keep for it has nothing to do.
const PAUSE_SCRIPT: &str = r#"sock=/run/macro-agent-pause/sock; if [ "$1" = keep ] && [ -s "$3/screen-gate" ]; then echo idle; exit 0; fi; if [ -S "$sock" ]; then printf '%s %s\n' "$1" "$2" | socat -t 25 - "UNIX-CONNECT:$sock"; elif [ "$1" = freeze ] && [ -d "$3" ]; then echo failed; else echo idle; fi"#;
/// How long a freeze or thaw may take: systemd freezes a cgroup within a
/// few seconds.
const PAUSE_TIMEOUT: Duration = Duration::from_secs(30);
/// Tries at a thaw before it is left to the next release.
const THAW_ATTEMPTS: u32 = 3;
/// The wait between them.
const THAW_RETRY_AFTER: Duration = Duration::from_secs(2);
/// The most a helper says.
const MAX_ANSWER_BYTES: u64 = 64;

/// Each computer's latest driver-file change not yet written.
#[derive(Default)]
struct PendingChanges {
    latest: Mutex<HashMap<ComputerId, DriverChange>>,
    arrived: tokio::sync::Notify,
}

fn path(file: &str) -> String {
    format!("{}/{STATE_DIRECTORY}/{file}", GUEST_USER.home)
}

/// One change to a computer's driver files.
#[derive(Debug, Clone)]
enum DriverChange {
    /// A person drives: the advisory and the record to write.
    Driving {
        computer: ComputerId,
        advisory: String,
        record: String,
    },
    /// The drive ended: the record with its hand-back.
    Released {
        computer: ComputerId,
        record: String,
    },
}

impl DriverChange {
    fn computer(&self) -> ComputerId {
        match self {
            Self::Driving { computer, .. } | Self::Released { computer, .. } => *computer,
        }
    }
}

/// The latest drive, as the agent reads it in `screen-drive.json`
/// (`packages/teammate/behavior/capabilities/screen/control.ts`). The
/// driver's display name only, never their id: the take-over notice names
/// them to the agent already.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DriveRecord<'a> {
    drive_id: &'a str,
    driver: RecordDriver<'a>,
    taken_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    returned_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'a str>,
}

#[derive(Debug, serde::Serialize)]
struct RecordDriver<'a> {
    name: Option<&'a str>,
}

/// `lease`'s drive as the agent reads it; with `returned` once it ended.
fn drive_record(
    lease: &Lease,
    returned: Option<(chrono::DateTime<chrono::Utc>, Option<&str>)>,
) -> String {
    let drive = lease.drive_id();
    let record = DriveRecord {
        drive_id: drive.as_str(),
        driver: RecordDriver {
            name: lease.driver.name.as_deref(),
        },
        taken_at: lease
            .started_at
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        returned_at: returned.map(|(at, _)| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        note: returned.and_then(|(_, note)| note),
    };
    serde_json::to_string(&record).unwrap_or_default()
}

/// The advisory for `lease`'s drive: `human:<driveId>:<takenAtMs>`.
fn advisory(lease: &Lease) -> String {
    format!(
        "{DRIVER_CONTENTS}:{}:{}",
        lease.drive_id().as_str(),
        lease.started_at.timestamp_millis()
    )
}

/// What telling the agent of a take-over found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    /// Its runtime keeps the gate: it pauses its own computer use.
    Gated,
    /// Told, but its runtime doesn't keep the gate: it must be frozen.
    Ungated,
    /// Not an agent's computer.
    Absent,
    /// It couldn't be told (a failed or slow exec).
    Failed,
}

/// The driver file, kept by one tracked worker off the request path (a
/// take-over, a hand-back or a held brain request never waits on it): only
/// each computer's latest change is written, a few computers at a time.
#[derive(Clone)]
pub struct GuestFiles {
    changes: Option<Arc<PendingChanges>>,
    guest: Option<Guest>,
    tasks: TaskTracker,
    unfrozen: mpsc::UnboundedSender<UnfrozenDrive>,
    unfrozen_drives: Arc<Mutex<Option<mpsc::UnboundedReceiver<UnfrozenDrive>>>>,
}

/// A drive a renewal found the agent not frozen for: the screen service
/// freezes it again while it is live, or ends it (`ScreenService::refreeze`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfrozenDrive {
    /// The computer.
    pub computer_id: ComputerId,
    /// The drive.
    pub drive: DriveId,
}

/// How the harness reaches computers' guests, and whether they run.
#[derive(Clone)]
pub struct Guest {
    /// The fleet's exec, as `macro`.
    pub exec: Arc<dyn GuestExec>,
    /// Whether a computer runs: a sleeping one is never exec'd into.
    pub power: Arc<dyn ScreenWaker>,
}

impl GuestFiles {
    /// Reach guests through `guest`, on a worker tracked by `tasks` that
    /// stops with `shutdown`; without a fleet nothing is written or frozen.
    pub fn new(guest: Option<Guest>, tasks: &TaskTracker, shutdown: CancellationToken) -> Self {
        let (unfrozen, unfrozen_drives) = mpsc::unbounded_channel();
        let unfrozen_drives = Arc::new(Mutex::new(Some(unfrozen_drives)));
        let Some(guest) = guest else {
            return Self {
                changes: None,
                guest: None,
                tasks: tasks.clone(),
                unfrozen,
                unfrozen_drives,
            };
        };
        let writer = Arc::clone(&guest.exec);
        let changes = Arc::new(PendingChanges::default());
        let pending = Arc::clone(&changes);
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    () = pending.arrived.notified() => {}
                }
                let batch: Vec<DriverChange> = pending
                    .latest
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .drain()
                    .map(|(_, change)| change)
                    .collect();
                futures::stream::iter(batch)
                    .for_each_concurrent(CONCURRENT_WRITES, |change| {
                        write_change(writer.as_ref(), change)
                    })
                    .await;
            }
        });
        Self {
            changes: Some(changes),
            guest: Some(guest),
            tasks: tasks.clone(),
            unfrozen,
            unfrozen_drives,
        }
    }

    /// The drives a renewal found unfrozen, for the one task that refreezes
    /// or ends them; `None` once taken.
    pub fn unfrozen_drives(&self) -> Option<mpsc::UnboundedReceiver<UnfrozenDrive>> {
        self.unfrozen_drives
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    fn queue(&self, change: DriverChange) {
        let Some(changes) = &self.changes else {
            return;
        };
        let computer = change.computer();
        changes
            .latest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(computer, change);
        changes.arrived.notify_one();
    }
}

/// One write, in its own span.
async fn write_change(exec: &dyn GuestExec, change: DriverChange) {
    let state = path("");
    let state = state.trim_end_matches('/');
    match change {
        DriverChange::Driving {
            computer,
            advisory,
            record,
        } => {
            let span = tracing::info_span!("computer.screen.driver_file", computer.id = %computer, screen.driver_file = "write");
            run(
                exec,
                computer,
                &[TELL_SCRIPT, state, advisory.as_str(), record.as_str()],
            )
            .instrument(span)
            .await;
        }
        DriverChange::Released { computer, record } => {
            let span = tracing::info_span!("computer.screen.driver_file", computer.id = %computer, screen.driver_file = "remove");
            run(exec, computer, &[RELEASE_SCRIPT, state, record.as_str()])
                .instrument(span)
                .await;
        }
    }
}

/// Tell `lease`'s agent a person drives, on the take-over's path: the files
/// are in place before the drive counts.
async fn tell(exec: &dyn GuestExec, lease: &Lease) -> Told {
    let state = path("");
    let advisory = advisory(lease);
    let record = drive_record(lease, None);
    let argv = [
        "sh",
        "-c",
        TELL_SCRIPT,
        "sh",
        state.trim_end_matches('/'),
        advisory.as_str(),
        record.as_str(),
    ];
    let told = tokio::time::timeout(WRITE_TIMEOUT, async {
        let mut process = exec
            .exec(lease.computer_id, &argv)
            .await
            .map_err(|error| error.to_string())?;
        drop(process.stdin);
        let mut answer = String::new();
        (&mut process.stdout)
            .take(MAX_ANSWER_BYTES)
            .read_to_string(&mut answer)
            .await
            .map_err(|error| error.to_string())?;
        drop(process.stdout);
        let code = process.exit.await?;
        Ok::<_, String>((code, answer))
    })
    .await;
    let told = match told {
        Ok(Ok((0, answer))) => match answer.trim() {
            "gated" => Told::Gated,
            "told" => Told::Ungated,
            "absent" => Told::Absent,
            _ => Told::Failed,
        },
        Ok(Ok((code, _))) => {
            tracing::warn!(code, "telling the agent of a take-over failed");
            Told::Failed
        }
        Ok(Err(error)) => {
            tracing::warn!(error = %error, "telling the agent of a take-over failed");
            Told::Failed
        }
        Err(_) => {
            tracing::warn!("telling the agent of a take-over timed out");
            Told::Failed
        }
    };
    tracing::Span::current().record("screen.told", tracing::field::debug(told));
    told
}

/// Record the computer's harness id for the agent, if it changed.
#[tracing::instrument(name = "computer.screen.harness_id_file", skip(exec), fields(computer.id = %computer, harness.id = %harness))]
pub async fn record_harness(exec: &dyn GuestExec, computer: ComputerId, harness: HarnessId) {
    run(
        exec,
        computer,
        &[
            WRITE_SCRIPT,
            path(HARNESS_ID_FILE).as_str(),
            harness.to_string().as_str(),
        ],
    )
    .await;
}

/// Run `sh -c <script> sh <args…>` for at most [`WRITE_TIMEOUT`]; a failure
/// is logged.
async fn run(exec: &dyn GuestExec, computer: ComputerId, script_and_args: &[&str]) {
    let Some((script, args)) = script_and_args.split_first() else {
        return;
    };
    let mut argv = vec!["sh", "-c", *script, "sh"];
    argv.extend_from_slice(args);

    let written = tokio::time::timeout(WRITE_TIMEOUT, async {
        let process = exec
            .exec(computer, &argv)
            .await
            .map_err(|error| error.to_string())?;
        // Nothing to say on stdin; the exit code is the answer.
        drop(process.stdin);
        drop(process.stdout);
        process.exit.await
    })
    .await;
    match written {
        Ok(Ok(0)) => {}
        Ok(Ok(code)) => tracing::warn!(code, "writing a guest file failed"),
        Ok(Err(error)) => tracing::warn!(error = %error, "writing a guest file failed"),
        Err(_) => tracing::warn!("writing a guest file timed out"),
    }
}

/// What the pause helper said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PauseAnswer {
    /// The agent is frozen.
    Frozen,
    /// The agent is running.
    Running,
    /// No agent runs there, so nothing was frozen.
    Idle,
    /// A newer drive froze the agent since; this one is done.
    Superseded,
    /// Nothing is frozen: the guest's own timer thawed the agent.
    Thawed,
    /// The computer isn't running.
    Asleep,
    /// It couldn't, or said something else.
    Failed,
}

/// Ask `computer`'s pause helper to `verb` the agent for `drive`.
async fn ask_pause(
    exec: &dyn GuestExec,
    computer: ComputerId,
    verb: &str,
    drive: &DriveId,
) -> PauseAnswer {
    let state = path("");
    let argv = [
        "sh",
        "-c",
        PAUSE_SCRIPT,
        "sh",
        verb,
        drive.as_str(),
        state.trim_end_matches('/'),
    ];
    let asked = tokio::time::timeout(PAUSE_TIMEOUT, async {
        let mut process = match exec.exec(computer, &argv).await {
            Ok(process) => process,
            Err(TunnelError::ComputerOff) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        drop(process.stdin);
        let mut answer = String::new();
        (&mut process.stdout)
            .take(MAX_ANSWER_BYTES)
            .read_to_string(&mut answer)
            .await
            .map_err(|error| error.to_string())?;
        drop(process.stdout);
        let code = process.exit.await?;
        Ok::<_, String>(Some((code, answer)))
    })
    .await;
    let answer = match asked {
        Ok(Ok(None)) => PauseAnswer::Asleep,
        Ok(Ok(Some((0, answer)))) => match answer.trim() {
            "frozen" => PauseAnswer::Frozen,
            "running" => PauseAnswer::Running,
            "idle" => PauseAnswer::Idle,
            "superseded" => PauseAnswer::Superseded,
            "thawed" => PauseAnswer::Thawed,
            _ => PauseAnswer::Failed,
        },
        Ok(Ok(Some((code, _)))) => {
            tracing::warn!(code, "the agent's pause helper failed");
            PauseAnswer::Failed
        }
        Ok(Err(error)) => {
            tracing::warn!(error = %error, "the agent's pause helper failed");
            PauseAnswer::Failed
        }
        Err(_) => {
            tracing::warn!("the agent's pause helper timed out");
            PauseAnswer::Failed
        }
    };
    tracing::Span::current().record("screen.pause", tracing::field::debug(answer));
    answer
}

impl Guest {
    /// Thaw `computer`'s agent for `drive`; the caller knows it runs.
    async fn thaw(&self, computer: ComputerId, drive: &DriveId) -> Result<Thawed, ThawFailed> {
        let span = tracing::info_span!("computer.screen.thaw", computer.id = %computer, screen.pause = tracing::field::Empty);
        match ask_pause(self.exec.as_ref(), computer, "thaw", drive)
            .instrument(span)
            .await
        {
            PauseAnswer::Running | PauseAnswer::Idle | PauseAnswer::Thawed => Ok(Thawed::Running),
            PauseAnswer::Superseded => Ok(Thawed::Superseded),
            PauseAnswer::Asleep => Err(ThawFailed::NotRunning),
            PauseAnswer::Frozen | PauseAnswer::Failed => Err(ThawFailed::Failed),
        }
    }

    /// Whether `computer` runs; a failed read counts as not.
    async fn runs(&self, computer: ComputerId) -> bool {
        match self.power.awake().await {
            Ok(awake) => awake.contains(&computer),
            Err(error) => {
                tracing::warn!(error = %error, "could not tell whether the computer runs");
                false
            }
        }
    }
}

/// Keep `drive` frozen: re-arm the guest's timer. When the guest says the
/// agent isn't frozen for this drive (its timer fired during an exec
/// outage, something thawed or restarted the unit, or a late freeze of
/// another drive took the fence), the drive is reported: the screen service
/// freezes it again only while the drive is live, or ends it.
async fn keep_frozen(
    exec: &dyn GuestExec,
    computer: ComputerId,
    drive: &DriveId,
    unfrozen: &mpsc::UnboundedSender<UnfrozenDrive>,
) {
    let kept = ask_pause(exec, computer, "keep", drive).await;
    if matches!(kept, PauseAnswer::Frozen | PauseAnswer::Idle) {
        return;
    }
    tracing::warn!(answer = ?kept, "the agent wasn't frozen for its drive");
    let _ = unfrozen.send(UnfrozenDrive {
        computer_id: computer,
        drive: drive.clone(),
    });
}

impl DriverSignal for GuestFiles {
    async fn driving(&self, lease: &Lease) -> Result<Paused, AgentNotPaused> {
        let computer = lease.computer_id;
        let Some(guest) = &self.guest else {
            return Ok(Paused::Frozen);
        };
        let span = tracing::info_span!("computer.screen.tell", computer.id = %computer, screen.told = tracing::field::Empty);
        let told = tell(guest.exec.as_ref(), lease).instrument(span).await;
        // An agent that keeps the gate pauses only its own computer use; any
        // other is frozen whole, as before.
        if told == Told::Gated {
            return Ok(Paused::ComputerUse);
        }
        let span = tracing::info_span!("computer.screen.freeze", computer.id = %computer, screen.pause = tracing::field::Empty);
        match ask_pause(guest.exec.as_ref(), computer, "freeze", &lease.drive_id())
            .instrument(span)
            .await
        {
            PauseAnswer::Frozen | PauseAnswer::Idle => {
                if told == Told::Failed {
                    self.queue(DriverChange::Driving {
                        computer,
                        advisory: advisory(lease),
                        record: drive_record(lease, None),
                    });
                }
                Ok(Paused::Frozen)
            }
            PauseAnswer::Running
            | PauseAnswer::Superseded
            | PauseAnswer::Thawed
            | PauseAnswer::Asleep
            | PauseAnswer::Failed => Err(AgentNotPaused),
        }
    }

    async fn renewed(&self, lease: &Lease) {
        let Some(guest) = &self.guest else {
            return;
        };
        let (exec, computer, drive) =
            (Arc::clone(&guest.exec), lease.computer_id, lease.drive_id());
        let span = tracing::info_span!("computer.screen.keep_frozen", computer.id = %computer, screen.pause = tracing::field::Empty);
        let unfrozen = self.unfrozen.clone();
        self.tasks.spawn(
            async move {
                keep_frozen(exec.as_ref(), computer, &drive, &unfrozen).await;
            }
            .instrument(span),
        );
    }

    async fn released(&self, lease: &Lease, note: Option<String>) {
        let Some(guest) = self.guest.clone() else {
            return;
        };
        let (computer, drive) = (lease.computer_id, lease.drive_id());
        self.queue(DriverChange::Released {
            computer,
            record: drive_record(lease, Some((chrono::Utc::now(), note.as_deref()))),
        });
        // Tried a few times here; `ScreenService::reap` retries until the
        // guest answers, and the guest's own timer thaws it regardless.
        self.tasks.spawn(
            async move {
                // A sleeping computer is never exec'd into; reaping thaws it
                // once it runs (and its own timer on resume).
                if !guest.runs(computer).await {
                    return;
                }
                for attempt in 0..THAW_ATTEMPTS {
                    if attempt > 0 {
                        tokio::time::sleep(THAW_RETRY_AFTER).await;
                    }
                    match guest.thaw(computer, &drive).await {
                        Ok(_) | Err(ThawFailed::NotRunning) => return,
                        Err(ThawFailed::Failed) => {}
                    }
                }
                tracing::warn!(computer.id = %computer, "the agent is still frozen after a hand-back; reaping retries");
            }
            .in_current_span(),
        );
    }

    async fn running(
        &self,
        computers: &[ComputerId],
    ) -> Result<std::collections::HashSet<ComputerId>, ThawFailed> {
        let Some(guest) = &self.guest else {
            return Ok(computers.iter().copied().collect());
        };
        guest.power.awake().await.map_err(|error| {
            tracing::warn!(error = %error, "could not tell which computers run");
            ThawFailed::Failed
        })
    }

    async fn thaw(&self, computer: ComputerId, drive: &DriveId) -> Result<Thawed, ThawFailed> {
        match &self.guest {
            Some(guest) => guest.thaw(computer, drive).await,
            None => Ok(Thawed::Running),
        }
    }
}

#[cfg(test)]
mod test;
