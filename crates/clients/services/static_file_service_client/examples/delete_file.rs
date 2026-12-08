//! Operator CLI example for deleting a single static file by UUID.
//!
//! Targets an explicit deployment (`--env local|dev|prod`), reads the
//! environment's internal API key from a caller-supplied file, refuses ambient
//! endpoint/credential overrides, and requires confirmation (or `--yes`) before
//! reading credentials or issuing the destructive DELETE request.

#[cfg(test)]
#[path = "delete_file/test.rs"]
mod test;

use std::ffi::OsString;
use std::future::Future;
use std::io::{self, BufRead, IsTerminal as _, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::ensure;
use clap::{Parser, ValueEnum};
use macro_env::Environment;
use serde::{Deserialize, Serialize};
use service_urls::StaticFileServiceUrl;
use static_file_service_client::StaticFileServiceClient;
use uuid::Uuid;

const INTERNAL_API_SECRET_KEY_ENV: &str = "INTERNAL_API_SECRET_KEY";
const LOG_SENSITIVE_BODIES_ENV: &str = "LOG_SENSITIVE_BODIES";

/// Delete a static file from the selected static file service environment.
#[derive(Debug, Parser)]
#[command(
    name = "delete_file",
    about = "Delete a static file from the selected static file service environment"
)]
struct Cli {
    /// Target environment to delete from.
    #[arg(long, value_enum)]
    env: Deployment,

    /// File holding the internal API key for the selected environment.
    #[arg(long)]
    internal_api_key_file: PathBuf,

    /// Skip the interactive confirmation prompt for automation.
    #[arg(long)]
    yes: bool,

    /// Emit the deletion result as a single JSON document on stdout.
    #[arg(long)]
    json: bool,

    /// UUID of the static file to delete.
    file_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Deployment {
    Local,
    Dev,
    Prod,
}

impl From<Deployment> for Environment {
    fn from(value: Deployment) -> Self {
        match value {
            Deployment::Local => Self::Local,
            Deployment::Dev => Self::Develop,
            Deployment::Prod => Self::Production,
        }
    }
}

struct Target {
    environment: Environment,
    service_url: StaticFileServiceUrl,
}

impl Target {
    fn new(deployment: Deployment) -> Self {
        let environment = Environment::from(deployment);
        let service_url = StaticFileServiceUrl::default_for_environment(environment);
        Self {
            environment,
            service_url,
        }
    }
}

/// Process exit mapping:
/// - `0`: file deleted
/// - `1`: operational error (key file, network, HTTP error, or I/O failure)
/// - `2`: CLI argument/usage error (handled by clap)
/// - `3`: refused (ambient override, non-interactive without `--yes`, or declined confirmation)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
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

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteFileResult {
    env: String,
    service_url: String,
    file_id: Uuid,
    status: u16,
    deleted: bool,
}

trait DeleteFilePort {
    fn read_internal_api_key(&self, path: &Path) -> anyhow::Result<String>;

    fn delete_file(
        &self,
        service_url: &StaticFileServiceUrl,
        internal_api_key: &str,
        file_id: Uuid,
    ) -> impl Future<Output = anyhow::Result<reqwest::StatusCode>>;
}

struct StaticFileServiceAdapter;

impl DeleteFilePort for StaticFileServiceAdapter {
    fn read_internal_api_key(&self, path: &Path) -> anyhow::Result<String> {
        read_internal_api_key_file(path)
    }

    async fn delete_file(
        &self,
        service_url: &StaticFileServiceUrl,
        internal_api_key: &str,
        file_id: Uuid,
    ) -> anyhow::Result<reqwest::StatusCode> {
        let client = StaticFileServiceClient::try_new_without_redirects(
            internal_api_key.to_owned(),
            service_url.to_string(),
        )?;
        client.delete_file(&file_id.to_string()).await
    }
}

fn read_internal_api_key_file(path: &Path) -> anyhow::Result<String> {
    let raw = std::fs::read_to_string(path).map_err(|error| {
        anyhow::anyhow!(
            "failed to read internal API key file {}: {}",
            path.display(),
            error.kind()
        )
    })?;
    let trimmed = raw.trim();
    ensure!(
        !trimmed.is_empty(),
        "internal API key file {} is empty",
        path.display()
    );
    Ok(trimmed.to_owned())
}

fn check_process_overrides(keys: impl IntoIterator<Item = OsString>) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        if matches!(
            key.as_ref(),
            StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME
                | INTERNAL_API_SECRET_KEY_ENV
                | LOG_SENSITIVE_BODIES_ENV
        ) {
            anyhow::bail!("unset {key} to use the selected deployment's configuration");
        }
    }

    Ok(())
}

fn confirmation_phrase(environment: Environment, file_id: Uuid) -> String {
    match environment {
        Environment::Production => format!("prod delete {file_id}"),
        Environment::Develop | Environment::Local => "y".to_owned(),
    }
}

fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &Target,
    file_id: Uuid,
) -> bool {
    let expected = confirmation_phrase(target.environment, file_id);
    let prompt = (|| -> io::Result<()> {
        writeln!(
            diagnostics,
            "Permanently delete static file {file_id} (metadata and stored objects)."
        )?;
        writeln!(
            diagnostics,
            "Target: {} ({})",
            target.environment, target.service_url
        )?;
        writeln!(diagnostics, "Type '{expected}' to continue:")?;
        diagnostics.flush()
    })();

    let mut answer = String::new();
    prompt.is_ok()
        && input.read_line(&mut answer).is_ok_and(|bytes| bytes > 0)
        && answer.ends_with('\n')
        && answer.trim_end_matches(['\r', '\n']) == expected
}

fn write_result(
    mut output: impl Write,
    json: bool,
    result: &DeleteFileResult,
) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer(&mut output, result)?;
        writeln!(output)?;
    } else {
        writeln!(
            output,
            "Deleted static file {} from {} ({}) [HTTP {}]",
            result.file_id, result.env, result.service_url, result.status
        )?;
    }
    output.flush()?;
    Ok(())
}

async fn run<P: DeleteFilePort>(
    cli: &Cli,
    env_keys: impl IntoIterator<Item = OsString>,
    interactive: bool,
    input: impl BufRead,
    output: impl Write,
    mut diagnostics: impl Write,
    port: &P,
) -> Outcome {
    if let Err(error) = check_process_overrides(env_keys) {
        let _ = writeln!(diagnostics, "Delete refused: {error}");
        return Outcome::Refused;
    }

    let target = Target::new(cli.env);

    // Gate destructive deletes before reading credentials or touching transport.
    if !cli.yes {
        if !interactive {
            let _ = writeln!(
                diagnostics,
                "Delete refused: destructive delete requires an interactive terminal or --yes"
            );
            return Outcome::Refused;
        }

        if !confirm(input, &mut diagnostics, &target, cli.file_id) {
            let _ = writeln!(diagnostics, "Delete refused: confirmation was not received");
            return Outcome::Refused;
        }
    }

    let internal_api_key = match port.read_internal_api_key(&cli.internal_api_key_file) {
        Ok(key) => key,
        Err(error) => {
            let _ = writeln!(diagnostics, "Delete failed: {error:#}");
            return Outcome::Failed;
        }
    };

    let status = match port
        .delete_file(&target.service_url, &internal_api_key, cli.file_id)
        .await
    {
        Ok(status) => status,
        Err(error) => {
            let _ = writeln!(diagnostics, "Delete failed: {error:#}");
            return Outcome::Failed;
        }
    };

    let result = DeleteFileResult {
        env: target.environment.to_string(),
        service_url: target.service_url.to_string(),
        file_id: cli.file_id,
        status: status.as_u16(),
        deleted: true,
    };

    if let Err(error) = write_result(output, cli.json, &result) {
        let _ = writeln!(
            diagnostics,
            "Deleted file, but failed to write output: {error:#}"
        );
        return Outcome::Failed;
    }

    Outcome::Success
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let interactive = io::stdin().is_terminal() && io::stderr().is_terminal();

    let outcome = run(
        &cli,
        std::env::vars_os().map(|(key, _)| key),
        interactive,
        io::BufReader::new(io::stdin()),
        io::stdout(),
        io::stderr(),
        &StaticFileServiceAdapter,
    )
    .await;

    outcome.into()
}
