//! Local build telemetry for `just run_local` and the stack commands: how long a
//! bring-up, each of its steps, each build and each service's health wait took,
//! sent to Loki as OTLP logs (the same design as CI's
//! `service_name="ci-telemetry"` events) and, as spans, to Tempo.
//!
//! On by default. Opted out (see [`config`]), [`Recorder::start`] returns `None`
//! and nothing is written or sent; it does the same while a recent attempt to
//! provision the token failed (see [`provision`]). On, every event is appended to
//! a buffer file first and a background thread provisions the token if needed
//! and sends it, so recording never waits on the network or on Doppler. A
//! process killed mid-run leaves its file behind, and the next recording process
//! sends it, closed off as an `interrupted` run.
//!
//! `services = true` in the settings also forwards the local stack's own
//! telemetry, which [`forwarding`] decides and `xtask_local` runs. Its runs, and
//! those of a machine with a `machine` setting, carry the readable machine name
//! as `host_name`; every run carries `machine`, that name or the hashed host.
//!
//! A run's trace id is its `run_id`. An event with a span key ([`Event::span`])
//! is the parent of the events naming that key ([`Event::under`]); the others
//! hang under the run's root span.

#![deny(missing_docs)]

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub mod forwarding;
mod otlp;
mod sender;

#[cfg(test)]
mod test;

/// The settings file, the opt-out switches and the machine's name.
pub use local_telemetry_config as config;
pub use local_telemetry_config::provision;
pub use local_telemetry_config::provision::take_hint;
pub use local_telemetry_config::{ConfigError, MachineName, Paths, Switch, host_name};

pub use forwarding::{Forwarding, ForwardingError};

/// One thing that happened: a finished step, a build, a service turning healthy.
#[derive(Clone, Debug)]
pub struct Event {
    event: String,
    name: Option<String>,
    at: SystemTime,
    duration: Option<Duration>,
    span: Option<String>,
    parent: Option<String>,
    fields: BTreeMap<String, Value>,
}

impl Event {
    /// An event of `kind` (the `event` field Loki queries filter on), ending now.
    pub fn new(kind: &str) -> Self {
        Self {
            event: kind.to_owned(),
            name: None,
            at: SystemTime::now(),
            duration: None,
            span: None,
            parent: None,
            fields: BTreeMap::new(),
        }
    }

    /// Name the event's span with `key`, unique within the run, so other events
    /// can hang under it with [`Event::under`]. Without one, the span gets an id
    /// of its own that nothing can refer to.
    pub fn span(mut self, key: &str) -> Self {
        self.span = Some(key.to_owned());
        self
    }

    /// Hang the event's span under the span keyed `key` instead of the run's root.
    pub fn under(mut self, key: &str) -> Self {
        self.parent = Some(key.to_owned());
        self
    }

    /// A structured-metadata field. Keep values low in size; never paths or secrets.
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.fields.insert(key.to_owned(), value.into());
        self
    }

    /// How long it took, ending at the event's time. Also makes it a span named `name`.
    pub fn lasting(mut self, name: &str, duration: Duration) -> Self {
        self.name = Some(name.to_owned());
        self.duration = Some(duration);
        self
    }

    /// Set when it ended, for an event recorded after the fact.
    pub fn at(mut self, at: SystemTime) -> Self {
        self.at = at;
        self
    }
}

/// Why telemetry stayed off for this process although it wasn't opted out.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The settings file can't be used.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The buffer directory or file couldn't be created and locked.
    #[error("cannot buffer telemetry in {path}: {source}")]
    Buffer {
        /// The buffer file or directory.
        path: PathBuf,
        /// What failed.
        source: std::io::Error,
    },
}

/// The first line of every buffer file: what every event of the run shares.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Begin {
    pub run_id: String,
    pub started_ns: u64,
    pub common: BTreeMap<String, Value>,
}

/// A recorded event, as buffered.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Record {
    pub seq: u32,
    pub event: String,
    pub name: Option<String>,
    pub at_ns: u64,
    pub duration_ns: Option<u64>,
    /// The key the span is known by, from [`Event::span`]. Buffers written
    /// before it existed have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<String>,
    /// The key of the span it hangs under, from [`Event::under`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub fields: BTreeMap<String, Value>,
}

/// One line of a buffer file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub(crate) enum Line {
    Begin(Begin),
    /// A step began. Never sent as is: it names what an interrupted run was
    /// doing, and becomes that step's span, so the spans under it keep their
    /// parent.
    Started {
        step: String,
        at_ns: u64,
        /// The key its finished event would carry, from [`Event::span`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<String>,
        /// The key of the step it began inside, from [`Event::under`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
    },
    Record(Record),
}

/// The event that closes a run, and the root span its steps hang under.
pub(crate) const RUN_EVENT: &str = "run";
/// The common field naming the machine, as forwarded telemetry's `host.name`
/// arrives in Loki, so one filter finds both.
pub(crate) const MACHINE_FIELD: &str = "host_name";
/// The common field holding the hashed hostname, which `common` provides.
pub(crate) const HOST_FIELD: &str = "host";
/// The common field every run is grouped by machine with: `host_name` when the
/// machine has a readable name, else the hashed `host`.
pub(crate) const MACHINE_LABEL_FIELD: &str = "machine";

/// Records one process's events: one run (a bring-up, a rebuild, a stop).
pub struct Recorder {
    shared: Arc<Shared>,
    done: mpsc::Receiver<()>,
}

pub(crate) struct Shared {
    pub begin: Begin,
    pub own_file: PathBuf,
    buffer: Mutex<Buffer>,
    signal: Mutex<Signal>,
    wake: Condvar,
}

struct Buffer {
    /// Holds the exclusive lock that tells other processes this run is alive.
    file: File,
    next_seq: u32,
}

#[derive(Default)]
struct Signal {
    flush: bool,
    shutdown: bool,
}

impl Shared {
    fn append(&self, line: &Line) {
        let Ok(mut text) = serde_json::to_string(line) else {
            return;
        };
        text.push('\n');
        let mut buffer = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        // A full disk costs this event only; the run carries on.
        let _ = buffer.file.write_all(text.as_bytes());
    }

    fn next_seq(&self) -> u32 {
        let mut buffer = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        buffer.next_seq += 1;
        buffer.next_seq
    }

    fn notify(&self, shutdown: bool) {
        let mut signal = self.signal.lock().unwrap_or_else(PoisonError::into_inner);
        signal.flush = true;
        signal.shutdown |= shutdown;
        self.wake.notify_all();
    }

    /// Wait until asked to flush or `interval` passes; true once shutting down.
    pub(crate) fn wait(&self, interval: Duration) -> bool {
        let signal = self.signal.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut signal, _) = self
            .wake
            .wait_timeout_while(signal, interval, |signal| !signal.flush)
            .unwrap_or_else(PoisonError::into_inner);
        signal.flush = false;
        signal.shutdown
    }
}

impl Recorder {
    /// Start recording a run that began at `started_at`, unless opted out.
    /// `common` builds the fields every event carries (kind, mode, instance,
    /// host, ...); it is only called when recording. The machine's readable name
    /// joins them as `host_name` when the settings name it or forward services,
    /// and `machine` is that name or else the hashed `host`.
    ///
    /// `Ok(None)` means off: opted out, or no settings file and no way to get one
    /// now (no provisioning, or it failed within the hour). Nothing was created,
    /// `common` was not called, and nothing will be sent.
    pub fn start(
        paths: &Paths,
        started_at: SystemTime,
        common: impl FnOnce() -> BTreeMap<String, Value>,
    ) -> Result<Option<Self>, StartError> {
        if paths.switch == Switch::Off {
            return Ok(None);
        }
        let config = match config::Config::load(&paths.config)? {
            config::Setting::Off => return Ok(None),
            config::Setting::On(config) => Some(config),
            // The sender thread provisions it, off the caller's path.
            config::Setting::Missing => {
                if paths.provision.is_none() || provision::backing_off(&paths.buffer_dir) {
                    return Ok(None);
                }
                None
            }
        };
        let buffer_error = |path: &PathBuf| {
            let path = path.clone();
            move |source| StartError::Buffer { path, source }
        };
        std::fs::create_dir_all(&paths.buffer_dir).map_err(buffer_error(&paths.buffer_dir))?;

        // Forwarding tags the stack's telemetry with this name; the same name on
        // the runs puts both under one machine. A `machine` the developer chose
        // names their runs even without forwarding; the hostname only with it.
        let machine = config.as_ref().and_then(|config| {
            config
                .machine()
                .cloned()
                .or_else(|| config.services().then(MachineName::of_this_host).flatten())
        });
        let mut common = common();
        if let Some(machine) = machine {
            common.insert(MACHINE_FIELD.to_owned(), Value::from(machine.as_str()));
        }
        // One field to group machines by: the readable name, else the hashed host.
        if let Some(label) = common
            .get(MACHINE_FIELD)
            .or_else(|| common.get(HOST_FIELD))
            .cloned()
        {
            common.insert(MACHINE_LABEL_FIELD.to_owned(), label);
        }
        let run_id = uuid::Uuid::now_v7().simple().to_string();
        let begin = Begin {
            run_id,
            started_ns: unix_ns(started_at),
            common,
        };
        let own_file = paths.buffer_dir.join(format!("{}.jsonl", begin.run_id));
        // Locked and holding its begin line before it gets the name other
        // processes look for, so none of them takes it for a dead run's.
        let staging = own_file.with_extension("new");
        let mut file = File::options()
            .create_new(true)
            .append(true)
            .open(&staging)
            .map_err(buffer_error(&staging))?;
        file.try_lock()
            .map_err(|error| std::io::Error::other(error.to_string()))
            .and_then(|()| {
                let mut line = serde_json::to_string(&Line::Begin(begin.clone()))?;
                line.push('\n');
                file.write_all(line.as_bytes())
            })
            .and_then(|()| std::fs::rename(&staging, &own_file))
            .map_err(buffer_error(&own_file))?;

        let shared = Arc::new(Shared {
            begin,
            own_file,
            buffer: Mutex::new(Buffer { file, next_seq: 0 }),
            signal: Mutex::new(Signal::default()),
            wake: Condvar::new(),
        });

        let (done_tx, done) = mpsc::channel();
        let sender_shared = Arc::clone(&shared);
        let sender_paths = paths.clone();
        std::thread::Builder::new()
            .name("local-telemetry".to_owned())
            .spawn(move || {
                sender::run(config, &sender_paths, &sender_shared);
                let _ = done_tx.send(());
            })
            .map_err(buffer_error(&paths.buffer_dir))?;
        Ok(Some(Self { shared, done }))
    }

    /// This run's id, the `run_id` field of every event.
    pub fn run_id(&self) -> &str {
        &self.shared.begin.run_id
    }

    /// The name this run's machine is grouped by, the `machine` field of every
    /// event: its readable name, else the hashed host.
    pub fn machine(&self) -> Option<&str> {
        self.shared
            .begin
            .common
            .get(MACHINE_LABEL_FIELD)
            .and_then(Value::as_str)
    }

    /// Note that a step began, keyed `span` and inside `parent` as its finished
    /// event will be. Only an interrupted run reports it: as the step it was in
    /// when it stopped, and as an `interrupted` step for each one still open.
    pub fn step_started(&self, step: &str, span: Option<&str>, parent: Option<&str>) {
        self.shared.append(&Line::Started {
            step: step.to_owned(),
            at_ns: unix_ns(SystemTime::now()),
            span: span.map(str::to_owned),
            parent: parent.map(str::to_owned),
        });
    }

    /// Buffer an event. It is sent within a flush interval, or when the run finishes.
    pub fn record(&self, event: Event) {
        let seq = self.shared.next_seq();
        self.shared.append(&Line::Record(Record {
            seq,
            event: event.event,
            name: event.name,
            at_ns: unix_ns(event.at),
            duration_ns: event
                .duration
                .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)),
            span: event.span,
            parent: event.parent,
            fields: event.fields,
        }));
    }

    /// Close the run with its `run` event, lasting from its start until `ended`,
    /// and send what is buffered. Waits at most `wait` for the send: whatever
    /// isn't delivered by then stays buffered, and a later run sends it.
    pub fn finish(self, fields: BTreeMap<String, Value>, ended: SystemTime, wait: Duration) {
        let started = UNIX_EPOCH + Duration::from_nanos(self.shared.begin.started_ns);
        let mut event = Event::new(RUN_EVENT)
            .at(ended)
            .lasting(RUN_EVENT, ended.duration_since(started).unwrap_or_default());
        event.fields = fields;
        self.record(event);
        self.shared.notify(true);
        let _ = self.done.recv_timeout(wait);
    }
}

impl Drop for Recorder {
    /// A run that ends without [`Recorder::finish`] still sends what it has.
    fn drop(&mut self) {
        self.shared.notify(true);
    }
}

pub(crate) fn unix_ns(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

/// A stable opaque id for a value that must not be sent as is, such as a host
/// name or a worktree path: the first 12 hex digits of its SHA-256.
pub fn opaque_id(value: &str) -> String {
    hex_digest(value.as_bytes())[..12].to_owned()
}

pub(crate) fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
