//! Register the account-wide deadsimple.email webhook that tells email_service
//! mail arrived in an agent's mailbox, for one environment. Part of setting
//! up an environment, like its Doppler secrets: the webhook always delivers.
//!
//! Run through `tooling/scripts/register-deadsimple-webhook.sh <dev|prod>`,
//! which supplies that environment's `DEADSIMPLE_API_KEY` from Doppler. A new
//! webhook's signing secret is printed once: put it in Doppler as
//! `DEADSIMPLE_WEBHOOK_SECRET` for email-service in the same environment.
//! Running it again reports the registered webhook, and turns its deliveries
//! back on if the provider turned them off after failures in a row.

use agent_mailbox::inbound::webhook::WEBHOOK_PATH;
use agent_mailbox::outbound::deadsimple::webhooks::MESSAGE_RECEIVED;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use clap::Parser;
use macro_service_urls::macro_env::Environment;
use macro_service_urls::{DeadSimpleApiUrl, EmailServiceUrl};

#[derive(Parser)]
#[command(about = "Register the deadsimple.email message.received webhook for one environment")]
struct Arguments {
    /// `dev` or `prod`: whose email_service receives it.
    #[arg(long)]
    environment: Environment,
    /// The provider key of that environment's account.
    #[arg(long, env = "DEADSIMPLE_API_KEY", hide_env_values = true)]
    api_key: String,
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

    let Some(webhook) = existing else {
        let created = provider
            .create_mail_received_webhook(&url)
            .await
            .map_err(|error| rootcause::report!("could not create the webhook: {error}"))?;
        println!("registered {} -> {url}", created.webhook_id);
        println!(
            "Put this in Doppler email-service ({:?}) as DEADSIMPLE_WEBHOOK_SECRET; it is not shown again:",
            arguments.environment
        );
        println!("{}", created.secret);
        return Ok(());
    };

    let covers = webhook.inbox_ids.is_empty()
        && webhook.events.iter().any(|event| event == MESSAGE_RECEIVED);
    if !covers {
        return Err(rootcause::report!(
            "{} -> {url} is not an account-wide message.received webhook: delete it in the provider and run again",
            webhook.webhook_id
        ));
    }
    if !webhook.is_active {
        provider
            .reactivate_webhook(&webhook.webhook_id)
            .await
            .map_err(|error| rootcause::report!("could not turn the webhook back on: {error}"))?;
        println!("turned deliveries back on");
    }
    println!("registered {} -> {url}", webhook.webhook_id);
    Ok(())
}
