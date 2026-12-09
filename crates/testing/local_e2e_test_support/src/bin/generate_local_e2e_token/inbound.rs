#[cfg(test)]
mod test;

use std::{io::Write, num::NonZeroUsize, process::ExitCode};

use clap::Parser;
use macro_user_id::{email::EmailStr, user_id::MacroUserIdStr};

use crate::core::{LocalTokenProvider, TokenRequest, generate_token};

#[derive(Debug, Parser)]
#[command(
    name = "generate_local_e2e_token",
    about = "Generate a local E2E Macro API JWT using the local test stack configuration"
)]
pub(crate) struct Cli {
    /// Email used to select a seeded local E2E user or derive a fallback Macro user ID.
    #[arg(long, value_parser = parse_email)]
    email: Option<String>,

    /// Explicit Macro user ID claim, e.g. macro|e2e@macro.local.
    #[arg(long, value_parser = parse_macro_user_id)]
    macro_user_id: Option<MacroUserIdStr<'static>>,

    /// Explicit FusionAuth user ID claim.
    #[arg(long, value_parser = parse_non_empty)]
    fusion_user_id: Option<String>,

    /// Token lifetime in seconds (positive integer).
    #[arg(long)]
    expiry_seconds: Option<NonZeroUsize>,

    /// Optional organization ID claim.
    #[arg(long, allow_negative_numbers = true)]
    organization_id: Option<i32>,

    /// Explicit JWT issuer claim (defaults to MACRO_API_TOKEN_ISSUER or "local").
    #[arg(long, value_parser = parse_non_empty)]
    issuer: Option<String>,
}

fn parse_non_empty(value: &str) -> Result<String, &'static str> {
    if value.trim().is_empty() {
        return Err("value must not be empty");
    }

    Ok(value.to_owned())
}

fn parse_email(value: &str) -> Result<String, &'static str> {
    let email = EmailStr::try_from(value.to_owned())
        .map_err(|_| "expected an email address like e2e@macro.local")?;

    Ok(String::from(email))
}

fn parse_macro_user_id(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned())
        .map_err(|_| "expected a Macro user ID in the form macro|<email>")
}

impl From<Cli> for TokenRequest {
    fn from(cli: Cli) -> Self {
        Self {
            email: cli.email,
            macro_user_id: cli.macro_user_id,
            fusion_user_id: cli.fusion_user_id,
            expiry_seconds: cli.expiry_seconds,
            organization_id: cli.organization_id,
            issuer: cli.issuer,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
        }
    }
}

pub(crate) fn execute(
    cli: Cli,
    provider: &impl LocalTokenProvider,
    mut stdout: impl Write,
    mut stderr: impl Write,
) -> Outcome {
    match generate_token(cli.into(), provider) {
        Ok(token) => match writeln!(stdout, "{token}").and_then(|()| stdout.flush()) {
            Ok(()) => Outcome::Success,
            Err(error) => {
                let _ = writeln!(stderr, "failed to write token to stdout: {error}");
                Outcome::Failed
            }
        },
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            Outcome::Failed
        }
    }
}
