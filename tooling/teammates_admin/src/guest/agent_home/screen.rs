//! `screen.take` and `screen.release`: whether a person drives the agent's
//! screen, in the files the harness's exec scripts wrote before.
//!
//! - `<display gate>/driver`: while it is there, the display's and the
//!   browser DevTools' gates (`macro-agent-xgate.py`, `macro-agent-cdpgate.py`)
//!   drop the agent's input. Out of the agent's view.
//! - `state/screen-drive.json`: the latest drive, as the agent's runtime reads
//!   it (`packages/teammate/behavior/capabilities/screen/control.ts`).
//! - `state/screen-driver`: the advisory `human:<driveId>:<takenAtMs>`.
//!
//! A take-over shuts the gate first, then writes the record and the
//! advisory. A hand-back writes the record and removes the advisory, then
//! opens the gate, only while the advisory is gone or still names this
//! drive: a late hand-back never undoes a newer take-over's files.

use chrono::{DateTime, SecondsFormat};
use teammate_guest_protocol::command::{HandBack, ScreenCommand, ScreenDrive, ScreenOutcome};

use super::{
    AgentHomeConfig, open_beneath, open_directory, open_home, read_small, remove, replace, touch,
};

/// The display gate's file.
const DRIVER_FILE: &str = "driver";
/// The latest drive's record.
const RECORD_FILE: &str = "screen-drive.json";
/// The advisory.
const ADVISORY_FILE: &str = "screen-driver";
/// What the advisory starts with.
const DRIVER_CONTENTS: &str = "human";
/// The most of the advisory read.
const MAX_ADVISORY_BYTES: u64 = 256;

pub(super) fn run(config: &AgentHomeConfig, command: &ScreenCommand) -> ScreenOutcome {
    let span = tracing::Span::current();
    match command {
        ScreenCommand::Take { drive } => {
            span.record("drive_id", drive.id.as_str());
            take(config, drive)
        }
        ScreenCommand::Release { drive, hand_back } => {
            span.record("drive_id", drive.id.as_str());
            release(config, drive, hand_back)
        }
    }
}

/// The latest drive, as the agent reads it: the driver's display name, when,
/// and on hand-back the note. `None` for a time out of range.
fn record(drive: &ScreenDrive, hand_back: Option<&HandBack>) -> Option<String> {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Record<'a> {
        drive_id: &'a str,
        driver: Driver<'a>,
        taken_at: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        returned_at: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<&'a str>,
    }
    #[derive(serde::Serialize)]
    struct Driver<'a> {
        name: Option<&'a str>,
    }
    let time = |ms: i64| {
        DateTime::from_timestamp_millis(ms).map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true))
    };
    let returned_at = match hand_back {
        Some(hand_back) => Some(time(hand_back.returned_at_ms)?),
        None => None,
    };
    let record = Record {
        drive_id: &drive.id,
        driver: Driver {
            name: drive.driver.as_deref(),
        },
        taken_at: time(drive.taken_at_ms)?,
        returned_at,
        note: hand_back.and_then(|hand_back| hand_back.note.as_deref()),
    };
    serde_json::to_string(&record).ok()
}

/// The advisory's prefix for `drive`: `human:<driveId>:`.
fn prefix(drive: &ScreenDrive) -> String {
    format!("{DRIVER_CONTENTS}:{}:", drive.id)
}

fn take(config: &AgentHomeConfig, drive: &ScreenDrive) -> ScreenOutcome {
    if !ScreenDrive::valid_id(&drive.id) {
        tracing::warn!("a take-over named a malformed drive");
        return ScreenOutcome::Failed {};
    }
    let Some(record) = record(drive, None) else {
        tracing::warn!("a take-over's time is out of range");
        return ScreenOutcome::Failed {};
    };
    let advisory = format!("{}{}", prefix(drive), drive.taken_at_ms);
    let told = (|| {
        let state = open_home(config).and_then(|home| open_beneath(&home, &config.state))?;
        // The gate first: the agent's input stops before it is told.
        touch(&open_directory(&config.display_gate)?, DRIVER_FILE, config)?;
        replace(
            &state,
            RECORD_FILE,
            format!("{record}\n").as_bytes(),
            config,
        )?;
        replace(
            &state,
            ADVISORY_FILE,
            format!("{advisory}\n").as_bytes(),
            config,
        )
    })();
    match told {
        Ok(()) => ScreenOutcome::Taken {},
        Err(error) => {
            tracing::error!(error = %error, "the agent could not be told a person drives");
            ScreenOutcome::Failed {}
        }
    }
}

fn release(config: &AgentHomeConfig, drive: &ScreenDrive, hand_back: &HandBack) -> ScreenOutcome {
    if !ScreenDrive::valid_id(&drive.id) {
        tracing::warn!("a hand-back named a malformed drive");
        return ScreenOutcome::Failed {};
    }
    let Some(record) = record(drive, Some(hand_back)) else {
        tracing::warn!("a hand-back's time is out of range");
        return ScreenOutcome::Failed {};
    };
    let mut failed = false;
    // Without a state directory there is no advisory to check: the gate opens.
    if let Ok(state) = open_home(config).and_then(|home| open_beneath(&home, &config.state)) {
        let advisory = read_small(&state, ADVISORY_FILE, MAX_ADVISORY_BYTES)
            .ok()
            .flatten()
            .unwrap_or_default();
        let advisory = String::from_utf8_lossy(&advisory);
        let advisory = advisory.trim_end_matches('\n');
        if !advisory.is_empty() && !advisory.starts_with(&prefix(drive)) {
            return ScreenOutcome::Superseded {};
        }
        if let Err(error) = replace(
            &state,
            RECORD_FILE,
            format!("{record}\n").as_bytes(),
            config,
        ) {
            tracing::error!(error = %error, "the hand-back's record could not be written");
            failed = true;
        }
        if let Err(error) = remove(&state, ADVISORY_FILE) {
            tracing::error!(error = %error, "the drive's advisory could not be removed");
            failed = true;
        }
    }
    let opened = open_directory(&config.display_gate).and_then(|gate| remove(&gate, DRIVER_FILE));
    if let Err(error) = opened {
        tracing::error!(error = %error, "the display gate could not be opened");
        failed = true;
    }
    if failed {
        ScreenOutcome::Failed {}
    } else {
        ScreenOutcome::Released {}
    }
}
