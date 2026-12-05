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

/// The analysis as batch mode writes it.
fn analysis_json(analysis: &agent_language::Analysis) -> serde_json::Value {
    let sites: Vec<serde_json::Value> = analysis
        .calls
        .iter()
        .map(|site| serde_json::json!({ "key": site.key, "line": site.line, "col": site.col }))
        .collect();

    serde_json::json!({
        "methods": analysis.methods,
        "module": analysis.module_functions,
        "free": analysis.free,
        "sites": sites,
    })
}

/// Parses (and with a table, analyzes) one program into its batch result.
fn check(id: String, src: &str, table: Option<&agent_language::KindTable>) -> Output {
    let module = match agent_language::parse(src) {
        Ok(module) => module,
        Err(diagnostics) => {
            return Output {
                id,
                accepted: false,
                codes: diagnostics.iter().map(|d| d.code).collect(),
                tree: None,
                analysis: None,
            };
        }
    };

    let tree = Some(agent_language::ts_tree::print_module(&module));
    let Some(table) = table else {
        return Output {
            id,
            accepted: true,
            codes: Vec::new(),
            tree,
            analysis: None,
        };
    };

    match agent_language::analyze_module(&module, src, table).into_result() {
        Ok(analysis) => Output {
            id,
            accepted: true,
            codes: Vec::new(),
            tree,
            analysis: Some(analysis_json(&analysis)),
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

/// Loads the kind table named by `--table`.
fn load_table(path: &PathBuf) -> Result<agent_language::KindTable, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    agent_language::KindTable::from_json(&text)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The report of an accepted program, for a person.
fn print_report(analysis: &agent_language::Analysis) {
    println!("accepted");
    for site in &analysis.calls {
        let hint = site
            .hint
            .map(|hint| format!(" ({hint})"))
            .unwrap_or_default();
        let kind = match site.kind {
            agent_language::SiteKind::Request => "calls",
            agent_language::SiteKind::Free => "free ",
        };
        println!("{kind} {}{hint} at {}:{}", site.key, site.line, site.col);
    }
    for name in &analysis.module_functions {
        println!("module {name}");
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let table = match args.table.as_ref().map(load_table).transpose() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };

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
                Ok(input) => check(input.id, &input.src, table.as_ref()),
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
    let result = match &table {
        Some(table) => agent_language::analyze(&src, table).map(|analysis| {
            print_report(&analysis);
        }),
        None => agent_language::parse(&src).map(|module| {
            println!("accepted");
            println!("{}", agent_language::ts_tree::print_module(&module));
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                print!("{}", diagnostic.render(&src));
            }
            ExitCode::from(1)
        }
    }
}
