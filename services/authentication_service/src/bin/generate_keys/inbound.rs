//! Typed clap CLI definition, stderr confirmation gate, and stdout/stderr rendering.

#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};

use clap::builder::{OsStringValueParser, TypedValueParser};
use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};

use crate::core::{
    ConfirmationPlan, DEFAULT_OUTPUT_DIR, GeneratedKeyReport, OutputDir, Refusal, key_id,
};

/// Generate RSA-2048 signing keys and JWKS for Macro access tokens.
#[derive(Debug, Parser)]
#[command(
    name = "generate_keys",
    about = "Generate RSA-2048 signing keys and JWKS for Macro access tokens"
)]
pub(crate) struct Cli {
    /// Target deployment environment for the generated key ID (macro_access_token_<env>).
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Directory where private.pem, public.pem, and jwks.json will be written.
    #[arg(
        long,
        value_name = "PATH",
        default_value = DEFAULT_OUTPUT_DIR,
        value_parser = output_dir_parser()
    )]
    pub(crate) output_dir: OutputDir,

    /// Allow replacing existing private.pem, public.pem, or jwks.json files.
    #[arg(long)]
    pub(crate) overwrite: bool,

    /// Bypass interactive stderr confirmation for production keys or overwriting existing files.
    #[arg(long)]
    pub(crate) yes: bool,

    /// Emit generated key metadata and output file paths as a single-line JSON document on stdout.
    #[arg(long)]
    pub(crate) json: bool,
}

/// Closed CLI choice of deployment environments that consume `macro_access_token_<env>` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum TargetEnv {
    Dev,
    Prod,
}

impl From<TargetEnv> for Environment {
    fn from(value: TargetEnv) -> Self {
        match value {
            TargetEnv::Dev => Self::Develop,
            TargetEnv::Prod => Self::Production,
        }
    }
}

fn output_dir_parser() -> impl TypedValueParser<Value = OutputDir> {
    OsStringValueParser::new().try_map(OutputDir::try_from)
}

/// Require explicit operator approval on stderr before generating production
/// signing keys or overwriting existing files.
///
/// Fails closed on non-TTY, EOF, I/O error, or any non-affirmative response
/// unless `yes` is true.
pub(crate) fn confirm_generation(
    yes: bool,
    interactive: bool,
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    plan: &ConfirmationPlan,
) -> Result<(), Refusal> {
    if !plan.is_required() || yes {
        return Ok(());
    }

    let _ = writeln!(
        diagnostics,
        "Target environment: {} (kid: {})",
        plan.environment,
        key_id(plan.environment)
    );
    let _ = writeln!(
        diagnostics,
        "Output directory: {}",
        plan.output_dir.display()
    );

    if matches!(plan.environment, Environment::Production) {
        let _ = writeln!(
            diagnostics,
            "WARNING: This generates production Macro access token signing keys."
        );
    }

    if !plan.existing_files.is_empty() {
        let _ = writeln!(
            diagnostics,
            "WARNING: The following existing file(s) will be overwritten:"
        );
        for path in &plan.existing_files {
            let _ = writeln!(diagnostics, "  - {}", path.display());
        }
    }

    if !interactive {
        let _ = diagnostics.flush();
        return Err(Refusal::NonInteractiveConfirmationRequired {
            environment: plan.environment,
            existing_files: plan.existing_files.clone(),
        });
    }

    if write!(diagnostics, "Proceed? [y/N]: ")
        .and_then(|()| diagnostics.flush())
        .is_err()
    {
        return Err(Refusal::ConfirmationDenied {
            environment: plan.environment,
            existing_files: plan.existing_files.clone(),
        });
    }

    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => {
            return Err(Refusal::ConfirmationDenied {
                environment: plan.environment,
                existing_files: plan.existing_files.clone(),
            });
        }
        Ok(_) => {}
    }

    let trimmed = line.trim_end_matches(['\r', '\n']);
    if trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes") {
        Ok(())
    } else {
        Err(Refusal::ConfirmationDenied {
            environment: plan.environment,
            existing_files: plan.existing_files.clone(),
        })
    }
}

/// Write non-secret generation metadata to stdout in human or single-line JSON format.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &GeneratedKeyReport,
) -> Result<(), Report> {
    if json {
        serde_json::to_writer(&mut output, report)
            .map_err(|err| report!("failed to serialize JSON output: {err}"))?;
        writeln!(output).map_err(|err| report!("failed to write JSON newline: {err}"))?;
        output
            .flush()
            .map_err(|err| report!("failed to flush stdout: {err}"))?;
        return Ok(());
    }

    writeln!(
        output,
        "Generated keys for environment: {}",
        report.environment
    )
    .map_err(|err| report!("failed to write stdout: {err}"))?;
    writeln!(output, "Key ID (kid): {}", report.kid)
        .map_err(|err| report!("failed to write stdout: {err}"))?;
    writeln!(output, "Algorithm: {} ({})", report.alg, report.kty)
        .map_err(|err| report!("failed to write stdout: {err}"))?;
    writeln!(output, "Private key: {}", report.private_key_path.display())
        .map_err(|err| report!("failed to write stdout: {err}"))?;
    writeln!(output, "Public key: {}", report.public_key_path.display())
        .map_err(|err| report!("failed to write stdout: {err}"))?;
    writeln!(output, "JWKS: {}", report.jwks_path.display())
        .map_err(|err| report!("failed to write stdout: {err}"))?;
    output
        .flush()
        .map_err(|err| report!("failed to flush stdout: {err}"))?;
    Ok(())
}

/// Write a refusal message to stderr.
pub(crate) fn write_refusal(mut diagnostics: impl Write, refusal: &Refusal) -> io::Result<()> {
    writeln!(diagnostics, "generate_keys refused: {refusal}")?;
    diagnostics.flush()
}

/// Write an operational failure message to stderr.
pub(crate) fn write_error(mut diagnostics: impl Write, error: &Report) -> io::Result<()> {
    writeln!(diagnostics, "generate_keys failed: {error}")?;
    diagnostics.flush()
}
