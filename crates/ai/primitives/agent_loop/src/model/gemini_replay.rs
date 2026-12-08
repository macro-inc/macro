//! Gemini's thought signatures are bound to their original parts. Keep only
//! the signatures, the part boundaries, and a digest of the visible content.
//!
//! Every native Gemini turn runs through one path: the transport strips
//! signatures before Rig parses a response, records them here, and restores
//! them on the next request. Replay fails open. A model message without
//! matching state goes to the provider unsigned, as it did before.

use crate::types::AssistantMessagePart;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[cfg(test)]
mod test;

/// Maximum private replay state persisted for one turn.
pub const MAX_GEMINI_TURN_REPLAY_BYTES: usize = 1024 * 1024;
/// Maximum private replay state hydrated for one session. Older turns beyond
/// it replay unsigned.
pub const MAX_GEMINI_SESSION_REPLAY_BYTES: usize = 8 * 1024 * 1024;

/// Whether a routed model runs on Gemini's native GenerateContent API, and so
/// on the signed replay path.
pub fn is_gemini_model(model: &str) -> bool {
    model
        .trim()
        .split_once('/')
        .is_some_and(|(provider, name)| provider == "google" && name.starts_with("gemini-"))
}

/// Private native replay state for one completed Gemini turn.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct GeminiReplay {
    model: String,
    responses: Vec<ReplayResponse>,
}

impl GeminiReplay {
    /// The routed model whose responses this state records.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Whether this state belongs to the selected provider model.
    pub fn is_for_model(&self, model: &str) -> bool {
        self.model == model.trim() && !self.responses.is_empty()
    }

    /// Validate persisted content and recover each model round's boundary.
    pub fn assistant_rounds(
        &self,
        parts: &[AssistantMessagePart],
    ) -> Option<Vec<Vec<AssistantMessagePart>>> {
        use AssistantMessagePart::{
            McpToolCall, Text, Thinking, ToolCall, ToolCallErr, ToolCallResponseJson,
        };
        let mut parts = parts.iter().filter(|part| !matches!(part, Thinking { .. }));
        let mut rounds = Vec::new();
        for response in &self.responses {
            let calls = response
                .parts
                .iter()
                .filter(|part| matches!(part, Part::Call { .. }))
                .count();
            let mut open = HashSet::new();
            let mut seen = 0;
            let mut round = Vec::new();
            let mut visible = Vec::new();
            for part in parts.by_ref() {
                match part {
                    Text { text } => {
                        visible.push(json!({ "text": text }));
                        round.push(part.clone());
                    }
                    ToolCall { name, json, id } => {
                        visible.push(json!({ "functionCall": { "name": name, "args": json } }));
                        open.insert(id.as_str());
                        seen += 1;
                        round.push(part.clone());
                    }
                    McpToolCall {
                        name,
                        service,
                        json,
                        id,
                        ..
                    } => {
                        let name = crate::types::mcp_tool_name(service, name);
                        visible.push(json!({ "functionCall": { "name": name, "args": json } }));
                        open.insert(id.as_str());
                        seen += 1;
                        round.push(ToolCall {
                            name,
                            json: json.clone(),
                            id: id.clone(),
                        });
                    }
                    ToolCallResponseJson { id, .. } | ToolCallErr { id, .. } => {
                        if !open.remove(id.as_str()) {
                            return None;
                        }
                        round.push(part.clone());
                        if open.is_empty() && seen == calls {
                            break;
                        }
                    }
                    Thinking { .. } => {}
                }
            }
            if !open.is_empty()
                || seen != calls
                || digest(&visible_parts(&visible)?)? != response.digest
            {
                return None;
            }
            rounds.push(round);
        }
        parts.next().is_none().then_some(rounds)
    }
}

impl std::fmt::Debug for GeminiReplay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GeminiReplay")
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
struct ReplayResponse {
    digest: [u8; 32],
    parts: Vec<Part>,
    /// The response cut after each of its calls but the last part. Rig rolls a
    /// response back to a call the turn can't run (an unknown or unloaded
    /// tool) and sends only that much of it when it asks again. Only this
    /// turn's own requests carry a cut, so [`GeminiReplaySession::complete`]
    /// drops them.
    #[serde(skip)]
    cuts: Vec<Cut>,
}

/// A response's first `parts` parts, and the digest of their visible content.
#[derive(Clone, Eq, PartialEq)]
struct Cut {
    digest: [u8; 32],
    parts: usize,
}

impl ReplayResponse {
    /// The layouts a model message may restore from: the whole response,
    /// then each cut, each with its digest.
    fn layouts(&self) -> impl Iterator<Item = (&[u8; 32], &[Part])> {
        std::iter::once((&self.digest, self.parts.as_slice())).chain(
            self.cuts
                .iter()
                .filter_map(|cut| Some((&cut.digest, self.parts.get(..cut.parts)?))),
        )
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
enum Part {
    Text {
        bytes: usize,
        signature: Option<String>,
    },
    /// A function call, with the provider's call ID when it sent one.
    Call {
        id: Option<String>,
        signature: Option<String>,
    },
}

/// A provider function call the turn may dispatch.
struct CapturedCall {
    id: Option<String>,
    name: Value,
    args: Value,
}

/// Replay state local to one turn. The transport adds each provider response
/// and the tool hook checks a call before dispatch.
#[derive(Clone)]
pub struct GeminiReplaySession(Arc<Mutex<ReplaySession>>);

impl std::fmt::Debug for GeminiReplaySession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GeminiReplaySession")
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct ReplaySession {
    /// The model the turn runs on, once the engine has chosen it.
    model: Option<String>,
    /// For each earlier prompt, oldest first, the state of the assistant
    /// turn that answered it, offered before the turn chose a model.
    offered: Vec<Option<GeminiReplay>>,
    /// For each earlier prompt, the responses that may restore the model
    /// messages answering it. Empty for a turn that replays unsigned.
    history: Vec<Vec<ReplayResponse>>,
    /// This turn's responses already sent back to the provider.
    current: Vec<ReplayResponse>,
    pending: Option<(ReplayResponse, Vec<CapturedCall>)>,
    /// The latest response carried signatures it could not record.
    lost: bool,
    /// The turn's reply holds text the provider did not write, so its state
    /// can never match it.
    discarded: bool,
}

/// How a turn's history paired with its replay state when it started.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeminiReplayStart {
    /// Earlier turns whose state replays on this model.
    pub signed_turns: usize,
    /// Earlier turns whose state belongs to another model.
    pub other_model_turns: usize,
    /// Earlier turns beyond the session's replay budget.
    pub over_budget_turns: usize,
}

/// How one request's model messages paired with replay state.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeminiReplayApplied {
    /// Model messages restored with their original parts and signatures.
    pub restored: usize,
    /// Model messages sent unsigned.
    pub unsigned: usize,
}

impl GeminiReplaySession {
    /// Begin a turn with, for each earlier prompt in the conversation the
    /// request sends, the state of the assistant turn that answered it.
    pub fn new(history: Vec<Option<GeminiReplay>>) -> Self {
        Self(Arc::new(Mutex::new(ReplaySession {
            offered: history,
            ..ReplaySession::default()
        })))
    }

    /// Bind the turn to the model that serves it. History from another model
    /// or beyond the session budget is left out and replays unsigned.
    pub fn start(&self, model: &str) -> GeminiReplayStart {
        let Ok(mut state) = self.0.lock() else {
            return GeminiReplayStart::default();
        };
        let model = model.trim().to_owned();
        let offered = std::mem::take(&mut state.offered);
        let mut start = GeminiReplayStart::default();
        let mut history = Vec::with_capacity(offered.len());
        let mut bytes = 0usize;
        // Newest first, so the budget keeps the turns nearest the prompt.
        for turn in offered.into_iter().rev() {
            let Some(turn) = turn else {
                history.push(Vec::new());
                continue;
            };
            if !turn.is_for_model(&model) {
                start.other_model_turns += 1;
                history.push(Vec::new());
                continue;
            }
            let size = serde_json::to_vec(&turn).map_or(usize::MAX, |json| json.len());
            match bytes.checked_add(size) {
                Some(total) if total <= MAX_GEMINI_SESSION_REPLAY_BYTES => {
                    bytes = total;
                    start.signed_turns += 1;
                    history.push(turn.responses);
                }
                _ => {
                    start.over_budget_turns += 1;
                    history.push(Vec::new());
                }
            }
        }
        history.reverse();
        state.history = history;
        state.model = Some(model);
        start
    }

    /// Whether the turn chose a Gemini model and started replay.
    pub fn started(&self) -> bool {
        self.0.lock().is_ok_and(|state| state.model.is_some())
    }

    /// Whether the provider sent the turn any response replay recorded.
    pub fn responded(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| !state.current.is_empty() || state.pending.is_some())
    }

    /// Persist nothing for this turn: its reply holds text the provider did
    /// not write. The turn's own requests still replay.
    pub fn discard(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.discarded = true;
        }
    }

    /// Whether [`Self::discard`] was called.
    pub fn discarded(&self) -> bool {
        self.0.lock().is_ok_and(|state| state.discarded)
    }

    /// Restore each model message the state recognizes. A saved turn only
    /// restores messages answering its own prompt, and this turn's responses
    /// only messages after the last prompt, so identical content in another
    /// turn never takes a signature. Unrecognized messages stay unsigned;
    /// this never fails the request.
    pub(super) fn apply(&self, body: &mut Value) -> GeminiReplayApplied {
        let mut applied = GeminiReplayApplied::default();
        let Ok(mut state) = self.0.lock() else {
            return applied;
        };
        let Some(messages) = body.get_mut("contents").and_then(Value::as_array_mut) else {
            return applied;
        };
        let prompts: Vec<usize> = (0..messages.len())
            .filter(|index| is_prompt(&messages[*index]))
            .collect();
        let Some((&last, earlier)) = prompts.split_last() else {
            applied.unsigned = messages.iter().filter(|message| is_model(message)).count();
            return applied;
        };
        // A history that does not line up with the request replays unsigned.
        // Prompts past the history's belong to this turn: feedback the loop
        // added when it asked the model again (a text-written tool call),
        // so this turn's responses restore on both sides of it.
        let turns = state.history.len();
        let aligned = earlier.len() >= turns;
        let current_start = if aligned { prompts[turns] } else { last };
        let mut segments: Vec<(std::ops::Range<usize>, Vec<&ReplayResponse>)> = Vec::new();
        segments.push((0..prompts[0], Vec::new()));
        for (turn, window) in prompts.windows(2).enumerate() {
            if window[0] >= current_start {
                break;
            }
            let candidates = if aligned {
                state.history[turn].iter().collect()
            } else {
                Vec::new()
            };
            segments.push((window[0]..window[1], candidates));
        }
        let mut current: Vec<&ReplayResponse> = state.current.iter().collect();
        current.extend(state.pending.as_ref().map(|(response, _)| response));
        segments.push((current_start..messages.len(), current));
        for (range, candidates) in segments {
            let mut cursor = 0;
            for index in range {
                if !is_model(&messages[index]) {
                    continue;
                }
                if restore_message(messages, index, &candidates, &mut cursor).is_some() {
                    applied.restored += 1;
                } else {
                    applied.unsigned += 1;
                }
            }
        }
        if let Some((replay, _)) = state.pending.take() {
            state.current.push(replay);
        }
        applied
    }

    /// Whether a tool call must not run: its response carried signatures the
    /// turn could not record, so Gemini would reject the request that
    /// returns its result.
    pub(crate) fn blocks_tool_call(&self, id: Option<&str>, name: &str, args: &str) -> bool {
        let Ok(state) = self.0.lock() else {
            return true;
        };
        if state.lost {
            return true;
        }
        let Some((_, calls)) = state.pending.as_ref() else {
            return false;
        };
        let Ok(args) = serde_json::from_str::<Value>(args) else {
            return false;
        };
        // A call the state recorded must match what Rig dispatches.
        !calls.iter().any(|call| {
            let same_id = match (&call.id, id) {
                (Some(native), Some(id)) => call_alias(native) == id,
                (None, _) => true,
                (Some(_), None) => false,
            };
            same_id && call.name == name && call.args == args
        })
    }

    /// The private state to persist after a successful turn, when it fits.
    pub fn complete(&self) -> Option<GeminiReplay> {
        let state = self.0.lock().ok()?;
        if state.discarded {
            return None;
        }
        let model = state.model.clone()?;
        let mut responses = state.current.clone();
        responses.extend(state.pending.as_ref().map(|(response, _)| response.clone()));
        // Later turns hold this state in memory too, and only this turn's
        // own requests may carry a cut.
        for response in &mut responses {
            response.cuts.clear();
        }
        if responses.is_empty() {
            return None;
        }
        let replay = GeminiReplay { model, responses };
        // Older turns make way for this one: loads and saves keep the newest
        // state within the session budget.
        let bytes = serde_json::to_vec(&replay).ok()?.len();
        (bytes <= MAX_GEMINI_TURN_REPLAY_BYTES).then_some(replay)
    }
}

/// Records one streamed provider response.
pub(super) struct Capture {
    session: GeminiReplaySession,
    parts: Vec<Value>,
    valid: bool,
    signed: bool,
    finished: bool,
}

impl Capture {
    pub(super) fn new(session: GeminiReplaySession) -> Self {
        if let Ok(mut state) = session.0.lock() {
            state.lost = false;
        }
        Self {
            session,
            parts: Vec::new(),
            valid: true,
            signed: false,
            finished: false,
        }
    }

    /// The response can no longer be recorded. Its signatures, if any, are
    /// lost.
    pub(super) fn invalidate(&mut self) {
        self.valid = false;
        self.parts.clear();
        self.settle_lost();
    }

    /// The response body ended. A response that never finished loses the
    /// signatures it carried.
    pub(super) fn end(&mut self) {
        if !self.finished {
            self.finished = true;
            self.invalidate();
        }
    }

    fn settle_lost(&self) {
        if self.signed
            && let Ok(mut state) = self.session.0.lock()
        {
            state.lost = true;
        }
    }

    /// Record one parsed event. Signatures seen are lost unless the response
    /// finishes in a form the state can replay.
    pub(super) fn event(&mut self, event: &Value) {
        if self.finished {
            return;
        }
        if let Some(parts) = event
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        {
            self.signed |= parts
                .iter()
                .any(|part| part["thought"] != true && part.get("thoughtSignature").is_some());
            if self.valid {
                self.parts.extend(parts.iter().cloned());
            }
        }
        if event.pointer("/candidates/0/finishReason").is_none() {
            return;
        }
        self.finished = true;
        let captured = self.valid.then(|| capture_parts(&self.parts)).flatten();
        self.parts.clear();
        match captured {
            Some(replay) => {
                if let Ok(mut state) = self.session.0.lock() {
                    state.pending = Some(replay);
                }
            }
            None => self.settle_lost(),
        }
    }
}

/// A user message that carries a prompt rather than only tool results.
fn is_prompt(message: &Value) -> bool {
    message["role"] == "user"
        && message["parts"].as_array().is_some_and(|parts| {
            parts
                .iter()
                .any(|part| part.get("functionResponse").is_none())
        })
}

fn is_model(message: &Value) -> bool {
    message["role"] == "model"
}

/// Restore `messages[index]` from the first candidate at or after `cursor`
/// whose visible content matches and whose layout and tool results restore,
/// and the tool results after it.
fn restore_message(
    messages: &mut [Value],
    index: usize,
    candidates: &[&ReplayResponse],
    cursor: &mut usize,
) -> Option<()> {
    let parts = messages.get(index)?.get("parts")?.as_array()?.clone();
    let digest = digest(&visible_parts(&parts)?)?;
    let start = *cursor;
    for (position, replay) in candidates.iter().enumerate().skip(start) {
        for (_, layout) in replay.layouts().filter(|(cut, _)| **cut == digest) {
            let mut restored = parts.clone();
            let mut next = messages.get(index + 1).cloned();
            let Some(sent) = restore(&mut restored, layout) else {
                continue;
            };
            if restore_result_ids(next.as_mut(), &sent, layout).is_none() {
                continue;
            }
            messages[index]["parts"] = Value::Array(restored);
            if let Some(next) = next {
                messages[index + 1] = next;
            }
            *cursor = position + 1;
            return Some(());
        }
    }
    None
}

fn capture_parts(parts: &[Value]) -> Option<(ReplayResponse, Vec<CapturedCall>)> {
    let mut layout = Vec::new();
    let mut calls = Vec::new();
    let mut ids = HashSet::new();
    // Where each call ends, in `parts` and in `layout`.
    let mut call_ends = Vec::new();
    for (position, part) in parts.iter().enumerate() {
        let signature = match part.get("thoughtSignature") {
            Some(value) => Some(value.as_str().filter(|text| !text.is_empty())?.to_owned()),
            None => None,
        };
        if part["thought"] == true {
            // Thought summaries never replay, so neither does a signature
            // on one.
            continue;
        }
        if let Some(text) = part["text"].as_str() {
            layout.push(Part::Text {
                bytes: text.len(),
                signature,
            });
        } else if let Some(call) = part.get("functionCall") {
            let id = match call.get("id") {
                Some(id) => Some(id.as_str().filter(|id| !id.is_empty())?.to_owned()),
                None => None,
            };
            if let Some(id) = &id
                && !ids.insert(id.clone())
            {
                return None;
            }
            calls.push(CapturedCall {
                id: id.clone(),
                name: call["name"].clone(),
                args: call["args"].clone(),
            });
            layout.push(Part::Call { id, signature });
            call_ends.push((position + 1, layout.len()));
        } else {
            return None;
        }
    }
    let visible = visible_parts(parts)?;
    if visible.0.is_empty() && visible.1.is_empty() {
        return None;
    }
    let cuts = call_ends
        .into_iter()
        .filter(|(_, kept)| *kept < layout.len())
        .map(|(end, kept)| {
            Some(Cut {
                digest: digest(&visible_parts(parts.get(..end)?)?)?,
                parts: kept,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((
        ReplayResponse {
            digest: digest(&visible)?,
            parts: layout,
            cuts,
        },
        calls,
    ))
}

// Rig coalesces text deltas and places text before calls. Match both streams
// independently before restoring the original interleaving. A call through
// `CallLoadedTool` is matched as the loaded tool's own call. Call IDs are
// checked when restoring, since Rig's replayed IDs differ from the provider's.
fn visible_parts(parts: &[Value]) -> Option<(String, Vec<Value>)> {
    let mut text = String::new();
    let mut calls = Vec::new();
    for part in parts {
        if part["thought"] == true {
            continue;
        }
        if let Some(delta) = part["text"].as_str() {
            text.push_str(delta);
        } else if let Some(call) = part.get("functionCall") {
            let (name, args) = (call.get("name")?, call.get("args")?);
            // The stream reports a `CallLoadedTool` call under the loaded
            // tool's name, and so the turn persists it.
            let mut call = match name
                .as_str()
                .and_then(|name| crate::loaded_tool_call::unwrap(name, args))
            {
                Some((name, args)) => json!({ "name": name, "args": args }),
                None => json!({ "name": name, "args": args }),
            };
            call.sort_all_objects();
            calls.push(call);
        } else {
            return None;
        }
    }
    Some((text, calls))
}

/// A stable transcript correlation ID that does not expose the provider ID.
pub(super) fn call_alias(id: &str) -> String {
    format!("gemini-call-{:x}", Sha256::digest(id.as_bytes()))
}

fn digest(visible: &(String, Vec<Value>)) -> Option<[u8; 32]> {
    Some(Sha256::digest(serde_json::to_vec(visible).ok()?).into())
}

/// Restore a model message's original parts and signatures from `layout`.
/// Returns the call IDs the request carried, in order, so its results can be
/// renamed.
fn restore(parts: &mut Vec<Value>, layout: &[Part]) -> Option<Vec<SentCall>> {
    let (text, calls) = visible_parts(parts)?;
    let sent: Vec<_> = parts
        .iter()
        .filter_map(|part| part.get("functionCall"))
        .cloned()
        .collect();
    if sent.len() != calls.len() {
        return None;
    }
    let mut remaining = text.as_str();
    let mut sent = sent.into_iter();
    let mut restored = Vec::with_capacity(layout.len());
    let mut sent_ids = Vec::new();
    for part in layout {
        let (mut value, signature) = match part {
            Part::Text { bytes, signature } => {
                let (text, rest) = remaining.split_at_checked(*bytes)?;
                remaining = rest;
                (json!({"text": text}), signature)
            }
            Part::Call { id, signature } => {
                let mut call = sent.next()?;
                let sent_id = call
                    .as_object_mut()?
                    .remove("id")
                    .and_then(|id| id.as_str().map(str::to_owned));
                if let Some(native) = id {
                    if sent_id.as_deref() != Some(call_alias(native).as_str()) {
                        return None;
                    }
                    call["id"] = Value::from(native.clone());
                }
                sent_ids.push(SentCall {
                    id: sent_id,
                    name: call.get("name")?.clone(),
                });
                (json!({"functionCall": call}), signature)
            }
        };
        if let Some(signature) = signature {
            value["thoughtSignature"] = Value::from(signature.clone());
        }
        restored.push(value);
    }
    if !remaining.is_empty() || sent.next().is_some() {
        return None;
    }
    *parts = restored;
    Some(sent_ids)
}

/// A function call as the request carried it.
struct SentCall {
    /// Rig's ID for it. Rig sends none for a call Gemini gave none.
    id: Option<String>,
    name: Value,
}

/// Give the results after a restored response the provider's call IDs, in
/// the order of its calls. A result without an ID pairs with the next call
/// of its name that has none.
fn restore_result_ids(next: Option<&mut Value>, sent: &[SentCall], parts: &[Part]) -> Option<()> {
    let native: Vec<_> = parts
        .iter()
        .filter_map(|part| match part {
            Part::Call { id, .. } => Some(id),
            Part::Text { .. } => None,
        })
        .collect();
    if native.is_empty() {
        return Some(());
    }
    let next = next?;
    if next["role"] != "user" {
        return None;
    }
    let parts = next.get_mut("parts")?.as_array_mut()?;
    let mut with_id = HashMap::new();
    let mut without_id = Vec::new();
    let mut other_parts = Vec::new();
    for part in parts.drain(..) {
        let Some(response) = part.get("functionResponse") else {
            other_parts.push(part);
            continue;
        };
        match response.get("id") {
            Some(id) => {
                if with_id.insert(id.as_str()?.to_owned(), part).is_some() {
                    return None;
                }
            }
            None => without_id.push(part),
        }
    }
    for (native, call) in native.into_iter().zip(sent) {
        let mut part = match &call.id {
            Some(id) => with_id.remove(id)?,
            None => {
                let position = without_id
                    .iter()
                    .position(|part| part["functionResponse"]["name"] == call.name)?;
                without_id.remove(position)
            }
        };
        let response = part.get_mut("functionResponse")?.as_object_mut()?;
        match native {
            Some(native) => {
                response.insert("id".to_owned(), Value::from(native.clone()));
            }
            None => {
                response.remove("id");
            }
        }
        parts.push(part);
    }
    parts.extend(other_parts);
    (with_id.is_empty() && without_id.is_empty()).then_some(())
}
