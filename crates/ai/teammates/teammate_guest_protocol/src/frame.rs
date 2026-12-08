//! The frames on a guest's socket: [`HarnessFrame`] from the harness,
//! [`GuestFrame`] from the guest, each one JSON text message.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::browser::BrowserFallback;
use crate::command::{Capabilities, GuestCommand, GuestOutcome};
use crate::runtime::RuntimeUpdateProgress;

/// A command as the harness sends it. Its `Debug` is safe to log: the
/// command's own redacts credentials and the bundle's URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Envelope {
    /// Its idempotency key (a UUIDv7): the guest runs one id once, and
    /// answers a repeat with the running command's progress or its outcome.
    pub id: Uuid,
    /// The harness span it was sent from, so the guest's work joins its trace.
    pub traceparent: Option<String>,
    /// How long the harness waits for its outcome, from the guest's receipt
    /// (not a time: a just-restored VM's clock can't be trusted). A command
    /// still running past it finishes and is reported anyway.
    pub deadline_ms: u64,
    /// The command.
    pub command: GuestCommand,
}

/// What the harness sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "frame",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HarnessFrame {
    /// A command.
    Command {
        /// It, with its id and deadline.
        envelope: Envelope,
    },
    /// The outcome of `id` is recorded: the guest stops replaying it.
    Ack {
        /// The command's id.
        id: Uuid,
    },
}

/// What the guest sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "frame",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GuestFrame {
    /// Its first frame on every connection.
    Hello {
        /// Who it is and what it serves.
        hello: Hello,
    },
    /// How a long command is getting on.
    Progress {
        /// The command's id.
        id: Uuid,
        /// The step.
        progress: Progress,
    },
    /// How a command ended: exactly one per id, replayed after each hello
    /// until acked.
    Outcome {
        /// The command's id.
        id: Uuid,
        /// The outcome.
        outcome: GuestOutcome,
    },
    /// Something the guest reports unasked.
    Event {
        /// The event.
        event: GuestEvent,
    },
}

/// The version of this protocol a guest speaks. The harness closes a socket
/// whose hello names another, rather than misread its frames. Only a
/// removed or changed shape bumps it; a new capability (with the commands
/// and outcomes behind it, sent only to a guest that lists it) does not.
/// 2: a runtime command's `result` is an object carrying a refusal's reason.
/// 3: capabilities decode with unknown names set aside; `screen`,
/// `clipboard` and `home`'s `current` outcome came with it.
/// 4: `agent.deliver` lost `browserNetwork` (and its two refusals): the
/// harness pushes the browser network's lease itself (`browser.*`).
pub const PROTOCOL_VERSION: u16 = 4;

/// A guest's first frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hello {
    /// [`PROTOCOL_VERSION`] as the guest was built.
    pub protocol: u16,
    /// The daemon's own build, so a stale one is visible.
    pub build: Build,
    /// The commands it serves: the harness sends no other.
    pub capabilities: Capabilities,
    /// The image the computer booted, when the host said.
    pub image: Option<String>,
    /// The enrollment generation its credential was claimed for.
    pub generation: u64,
    /// The selected runtime's version, or none before the first install.
    pub runtime: Option<String>,
    /// The teammate's Home Manager state.
    pub home: HomeStatus,
}

/// A daemon build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Build {
    /// Its version.
    pub version: String,
    /// The source revision of the image it runs on (the flake's rev, or
    /// `<rev>-dirty`), or `unknown` when the image names none. The image,
    /// not the daemon's package, carries it, so the package doesn't change
    /// with every commit.
    pub commit: String,
}

/// The teammate's Home Manager state (`~/.local/state/macro-home/status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumIter)]
#[serde(rename_all = "camelCase")]
pub enum HomeStatus {
    /// No generation yet.
    NoGeneration,
    /// The newest generation is active.
    Active,
    /// The newest generation is not on this image's disk.
    NeedsSwitch,
    /// The last rebuild failed.
    SwitchFailed,
}

/// A long command's progress, in its area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "area", rename_all = "camelCase")]
pub enum Progress {
    /// A runtime install or update.
    Runtime(RuntimeUpdateProgress),
}

/// What a guest reports unasked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GuestEvent {
    /// The teammate's Home Manager state changed.
    Home {
        /// The new state.
        status: HomeStatus,
    },
    /// The browser fell back to direct from its lease. Sent once per
    /// fallback (when a socket is up, else on the next); a lease's outcome
    /// repeats it while it lasts.
    BrowserFallback {
        /// Which, and why.
        fallback: BrowserFallback,
    },
    /// The bytes the browser's forwarder has moved so far in one run (both
    /// directions), every minute while it runs and as it stops.
    BrowserUsage {
        /// The run, minted when the forwarder starts.
        run_id: Uuid,
        /// Its running total.
        total_bytes: u64,
    },
}
