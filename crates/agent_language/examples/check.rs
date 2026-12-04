//! Command-line front end for the parser (and, with `--table`, the analyzer).
//!
//! `check --batch` reads JSON lines `{"id", "src"}` on stdin and writes one
//! JSON line per input: `{"id", "accepted", "codes", "tree", "analysis"}`.
//! `check FILE` prints the rendered diagnostics, or the tree, for a person.

use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use serde::{Deserialize, Serialize};

/// Checks SDK programs written in the agent language.
#[derive(Parser)]
struct Args {
    /// Read JSON lines `{"id", "src"}` on stdin; write one result line each.
    #[arg(long)]
    batch: bool,
    /// The kind table; runs the analyzer after the parser.
    #[arg(long)]
    table: Option<PathBuf>,
    /// The program to check (without --batch).
    file: Option<PathBuf>,
}

/// One input line of batch mode.
#[derive(Deserialize)]
struct Input {
    id: String,
    src: String,
}

/// One output line of batch mode.
#[derive(Serialize)]
struct Output {
    id: String,
    accepted: bool,
    codes: Vec<agent_language::ErrorCode>,
    tree: Option<String>,
    analysis: Option<serde_json::Value>,
}

/// Parses one program into its batch result.
fn check(id: String, src: &str) -> Output {
    match agent_language::parse(src) {
        Ok(module) => Output {
            id,
            accepted: true,
            codes: Vec::new(),
            tree: Some(agent_language::ts_tree::print_module(&module)),
            analysis: None,
        },
        Err(diagnostics) => Output {
            id,
            accepted: false,
            codes: diagnostics.iter().map(|d| d.code).collect(),
            tree: None,
            analysis: None,
        },
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.table.is_some() {
        eprintln!("--table: the analyzer is not built into this binary yet");
        return ExitCode::from(2);
    }

    if args.batch {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let Ok(line) = line else {
                return ExitCode::from(2);
            };
            if line.trim().is_empty() {
                continue;
            }
            let output = match serde_json::from_str::<Input>(&line) {
                Ok(input) => check(input.id, &input.src),
                Err(error) => {
                    eprintln!("bad input line: {error}");
                    return ExitCode::from(2);
                }
            };
            let Ok(json) = serde_json::to_string(&output) else {
                return ExitCode::from(2);
            };
            if writeln!(stdout, "{json}").is_err() {
                return ExitCode::from(2);
            }
        }
        return ExitCode::SUCCESS;
    }

    let Some(file) = args.file else {
        eprintln!("usage: check --batch [--table T.json] | check FILE [--table T.json]");
        return ExitCode::from(2);
    };
    let src = match std::fs::read_to_string(&file) {
        Ok(src) => src,
        Err(error) => {
            eprintln!("{}: {error}", file.display());
            return ExitCode::from(2);
        }
    };
    match agent_language::parse(&src) {
        Ok(module) => {
            println!("accepted");
            println!("{}", agent_language::ts_tree::print_module(&module));
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                print!("{}", diagnostic.render(&src));
            }
            ExitCode::from(1)
        }
    }
}
