//! Composition root for the `generate_keys` operator CLI.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, IsTerminal as _, Write};
use std::process::ExitCode;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::Report;

use crate::core::{
    GeneratedKeyReport, KeyOutputStore, Outcome, Refusal, StoreError, evaluate_preconditions,
    generate_key_bundle,
};
use crate::inbound::{Cli, confirm_generation, write_error, write_refusal, write_report};
use crate::outbound::FsKeyOutputStore;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let interactive = io::stdin().is_terminal() && io::stderr().is_terminal();
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();

    match run_with_io(
        &cli,
        &FsKeyOutputStore,
        interactive,
        stdin.lock(),
        &mut stdout,
        &mut stderr,
    ) {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            let _ = write_error(&mut stderr, &error);
            Outcome::Failed.into()
        }
    }
}

fn run_with_io(
    cli: &Cli,
    store: &impl KeyOutputStore,
    interactive: bool,
    input: impl BufRead,
    mut stdout: impl Write,
    mut stderr: impl Write,
) -> Result<Outcome, Report> {
    let environment = Environment::from(cli.env);

    let inspection = match store.inspect(&cli.output_dir) {
        Ok(inspection) => inspection,
        Err(StoreError::SymlinkTargets(paths)) => {
            let _ = write_refusal(&mut stderr, &Refusal::SymlinkTargets(paths));
            return Ok(Outcome::Refused);
        }
        Err(StoreError::ExistingFiles(paths)) => {
            let _ = write_refusal(&mut stderr, &Refusal::ExistingFiles(paths));
            return Ok(Outcome::Refused);
        }
        Err(StoreError::Io(err)) => return Err(err),
    };

    let plan = match evaluate_preconditions(environment, &cli.output_dir, cli.overwrite, inspection)
    {
        Ok(plan) => plan,
        Err(refusal) => {
            let _ = write_refusal(&mut stderr, &refusal);
            return Ok(Outcome::Refused);
        }
    };

    if let Err(refusal) = confirm_generation(cli.yes, interactive, input, &mut stderr, &plan) {
        let _ = write_refusal(&mut stderr, &refusal);
        return Ok(Outcome::Refused);
    }

    let bundle = generate_key_bundle(environment)?;

    let written_paths = match store.write_bundle(&cli.output_dir, &bundle, cli.overwrite) {
        Ok(paths) => paths,
        Err(StoreError::SymlinkTargets(paths)) => {
            let _ = write_refusal(&mut stderr, &Refusal::SymlinkTargets(paths));
            return Ok(Outcome::Refused);
        }
        Err(StoreError::ExistingFiles(paths)) => {
            let _ = write_refusal(&mut stderr, &Refusal::ExistingFiles(paths));
            return Ok(Outcome::Refused);
        }
        Err(StoreError::Io(err)) => return Err(err),
    };

    let report = GeneratedKeyReport::new(&bundle, written_paths);
    write_report(&mut stdout, cli.json, &report)?;

    Ok(Outcome::Generated)
}
