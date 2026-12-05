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
}

/// The calls of one good run of a case.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Golden {
    /// The model that made them.
    pub model: String,
    /// The calls, in order.
    pub calls: Vec<RecordedCall>,
    /// The model's final reply, kept for cases with `reply_says` checks (which
    /// a replay, having no model, leaves out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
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
    /// A deck could not be opened.
    #[error("{0}")]
    Deck(String),
}

/// Replays `golden` on `deck` and checks the result against `case`.
pub async fn replay(
    case: &Case,
    golden: &Golden,
    deck: Vec<u8>,
) -> Result<Vec<CheckResult>, ReplayError> {
    let host = EvalHost::with_deck(deck.clone());
    for (index, call) in golden.calls.iter().enumerate() {
        if call.tool != "EditPresentation" {
            continue;
        }
        let edit: EditPresentation = serde_json::from_value(call.input.clone())
            .map_err(|source| ReplayError::Parse { index, source })?;
        let req = RequestContext::new(EvalHost::user()).with_genai_telemetry(false);
        edit.call(ServiceContext(host.clone()), req)
            .await
            .map_err(|e| ReplayError::Call {
                index,
                description: e.description,
            })?;
    }
    let before = Deck::open(&deck).map_err(ReplayError::Deck)?;
    let after_bytes = host
        .files
        .latest(DECK_ID)
        .ok_or_else(|| ReplayError::Deck("the deck is gone".to_owned()))?;
    let mut after = Deck::open(&after_bytes).map_err(ReplayError::Deck)?;
    Ok(evaluate(&case.checks, &before, &mut after))
}
