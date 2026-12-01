//! Manage the account-wide deadsimple.email webhook that tells email_service
//! mail arrived in an agent's mailbox, for one environment: `register` it
//! (inactive), then `activate` it once email_service serves the route.
//! Registering again reports the existing webhook and leaves it alone.
//!
//! Run through `tooling/scripts/register-deadsimple-webhook.sh <dev|prod>
//! <register|activate|deactivate>`, which supplies that environment's
//! `DEADSIMPLE_API_KEY` from Doppler. The signing secret is printed once: put
//! it in Doppler as `DEADSIMPLE_WEBHOOK_SECRET` for email-service in the same
//! environment.

use agent_mailbox::inbound::webhook::WEBHOOK_PATH;
use agent_mailbox::outbound::deadsimple::webhooks::MESSAGE_RECEIVED;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use clap::Parser;
use macro_service_urls::macro_env::Environment;
use macro_service_urls::{DeadSimpleApiUrl, EmailServiceUrl};

#[derive(Parser)]
#[command(about = "Manage the deadsimple.email message.received webhook for one environment")]
struct Arguments {
    /// `dev` or `prod`: whose email_service receives it.
    #[arg(long)]
    environment: Environment,
    /// The provider key of that environment's account.
    #[arg(long, env = "DEADSIMPLE_API_KEY", hide_env_values = true)]
    api_key: String,
    #[command(subcommand)]
    step: Step,
}

#[derive(clap::Subcommand)]
enum Step {
    /// Create the webhook, inactive, and print its signing secret once.
    /// Inactive, it delivers nothing, so it never fails (and is never
    /// auto-disabled) before email_service serves the route; the mail stays
    /// in the inboxes, where the mailbox backfill indexes it.
    Register,
    /// Start deliveries, once email_service with the route is deployed in
    /// the environment. Also resets the provider's failure count.
    Activate,
    /// Stop deliveries.
    Deactivate,
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let arguments = Arguments::parse();
    let url = format!(
        "{}{WEBHOOK_PATH}",
        EmailServiceUrl::new_for_environment(arguments.environment)?
            .as_str()
            .trim_end_matches('/')
    );
    let provider = DeadSimple::new(
        DeadSimpleApiUrl::new_for_environment(arguments.environment)?.as_str(),
        ApiKey::new(arguments.api_key),
    )?;

    let existing = provider
        .webhooks()
        .await
        .map_err(|error| rootcause::report!("could not list webhooks: {error}"))?
        .into_iter()
        .find(|webhook| webhook.url == url);

    match (arguments.step, existing) {
        (Step::Register, Some(webhook)) => {
            let covers = webhook.inbox_ids.is_empty()
                && webhook.events.iter().any(|event| event == MESSAGE_RECEIVED);
            println!(
                "already registered: {} -> {url} ({}, {})",
                webhook.webhook_id,
                if covers {
                    "message.received for every inbox"
                } else {
                    "NOT account-wide message.received: delete it in the provider and run again"
                },
                if webhook.is_active {
                    "active"
                } else {
                    "inactive"
                }
            );
        }
        (Step::Register, None) => {
            let created = provider
                .create_mail_received_webhook(&url)
                .await
                .map_err(|error| rootcause::report!("could not create the webhook: {error}"))?;
            // The secret is printed even if this fails: it is shown only once.
            let deactivated = provider
                .set_webhook_active(&created.webhook_id, false)
                .await;
            println!("registered {} -> {url}", created.webhook_id);
            match deactivated {
                Ok(()) => println!("inactive until: activate"),
                Err(error) => {
                    println!("STILL ACTIVE (deactivating failed: {error}): run deactivate now")
                }
            }
            println!(
                "Put this in Doppler email-service ({:?}) as DEADSIMPLE_WEBHOOK_SECRET; it is not shown again:",
                arguments.environment
            );
            println!("{}", created.secret);
        }
        (Step::Activate | Step::Deactivate, None) => {
            return Err(rootcause::report!(
                "no webhook to {url}: run register first"
            ));
        }
        (step @ (Step::Activate | Step::Deactivate), Some(webhook)) => {
            let active = matches!(step, Step::Activate);
            provider
                .set_webhook_active(&webhook.webhook_id, active)
                .await
                .map_err(|error| rootcause::report!("could not change the webhook: {error}"))?;
            println!(
                "{} {} -> {url}",
                if active { "activated" } else { "deactivated" },
                webhook.webhook_id
            );
        }
    }
    Ok(())
}
