//! mj runs a heavy build command exactly as given and records how long it
//! took and what it used. See `AGENTS.md` for how it fits together.

mod core;
mod inbound;
mod outbound;

use std::ffi::OsString;
use std::process::ExitCode;

use clap::Parser;

use crate::inbound::cli::Cli;
use crate::inbound::diagnostics;
use crate::inbound::dispatch::{self, Outcome};
use crate::outbound::config::{Settings, env};

fn main() -> ExitCode {
    diagnostics::init();
    let arguments: Vec<OsString> = std::env::args_os().collect();
    let cli = Cli::parse_from(&arguments);
    let settings = Settings::resolve(env);

    let code = match dispatch::run(cli, &arguments[1..], &settings) {
        Outcome::Ran(ending) => ending.exit_code(),
        Outcome::RanInScope(code) => code,
    };
    ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1))
}
