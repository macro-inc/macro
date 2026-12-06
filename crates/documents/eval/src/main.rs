//! `presentation_eval`: run AI presentation-edit cases, replay goldens, or
//! print a deck as `ReadPresentation` describes it (for writing cases).

use ai_toolset::{AsyncTool, RequestContext, ServiceContext};
use clap::{Parser, Subcommand};
use documents::inbound::toolset::ReadPresentation;
use presentation_eval::cases::{DeckSource, LoadError, load_suite, suite_paths};
use presentation_eval::host::{DECK_ID, EvalHost};
use presentation_eval::replay::{read_golden, replay};
use presentation_eval::run::{RunOptions, run_cases};
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Evaluate AI presentation edits")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print a deck as ReadPresentation describes it.
    Describe {
        /// Corpus path (`generated/...`) or `local/<file>`.
        deck: String,
        /// 1-based slides.
        #[arg(long, value_delimiter = ',')]
        slides: Option<Vec<u32>>,
    },
    /// Replay the committed goldens through the tools, with no model.
    Replay,
    /// Run cases against a model.
    Run(RunOptions),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Describe { deck, slides } => describe(&deck, slides).await,
        Command::Replay => replay_all().await,
        Command::Run(options) => run_cases(options).await,
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e:#}");
            ExitCode::from(2)
        }
    }
}

async fn describe(deck: &str, slides: Option<Vec<u32>>) -> anyhow::Result<bool> {
    let bytes = DeckSource::from_env().read(deck)?;
    let host = EvalHost::with_deck(bytes);
    let tool = ReadPresentation {
        document_id: DECK_ID.to_owned(),
        slides,
    };
    let out = tool
        .call(ServiceContext(host), RequestContext::new(EvalHost::user()))
        .await
        .map_err(|e| e.internal_error)?;
    println!("{}", out.content);
    Ok(true)
}

async fn replay_all() -> anyhow::Result<bool> {
    let decks = DeckSource::from_env();
    let mut ok = true;
    for path in suite_paths()? {
        for case in load_suite(&path)?.cases {
            let Some(golden) = read_golden(&case)? else {
                continue;
            };
            let deck = match decks.read(&case.deck) {
                Ok(deck) => deck,
                Err(LoadError::NoLocalDecks(_)) => {
                    println!("skip {} (no PRESENTATION_EVAL_LOCAL_DECKS)", case.id);
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let results = replay(&case, &golden, deck).await?;
            let failed: Vec<_> = results.iter().filter(|r| !r.passed).collect();
            println!(
                "{} {}",
                if failed.is_empty() { "pass" } else { "FAIL" },
                case.id
            );
            for r in failed {
                println!("    {}: {}", r.kind, r.detail);
                ok = false;
            }
        }
    }
    Ok(ok)
}
