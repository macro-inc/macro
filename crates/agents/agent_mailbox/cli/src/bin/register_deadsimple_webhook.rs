//! Register the account-wide deadsimple.email webhook that tells email_service
//! mail arrived in an agent's mailbox, for one environment. Part of setting
//! up an environment, like its Doppler secrets: the webhook always delivers.
//!
//! Run through `tooling/scripts/register-deadsimple-webhook.sh <dev|prod>`,
//! which supplies that environment's `DEADSIMPLE_API_KEY` from Doppler. A new
//! webhook's signing secret is printed once: put it in Doppler as
//! `DEADSIMPLE_WEBHOOK_SECRET` for email-service in the same environment.
//! Running it again reports the registered webhook, and turns its deliveries
//! back on if the provider turned them off after failures in a row, as
//! email_service also does at every startup.

use agent_mailbox_inbound::webhook::webhook_url;
use {agent_mailbox_outbound::deadsimple::webhooks::EnsureWebhookError, agent_mailbox_outbound::deadsimple::webhooks::EnsuredWebhook};
use {agent_mailbox_outbound::deadsimple::ApiKey, agent_mailbox_outbound::deadsimple::DeadSimple, agent_mailbox_outbound::deadsimple::MailboxOwner};
use clap::Parser;
use dead_simple_api_url::DeadSimpleApiUrl;
use email_service_url::EmailServiceUrl;
use macro_env::Environment;

#[derive(Parser)]
#[command(about = "Register the deadsimple.email message.received webhook for one environment")]
struct Arguments {
    /// `dev` or `prod`: whose email_service receives it.
    #[arg(long)]
    environment: Environment,
    /// The provider account's key, from that environment's Doppler.
    #[arg(long, env = "DEADSIMPLE_API_KEY", hide_env_values = true)]
    api_key: String,
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let arguments = Arguments::parse();
    let url = webhook_url(EmailServiceUrl::new_for_environment(arguments.environment)?.as_str());
    let provider = DeadSimple::new(
        DeadSimpleApiUrl::new_for_environment(arguments.environment)?.as_str(),
        ApiKey::new(arguments.api_key),
        MailboxOwner::of(arguments.environment),
    )?;

    let ensured = provider.ensure_mail_received_webhook(&url).await;
    match ensured {
        Ok((webhook, ensured)) => {
            if ensured == EnsuredWebhook::TurnedBackOn {
                println!("turned deliveries back on");
            }
            println!("registered {} -> {url}", webhook.webhook_id);
            Ok(())
        }
        Err(EnsureWebhookError::Missing { .. }) => {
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
            Ok(())
        }
        Err(error) => Err(rootcause::report!("{error}")),
    }
}
