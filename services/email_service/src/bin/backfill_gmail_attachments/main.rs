//! Operator CLI for planning and backfilling pending Gmail document email attachments to DSS.
//!
//! Runs in read-only dry-run mode by default (`default_transaction_read_only=on`), querying
//! PostgreSQL for candidate document attachments per user with zero FusionAuth, Gmail, or DSS
//! network calls and zero database writes. Pass `--execute` to download from Gmail and upload
//! documents to Document Storage Service (DSS).

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::process::ExitCode;

use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    AttachmentBackfillStore, BackfillMode, BackfillRequest, ConfigError, DssAttachmentUploader,
    GmailAttachmentSource, InternalAuthKey, Outcome, TargetRefusal, UploadConcurrency,
    ValidatedDssUrl, ValidatedPostgresTarget, parse_postgres_url, resolve_dss_url,
    resolve_fusionauth_base_url, resolve_macro_ids, resolve_upload_concurrency, run_dry_run,
    run_execute, validate_ambient_environment, validate_fusionauth_api_key,
    validate_fusionauth_identity_provider_id, validate_gmail_client_id,
    validate_gmail_client_secret, validate_internal_auth_key, validate_process_overrides,
};
use crate::inbound::{Cli, ConfirmationTarget, confirm_execute, write_report};
use crate::outbound::{
    GmailAuthConfig, HttpDssAttachmentUploader, HttpGmailAttachmentSource,
    PgAttachmentBackfillStore, RawEnvConfig,
};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ExecutePorts<'a, S, G, U> {
    store: &'a S,
    gmail: &'a G,
    dss: &'a U,
}

struct ExecuteConfig {
    internal_auth_key: InternalAuthKey,
    gmail_auth: GmailAuthConfig,
}

struct ResolvedConfig {
    environment: Environment,
    mode: BackfillMode,
    postgres: ValidatedPostgresTarget,
    dss_url: ValidatedDssUrl,
    fusionauth_base_url_display: Option<String>,
    macro_ids: Vec<MacroUserIdStr<'static>>,
    upload_concurrency: UploadConcurrency,
    execute: Option<ExecuteConfig>,
}

enum StartupDecision {
    Ready(Box<ResolvedConfig>),
    Refused(TargetRefusal),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            write_stderr_line(&format!(
                "backfill_gmail_attachments failed: {}",
                error.format_current_context()
            ));
            Outcome::OperationalFailure.into()
        }
    }
}

async fn run(cli: Cli) -> Result<Outcome, Report> {
    let stdin_is_terminal = io::stdin().is_terminal();
    let stderr_is_terminal = io::stderr().is_terminal();

    let resolved = match resolve_startup_config(&cli, stdin_is_terminal, stderr_is_terminal)? {
        StartupDecision::Ready(config) => config,
        StartupDecision::Refused(refusal) => {
            write_stderr_line(&format!("Refused: {refusal}"));
            return Ok(Outcome::Refused);
        }
    };

    let request = BackfillRequest {
        environment: resolved.environment,
        mode: resolved.mode,
        database: resolved.postgres.sanitized_display(),
        dss_url: resolved.dss_url.as_str().to_owned(),
        fusionauth_base_url: resolved.fusionauth_base_url_display.clone(),
        upload_concurrency: resolved.upload_concurrency,
    };

    match resolved.mode {
        BackfillMode::DryRun => {
            let store = PgAttachmentBackfillStore::connect(
                &resolved.postgres,
                resolved.upload_concurrency,
                BackfillMode::DryRun,
            )
            .await?;

            let mut cli_io = CliIo {
                stdin_is_terminal,
                stderr_is_terminal,
                input: BufReader::new(io::stdin()),
                stdout: io::stdout(),
                diagnostics: io::stderr(),
            };

            run_dry_run_with_io(&cli, request, resolved.macro_ids, &store, &mut cli_io).await
        }
        BackfillMode::Execute => {
            let execute_config = resolved
                .execute
                .ok_or_else(|| report!("missing validated execute configuration"))?;

            // Confirm interactive writes BEFORE opening live DB, FusionAuth, Gmail, or DSS clients.
            if cli.needs_confirmation() {
                let target = ConfirmationTarget {
                    environment: resolved.environment,
                    database: &request.database,
                    dss_url: &request.dss_url,
                    fusionauth_base_url: execute_config.gmail_auth.fusionauth_base_url.as_str(),
                    macro_ids: &resolved.macro_ids,
                    upload_concurrency: resolved.upload_concurrency,
                };
                let approved = confirm_execute(BufReader::new(io::stdin()), io::stderr(), &target)
                    .map_err(|err| report!("failed to read confirmation input: {err}"))?;

                if !approved {
                    write_stderr_line(&format!("Refused: {}", TargetRefusal::ConfirmationDeclined));
                    return Ok(Outcome::Refused);
                }
            }

            let dss = HttpDssAttachmentUploader::new(
                resolved.environment,
                resolved.dss_url,
                execute_config.internal_auth_key,
            )?;
            let gmail =
                HttpGmailAttachmentSource::new(resolved.environment, execute_config.gmail_auth)?;
            let store = PgAttachmentBackfillStore::connect(
                &resolved.postgres,
                resolved.upload_concurrency,
                BackfillMode::Execute,
            )
            .await?;

            // Do not hold stdio locks across `.await` points or tracing calls.
            let mut cli_io = CliIo {
                stdin_is_terminal,
                stderr_is_terminal,
                input: BufReader::new(io::stdin()),
                stdout: io::stdout(),
                diagnostics: io::stderr(),
            };

            let ports = ExecutePorts {
                store: &store,
                gmail: &gmail,
                dss: &dss,
            };

            run_execute_with_io(&cli, request, resolved.macro_ids, ports, false, &mut cli_io).await
        }
    }
}

fn resolve_startup_config(
    cli: &Cli,
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
) -> Result<StartupDecision, Report> {
    let environment = Environment::from(cli.env);
    let mode = cli.mode();

    if let Err(refusal) = validate_process_overrides(std::env::vars_os().map(|(key, _)| key)) {
        return Ok(StartupDecision::Refused(refusal));
    }

    let raw_env = match RawEnvConfig::load_from_env() {
        Ok(env) => env,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    if let Err(refusal) = validate_ambient_environment(environment, raw_env.environment.as_deref())
    {
        return Ok(StartupDecision::Refused(refusal));
    }

    let dss_url = match resolve_dss_url(
        environment,
        cli.dss_url.as_deref(),
        raw_env.dss_url.as_deref(),
        raw_env.override_dss_url.as_deref(),
    ) {
        Ok(url) => url,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let fusionauth_base_url = match resolve_fusionauth_base_url(
        environment,
        cli.fusionauth_base_url.as_deref(),
        raw_env.fusionauth_base_url.as_deref(),
    ) {
        Ok(url) => url,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let postgres = match raw_env.database_url.as_deref() {
        Some(raw_db_url) => match parse_postgres_url(environment, raw_db_url) {
            Ok(target) => Some(target),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let internal_auth_key = match raw_env.internal_auth_key.as_deref() {
        Some(raw_key) => match validate_internal_auth_key(raw_key) {
            Ok(key) => Some(key),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let fusionauth_api_key = match raw_env.fusionauth_api_key.as_deref() {
        Some(raw_key) => match validate_fusionauth_api_key(raw_key) {
            Ok(key) => Some(key),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let fusionauth_identity_provider_id = match raw_env.fusionauth_identity_provider_id.as_deref() {
        Some(raw_id) => match validate_fusionauth_identity_provider_id(raw_id) {
            Ok(id) => Some(id),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let gmail_client_id = match raw_env.gmail_client_id.as_deref() {
        Some(raw_id) => match validate_gmail_client_id(raw_id) {
            Ok(id) => Some(id),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let gmail_client_secret = match raw_env.gmail_client_secret.as_deref() {
        Some(raw_secret) => match validate_gmail_client_secret(raw_secret) {
            Ok(secret) => Some(secret),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyExecuteRequiresYes,
        ));
    }

    let macro_ids = resolve_macro_ids(&cli.macro_ids, raw_env.macro_ids.as_deref())
        .map_err(|err| Report::new(err).into_dynamic())?;

    let upload_concurrency = resolve_upload_concurrency(
        cli.upload_concurrency,
        raw_env.upload_concurrency.as_deref(),
    )
    .map_err(|err| Report::new(err).into_dynamic())?;

    let postgres =
        postgres.ok_or_else(|| Report::new(ConfigError::MissingDatabaseUrl).into_dynamic())?;

    let fusionauth_base_url_display = fusionauth_base_url
        .as_ref()
        .map(|url| url.as_str().to_owned());

    let execute = match mode {
        BackfillMode::DryRun => None,
        BackfillMode::Execute => {
            let internal_auth_key = internal_auth_key
                .ok_or_else(|| Report::new(ConfigError::MissingInternalAuthKey).into_dynamic())?;
            let fusionauth_base_url = fusionauth_base_url
                .ok_or_else(|| Report::new(ConfigError::MissingFusionauthBaseUrl).into_dynamic())?;
            let fusionauth_api_key = fusionauth_api_key
                .ok_or_else(|| Report::new(ConfigError::MissingFusionauthApiKey).into_dynamic())?;
            let fusionauth_identity_provider_id =
                fusionauth_identity_provider_id.ok_or_else(|| {
                    Report::new(ConfigError::MissingFusionauthIdentityProviderId).into_dynamic()
                })?;
            let gmail_client_id = gmail_client_id
                .ok_or_else(|| Report::new(ConfigError::MissingGmailClientId).into_dynamic())?;
            let gmail_client_secret = gmail_client_secret
                .ok_or_else(|| Report::new(ConfigError::MissingGmailClientSecret).into_dynamic())?;

            Some(ExecuteConfig {
                internal_auth_key,
                gmail_auth: GmailAuthConfig {
                    fusionauth_base_url,
                    fusionauth_api_key,
                    fusionauth_identity_provider_id,
                    gmail_client_id,
                    gmail_client_secret,
                },
            })
        }
    };

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        mode,
        postgres,
        dss_url,
        fusionauth_base_url_display,
        macro_ids,
        upload_concurrency,
        execute,
    })))
}

async fn run_dry_run_with_io<S, R, W, E>(
    cli: &Cli,
    request: BackfillRequest,
    macro_ids: Vec<MacroUserIdStr<'static>>,
    store: &S,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: AttachmentBackfillStore,
    R: BufRead,
    W: Write,
    E: Write,
{
    let report = run_dry_run(store, request, macro_ids).await;
    write_report(&mut cli_io.stdout, cli.json, &report)?;

    if report.failed_users > 0 {
        writeln!(
            cli_io.diagnostics,
            "{} user(s) failed during dry-run planning; inspect the stdout report for details",
            report.failed_users
        )
        .map_err(|err| report!("failed to write diagnostics: {err}"))?;
        cli_io
            .diagnostics
            .flush()
            .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
    }

    Ok(report.outcome())
}

async fn run_execute_with_io<S, G, U, R, W, E>(
    cli: &Cli,
    request: BackfillRequest,
    macro_ids: Vec<MacroUserIdStr<'static>>,
    ports: ExecutePorts<'_, S, G, U>,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: AttachmentBackfillStore,
    G: GmailAttachmentSource,
    U: DssAttachmentUploader,
    R: BufRead,
    W: Write,
    E: Write,
{
    if prompt_before_run {
        if !cli.can_confirm(cli_io.stdin_is_terminal, cli_io.stderr_is_terminal) {
            writeln!(
                cli_io.diagnostics,
                "Refused: {}",
                TargetRefusal::NonTtyExecuteRequiresYes
            )
            .map_err(|err| report!("failed to write diagnostics: {err}"))?;
            cli_io
                .diagnostics
                .flush()
                .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
            return Ok(Outcome::Refused);
        }

        if cli.needs_confirmation() {
            let fusionauth_url = request
                .fusionauth_base_url
                .as_deref()
                .unwrap_or("(not configured)");
            let target = ConfirmationTarget {
                environment: request.environment,
                database: &request.database,
                dss_url: &request.dss_url,
                fusionauth_base_url: fusionauth_url,
                macro_ids: &macro_ids,
                upload_concurrency: request.upload_concurrency,
            };
            let approved = confirm_execute(&mut cli_io.input, &mut cli_io.diagnostics, &target)
                .map_err(|err| report!("failed to read confirmation input: {err}"))?;

            if !approved {
                writeln!(
                    cli_io.diagnostics,
                    "Refused: {}",
                    TargetRefusal::ConfirmationDeclined
                )
                .map_err(|err| report!("failed to write diagnostics: {err}"))?;
                cli_io
                    .diagnostics
                    .flush()
                    .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
                return Ok(Outcome::Refused);
            }
        }
    }

    let report = run_execute(ports.store, ports.gmail, ports.dss, request, macro_ids).await;
    write_report(&mut cli_io.stdout, cli.json, &report)?;

    if report.failed_users > 0 || report.total_failed_attachments > 0 {
        writeln!(
            cli_io.diagnostics,
            "{} user(s) and {} attachment(s) failed; inspect the stdout report and rerun with --macro-id to retry",
            report.failed_users, report.total_failed_attachments
        )
        .map_err(|err| report!("failed to write diagnostics: {err}"))?;
        cli_io
            .diagnostics
            .flush()
            .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
    }

    Ok(report.outcome())
}

fn write_stderr_line(message: &str) {
    let mut stderr = io::stderr();
    let _ = writeln!(stderr, "{message}");
    let _ = stderr.flush();
}
