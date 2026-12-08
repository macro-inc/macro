#[cfg(test)]
mod test;

use std::{io::Write, process::ExitCode, str::FromStr};

use clap::{Parser, ValueEnum};
use entity_access_core::{
    models::{AccessExplanation, EntityType},
    ports::ExplainAccessService,
};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum TargetEnv {
    Local,
    Dev,
    Prod,
}

impl From<TargetEnv> for Environment {
    fn from(value: TargetEnv) -> Self {
        match value {
            TargetEnv::Local => Self::Local,
            TargetEnv::Dev => Self::Develop,
            TargetEnv::Prod => Self::Production,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum OutputFormat {
    Text,
    Json,
}

#[derive(Clone, Debug, Parser)]
#[command(version, about = "Explain how a user has access to an entity")]
pub(crate) struct Cli {
    /// Target environment (`local`, `dev`, or `prod`).
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Macro user id, for example `macro|alice@example.com`.
    #[arg(long, value_parser = parse_user_id)]
    pub(crate) user: MacroUserIdStr<'static>,

    /// Entity id.
    #[arg(long, value_parser = parse_entity_id)]
    pub(crate) entity_id: String,

    /// Entity type (`document`, `email_thread`, `thread`, …).
    #[arg(long, value_parser = parse_entity_type)]
    pub(crate) entity_type: EntityType,

    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text, conflicts_with = "json")]
    format: OutputFormat,

    /// Print the explanation as JSON (shorthand for `--format json`).
    #[arg(long)]
    json: bool,
}

impl Cli {
    pub(crate) fn output_format(&self) -> OutputFormat {
        if self.json {
            OutputFormat::Json
        } else {
            self.format
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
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

fn parse_user_id(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned())
        .map_err(|_| "expected a Macro user ID, for example `macro|alice@example.com`")
}

fn parse_entity_id(value: &str) -> Result<String, &'static str> {
    if value.trim().is_empty() {
        return Err("entity id must not be empty");
    }
    Ok(value.to_owned())
}

fn parse_entity_type(value: &str) -> Result<EntityType, String> {
    let normalized = if value == "thread" {
        "email_thread"
    } else {
        value
    };
    EntityType::from_str(normalized).map_err(|_| format!("invalid entity type: {value}"))
}

pub(crate) async fn execute<S: ExplainAccessService>(
    cli: &Cli,
    service: &S,
    output: impl Write,
) -> Result<Outcome, Report> {
    let explanation = service
        .explain_access(&cli.user, &cli.entity_id, cli.entity_type)
        .await?;
    write_explanation(output, cli.output_format(), &explanation)?;
    Ok(Outcome::Success)
}

pub(crate) fn write_explanation(
    mut output: impl Write,
    format: OutputFormat,
    explanation: &AccessExplanation,
) -> Result<(), Report> {
    match format {
        OutputFormat::Text => write!(output, "{explanation}")?,
        OutputFormat::Json => {
            serde_json::to_writer_pretty(&mut output, explanation)?;
            writeln!(output)?;
        }
    }
    output.flush()?;
    Ok(())
}
