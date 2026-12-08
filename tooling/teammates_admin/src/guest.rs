//! `guest serve`: the teammate guest daemon on an agent teammate's computer
//! (`docs/design/teammates-control-plane.md`, "The teammate guest daemon").
//! It runs as root, claims this computer's credential with its enrollment's
//! one-time secret, and holds one socket to the harness, on which it serves
//! `agent.*`, `runtime.*`, `screen.*`, `clipboard.check`, `home.rebuild` and
//! `browser.*` (the browser network's lease, whose forwarder it runs).
//! It is the harness's only way onto an agent computer besides the fleet's
//! root exec (the screen's stream, restarting the daemon): agent computers
//! run no macrod.

mod agent;
mod agent_home;
mod browser;
mod claim;
mod commands;
mod enrollment;
mod hello;
mod runtime;
mod socket;
mod state;
mod telemetry;
#[cfg(test)]
mod test;
mod transaction;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Args, Subcommand};
use tokio_util::sync::CancellationToken;

use agent::{AgentConfig, AgentEnvironment, SystemctlUnit};
use agent_home::{AgentHome, AgentHomeConfig, SystemctlHomeManager};
use browser::{Boottime, BrowserConfig, BrowserNetwork, BrowserTiming, Events, SystemctlForwarder};
use commands::Commands;
use enrollment::{EnrollmentSource, GuestEnrollment};
use hello::Machine;
use runtime::RuntimeTransaction;
use socket::{SessionEnd, Target};
use state::{StateDirectory, Stored, StoredDeployment};
use transaction::TransactionConfig;

/// The daemon's commands.
#[derive(Subcommand)]
pub enum GuestCommand {
    /// Hold this computer's socket to the harness (root, on an agent
    /// teammate's computer).
    Serve(ServeArgs),
    /// At boot, restore what an interrupted runtime transaction left before
    /// the agent starts: the daemon unit's `ExecStartPre`. A later one is
    /// reconciled by `serve`.
    RecoverRuntime(RecoverArgs),
}

/// `guest serve`.
#[derive(Args)]
pub struct ServeArgs {
    /// Where the enrollment is: `mmds`, or `file:<path>` on a Docker computer.
    #[arg(long, default_value = "mmds")]
    from: EnrollmentSource,
    /// The daemon's state: its credential and the generation it was claimed for.
    #[arg(long, default_value = state::DEFAULT_DIRECTORY)]
    state: PathBuf,
    /// The runtime transaction's paths and sandbox, as the image writes them.
    #[arg(long)]
    runtime_transaction: PathBuf,
    /// The agent's environment files and service, as the image writes them.
    #[arg(long)]
    agent_environment: PathBuf,
    /// The agent's home: its drive files, clipboard marks and Home Manager
    /// rebuild, as the image writes them.
    #[arg(long)]
    agent_home: PathBuf,
    /// The browser network's forwarder unit and files, as the image writes them.
    #[arg(long)]
    browser_network: PathBuf,
}

/// `guest recover-runtime`.
#[derive(Args)]
pub struct RecoverArgs {
    /// The daemon's state, whose deployment names the telemetry intake.
    #[arg(long, default_value = state::DEFAULT_DIRECTORY)]
    state: PathBuf,
    /// The runtime transaction's paths and sandbox, as the image writes them.
    #[arg(long)]
    runtime_transaction: PathBuf,
}

pub async fn run(command: GuestCommand) -> Result<(), rootcause::Report> {
    match command {
        GuestCommand::Serve(args) => serve(args).await,
        GuestCommand::RecoverRuntime(args) => recover_runtime(args).await,
    }
}

async fn serve(args: ServeArgs) -> Result<(), rootcause::Report> {
    // reqwest and the socket's `wss` share one rustls provider, chosen once.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let agent = AgentConfig::load(&args.agent_environment)?;
    let unit = Box::new(SystemctlUnit(agent.agent_unit.clone()));
    let home = AgentHomeConfig::load(&args.agent_home)?;
    let home_manager = Box::new(SystemctlHomeManager(home.home_rebuild_unit.clone()));
    let browser = BrowserConfig::load(&args.browser_network)?;
    let forwarder = Arc::new(SystemctlForwarder(browser.unit.clone()));
    let transaction = TransactionConfig::load(&args.runtime_transaction)?;
    let recovery = TransactionConfig::load(&args.runtime_transaction)?.transaction()?;
    let bundle_origin = transaction.paths.bundle_origin.clone();
    let state = StateDirectory::new(args.state);
    let events = Arc::new(Events::default());
    let browser = BrowserNetwork::spawn(
        browser,
        forwarder,
        Box::new(Boottime),
        Arc::clone(&events),
        BrowserTiming::default(),
    )?;
    let machine = Machine::new(home.clone());
    let commands = Commands::new(
        transaction.transaction()?,
        AgentEnvironment::new(agent, unit),
        AgentHome::new(home, home_manager),
        browser,
        events,
        state.clone(),
    );
    let daemon = Daemon::new(
        args.from,
        state,
        bundle_origin,
        machine,
        commands,
        Timing::DEFAULT,
    )?;
    // Spans need the deployment's telemetry intake, which a computer learns
    // only from its enrollment or the state an earlier claim stored.
    let deployment = daemon.first_deployment().await;
    let _telemetry = telemetry::install(Some(&deployment));
    // A transaction the daemon's death interrupted: reconciled now that its
    // unit has started, so the agent's restart isn't held behind it.
    recovery.recover().await;
    daemon.run(CancellationToken::new()).await;
    Ok(())
}

async fn recover_runtime(args: RecoverArgs) -> Result<(), rootcause::Report> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let transaction = TransactionConfig::load(&args.runtime_transaction)?.transaction()?;
    // Before a first claim there is no intake: stderr only.
    let deployment = StateDirectory::new(args.state)
        .load()
        .inspect_err(|report| eprintln!("teammate guest: {report}"))
        .ok()
        .flatten()
        .map(|stored| stored.deployment);
    let _telemetry = telemetry::install(deployment.as_ref());
    transaction.recover_before_start().await;
    Ok(())
}

/// The daemon's clocks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// How often it pings the harness.
    pub heartbeat: Duration,
    /// How long a socket may stay silent before it is closed.
    pub silence: Duration,
    /// How long a dial and its upgrade may take.
    pub dial: Duration,
    /// The wait between rounds.
    pub backoff: Backoff,
}

impl Timing {
    /// The contract's: a ping every 15 s, closed after 45 s of silence.
    pub const DEFAULT: Self = Self {
        heartbeat: Duration::from_secs(15),
        silence: Duration::from_secs(45),
        dial: Duration::from_secs(20),
        backoff: Backoff {
            first: Duration::from_secs(1),
            cap: Duration::from_secs(60),
        },
    };
}

/// Capped exponential backoff with jitter.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Backoff {
    /// The first wait, before jitter.
    pub first: Duration,
    /// The longest wait.
    pub cap: Duration,
}

impl Backoff {
    /// The wait before round `attempt` (0 for the first retry): `first`
    /// doubled per attempt up to `cap`, of which the upper half is scaled by
    /// `jitter` (in `0.0..=1.0`), so computers that lost the harness together
    /// don't all dial it again together.
    pub fn delay(&self, attempt: u32, jitter: f64) -> Duration {
        let doubled = self
            .first
            .saturating_mul(2u32.saturating_pow(attempt.min(16)));
        let full = doubled.min(self.cap);
        full / 2 + (full / 2).mul_f64(jitter.clamp(0.0, 1.0))
    }

    /// The wait before asking again a harness that said when to: what it
    /// said (else the first wait), at most the cap.
    pub fn retry_after(&self, said: Option<Duration>) -> Duration {
        said.unwrap_or(self.first).min(self.cap)
    }

    fn jittered(&self, attempt: u32) -> Duration {
        self.delay(attempt, rand::random::<f64>())
    }
}

/// What the next round does, from what the enrollment and the state hold.
#[derive(Debug)]
pub(crate) enum Step {
    /// Claim a credential for this enrollment.
    Claim(GuestEnrollment),
    /// Dial with the stored credential.
    Reuse(Stored),
    /// Nothing to dial with: wait for an enrollment.
    Wait,
}

/// The next step. A newer enrollment claims again; a credential the harness
/// revoked is used again only once a newer enrollment replaces it.
pub(crate) fn next_step(
    enrollment: Option<GuestEnrollment>,
    stored: Option<Stored>,
    revoked: bool,
) -> Step {
    match (enrollment, stored) {
        (Some(enrollment), None) => Step::Claim(enrollment),
        (Some(enrollment), Some(stored)) if enrollment.generation > stored.generation => {
            Step::Claim(enrollment)
        }
        (_, Some(_)) if revoked => Step::Wait,
        (_, Some(stored)) => Step::Reuse(stored),
        (None, None) => Step::Wait,
    }
}

/// How a round ended.
#[derive(Debug, PartialEq, Eq)]
enum RoundEnd {
    /// Nothing to dial with yet, or the claim was refused.
    Waiting,
    /// The harness asked for the claim again after this long: not a failure.
    ClaimBusy(Duration),
    /// A connection, and whether it got as far as its hello.
    Connection { established: bool, end: SessionEnd },
}

pub(crate) struct Daemon<Transaction> {
    source: EnrollmentSource,
    state: StateDirectory,
    /// Where a claim records the enrollment's runtime bucket origin.
    bundle_origin: PathBuf,
    machine: Machine,
    commands: Arc<Commands<Transaction>>,
    timing: Timing,
    harness: reqwest::Client,
    mmds: reqwest::Client,
}

impl<Transaction: RuntimeTransaction> Daemon<Transaction> {
    pub fn new(
        source: EnrollmentSource,
        state: StateDirectory,
        bundle_origin: PathBuf,
        machine: Machine,
        commands: Commands<Transaction>,
        timing: Timing,
    ) -> Result<Self, rootcause::Report> {
        Ok(Self {
            source,
            commands: Arc::new(commands),
            state,
            bundle_origin,
            machine,
            timing,
            harness: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?,
            mmds: enrollment::mmds_client()?,
        })
    }

    /// The deployment of the stored credential, or else of the enrollment,
    /// waiting until there is one. Before telemetry is installed, so it
    /// reports on stderr.
    async fn first_deployment(&self) -> StoredDeployment {
        let mut attempt = 0;
        loop {
            match self.deployment().await {
                Ok(Some(deployment)) => return deployment,
                Ok(None) => eprintln!("teammate guest: no enrollment yet"),
                Err(report) => eprintln!("teammate guest: {report}"),
            }
            tokio::time::sleep(self.timing.backoff.jittered(attempt)).await;
            attempt = attempt.saturating_add(1);
        }
    }

    async fn deployment(&self) -> Result<Option<StoredDeployment>, rootcause::Report> {
        if let Some(stored) = self.state.load()? {
            return Ok(Some(stored.deployment));
        }
        let enrollment = self.source.read(&self.mmds).await?;
        Ok(enrollment.map(|enrollment| enrollment.stored_deployment()))
    }

    /// Rounds until `cancel`: claim or reuse a credential, dial, hold the
    /// socket, and back off before the next.
    pub async fn run(self, cancel: CancellationToken) {
        let mut attempt: u32 = 0;
        let mut revoked = false;
        loop {
            let round = tokio::select! {
                () = cancel.cancelled() => return,
                round = self.round(revoked, attempt) => round,
            };
            let delay = match round {
                Ok(RoundEnd::ClaimBusy(delay)) => {
                    tokio::select! {
                        () = cancel.cancelled() => return,
                        () = tokio::time::sleep(delay) => {}
                    }
                    continue;
                }
                Ok(RoundEnd::Waiting) => self.timing.backoff.jittered(attempt),
                Ok(RoundEnd::Connection { established, end }) => {
                    if established {
                        attempt = 0;
                    }
                    revoked = end == SessionEnd::Revoked;
                    if end == SessionEnd::ProtocolMismatch {
                        // Retrying can't help until another daemon ships.
                        self.timing.backoff.cap
                    } else {
                        self.timing.backoff.jittered(attempt)
                    }
                }
                Err(report) => {
                    tracing::error!(error = %report, "teammate guest round failed");
                    self.timing.backoff.jittered(attempt)
                }
            };
            attempt = attempt.saturating_add(1);
            tokio::select! {
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(delay) => {}
            }
        }
    }

    async fn round(&self, revoked: bool, attempt: u32) -> Result<RoundEnd, rootcause::Report> {
        let enrollment = self.source.read(&self.mmds).await?;
        let stored = self.state.load()?;
        let stored = match next_step(enrollment, stored, revoked) {
            Step::Wait => return Ok(RoundEnd::Waiting),
            Step::Reuse(stored) => stored,
            Step::Claim(enrollment) => match claim::claim(&self.harness, &enrollment).await {
                Ok(credential) => {
                    enrollment.record_bundle_origin(&self.bundle_origin)?;
                    let stored = Stored {
                        generation: enrollment.generation,
                        credential,
                        deployment: enrollment.stored_deployment(),
                    };
                    self.state.store(&stored)?;
                    stored
                }
                Err(claim::ClaimError::Busy { retry_after }) => {
                    return Ok(RoundEnd::ClaimBusy(
                        self.timing.backoff.retry_after(retry_after),
                    ));
                }
                // The span says why; an enrollment that can't be claimed
                // waits for a newer one.
                Err(_) => return Ok(RoundEnd::Waiting),
            },
        };

        let runtime = self.commands.transaction().selected();
        let hello = self.machine.hello(stored.generation, runtime);
        let target = Target {
            computer_id: &stored.deployment.computer_id,
            harness: &stored.deployment.agent_harness_url,
            credential: &stored.credential,
        };
        let session = socket::connect(&target, &hello, &self.timing, attempt, &self.commands).await;
        Ok(RoundEnd::Connection {
            established: session.established,
            end: session.end,
        })
    }
}
