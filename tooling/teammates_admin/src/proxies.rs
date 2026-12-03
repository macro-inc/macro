//! `teammates_admin proxies`: import residential browser proxies, read the
//! pool's counts, and serve the waiting line. Uses the agent harness
//! environment's database and KMS key.
//!
//! It prints counts only: never a proxy's host or sign-in, and never the
//! list it reads.

use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};
use datastore_env_vars::DatabaseUrl;
use macro_env_var::env_vars;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::postgres::PgPoolOptions;
use team_agents::domain::browser_network::{ProxyCountry, ProxyScheme};
use team_agents::domain::browser_proxies::{
    BrowserProxyService, BrowserProxyServiceImpl, parse_proxy_list,
};
use team_agents::domain::models::{
    ComputerDetails, ComputerId, ComputerPurchase, ComputerState, TeamAgentError,
};
use team_agents::domain::ports::Computers;
use zeroize::Zeroizing;

use crate::environment;

env_vars! {
    struct AgentBrowserProxyKmsKeyId;
}

#[derive(Debug, clap::Subcommand)]
pub enum ProxyCommand {
    /// Add or update proxies from a provider's list: one
    /// `host:port:username:password` per line. A proxy already in the pool
    /// (by host, lowercased, and port) gets the list's sign-in, country and
    /// expiry, and is healthy again; a bad one listed unchanged is revived.
    /// A list naming one host:port twice with different sign-ins is
    /// refused. Waiting agents are served afterwards.
    Import {
        /// The list. Read, never printed.
        file: PathBuf,
        /// Where the list's exit IPs are (ISO 3166-1 alpha-2, e.g. `US`).
        #[arg(long)]
        country: ProxyCountry,
        /// How to talk to the proxies.
        #[arg(long, default_value = "http")]
        scheme: ProxyScheme,
        /// The last day (UTC) the provider serves them; they lapse after.
        #[arg(long)]
        expires: Option<NaiveDate>,
    },
    /// The pool's counts.
    Status,
    /// Serve the whole waiting line now, rather than at the service's next
    /// round: until no proxy is free or no waiter whose computer is asking
    /// is left.
    Drain,
}

/// Refuses every computer call. The operator command only imports, counts
/// and serves the line, none of which asks a computer; ending stale leases,
/// which does, is the service's own round.
struct NoComputers;

#[derive(Debug, thiserror::Error)]
#[error("the agent browser proxy command reads no computers")]
struct NoComputersError;

impl Computers for NoComputers {
    async fn purchase(&self, _: ComputerPurchase) -> Result<ComputerId, TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn computer_for_agent(
        &self,
        _: uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn agent_of(
        &self,
        _: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn state(&self, _: uuid::Uuid, _: ComputerId) -> Result<ComputerState, TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn details(
        &self,
        _: uuid::Uuid,
        _: ComputerId,
    ) -> Result<ComputerDetails, TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn require_purchase_rollout(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<(), TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn release(&self, _: uuid::Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }

    async fn agent_online(&self, _: uuid::Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        Err(TeamAgentError::internal(NoComputersError))
    }
}

/// The first instant after `last_day` (UTC).
fn expiry(last_day: NaiveDate) -> Result<DateTime<Utc>, rootcause::Report> {
    last_day
        .succ_opt()
        .and_then(|day| day.and_hms_opt(0, 0, 0))
        .map(|instant| instant.and_utc())
        .ok_or_else(|| rootcause::report!("--expires is out of range"))
}

/// Run one `proxies` subcommand.
pub async fn run(command: ProxyCommand) -> Result<(), rootcause::Report> {
    let environment = environment::current()?;
    let database_url = DatabaseUrl::new()?;
    let kms_key_id = AgentBrowserProxyKmsKeyId::new()?;
    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(database_url.as_ref())
        .await?;

    let service = BrowserProxyServiceImpl::new(
        team_agents::outbound::pg_browser_proxies::PgBrowserProxyStore::new(db.clone()),
        team_agents::outbound::kms_proxy_credentials::KmsProxyCredentials::new(
            team_agents::outbound::kms_proxy_credentials::AwsKmsCiphertexts::new(
                aws_sdk_kms::Client::new(&aws_config),
                kms_key_id.as_ref().to_owned(),
            ),
        ),
        team_agents::outbound::http_proxy_prober::HttpProxyProber::new()?,
        team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db),
        NoComputers,
        team_agents::outbound::agent_addresses::AgentAddresses { environment },
    );

    match command {
        ProxyCommand::Import {
            file,
            country,
            scheme,
            expires,
        } => {
            let list = Zeroizing::new(std::fs::read_to_string(&file)?);
            let expires_at = expires.map(expiry).transpose()?;
            let proxies = parse_proxy_list(&list, country, scheme, expires_at)?;
            let read = proxies.len();
            let report = service.import(proxies).await?;
            println!(
                "read {read}: added {}, rotated {}, revived {}, unchanged {}; {} waiting agents served",
                report.added, report.rotated, report.revived, report.unchanged, report.assigned
            );
        }
        ProxyCommand::Status => {
            let counts = service.counts().await?;
            println!(
                "usable {} (leased {}, free {}), bad {}, lapsed {}, waiting {} ({} asking)",
                counts.usable,
                counts.leased,
                counts.free(),
                counts.bad,
                counts.lapsed,
                counts.waiting,
                counts.waiting_asking
            );
        }
        ProxyCommand::Drain => {
            let assigned = service.drain().await?;
            let counts = service.counts().await?;
            println!(
                "{assigned} waiting agents served; {} still waiting ({} asking), {} free",
                counts.waiting,
                counts.waiting_asking,
                counts.free()
            );
        }
    }
    Ok(())
}
