//! Golden replays: the Code Mode programs a model ran on a good run, run
//! again through the production ExecuteCode tool and the SDK with no model.
//! They catch engine, route and SDK changes that break edits that used to
//! work, for free.

use crate::cases::Case;
use crate::checks::{CheckResult, Deck, evaluate};
use crate::code::CodeMode;
use crate::host::{DECK_ID, EvalHost};
use agent_code_mode::inbound::toolset::ExecuteCode;
use ai_toolset::{AsyncTool, RequestContext, ServiceContext};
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
    /// A recorded program now fails.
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
    /// Code Mode could not start.
    #[error("code mode: {0}")]
    Start(String),
}

/// Replays `golden` on `deck` and checks the result against `case`.
pub async fn replay(
    case: &Case,
    golden: &Golden,
    deck: Vec<u8>,
) -> Result<Vec<CheckResult>, ReplayError> {
    let host = EvalHost::with_deck(deck.clone());
    let start = |e: anyhow::Error| ReplayError::Start(format!("{e:#}"));
    let stub = crate::stub::serve(host.clone()).await.map_err(start)?;
    let code = CodeMode::start(&host, stub).await.map_err(start)?;
    for (index, call) in golden.calls.iter().enumerate() {
        if call.tool != "ExecuteCode" {
            continue;
        }
        let execute: ExecuteCode = serde_json::from_value(call.input.clone())
            .map_err(|source| ReplayError::Parse { index, source })?;
        let req = RequestContext::new(EvalHost::user()).with_genai_telemetry(false);
        let receipt = execute
            .call(ServiceContext(code.context.clone()), req)
            .await
            .map_err(|e| ReplayError::Call {
                index,
                description: e.description,
            })?;
        if let Some(error) = receipt.error {
            return Err(ReplayError::Call {
                index,
                description: error,
            });
        }
    }
    let before = Deck::open(&deck).map_err(ReplayError::Deck)?;
    let after_bytes = host
        .files
        .latest(DECK_ID)
        .ok_or_else(|| ReplayError::Deck("the deck is gone".to_owned()))?;
    let mut after = Deck::open(&after_bytes).map_err(ReplayError::Deck)?;
    Ok(evaluate(&case.checks, &before, &mut after))
}
