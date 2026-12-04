//! `teammates_admin mail`: agent teammates' mailboxes at the mail provider,
//! whose one account serves every environment.
//!
//! Config (the environment's `email-service` Doppler config): `ENVIRONMENT`,
//! `DATABASE_URL`, `DEADSIMPLE_API_KEY`. Prints ids, times and counts only,
//! never mail.

use agent_credentials::rollout::PgAgentCreators;
use agent_mailbox_core::service::AgentMailboxService;
use agent_mailbox_outbound::broker::NoMailChanges;
use agent_mailbox_outbound::rollout::CreatorRollout;
use clap::Subcommand;
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use macro_env_var::env_vars;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use service_urls::DeadSimpleApiUrl;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use {agent_mailbox_core::admin::MailboxAdmin, agent_mailbox_core::admin::Ownership};
use {
    agent_mailbox_core::models::AgentMailboxError, agent_mailbox_core::models::ProviderMailboxId,
    agent_mailbox_core::models::VendorMode,
};
use {
    agent_mailbox_outbound::deadsimple::ApiKey, agent_mailbox_outbound::deadsimple::DeadSimple,
    agent_mailbox_outbound::deadsimple::MailboxOwner,
};
use {
    agent_mailbox_outbound::pg::PgAgentDirectory,
    agent_mailbox_outbound::pg::PgAgentMailboxRepository,
};

use crate::confirm;
use crate::environment;

env_vars! {
    struct DatabaseUrl;
    struct DeadsimpleApiKey;
}

#[derive(Subcommand)]
pub enum MailCommand {
    /// Every mailbox the provider account holds: whose it is (this
    /// environment's agent, another environment's, an orphan of this
    /// environment, or untagged), when it was made, its message count and its
    /// newest mail.
    List,
    /// Delete a removed agent's mailbox and its mail, as removing the agent
    /// does, when its removal could not. Only this environment's agents no
    /// longer seated (a seated one's would be made again); the agent id is
    /// typed to confirm.
    Release {
        /// The agent's user id, `macro|<email>`.
        agent: String,
    },
    /// Delete a mailbox this environment made that none of its agents holds.
    /// Refuses any other (this environment's agents', another environment's,
    /// untagged ones, or one made in the last ten minutes); the id is typed
    /// to confirm.
    DeleteOrphan {
        /// The provider's mailbox id.
        mailbox: String,
    },
}

/// Run one `mail` subcommand.
pub async fn run(command: MailCommand) -> Result<(), rootcause::Report> {
    let environment = environment::current()?;
    let owner = MailboxOwner::of(environment);
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(DatabaseUrl::new()?.as_ref())
        .await?;
    let base_url = DeadSimpleApiUrl::new_for_environment(environment)?;
    let vendor_mode = DeadSimple::vendor_mode(base_url.as_str());
    let provider = DeadSimple::new(
        base_url.as_str(),
        ApiKey::new(DeadsimpleApiKey::new()?.as_ref().to_owned()),
        owner.clone(),
    )?;
    let admin = MailboxAdmin::new(
        PgAgentMailboxRepository::new(pool.clone()),
        provider.clone(),
        owner.environment().to_owned(),
    );

    match command {
        MailCommand::List => list(&admin, owner.environment()).await,
        MailCommand::Release { agent } => {
            let agent = MacroUserIdStr::parse_from_str(&agent)
                .map(CowLike::into_owned)
                .map_err(|_| rootcause::report!("not an agent user id: macro|<email>"))?;
            release(&admin, mailboxes(pool, provider, vendor_mode), &agent).await
        }
        MailCommand::DeleteOrphan { mailbox } => {
            let mailbox = ProviderMailboxId(mailbox);
            confirm::typed(
                &format!(
                    "Delete mailbox {} and all its mail at the provider",
                    mailbox.0
                ),
                &mailbox.0,
            )?;
            admin.delete_orphan(&mailbox).await?;
            println!("deleted {}", mailbox.0);
            Ok(())
        }
    }
}

type Admin = MailboxAdmin<PgAgentMailboxRepository, DeadSimple>;
type Mailboxes = AgentMailboxService<
    PgAgentMailboxRepository,
    DeadSimple,
    PgAgentDirectory,
    CreatorRollout<PgAgentCreators, PostHogFeatureFlags>,
    NoMailChanges,
>;

/// The mailbox service, for its release. Release is never gated by the
/// teammates rollout, so no flags are read.
fn mailboxes(pool: PgPool, provider: DeadSimple, vendor_mode: VendorMode) -> Mailboxes {
    AgentMailboxService::new(
        PgAgentMailboxRepository::new(pool.clone()),
        provider,
        PgAgentDirectory::new(pool.clone()),
        CreatorRollout::new(PgAgentCreators::new(pool), None),
        NoMailChanges,
        vendor_mode,
    )
}

async fn list(admin: &Admin, environment: &str) -> Result<(), rootcause::Report> {
    let reports = admin.list().await?;
    println!("environment: {environment}");
    for report in &reports {
        let agent = match &report.ownership {
            Ownership::Recorded(agent) => agent.as_ref().to_owned(),
            Ownership::OtherEnvironment(other) => format!("({other})"),
            Ownership::Orphan | Ownership::Recording | Ownership::Untagged => "-".to_owned(),
        };
        let newest = match (report.newest_mail, report.newest_unknown) {
            (_, true) => "unknown".to_owned(),
            (Some(at), false) => at.to_rfc3339(),
            (None, false) => "none".to_owned(),
        };
        println!(
            "{}  {:<9}  {}  created={}  messages={}  newest={}",
            report.mailbox.id.0,
            report.ownership.label(),
            agent,
            report
                .mailbox
                .created_at
                .map_or_else(|| "unknown".to_owned(), |at| at.to_rfc3339()),
            report
                .mailbox
                .message_count
                .map_or_else(|| "unknown".to_owned(), |count| count.to_string()),
            newest,
        );
    }
    let count = |label: &str| {
        reports
            .iter()
            .filter(|report| report.ownership.label() == label)
            .count()
    };
    println!(
        "total {}: this-env {}, other-env {}, orphan {}, recording {}, untagged {}",
        reports.len(),
        count("this-env"),
        count("other-env"),
        count("orphan"),
        count("recording"),
        count("untagged"),
    );
    Ok(())
}

async fn release(
    admin: &Admin,
    mailboxes: Mailboxes,
    agent: &MacroUserIdStr<'static>,
) -> Result<(), rootcause::Report> {
    let Some(mailbox) = admin.recorded(agent).await? else {
        println!(
            "this environment has no mailbox for {}: nothing to release",
            agent.as_ref()
        );
        return Ok(());
    };
    // A seated agent's mailbox would be made again by the next reconcile
    // round: remove the agent instead.
    match mailboxes.setup(agent).await {
        Err(AgentMailboxError::NotAnAgent) => {}
        Ok(_) => {
            return Err(rootcause::report!(
                "{} is still a seated agent teammate: its mailbox would be made again; remove the agent instead",
                agent.as_ref()
            ));
        }
        Err(error) => return Err(error.into()),
    }
    confirm::typed(
        &format!(
            "Delete {}'s mailbox {} and all its mail",
            agent.as_ref(),
            mailbox.0
        ),
        agent.as_ref(),
    )?;
    mailboxes.release(agent).await?;
    println!("released {}", mailbox.0);
    Ok(())
}
