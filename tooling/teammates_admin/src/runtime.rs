//! `teammates_admin runtime`: one dev teammate's runtime update, through
//! agent_harness_service's internal `/internal/runtime-updates` routes. The
//! service checks the bundle against its deployment's bucket and records
//! the request; its runtime update pass runs it. Releases reach computers
//! through `channels`; this is for trying one build on one dev teammate.
//!
//! The request file holds a presigned URL: it is read, never printed.

use std::path::PathBuf;
use std::time::Duration;

use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::runtime_update::{RuntimeBundle, RuntimeUpdateOutcome};
use hosted_runtimes::inbound::operator_router::{OutcomeView, UpdateRequest, UpdateView};
use macro_service_urls::macro_env::Environment;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::environment;
use crate::harness::Harness;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Longer than an update's deadline, so `--wait` sees its outcome.
const WAIT_LIMIT: Duration = Duration::from_secs(95 * 60);
/// How often `--wait` asks for the outcome.
const WAIT_INTERVAL: Duration = Duration::from_secs(10);

const ROUTES: &str = "/internal/runtime-updates";

#[derive(Debug, clap::Subcommand)]
pub enum RuntimeCommand {
    /// Request a runtime update of one dev teammate's computer.
    Update {
        /// The teammate's computer.
        #[arg(long)]
        computer: ComputerId,
        /// JSON `{version, digest, url}`: the bundle's version, its SHA-256
        /// and a presigned download URL from this environment's bucket.
        #[arg(long)]
        request: PathBuf,
        /// Wait for its outcome, and fail unless it applied.
        #[arg(long)]
        wait: bool,
    },
    /// A requested update's outcome.
    Status { id: Uuid },
}

/// Run one `runtime` subcommand.
pub async fn run(command: RuntimeCommand) -> Result<(), rootcause::Report> {
    let harness = Harness::new(REQUEST_TIMEOUT)?;
    match command {
        RuntimeCommand::Update {
            computer,
            request,
            wait,
        } => {
            let Environment::Develop = environment::current()? else {
                return Err(rootcause::report!(
                    "a single runtime update is dev only; release through `channels`"
                ));
            };
            let bundle: RuntimeBundle =
                serde_json::from_slice(&Zeroizing::new(std::fs::read(request)?))
                    .map_err(|_| rootcause::report!("the request is not a runtime bundle"))?;
            if !bundle.well_formed() {
                return Err(rootcause::report!("the request is not a runtime bundle"));
            }
            let recorded: UpdateView = harness
                .post(ROUTES, Some(&UpdateRequest { computer, bundle }))
                .await?;
            println!("runtime update {} recorded", recorded.id);
            if wait {
                return wait_for(&harness, recorded.id).await;
            }
        }
        RuntimeCommand::Status { id } => {
            let answer: OutcomeView = harness.get(&format!("{ROUTES}/{id}")).await?;
            match answer.outcome {
                Some(outcome) => println!("runtime update {id}: {}", outcome.as_ref()),
                None => println!("runtime update {id}: pending"),
            }
        }
    }
    Ok(())
}

/// Ask for `id`'s outcome until it has one.
async fn wait_for(harness: &Harness, id: Uuid) -> Result<(), rootcause::Report> {
    let deadline = tokio::time::Instant::now() + WAIT_LIMIT;
    loop {
        let answer: OutcomeView = harness.get(&format!("{ROUTES}/{id}")).await?;
        if let Some(outcome) = answer.outcome {
            println!("runtime update {id}: {}", outcome.as_ref());
            return match outcome {
                RuntimeUpdateOutcome::Applied => Ok(()),
                RuntimeUpdateOutcome::Refused
                | RuntimeUpdateOutcome::RolledBack
                | RuntimeUpdateOutcome::RollbackFailed
                | RuntimeUpdateOutcome::Expired
                | RuntimeUpdateOutcome::NeedsOperator
                | RuntimeUpdateOutcome::Busy
                | RuntimeUpdateOutcome::Incompatible => {
                    Err(rootcause::report!("runtime update {id} did not apply"))
                }
            };
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(rootcause::report!("runtime update {id} has no outcome yet"));
        }
        tokio::time::sleep(WAIT_INTERVAL).await;
    }
}
