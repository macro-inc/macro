//! Eval cases: a deck, an instruction, and what the edited deck must satisfy.

use crate::checks::Check;
use pptx_engine::font::FontDb;
use pptx_engine::{EditOp, Presentation};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod test;

/// The deck name for a new presentation: the one empty Title Slide
/// CreateDocument stores (the same `blank_deck` it calls).
pub const BLANK: &str = "blank";

/// One case: the model gets `instruction` about the deck at `deck`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Unique id, `suite/name`.
    pub id: String,
    /// The deck, relative to the corpus (`generated/...`, `wild/...`), or to
    /// `PRESENTATION_EVAL_LOCAL_DECKS` for a local case.
    pub deck: String,
    /// What the user asks for.
    pub instruction: String,
    /// What the edited deck must satisfy; the case passes when all do.
    pub checks: Vec<Check>,
    /// Grouping for reports.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Most tool calls the model may make.
    #[serde(default)]
    pub budget: Budget,
    /// Edits applied to the deck before the run, to plant content (such as
    /// text that tries to give the assistant instructions) without
    /// committing another deck.
    #[serde(default)]
    pub setup: Vec<EditOp>,
}

/// Limits on one run of a case.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    /// Most tool calls.
    pub max_tool_calls: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Self { max_tool_calls: 12 }
    }
}

/// A suite file: its cases, in order.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    /// The cases.
    pub cases: Vec<Case>,
}

/// Where decks come from.
#[derive(Clone, Debug)]
pub struct DeckSource {
    /// The pptx_engine corpus (`crates/engines/pptx/pptx_engine/tests/corpus`).
    pub corpus: PathBuf,
    /// Decks that are not in the repository, when configured.
    pub local: Option<PathBuf>,
}

/// Why a case or suite could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The file could not be read.
    #[error("reading {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: std::io::Error,
    },
    /// The file is not a valid suite.
    #[error("parsing {path}: {source}")]
    Parse {
        /// The file.
        path: PathBuf,
        /// The failure.
        source: serde_json::Error,
    },
    /// A case's setup edits failed.
    #[error("{case}: setup failed: {message}")]
    Setup {
        /// The case.
        case: String,
        /// The engine's message.
        message: String,
    },
    /// A local case ran without `PRESENTATION_EVAL_LOCAL_DECKS`.
    #[error("{0} needs PRESENTATION_EVAL_LOCAL_DECKS")]
    NoLocalDecks(String),
}

impl DeckSource {
    /// The corpus next to this crate, and local decks from
    /// `PRESENTATION_EVAL_LOCAL_DECKS` when it is set.
    pub fn from_env() -> Self {
        Self {
            corpus: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../engines/pptx/pptx_engine/tests/corpus"),
            local: std::env::var_os("PRESENTATION_EVAL_LOCAL_DECKS").map(PathBuf::from),
        }
    }

    /// The bytes of a case's deck (`local/` names a local deck; [`BLANK`]
    /// is the deck CreateDocument makes for a new presentation).
    pub fn read(&self, deck: &str) -> Result<Vec<u8>, LoadError> {
        if deck == BLANK {
            return pptx_engine::blank::blank_deck().map_err(|e| LoadError::Setup {
                case: deck.to_owned(),
                message: e.to_string(),
            });
        }
        let path = match deck.strip_prefix("local/") {
            Some(name) => self
                .local
                .as_ref()
                .ok_or_else(|| LoadError::NoLocalDecks(deck.to_owned()))?
                .join(name),
            None => self.corpus.join(deck),
        };
        std::fs::read(&path).map_err(|source| LoadError::Read { path, source })
    }
}

impl DeckSource {
    /// A case's deck as the model sees it: read, then its setup applied.
    pub fn read_case(&self, case: &Case) -> Result<Vec<u8>, LoadError> {
        let deck = self.read(&case.deck)?;
        if case.setup.is_empty() {
            return Ok(deck);
        }
        let setup = |message: String| LoadError::Setup {
            case: case.id.clone(),
            message,
        };
        let mut pres = Presentation::open(deck).map_err(|e| setup(e.to_string()))?;
        pres.apply(&case.setup, FontDb::global())
            .map_err(|e| setup(e.to_string()))?;
        pres.save().map_err(|e| setup(e.to_string()))
    }
}

/// Loads a suite file.
pub fn load_suite(path: &Path) -> Result<Suite, LoadError> {
    let text = std::fs::read_to_string(path).map_err(|source| LoadError::Read {
        path: path.to_owned(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|source| LoadError::Parse {
        path: path.to_owned(),
        source,
    })
}

/// The committed suites, `cases/*.json`, by file name.
pub fn suite_paths() -> Result<Vec<PathBuf>, LoadError> {
    json_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("cases"))
}

/// The held-out suites, `cases/heldout/*.json`: cases nothing is tuned
/// against, run only with `--heldout` and never given goldens.
pub fn heldout_suite_paths() -> Result<Vec<PathBuf>, LoadError> {
    json_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("cases/heldout"))
}

fn json_files(dir: &Path) -> Result<Vec<PathBuf>, LoadError> {
    let entries = std::fs::read_dir(dir).map_err(|source| LoadError::Read {
        path: dir.to_owned(),
        source,
    })?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    Ok(paths)
}
