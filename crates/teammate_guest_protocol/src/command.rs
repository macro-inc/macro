//! What the harness asks a teammate's computer to do: [`GuestCommand`], one
//! variant per area, each the area's own command, and [`GuestOutcome`], how
//! it ended. Serialized flat, as `AdminCommand` is: `{"area": "runtime",
//! "command": "update", "bundle": {...}}`.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::runtime::{GuestRuntimeOutcome, RuntimeBundle};

/// One command for the guest daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "area", rename_all = "camelCase")]
#[strum_discriminants(
    name(GuestArea),
    doc = "Which area a command is in.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
pub enum GuestCommand {
    /// The agent's credentials and environment.
    Agent(AgentCommand),
    /// The teammate runtime.
    Runtime(RuntimeCommand),
    /// The teammate's Home Manager configuration.
    Home(HomeCommand),
    /// Whether a person drives the agent's screen.
    Screen(ScreenCommand),
    /// The agent's clipboard.
    Clipboard(ClipboardCommand),
}

/// A command as the hello lists the ones a guest serves. A name this build
/// doesn't know decodes into [`Capabilities::unknown`], never here.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    strum::EnumIter,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Capability {
    /// [`AgentCommand::Deliver`].
    AgentDeliver,
    /// [`AgentCommand::Remove`].
    AgentRemove,
    /// [`RuntimeCommand::Install`].
    RuntimeInstall,
    /// [`RuntimeCommand::Update`].
    RuntimeUpdate,
    /// [`RuntimeCommand::Status`].
    RuntimeStatus,
    /// [`HomeCommand::Rebuild`].
    HomeRebuild,
    /// [`ScreenCommand::Take`].
    ScreenTake,
    /// [`ScreenCommand::Release`].
    ScreenRelease,
    /// [`ScreenCommand::Identify`].
    ScreenIdentify,
    /// [`ClipboardCommand::Check`].
    ClipboardCheck,
}

/// The capabilities a hello lists. Adding one never changes the protocol's
/// version: a name this build doesn't know is kept in `unknown` (for spans:
/// names are not secrets) and is never a command's, so the harness sends
/// nothing for it. Serialized as one list of names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
    /// The ones this build knows: the guest's effective set.
    pub known: Vec<Capability>,
    /// The names of the rest, as listed.
    pub unknown: Vec<String>,
}

impl Capabilities {
    /// Whether `capability` is listed.
    pub fn contains(&self, capability: Capability) -> bool {
        self.known.contains(&capability)
    }
}

impl From<Vec<Capability>> for Capabilities {
    fn from(known: Vec<Capability>) -> Self {
        Self {
            known,
            unknown: Vec::new(),
        }
    }
}

impl Serialize for Capabilities {
    fn serialize<Out: serde::Serializer>(&self, serializer: Out) -> Result<Out::Ok, Out::Error> {
        use serde::ser::SerializeSeq as _;
        let mut names = serializer.serialize_seq(Some(self.known.len() + self.unknown.len()))?;
        for capability in &self.known {
            names.serialize_element(<&str>::from(*capability))?;
        }
        for name in &self.unknown {
            names.serialize_element(name)?;
        }
        names.end()
    }
}

impl<'de> Deserialize<'de> for Capabilities {
    fn deserialize<In: serde::Deserializer<'de>>(deserializer: In) -> Result<Self, In::Error> {
        let mut capabilities = Self::default();
        for name in Vec::<String>::deserialize(deserializer)? {
            match name.parse::<Capability>() {
                Ok(capability) => capabilities.known.push(capability),
                Err(_) => capabilities.unknown.push(name),
            }
        }
        Ok(capabilities)
    }
}

impl GuestCommand {
    /// The capability a guest must have listed for this command.
    pub fn capability(&self) -> Capability {
        match self {
            Self::Agent(AgentCommand::Deliver { .. }) => Capability::AgentDeliver,
            Self::Agent(AgentCommand::Remove {}) => Capability::AgentRemove,
            Self::Runtime(RuntimeCommand::Install { .. }) => Capability::RuntimeInstall,
            Self::Runtime(RuntimeCommand::Update { .. }) => Capability::RuntimeUpdate,
            Self::Runtime(RuntimeCommand::Status {}) => Capability::RuntimeStatus,
            Self::Home(HomeCommand::Rebuild {}) => Capability::HomeRebuild,
            Self::Screen(ScreenCommand::Take { .. }) => Capability::ScreenTake,
            Self::Screen(ScreenCommand::Release { .. }) => Capability::ScreenRelease,
            Self::Screen(ScreenCommand::Identify { .. }) => Capability::ScreenIdentify,
            Self::Clipboard(ClipboardCommand::Check {}) => Capability::ClipboardCheck,
        }
    }

    /// Whether it runs long enough to report progress, and so at most one of
    /// its area at a time: a second one is answered busy.
    pub fn long(&self) -> bool {
        matches!(
            self,
            Self::Runtime(RuntimeCommand::Install { .. } | RuntimeCommand::Update { .. })
                | Self::Home(HomeCommand::Rebuild {})
        )
    }
}

/// An environment of `KEY=value` pairs. It holds credentials: its `Debug`
/// shows only the keys.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Environment(pub BTreeMap<String, String>);

/// The variable the computer's browser network key is in: only ever in
/// [`AgentCommand::Deliver`]'s `browser_network`, never the agent's own.
pub const BROWSER_NETWORK_KEY: &str = "MACRO_BROWSER_NETWORK_KEY";

impl Environment {
    /// Whether `name` is a variable an environment may set: upper-case ASCII
    /// letters, digits and underscores, starting with a letter.
    pub fn valid_name(name: &str) -> bool {
        let mut chars = name.chars();
        chars.next().is_some_and(|first| first.is_ascii_uppercase())
            && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    }

    /// Whether `value` is one line, so it can't inject another variable.
    pub fn valid_value(value: &str) -> bool {
        !value.contains(['\n', '\r', '\0'])
    }

    /// Whether every name and value is valid.
    pub fn well_formed(&self) -> bool {
        self.0
            .iter()
            .all(|(name, value)| Self::valid_name(name) && Self::valid_value(value))
    }
}

impl fmt::Debug for Environment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.0.keys()).finish()
    }
}

/// The agent's credentials and environment. Struct variants with no fields
/// rather than unit ones, so a stray field is refused: serde ignores the
/// rest of the map for an internally tagged unit variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AgentCommand {
    /// Install the agent's environment (its credential file) and start or
    /// restart it.
    Deliver {
        /// What the agent's unit loads as `agent.env`.
        environment: Environment,
        /// What the browser network loads, apart from the agent's.
        browser_network: Environment,
    },
    /// Stop the agent and remove its environment.
    Remove {},
}

/// The teammate runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RuntimeCommand {
    /// Install a computer's first runtime, before its agent first starts.
    Install {
        /// The bundle.
        bundle: RuntimeBundle,
    },
    /// Replace the running runtime: download, check, drain, swap, and
    /// roll back if it doesn't come up ready.
    Update {
        /// The bundle.
        bundle: RuntimeBundle,
    },
    /// The selected runtime.
    Status {},
}

/// The teammate's Home Manager configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HomeCommand {
    /// Switch to the brain's committed `home/` again.
    Rebuild {},
}

/// A person's drive of the agent's screen, as the agent reads it in its
/// drive files (`state/screen-driver`, `state/screen-drive.json`). Its
/// `Debug` leaves the driver's name out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenDrive {
    /// The drive's id: 24 lowercase hex digits ([`ScreenDrive::valid_id`]).
    pub id: String,
    /// The driver's display name, never their id.
    pub driver: Option<String>,
    /// When the drive started, in Unix milliseconds.
    pub taken_at_ms: i64,
}

impl ScreenDrive {
    /// Whether `id` has a drive id's shape, so it can name a file's prefix.
    pub fn valid_id(id: &str) -> bool {
        id.len() == 24
            && id
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }
}

impl fmt::Debug for ScreenDrive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ScreenDrive")
            .field("id", &self.id)
            .field("taken_at_ms", &self.taken_at_ms)
            .finish_non_exhaustive()
    }
}

/// How a drive ended: when, and the driver's note to the agent. Its `Debug`
/// leaves the note out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HandBack {
    /// When it ended, in Unix milliseconds.
    pub returned_at_ms: i64,
    /// What the driver left for the agent.
    pub note: Option<String>,
}

impl fmt::Debug for HandBack {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HandBack")
            .field("returned_at_ms", &self.returned_at_ms)
            .finish_non_exhaustive()
    }
}

/// Whether a person drives the agent's screen, and where its owner opens
/// it. While a person drives, the display's and the browser's gates drop
/// the agent's input, and the agent's runtime pauses its own computer use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ScreenCommand {
    /// A person drives: shut the gates, then tell the agent.
    Take {
        /// The drive.
        drive: ScreenDrive,
    },
    /// The drive ended: tell the agent, then open the gates. Nothing
    /// changes once a newer drive has taken the screen.
    Release {
        /// The drive.
        drive: ScreenDrive,
        /// How it ended.
        hand_back: HandBack,
    },
    /// The harness the screen is reached through (`/app/screen/<harnessId>`),
    /// which the agent reads in `state/harness-id` for the take-over link it
    /// gives its owner. Sent on every connect; an unchanged id is not
    /// written again.
    Identify {
        /// The computer's harness.
        harness_id: Uuid,
    },
}

/// The agent's clipboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ClipboardCommand {
    /// Whether the agent's secrets capability marks a vault secret on it.
    Check {},
}

/// How a command ended, in the command's area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "area", rename_all = "camelCase")]
pub enum GuestOutcome {
    /// An agent command's outcome.
    Agent(AgentOutcome),
    /// A runtime command's outcome.
    Runtime(RuntimeOutcome),
    /// A home command's outcome.
    Home(HomeOutcome),
    /// A screen command's outcome.
    Screen(ScreenOutcome),
    /// A clipboard command's outcome.
    Clipboard(ClipboardOutcome),
}

/// How an agent command ended: what was done, never what was installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AgentOutcome {
    /// The environment is installed and the agent (re)starting.
    Delivered {},
    /// The agent is stopped and its environment gone.
    Removed {},
    /// The environment was refused: nothing changed.
    Refused {
        /// Why.
        reason: AgentRefusal,
    },
    /// A file could not be written or removed, or the agent could not be
    /// stopped. Sending it again may help.
    Failed {},
}

/// Why an environment was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumIter)]
#[serde(rename_all = "camelCase")]
pub enum AgentRefusal {
    /// A name is not [`Environment::valid_name`], a value spans lines, or
    /// the agent's environment is empty.
    Malformed,
    /// The agent's environment holds [`BROWSER_NETWORK_KEY`], which the
    /// agent must never read.
    BrowserNetworkKeyInEnvironment,
    /// The browser network's environment is not empty but lacks
    /// [`BROWSER_NETWORK_KEY`].
    BrowserNetworkWithoutKey,
    /// A file would be larger than a computer installs.
    TooLarge,
}

/// How a runtime command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RuntimeOutcome {
    /// An install or update ran to its end.
    Finished {
        /// How it ended.
        result: GuestRuntimeOutcome,
        /// The runtime it replaced, when there was one: a bundle version.
        from: Option<String>,
    },
    /// The selected runtime's version, or none before the first install.
    Selected {
        /// That version.
        version: Option<String>,
    },
    /// Another install or update is running: nothing was done.
    Busy {},
}

/// How a home command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HomeOutcome {
    /// The configuration was switched to again.
    Rebuilt {},
    /// The newest generation is active already: nothing was run.
    Current {},
    /// The switch failed; the generation the computer had stays.
    Failed {},
    /// There is no generation, or the brain has no `home/`, to switch to.
    NoConfiguration {},
    /// Another rebuild is running: nothing was done.
    Busy {},
}

/// How a screen command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ScreenOutcome {
    /// The gates are shut and the agent told.
    Taken {},
    /// The agent is told the drive ended and the gates are open.
    Released {},
    /// A newer drive has the screen: nothing changed.
    Superseded {},
    /// The agent's file names the harness: written now, or already.
    Identified {},
    /// A file could not be written or removed, or the drive was malformed.
    /// A take-over that fails is refused.
    Failed {},
}

/// How a clipboard command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ClipboardOutcome {
    /// No vault secret is marked on it.
    Clear {},
    /// A vault secret is marked on it, or a mark can't be read as a time.
    Secret {},
    /// The marks could not be read: treat it as a secret.
    Failed {},
}
