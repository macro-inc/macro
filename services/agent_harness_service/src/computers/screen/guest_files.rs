//! Files the harness keeps in the agent's home on its computer, written over
//! the fleet's exec as `macro`: whether a person drives the screen
//! (`state/screen-driver`, `human:<driveId>:<takenAtMs>`), the latest drive
//! (`state/screen-drive.json`: the driver's display name, when, and on
//! hand-back the note) and the computer's harness id (`state/harness-id`).
//!
//! A take-over pauses only the agent's computer use, and never freezes the
//! agent. Before it counts, [`GuestFiles`] writes the two drive files on its
//! path; the agent's runtime (`packages/teammate/behavior/capabilities/screen`)
//! refuses its own computer use while a person drives, reacts to the
//! take-over and hand-back as events, and keeps running otherwise. Whatever
//! else it runs (a Bash `xdotool`) is stopped at the display: the driver file
//! in `/run/macro-agent-screen`, out of the agent's view, makes the guest's
//! display gate (`nix/macro-box/files/macro-agent-xgate.py`) drop its input
//! and its browser's DevTools gate (`macro-agent-cdpgate.py`) refuse its
//! DevTools input calls while the driver has the screen.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use computer_screen_core::ports::DriverSignal;
use futures::StreamExt as _;
use harness_id::HarnessId;
use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::ports::GUEST_USER;
use tokio::io::AsyncReadExt as _;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;
use {computer_screen_core::models::AgentNotPaused, computer_screen_core::models::Lease};

use super::tunnel::GuestExec;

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
/// Tell the agent in `$1` (its state directory) that a person drives: first
/// the display gate's driver file in `$4` (out of the agent's view: while it
/// is there the agent's X input goes nowhere,
/// `nix/macro-box/files/macro-agent-xgate.py`), then the record `$3`
/// (`screen-drive.json`), then the advisory `$2` (`screen-driver`), each
/// atomically. Says `told`, or `absent` for a guest without the state
/// directory (not an agent's computer). An agent's computer whose gate can't
/// be shut fails, so the take-over is refused.
const TELL_SCRIPT: &str = r#"dir=$1; [ -d "$dir" ] || { echo absent; exit 0; }; : > "$4/driver" || exit 1; printf '%s\n' "$3" > "$dir/screen-drive.json.tmp" && mv -f "$dir/screen-drive.json.tmp" "$dir/screen-drive.json" && printf '%s\n' "$2" > "$dir/screen-driver.tmp" && mv -f "$dir/screen-driver.tmp" "$dir/screen-driver" || exit 1; echo told"#;
/// Tell the agent in `$1` the drive ended: its record `$2` (with the
/// hand-back), then remove the advisory, then the display gate's driver file
/// in `$4`. Only while the advisory is gone or still names this drive (`$3`,
/// its `human:<driveId>:` prefix): a hand-back written late never undoes a
/// newer take-over's files.
const RELEASE_SCRIPT: &str = r#"dir=$1; case "$(cat "$dir/screen-driver" 2>/dev/null)" in ''|"$3"*) ;; *) exit 0;; esac; if [ -d "$dir" ]; then printf '%s\n' "$2" > "$dir/screen-drive.json.tmp" && mv -f "$dir/screen-drive.json.tmp" "$dir/screen-drive.json"; rm -f "$dir/screen-driver"; fi; rm -f "$4/driver""#;
/// Where the display gate reads whether a person drives
/// (`nix/macro-box/_agent.nix` `screenState`).
const DISPLAY_GATE_DIRECTORY: &str = "/run/macro-agent-screen";
/// The most the tell script says.
const MAX_ANSWER_BYTES: u64 = 64;

/// Each computer's latest hand-back not yet written.
#[derive(Default)]
struct PendingChanges {
    latest: Mutex<HashMap<ComputerId, DriverChange>>,
    arrived: tokio::sync::Notify,
}

fn path(file: &str) -> String {
    format!("{}/{STATE_DIRECTORY}/{file}", GUEST_USER.home)
}

/// A drive that ended, for a computer's driver files: the record with its
/// hand-back.
#[derive(Debug, Clone)]
struct DriverChange {
    computer: ComputerId,
    /// The advisory's prefix for this drive (`human:<driveId>:`).
    drive: String,
    record: String,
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
) -> Result<String, serde_json::Error> {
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
    serde_json::to_string(&record)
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
    /// The drive files are in place: it pauses its own computer use.
    Written,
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
}

/// How the harness reaches computers' guests.
#[derive(Clone)]
pub struct Guest {
    /// The fleet's exec, as `macro`.
    pub exec: Arc<dyn GuestExec>,
}

impl GuestFiles {
    /// Reach guests through `guest`, on a worker tracked by `tasks` that
    /// stops with `shutdown`; without a fleet nothing is written.
    pub fn new(guest: Option<Guest>, tasks: &TaskTracker, shutdown: CancellationToken) -> Self {
        let Some(guest) = guest else {
            return Self {
                changes: None,
                guest: None,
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
        }
    }

    fn queue(&self, change: DriverChange) {
        let Some(changes) = &self.changes else {
            return;
        };
        let computer = change.computer;
        changes
            .latest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(computer, change);
        changes.arrived.notify_one();
    }
}

/// One write, in its own span.
async fn write_change(
    exec: &dyn GuestExec,
    DriverChange {
        computer,
        drive,
        record,
    }: DriverChange,
) {
    let state = path("");
    let state = state.trim_end_matches('/');
    let span = tracing::info_span!("computer.screen.driver_file", computer.id = %computer, screen.driver_file = "remove");
    run(
        exec,
        computer,
        &[
            RELEASE_SCRIPT,
            state,
            record.as_str(),
            drive.as_str(),
            DISPLAY_GATE_DIRECTORY,
        ],
    )
    .instrument(span)
    .await;
}

/// Tell `lease`'s agent a person drives, on the take-over's path: the files
/// are in place before the drive counts.
async fn tell(exec: &dyn GuestExec, lease: &Lease) -> Told {
    let state = path("");
    let advisory = advisory(lease);
    let record = match drive_record(lease, None) {
        Ok(record) => record,
        Err(error) => {
            tracing::error!(error = %error, "the drive record could not be written out");
            return Told::Failed;
        }
    };
    let argv = [
        "sh",
        "-c",
        TELL_SCRIPT,
        "sh",
        state.trim_end_matches('/'),
        advisory.as_str(),
        record.as_str(),
        DISPLAY_GATE_DIRECTORY,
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
            "told" => Told::Written,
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

impl DriverSignal for GuestFiles {
    async fn driving(&self, lease: &Lease) -> Result<(), AgentNotPaused> {
        let Some(guest) = &self.guest else {
            return Ok(());
        };
        let span = tracing::info_span!("computer.screen.tell", computer.id = %lease.computer_id, screen.told = tracing::field::Empty);
        match tell(guest.exec.as_ref(), lease).instrument(span).await {
            Told::Written | Told::Absent => Ok(()),
            Told::Failed => Err(AgentNotPaused),
        }
    }

    async fn released(&self, lease: &Lease, note: Option<String>) {
        let record = match drive_record(lease, Some((chrono::Utc::now(), note.as_deref()))) {
            Ok(record) => record,
            Err(error) => {
                tracing::error!(computer.id = %lease.computer_id, error = %error, "the hand-back record could not be written out; the agent is not told");
                return;
            }
        };
        self.queue(DriverChange {
            computer: lease.computer_id,
            drive: format!("{DRIVER_CONTENTS}:{}:", lease.drive_id().as_str()),
            record,
        });
    }
}

#[cfg(test)]
mod test;
