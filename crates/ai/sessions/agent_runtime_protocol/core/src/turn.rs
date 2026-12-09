//! Optional agent-neutral lifecycle facts for reconstructed conversation turns.
use agent_client_protocol::JsonRpcNotification;
use agent_client_protocol::schema::v1::SessionId;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod test;

/// A turn failure the person who prompted can act on, in their terms.
///
/// A runtime attaches this to the `session/prompt` error as its `data`; the
/// fold reads it back onto the failed turn's stop reason. It exists so a
/// billing wall or a disconnected integration renders as an instruction with
/// somewhere to go, not as the runtime's error text - and so the runtime's
/// error text, which for a report includes source locations, never has to
/// double as the thing a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FailureNotice {
    /// Which class of failure, for readers that treat one specially.
    pub kind: FailureNoticeKind,
    /// One short line naming what happened.
    pub title: String,
    /// What it means and what to do, in plain language.
    pub body: String,
    /// Where acting on it happens, when that is somewhere else.
    #[serde(default)]
    pub link: Option<FailureLink>,
}

impl FailureNotice {
    /// The notice a prompt error's `data` carries, if it carries one.
    ///
    /// Anything else in `data` - another runtime's debugging payload, a bare
    /// string - is not a notice and reads as `None`, so an unclassified
    /// failure is never dressed up as an actionable one.
    #[must_use]
    pub fn from_error_data(data: Option<&serde_json::Value>) -> Option<Self> {
        data.and_then(|data| serde_json::from_value(data.clone()).ok())
    }
}

/// The longest runtime detail a failed turn's message carries, in characters.
const MAX_FAILURE_DETAIL_CHARS: usize = 2_000;

/// The text a failed prompt reads as: the error's message, followed by the
/// detail the runtime put in its `data` when that is readable text.
///
/// ACP runtimes built on the Rust and Python SDKs (codex-acp, Hermes, our own
/// in-memory agent) answer every failure with the generic JSON-RPC
/// `-32603 "Internal error"` and carry the actual reason in `data`: a bare
/// string, or an object's `details` or `message`. Without it the person sees
/// only "Internal error" and has nothing to act on. A `data` that is a
/// [`FailureNotice`] is shown as the notice instead, and anything else (a
/// debugging payload with no text field) adds nothing.
#[must_use]
pub fn failure_message(message: &str, data: Option<&serde_json::Value>) -> String {
    if FailureNotice::from_error_data(data).is_some() {
        return message.to_owned();
    }
    let detail = data
        .and_then(|data| match data {
            serde_json::Value::String(text) => Some(text.as_str()),
            serde_json::Value::Object(fields) => ["details", "message"]
                .into_iter()
                .find_map(|field| fields.get(field)?.as_str()),
            _ => None,
        })
        .map(str::trim)
        .filter(|detail| !detail.is_empty() && !message.contains(detail));
    let Some(detail) = detail else {
        return message.to_owned();
    };
    // A detail that already leads with the message ("Internal error: ...")
    // stands alone rather than repeating it.
    let stands_alone = message.trim().is_empty() || detail.starts_with(message);
    let detail = match detail.char_indices().nth(MAX_FAILURE_DETAIL_CHARS) {
        Some((end, _)) => format!("{}…", &detail[..end]),
        None => detail.to_owned(),
    };
    if stands_alone {
        detail
    } else {
        format!("{message}: {detail}")
    }
}

/// The classes of actionable failure a runtime can report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum FailureNoticeKind {
    /// The person's own account with the provider has no budget left for
    /// this work; the fix is on the provider's billing page.
    ProviderUsageLimit,
    /// The selected model cannot read image attachments in this conversation.
    UnsupportedImageInput,
    /// The provider ended the run in failure; its own page for the run is
    /// where any detail it kept lives.
    ProviderRunFailed,
    /// The runtime accepted the prompt but never handed it to the agent;
    /// the fix is to send it again.
    PromptNotDelivered,
    /// Macro's account with the selected model's provider is suspended or
    /// out of credit, so the model cannot answer until that is fixed; other
    /// models still can.
    ModelUnavailable,
    /// The agent's host policy forbids the sandbox mode the session runs
    /// in, so the agent refused the prompt before any model call; the fix
    /// is a mode the policy allows, or a policy that allows a confined mode.
    SandboxModeNotAllowed,
}

/// An external page where the person can act on a [`FailureNotice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FailureLink {
    /// The link's text, e.g. `Manage Cursor usage`.
    pub label: String,
    /// The page, absolute.
    pub url: String,
}

/// Completes the currently projected turn without inventing a prompt response.
/// This optional extension conveys history facts; it does not certify a load,
/// change load success semantics, or imply completion when absent.
#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcNotification)]
#[notification(method = "_session/turn_complete")]
#[serde(rename_all = "camelCase")]
pub struct TurnCompleteNotification {
    /// ACP session whose current projected turn ended.
    pub session_id: SessionId,
    /// The recorded terminal outcome.
    pub outcome: TurnOutcome,
}

/// The runtime session backing this ACP session was deliberately ended by
/// the person or agent driving it, such as its terminal tab being closed.
///
/// An optional extension. A runtime sends it only for an explicit closure
/// fact it observed, never for a disconnect, crash, timeout, or other loss it
/// cannot attribute to a deliberate close. Receivers treat repeats as one
/// fact; the ACP session may still be resumed by a later prompt.
#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcNotification)]
#[notification(method = "_session/closed")]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSessionClosedNotification {
    /// ACP session whose runtime session was closed.
    pub session_id: SessionId,
}

/// Recorded terminal outcome of a reconstructed turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurnOutcome {
    /// The agent completed its work.
    Finished,
    /// The turn was cancelled.
    Cancelled,
    /// The turn failed.
    Failed {
        /// Failure description supplied by the adapter.
        message: String,
    },
}
