use std::{
    io::{self, BufRead, Write},
    process::ExitCode,
};

use agent_mailbox_inbound::webhook::webhook_url;
use agent_mailbox_outbound::deadsimple::{
    DeadSimple,
    webhooks::{CreateWebhookError, EnsureWebhookError, EnsuredWebhook},
};
use clap::{Parser, ValueEnum};
use macro_env::Environment;
use service_urls::{DeadSimpleApiUrl, EmailServiceUrl};

#[cfg(test)]
mod test;

#[derive(Parser)]
#[command(about = "Register the deadsimple.email message.received webhook for one environment")]
pub(super) struct Cli {
    /// Select the email service and its Doppler credential config.
    #[arg(long, visible_alias = "environment", value_enum)]
    pub(super) env: TargetEnvironment,

    /// Approve the production write without prompting.
    #[arg(long)]
    yes: bool,

    /// Write one JSON result to stdout.
    #[arg(long)]
    pub(super) json: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(super) enum TargetEnvironment {
    Dev,
    Prod,
}

impl From<TargetEnvironment> for Environment {
    fn from(value: TargetEnvironment) -> Self {
        match value {
            TargetEnvironment::Dev => Self::Develop,
            TargetEnvironment::Prod => Self::Production,
        }
    }
}

pub(super) struct Target {
    pub(super) provider: DeadSimpleApiUrl,
    pub(super) webhook: String,
    pub(super) doppler_config: &'static str,
}

impl Target {
    pub(super) fn resolve(
        env: TargetEnvironment,
        email: EmailServiceUrl,
        provider: DeadSimpleApiUrl,
    ) -> Result<Self, &'static str> {
        let environment = env.into();
        let expected_email = EmailServiceUrl::default_for_environment(environment);
        let expected_provider = DeadSimpleApiUrl::default_for_environment(environment);
        if email.as_str() != expected_email.as_str() {
            return Err("Email service URL override does not match the selected environment.");
        }
        if provider.as_str() != expected_provider.as_str() {
            return Err("Provider API URL override does not match the selected environment.");
        }

        let doppler_config = match env {
            TargetEnvironment::Dev => "dev",
            TargetEnvironment::Prod => "prd",
        };
        Ok(Self {
            provider: expected_provider,
            webhook: webhook_url(expected_email.as_str()),
            doppler_config,
        })
    }
}

impl Cli {
    pub(super) fn confirm(
        &self,
        target: &Target,
        interactive: bool,
        input: &mut impl BufRead,
        diagnostic: &mut impl Write,
    ) -> io::Result<bool> {
        if self.env == TargetEnvironment::Dev || self.yes {
            return Ok(true);
        }
        if !interactive {
            return Ok(false);
        }

        write!(
            diagnostic,
            "Register or reactivate the production message.received webhook at {} for {}? [y/N] ",
            target.provider.as_str(),
            target.webhook,
        )?;
        diagnostic.flush()?;

        let mut answer = String::new();
        input.read_line(&mut answer)?;
        Ok(answer.ends_with('\n')
            && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"))
    }
}

pub(super) enum Outcome {
    Success,
    Failed,
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}

pub(super) enum Registration {
    Existing { id: String, ensured: EnsuredWebhook },
    Created { id: String, signing_secret: String },
}

pub(super) async fn register(
    provider: &DeadSimple,
    url: &str,
) -> Result<Registration, &'static str> {
    // Provider errors can contain response-derived data. Report the operation
    // and failure category without forwarding the provider's text.
    match provider.ensure_mail_received_webhook(url).await {
        Ok((webhook, ensured)) => Ok(Registration::Existing {
            id: webhook.webhook_id,
            ensured,
        }),
        Err(EnsureWebhookError::Missing { .. }) => {
            let created = provider.create_mail_received_webhook(url).await.map_err(|error| {
                match error {
                    CreateWebhookError::Provider(_) => "Could not create the webhook.",
                    CreateWebhookError::Undecoded { .. } => {
                        "The create response did not contain a usable webhook ID and signing secret. Check the provider before retrying."
                    }
                }
            })?;
            Ok(Registration::Created {
                id: created.webhook_id,
                signing_secret: created.secret,
            })
        }
        Err(EnsureWebhookError::NotAccountWide { .. }) => {
            Err("The existing webhook is not an account-wide message.received webhook.")
        }
        Err(EnsureWebhookError::Provider(_)) => Err("Could not read or reactivate the webhook."),
    }
}

#[derive(serde::Serialize)]
struct JsonResult<'a> {
    webhook_id: &'a str,
    url: &'a str,
    status: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    signing_secret: Option<&'a str>,
}

impl Registration {
    pub(super) fn render(
        &self,
        json: bool,
        target: &Target,
        result: &mut impl Write,
        diagnostic: &mut impl Write,
    ) -> io::Result<()> {
        let (id, status, signing_secret) = match self {
            Self::Existing { id, ensured } => (id, ensured.as_ref(), None),
            Self::Created { id, signing_secret } => (id, "created", Some(signing_secret.as_str())),
        };

        if json {
            serde_json::to_writer(
                &mut *result,
                &JsonResult {
                    webhook_id: id,
                    url: &target.webhook,
                    status,
                    signing_secret,
                },
            )?;
            writeln!(result)?;
        } else {
            writeln!(result, "registered {id} -> {}", target.webhook)?;
            if let Some(secret) = signing_secret {
                writeln!(result, "{secret}")?;
            }
        }
        result.flush()?;

        match self {
            Self::Existing {
                ensured: EnsuredWebhook::TurnedBackOn,
                ..
            } => {
                writeln!(diagnostic, "Turned deliveries back on.")
            }
            Self::Created { .. } => writeln!(
                diagnostic,
                "Store the one-time signing secret from stdout in Doppler email-service ({}) as DEADSIMPLE_WEBHOOK_SECRET.",
                target.doppler_config
            ),
            Self::Existing { .. } => Ok(()),
        }
    }
}
