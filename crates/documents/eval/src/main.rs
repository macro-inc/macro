//! `presentation_eval`: run AI presentation-edit cases, replay goldens, or
//! print a deck as `Presentation.describe()` reads it (for writing cases).

use clap::{Parser, Subcommand};
use entity_access::domain::models::ViewAccessLevel;
use presentation_eval::cases::{DeckSource, heldout_suite_paths, load_suite, suite_paths};
use presentation_eval::checks::{Deck, evaluate};
use presentation_eval::host::{DECK_ID, EvalHost};
use presentation_eval::judge::DEFAULT_JUDGE_MODEL;
use presentation_eval::labels::{agreement, write_renders};
use presentation_eval::replay::{Golden, golden_path, replay};
use presentation_eval::run::{RunOptions, run_cases};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Evaluate AI presentation edits")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print a deck as `Presentation.describe()` reads it.
    Describe {
        /// Corpus path (`generated/...`) or `local/<file>`.
        deck: String,
        /// 1-based slides.
        #[arg(long, value_delimiter = ',')]
        slides: Option<Vec<u32>>,
    },
    /// Replay the committed goldens' programs through Code Mode, with no model.
    Replay,
    /// Print the sizes of what every turn sends: the code-mode tool
    /// definitions, system prompt and SDK docs, and each case deck's full
    /// structured read.
    Sizes,
    /// Run cases against a model.
    Run(RunOptions),
    /// Render every slide of a deck file as PNGs (`<n>.png`), to look at a
    /// run's result.
    Render {
        /// The deck file.
        deck: PathBuf,
        /// Directory for the PNGs.
        #[arg(long)]
        out: PathBuf,
    },
    /// Check a saved deck (from `run --out`) against a case's checks, with
    /// no model: for re-checking after a check changes. `reply_says` checks are
    /// left out (they need a model).
    Check {
        /// Case id.
        case: String,
        /// The edited deck.
        deck: PathBuf,
    },
    /// Write the judge's labelled sample as PNGs (changed slides, before and
    /// after), for labelling by eye before the judge runs.
    LabelRenders {
        /// Directory for the PNGs.
        #[arg(long)]
        out: PathBuf,
        /// Only items whose id contains this.
        #[arg(long)]
        only: Option<String>,
    },
    /// Run the render judge over the labelled sample and report agreement.
    JudgeAgreement {
        /// The judge's model.
        #[arg(long, default_value = DEFAULT_JUDGE_MODEL)]
        model: String,
        /// Only items whose id contains this.
        #[arg(long)]
        only: Option<String>,
        /// Write the report (JSON) here.
        #[arg(long)]
        report: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Describe { deck, slides } => describe(&deck, slides).await,
        Command::Replay => replay_all().await,
        Command::Sizes => sizes().await,
        Command::Run(options) => run_cases(options).await,
        Command::Check { case, deck } => check_saved(&case, &deck),
        Command::Render { deck, out } => render_all(&deck, &out),
        Command::LabelRenders { out, only } => write_renders(&out, only.as_deref()).map(|n| {
            eprintln!("wrote {n} slides to {}", out.display());
            true
        }),
        Command::JudgeAgreement {
            model,
            only,
            report,
        } => judge_agreement(&model, only.as_deref(), report).await,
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
    let slides: Option<Vec<usize>> = slides.map(|s| s.into_iter().map(|n| n as usize).collect());
    let content = host
        .presentations
        .read(
            EvalHost::receipt::<ViewAccessLevel>(DECK_ID)?,
            slides.as_deref(),
        )
        .await?;
    println!("{content}");
    Ok(true)
}

async fn replay_all() -> anyhow::Result<bool> {
    let decks = DeckSource::from_env();
    let mut ok = true;
    for path in suite_paths()? {
        for case in load_suite(&path)?.cases {
            let Ok(text) = std::fs::read_to_string(golden_path(&case)) else {
                continue;
            };
            let golden: Golden = serde_json::from_str(&text)?;
            let results = replay(&case, &golden, decks.read_case(&case)?).await?;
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

async fn sizes() -> anyhow::Result<bool> {
    use agent_code_mode::inbound::toolset::{DescribeCodeTools, ExecuteCode, ReadCodeDocs};
    use ai_toolset::schema::generate_validated_input_schema as schema;
    let tools = [
        schema::<ExecuteCode>()?,
        schema::<DescribeCodeTools>()?,
        schema::<ReadCodeDocs>()?,
    ];
    for t in &tools {
        let body = serde_json::to_string(&t.schema)?;
        if let Some(dir) = std::env::var_os("PRESENTATION_EVAL_DUMP_SCHEMAS") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{}.json", t.name)),
                &body,
            )?;
        }
        println!(
            "tool {}: description {} chars, input schema {} chars",
            t.name,
            t.description.len(),
            body.len()
        );
    }
    println!(
        "system prompt: {} chars",
        presentation_eval::run::system_prompt().len()
    );
    let docs = presentation_eval::code::documentation(&EvalHost::user(), "Edit the deck.").await;
    println!("routed SDK docs: {} chars", docs.len());
    let decks = DeckSource::from_env();
    let mut seen = std::collections::BTreeSet::new();
    for path in suite_paths()? {
        for case in load_suite(&path)?.cases {
            if !seen.insert(case.deck.clone()) {
                continue;
            }
            let Ok(bytes) = decks.read_case(&case) else {
                continue;
            };
            let host = EvalHost::with_deck(bytes);
            match host
                .presentations
                .structure(EvalHost::receipt::<ViewAccessLevel>(DECK_ID)?, None)
                .await
            {
                Ok(read) => println!(
                    "deck {}: full structured read {} chars",
                    case.deck,
                    serde_json::to_string(&read)?.len()
                ),
                Err(e) => println!("deck {}: {e:#}", case.deck),
            }
        }
    }
    Ok(true)
}

async fn judge_agreement(
    model: &str,
    only: Option<&str>,
    report: Option<PathBuf>,
) -> anyhow::Result<bool> {
    let result = agreement(model, only).await?;
    if let Some(path) = report {
        std::fs::write(path, serde_json::to_string_pretty(&result)? + "\n")?;
    }
    Ok(true)
}

fn check_saved(id: &str, path: &std::path::Path) -> anyhow::Result<bool> {
    let case = suite_paths()?
        .iter()
        .chain(&heldout_suite_paths()?)
        .map(|p| load_suite(p))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flat_map(|s| s.cases)
        .find(|c| c.id == id)
        .ok_or_else(|| anyhow::anyhow!("no case {id}"))?;
    let before =
        Deck::open(&DeckSource::from_env().read_case(&case)?).map_err(anyhow::Error::msg)?;
    let mut after = Deck::open(&std::fs::read(path)?).map_err(anyhow::Error::msg)?;
    let results = evaluate(&case.checks, &before, &mut after);
    for r in &results {
        eprintln!(
            "{} {}{}",
            if r.passed { "pass" } else { "FAIL" },
            r.kind,
            if r.detail.is_empty() {
                String::new()
            } else {
                format!(": {}", r.detail)
            }
        );
    }
    Ok(results.iter().all(|r| r.passed))
}

fn render_all(deck: &std::path::Path, out: &std::path::Path) -> anyhow::Result<bool> {
    let mut pres = pptx_engine::Presentation::open(std::fs::read(deck)?)?;
    let count = pres.outline()?.slides.len();
    std::fs::create_dir_all(out)?;
    for index in 0..count {
        let png = pres
            .render_slide(index, 960, pptx_engine::font::FontDb::global())?
            .to_png();
        std::fs::write(out.join(format!("{}.png", index + 1)), png)?;
    }
    eprintln!("wrote {count} slides to {}", out.display());
    Ok(true)
}
