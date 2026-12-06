//! Golden replays: the tool calls a model made on a good run, played back
//! through the production tools with no model. They catch engine and tool
//! changes that break edits that used to work, for free.

use crate::cases::Case;
use crate::checks::{CheckResult, Deck, evaluate};
use crate::host::{DECK_ID, EvalHost};
use ai_toolset::{AsyncTool, RequestContext, ServiceContext};
use documents::inbound::toolset::EditPresentation;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod test;

/// One recorded tool call.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RecordedCall {
    /// Tool name.
    pub tool: String,
    /// The arguments the model passed.
    pub input: serde_json::Value,
    /// The call failed in the recorded run, and the model carried on from
    /// that failure (a replay expects it to fail again).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

/// The calls of one good run of a case.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Golden {
    /// The model that made them.
    pub model: String,
    /// The calls, in order.
    pub calls: Vec<RecordedCall>,
}

/// The golden file of a case: `cases/<suite>.golden/<name>.json`.
pub fn golden_path(case: &Case) -> PathBuf {
    let (suite, name) = case
        .id
        .split_once('/')
        .unwrap_or(("cases", case.id.as_str()));
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("cases")
        .join(format!("{suite}.golden"))
        .join(format!("{name}.json"))
}

/// Why a replay could not finish.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    /// A recorded call no longer parses as the tool's input.
    #[error("call {index} no longer parses: {source}")]
    Parse {
        /// 0-based call.
        index: usize,
        /// The failure.
        source: serde_json::Error,
    },
    /// A recorded edit now fails.
    #[error("call {index} failed: {description}")]
    Call {
        /// 0-based call.
        index: usize,
        /// The tool's message.
        description: String,
    },
    /// An edit that failed in the recording now succeeds, so the replay no
    /// longer reaches the deck the recording checked.
    #[error("call {index} failed when recorded but now succeeds")]
    NowSucceeds {
        /// 0-based call.
        index: usize,
    },
    /// The golden file could not be read or parsed.
    #[error("reading {path}: {message}")]
    Golden {
        /// The golden file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// A deck could not be opened.
    #[error("{0}")]
    Deck(String),
}

/// The golden of `case`, or `None` when the case has none yet. Any other
/// failure to read or parse it is an error, so a case never drops out of
/// the replay silently.
pub fn read_golden(case: &Case) -> Result<Option<Golden>, ReplayError> {
    let path = golden_path(case);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(ReplayError::Golden {
                path,
                message: e.to_string(),
            });
        }
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| ReplayError::Golden {
            path,
            message: e.to_string(),
        })
}

/// Replays `golden` on `deck` and checks the result against `case`: the
/// deck checked is the one the last successful edit produced (a `saveAs`
/// copy, or the original).
pub async fn replay(
    case: &Case,
    golden: &Golden,
    deck: Vec<u8>,
) -> Result<Vec<CheckResult>, ReplayError> {
    let host = EvalHost::with_deck(deck.clone());
    let mut output = DECK_ID.to_owned();
    for (index, call) in golden.calls.iter().enumerate() {
        if call.tool != "EditPresentation" {
            continue;
        }
        let edit: EditPresentation = serde_json::from_value(call.input.clone())
            .map_err(|source| ReplayError::Parse { index, source })?;
        let req = RequestContext::new(EvalHost::user()).with_genai_telemetry(false);
        match (
            edit.call(ServiceContext(host.clone()), req).await,
            call.failed,
        ) {
            (Ok(result), false) => output = result.outcome.document_id,
            (Err(_), true) => {}
            (Ok(_), true) => return Err(ReplayError::NowSucceeds { index }),
            (Err(e), false) => {
                return Err(ReplayError::Call {
                    index,
                    description: e.description,
                });
            }
        }
    }
    let before = Deck::open(&deck).map_err(ReplayError::Deck)?;
    let after_bytes = host
        .files
        .latest(&output)
        .ok_or_else(|| ReplayError::Deck(format!("document {output} is gone")))?;
    let mut after = Deck::open(&after_bytes).map_err(ReplayError::Deck)?;
    Ok(evaluate(&case.checks, &before, &mut after))
}
