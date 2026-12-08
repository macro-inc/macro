//! The first line of a turn's reply, written by a fast model racing the
//! turn's own.
//!
//! On the first turn of a conversation, the fast model answers `<line>|true`
//! when the line is the whole reply (a greeting, thanks, a trivial fact) and
//! `<line>|false` when it only opens one. Placing the verdict at the end lets
//! the fast model see its own line before committing to `true`; the line
//! streams incrementally while holding back only any potential trailing
//! delimiter so no delimiter bytes leak to the user.
//!
//! On follow-up turns (once any prior assistant message exists), completion is
//! structurally disallowed in Rust: the fast model may only emit
//! `<line>|false` or `skip|`, and any unexpected `|true` is refused without
//! emitting the line or cancelling the turn's model.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use agent_loop::types::{AssistantMessagePart, ChatMessage, ChatMessageContent, Role};
use agent_loop::{AgentError, AgentLoop, Message, ReasoningEffort, StreamPart};
use ai_toolset::AsyncToolCollection;
use futures::{Stream, StreamExt as _};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use {ai_usage_core::UsageContext, ai_usage_core::UsageRecorder};

/// The fastest small model that judged every whole-reply-or-not case right.
/// Cerebras gpt-oss-120b was about 4x faster but rate-limited under load.
pub(super) const MODEL: &str = "openai/gpt-5.4-mini";

/// How long the turn waits for the opener's first deliverable text (on turn 1)
/// or full short line (on follow-ups). Past it, the turn's own model is close
/// enough that an opening line is not worth showing.
pub(super) const VERDICT_TIMEOUT: Duration = Duration::from_millis(1500);

/// How long the rest of a streamed turn-1 line may take once it has started.
pub(super) const LINE_TIMEOUT: Duration = Duration::from_secs(2);

/// Told to the turn's model when no opening line is shown, since the shared
/// session prompt says one may be.
pub(super) const NOT_OPENED: &str = "In this session no faster model opens your replies: \
nothing is shown before your reply, so its first line is yours to write. Still begin with \
substance.";

const MAX_TOKENS: u64 = 64;

/// The tail of the conversation the fast model reads: enough to tell "thanks"
/// that closes a task from "thanks, now also…".
const TRANSCRIPT_MESSAGES: usize = 6;
const TRANSCRIPT_MESSAGE_CHARS: usize = 600;
const MAX_TOOL_MARKERS: usize = 8;

/// Who the line speaks as: the session's agent and the model behind it, so a
/// question about either is answered truthfully rather than as the fast
/// model itself.
pub(super) struct Speaker<'a> {
    /// The agent's name, with its `@` handle when it has one.
    pub agent: &'a str,
    /// The model the session's own turn runs on.
    pub model: &'a str,
}

/// Whether `messages` already contains a prior assistant turn.
pub(super) fn is_follow_up(messages: &[ChatMessage]) -> bool {
    messages
        .iter()
        .any(|message| matches!(message.role, Role::Assistant))
}

/// Start the fast model on `messages`, the conversation ending with the
/// prompt being answered. Its text arrives on the returned receiver as it is
/// written; dropping the receiver stops it.
pub(super) fn spawn(
    recorder: Arc<dyn UsageRecorder>,
    usage_context: UsageContext,
    speaker: &Speaker<'_>,
    tool_names: &str,
    messages: &[ChatMessage],
    follow_up: bool,
) -> mpsc::Receiver<String> {
    let (lines, receiver) = mpsc::channel(32);
    let system_prompt = system_prompt(speaker, tool_names, follow_up);
    let prompt = Message::user(format!(
        "The conversation so far. Write the first line of the reply to the last message.\n\n{}",
        transcript(messages)
    ));
    let metering = agent_loop::MeteringContext::current();
    tokio::spawn(
        agent_loop::MeteringContext::carry(metering, async move {
            let agent_loop = AgentLoop::new(recorder)
                .with_model(MODEL)
                .with_reasoning_effort(ReasoningEffort::None)
                .with_max_tokens(MAX_TOKENS)
                .with_genai_telemetry(false);
            let (mut session, cancel) = agent_loop
                .session(
                    Arc::new(AsyncToolCollection::<()>::new()),
                    Arc::new(()),
                    system_prompt,
                    usage_context,
                )
                .await
                .cancellable();
            // The turn stops listening once it has what it needs; stop the
            // request then too, not at the next chunk.
            let started = tokio::select! {
                () = lines.closed() => return cancel.cancel(),
                started = session.send_message(vec![prompt]) => started,
            };
            let mut stream = match started {
                Ok(stream) => stream,
                Err(error) => {
                    tracing::warn!(%error, "the opening line's model did not start");
                    return;
                }
            };
            loop {
                let part = tokio::select! {
                    () = lines.closed() => return cancel.cancel(),
                    part = stream.next() => part,
                };
                match part {
                    None => return,
                    Some(Ok(StreamPart::Content(delta))) => {
                        if lines.send(delta).await.is_err() {
                            return cancel.cancel();
                        }
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => {
                        tracing::warn!(%error, "the opening line's model failed");
                        return;
                    }
                }
            }
        })
        .in_current_span(),
    );
    receiver
}

/// Race the opener against the main model's stream and forward the resulting
/// parts to `parts`.
///
/// On turn 1 (`follow_up == false`), `<line>` streams incrementally while
/// holding back only any potential trailing verdict delimiter (`|true`,
/// `|false`, `|skip`). Only a non-empty finished line with `|true` cancels
/// `loop_cancel`.
///
/// On follow-up turns (`follow_up == true`), the short line is buffered until
/// its suffix arrives: `<line>|false` is shown before the main reply, `skip|`
/// shows nothing, and any unexpected `|true` is refused (dropped completely)
/// without ever cancelling `loop_cancel`.
#[expect(clippy::too_many_arguments)]
pub(super) async fn forward_turn(
    stream: impl Stream<Item = Result<StreamPart, AgentError>>,
    opening_line: mpsc::Receiver<String>,
    follow_up: bool,
    started: tokio::time::Instant,
    opener_span: &tracing::Span,
    gemini_replay: Option<&agent_loop::GeminiReplaySession>,
    loop_cancel: &CancellationToken,
    parts: &mpsc::Sender<Result<StreamPart, AgentError>>,
) -> Result<(), AgentError> {
    tokio::pin!(stream);
    let mut turn_spoke = false;
    let mut separate = false;

    if follow_up {
        let mut opening_line = opening_line;
        let race = {
            let collect =
                tokio::time::timeout(VERDICT_TIMEOUT, collect_follow_up(&mut opening_line));
            tokio::pin!(collect);
            loop {
                tokio::select! {
                    biased;
                    part = stream.next() => {
                        if !turn_spoke {
                            turn_spoke = true;
                            opener_span
                                .record("agent.opener.turn_first_part_ms", elapsed_ms(started));
                        }
                        match part {
                            Some(Ok(part @ (StreamPart::Thinking(_) | StreamPart::Usage(_)))) => {
                                if parts.send(Ok(part)).await.is_err() {
                                    loop_cancel.cancel();
                                    return Ok(());
                                }
                            }
                            part => break FollowUpRace::TurnFirst(part),
                        }
                    }
                    opening = &mut collect => break FollowUpRace::Opening(opening),
                }
            }
        };
        drop(opening_line);
        match race {
            FollowUpRace::TurnFirst(None) => {
                opener_span.record("agent.opener.outcome", "turn_first");
                return Ok(());
            }
            FollowUpRace::TurnFirst(Some(part)) => {
                opener_span.record("agent.opener.outcome", "turn_first");
                if parts.send(part).await.is_err() {
                    loop_cancel.cancel();
                    return Ok(());
                }
            }
            FollowUpRace::Opening(Ok(FollowUpOutcome::Opening(line))) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                opener_span.record("agent.opener.outcome", "opening");
                let line_chars = line.chars().count();
                opener_span.record("agent.opener.line_chars", line_chars);
                if parts.send(Ok(StreamPart::Content(line))).await.is_err() {
                    loop_cancel.cancel();
                    return Ok(());
                }
                separate = true;
                // The line joins the reply's text, which Gemini's replay state
                // can no longer match.
                if let Some(replay) = gemini_replay {
                    replay.discard();
                }
            }
            FollowUpRace::Opening(Ok(FollowUpOutcome::Silent)) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                opener_span.record("agent.opener.outcome", "silent");
            }
            FollowUpRace::Opening(Ok(FollowUpOutcome::RefusedComplete)) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                opener_span.record("agent.opener.outcome", "refused_complete");
            }
            FollowUpRace::Opening(Ok(FollowUpOutcome::NoVerdict)) => {
                opener_span.record("agent.opener.outcome", "no_verdict");
            }
            FollowUpRace::Opening(Err(_)) => {
                opener_span.record("agent.opener.outcome", "timeout");
            }
        }
    } else {
        let mut opening_line = opening_line;
        let mut buf = SuffixBuffer::new();
        let race = {
            let start = tokio::time::timeout(
                VERDICT_TIMEOUT,
                first_turn_start(&mut opening_line, &mut buf),
            );
            tokio::pin!(start);
            loop {
                tokio::select! {
                    biased;
                    part = stream.next() => {
                        if !turn_spoke {
                            turn_spoke = true;
                            opener_span
                                .record("agent.opener.turn_first_part_ms", elapsed_ms(started));
                        }
                        match part {
                            Some(Ok(part @ (StreamPart::Thinking(_) | StreamPart::Usage(_)))) => {
                                if parts.send(Ok(part)).await.is_err() {
                                    loop_cancel.cancel();
                                    return Ok(());
                                }
                            }
                            part => break FirstTurnRace::TurnFirst(part),
                        }
                    }
                    opening = &mut start => break FirstTurnRace::Opening(opening),
                }
            }
        };
        match race {
            FirstTurnRace::TurnFirst(None) => {
                opener_span.record("agent.opener.outcome", "turn_first");
                return Ok(());
            }
            FirstTurnRace::TurnFirst(Some(part)) => {
                opener_span.record("agent.opener.outcome", "turn_first");
                if parts.send(part).await.is_err() {
                    loop_cancel.cancel();
                    return Ok(());
                }
            }
            FirstTurnRace::Opening(Ok(FirstTurnStart::Silent)) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                opener_span.record("agent.opener.outcome", "silent");
            }
            FirstTurnRace::Opening(Ok(FirstTurnStart::NoVerdict)) => {
                opener_span.record("agent.opener.outcome", "no_verdict");
            }
            FirstTurnRace::Opening(Err(_)) => {
                opener_span.record("agent.opener.outcome", "timeout");
            }
            FirstTurnRace::Opening(Ok(FirstTurnStart::Finished(line, verdict))) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                let line_chars = line.chars().count();
                if line_chars > 0 {
                    opener_span.record("agent.opener.line_chars", line_chars);
                    if parts.send(Ok(StreamPart::Content(line))).await.is_err() {
                        loop_cancel.cancel();
                        return Ok(());
                    }
                }
                if line_chars > 0 && verdict == RawVerdict::Complete {
                    opener_span.record("agent.opener.outcome", "complete");
                    if let Some(replay) = gemini_replay {
                        replay.discard();
                    }
                    loop_cancel.cancel();
                    return Ok(());
                }
                let outcome = match verdict {
                    RawVerdict::Opening if line_chars > 0 => "opening",
                    RawVerdict::Silent if line_chars == 0 => "silent",
                    _ => "no_verdict",
                };
                opener_span.record("agent.opener.outcome", outcome);
                separate = line_chars > 0;
                if separate && let Some(replay) = gemini_replay {
                    replay.discard();
                }
            }
            FirstTurnRace::Opening(Ok(FirstTurnStart::Stream(head))) => {
                opener_span.record("agent.opener.verdict_ms", elapsed_ms(started));
                let mut line_chars = head.chars().count();
                opener_span.record("agent.opener.line_chars", line_chars);
                if parts.send(Ok(StreamPart::Content(head))).await.is_err() {
                    loop_cancel.cancel();
                    return Ok(());
                }
                let deadline = tokio::time::Instant::now() + LINE_TIMEOUT;
                let mut finished = false;
                let mut timed_out = false;
                let mut verdict = None;
                loop {
                    match tokio::time::timeout_at(deadline, opening_line.recv()).await {
                        Ok(Some(delta)) => match buf.push(&delta) {
                            Step::Emit(text) => {
                                line_chars += text.chars().count();
                                opener_span.record("agent.opener.line_chars", line_chars);
                                if parts.send(Ok(StreamPart::Content(text))).await.is_err() {
                                    loop_cancel.cancel();
                                    return Ok(());
                                }
                            }
                            Step::Done(tail, parsed) => {
                                if !tail.is_empty() {
                                    line_chars += tail.chars().count();
                                    opener_span.record("agent.opener.line_chars", line_chars);
                                    if parts.send(Ok(StreamPart::Content(tail))).await.is_err() {
                                        loop_cancel.cancel();
                                        return Ok(());
                                    }
                                }
                                finished = true;
                                verdict = Some(parsed);
                                break;
                            }
                            Step::Hold => {}
                        },
                        Ok(None) => {
                            finished = true;
                            let (tail, parsed) = buf.take_finish();
                            if !tail.is_empty() {
                                line_chars += tail.chars().count();
                                opener_span.record("agent.opener.line_chars", line_chars);
                                if parts.send(Ok(StreamPart::Content(tail))).await.is_err() {
                                    loop_cancel.cancel();
                                    return Ok(());
                                }
                            }
                            verdict = parsed;
                            break;
                        }
                        Err(_) => {
                            timed_out = true;
                            break;
                        }
                    }
                }
                // Only a whole turn-1 line ending in `|true` stands alone; one
                // that stalled, came out empty, or ended without `|true` leaves
                // the reply to the turn's model.
                if finished && line_chars > 0 && verdict == Some(RawVerdict::Complete) {
                    opener_span.record("agent.opener.outcome", "complete");
                    if let Some(replay) = gemini_replay {
                        replay.discard();
                    }
                    loop_cancel.cancel();
                    return Ok(());
                }
                let outcome = if timed_out {
                    "timeout"
                } else if verdict == Some(RawVerdict::Opening) {
                    "opening"
                } else {
                    "no_verdict"
                };
                opener_span.record("agent.opener.outcome", outcome);
                separate = line_chars > 0;
                if separate && let Some(replay) = gemini_replay {
                    replay.discard();
                }
            }
        }
        drop(opening_line);
    }

    while let Some(part) = stream.next().await {
        if !turn_spoke {
            turn_spoke = true;
            opener_span.record("agent.opener.turn_first_part_ms", elapsed_ms(started));
        }
        let part = match part {
            Ok(StreamPart::Content(text)) if separate && !text.trim().is_empty() => {
                separate = false;
                Ok(StreamPart::Content(format!("\n\n{}", text.trim_start())))
            }
            other => other,
        };
        if parts.send(part).await.is_err() {
            // The consumer is gone; stop the loop rather than keep spending
            // tokens into the void.
            loop_cancel.cancel();
            break;
        }
    }
    Ok(())
}

/// Raw trailing verdict parsed from `|true`, `|false`, or `|skip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RawVerdict {
    Complete,
    Opening,
    Silent,
}

/// Outcome of reading a follow-up turn's opener. Deliberately omits any
/// `Complete` variant so follow-up turns can never cancel the main model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FollowUpOutcome {
    Opening(String),
    Silent,
    RefusedComplete,
    NoVerdict,
}

enum FollowUpRace {
    TurnFirst(Option<Result<StreamPart, AgentError>>),
    Opening(Result<FollowUpOutcome, tokio::time::error::Elapsed>),
}

enum FirstTurnStart {
    Stream(String),
    Finished(String, RawVerdict),
    Silent,
    NoVerdict,
}

enum FirstTurnRace {
    TurnFirst(Option<Result<StreamPart, AgentError>>),
    Opening(Result<FirstTurnStart, tokio::time::error::Elapsed>),
}

/// Collect a follow-up opener's short line. Exits early on `skip|` or as soon
/// as a newline terminates the first line; otherwise waits for EOF and
/// structurally refuses `|true`.
pub(super) async fn collect_follow_up(lines: &mut mpsc::Receiver<String>) -> FollowUpOutcome {
    let mut text = String::new();
    while let Some(delta) = lines.recv().await {
        text.push_str(&delta);
        let trimmed = text.trim_start();
        if trimmed.starts_with("skip|") {
            return FollowUpOutcome::Silent;
        }
        if let Some(newline) = trimmed.find(['\n', '\r']) {
            return parse_follow_up_line(&trimmed[..newline]);
        }
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return FollowUpOutcome::NoVerdict;
    }
    parse_follow_up_line(trimmed)
}

fn parse_follow_up_line(line: &str) -> FollowUpOutcome {
    let trimmed = line.trim();
    if trimmed.starts_with("skip|") {
        return FollowUpOutcome::Silent;
    }
    let Some((prose, verdict)) = trimmed.rsplit_once('|') else {
        return FollowUpOutcome::NoVerdict;
    };
    match parse_verdict_tail(verdict) {
        Some(RawVerdict::Opening) => {
            let prose = prose.trim();
            if prose.is_empty() {
                FollowUpOutcome::NoVerdict
            } else {
                FollowUpOutcome::Opening(prose.to_owned())
            }
        }
        Some(RawVerdict::Complete) => FollowUpOutcome::RefusedComplete,
        Some(RawVerdict::Silent) => FollowUpOutcome::Silent,
        None => FollowUpOutcome::NoVerdict,
    }
}

async fn first_turn_start(
    lines: &mut mpsc::Receiver<String>,
    buf: &mut SuffixBuffer,
) -> FirstTurnStart {
    while let Some(delta) = lines.recv().await {
        match buf.push(&delta) {
            Step::Emit(text) => return FirstTurnStart::Stream(text),
            Step::Done(tail, verdict) => return FirstTurnStart::Finished(tail, verdict),
            Step::Hold => {}
        }
    }
    let (_, verdict) = buf.take_finish();
    match verdict {
        Some(RawVerdict::Silent) => FirstTurnStart::Silent,
        _ => FirstTurnStart::NoVerdict,
    }
}

/// Incrementally yields prose before a trailing `|true` / `|false` / `|skip`
/// suffix while holding back any bytes that could still turn into a delimiter,
/// so no delimiter character ever leaks across chunk boundaries.
#[derive(Default)]
pub(super) struct SuffixBuffer {
    buf: String,
    emitted: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Emit(String),
    /// A complete verdict terminated by a newline arrived; any remaining safe
    /// prose before the `|` is returned alongside the verdict so trailing lines
    /// after `|true\n...` or `|false\n...` never leak.
    Done(String, RawVerdict),
    Hold,
}

impl SuffixBuffer {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn push(&mut self, delta: &str) -> Step {
        self.buf.push_str(delta);
        if !self.emitted {
            let trimmed_len = self.buf.trim_start().len();
            if trimmed_len < self.buf.len() {
                self.buf.drain(..self.buf.len() - trimmed_len);
            }
            if self.buf.is_empty() {
                return Step::Hold;
            }
        }

        // If a verdict suffix has already been terminated by a newline (e.g.
        // `Hi!|true\nHow can I help?`), end the opener line here so neither the
        // delimiter nor a second line leaks.
        for (pipe, _) in self.buf.match_indices('|') {
            if let Some(verdict) = newline_terminated_verdict(&self.buf[pipe + 1..]) {
                let tail = self.buf[..pipe].trim_end().to_owned();
                self.buf.clear();
                if !tail.is_empty() {
                    self.emitted = true;
                }
                return Step::Done(tail, verdict);
            }
        }

        // Everything before the last `|` (minus whitespace directly preceding
        // it) is safe to emit whenever the tail after `|` could still be a
        // verdict. Otherwise, everything except trailing whitespace (which
        // might precede a coming `|`) is safe to emit.
        let safe_end = match self.buf.rfind('|') {
            Some(pipe) if may_be_verdict_tail(&self.buf[pipe + 1..]) => {
                self.buf[..pipe].trim_end().len()
            }
            _ => self.buf.trim_end().len(),
        };

        if safe_end > 0 {
            let out: String = self.buf.drain(..safe_end).collect();
            self.emitted = true;
            Step::Emit(out)
        } else {
            Step::Hold
        }
    }

    /// Consume buffered tail bytes at EOF, returning any final safe prose and
    /// the parsed trailing verdict without leaking partial delimiters.
    pub(super) fn take_finish(&mut self) -> (String, Option<RawVerdict>) {
        let buf = std::mem::take(&mut self.buf);
        if let Some(pipe) = buf.rfind('|') {
            let before = buf[..pipe].trim_end();
            let after = &buf[pipe + 1..];
            if let Some(verdict) = parse_verdict_tail(after) {
                return (before.to_owned(), Some(verdict));
            }
            if may_be_verdict_tail(after) {
                // Truncated mid-delimiter (e.g. `|`, `|f`, `|tr`): never leak.
                return (before.to_owned(), None);
            }
        }
        if !self.emitted {
            return (String::new(), None);
        }
        (buf.trim_end().to_owned(), None)
    }
}

/// Returns `Some(verdict)` when `after_pipe` starts on the same line with a
/// complete verdict word (`true`, `false`, `skip`, optionally followed by `.`
/// or horizontal spaces) and then a newline (`\n` or `\r`).
fn newline_terminated_verdict(after_pipe: &str) -> Option<RawVerdict> {
    let newline = after_pipe.find(['\n', '\r'])?;
    parse_verdict_tail(&after_pipe[..newline])
}

/// Whether `after_pipe` could still become a same-line `true`, `false`, or
/// `skip` verdict (with optional horizontal whitespace before the word, optional
/// trailing `.`, and optional trailing whitespace after) as more chunks arrive.
fn may_be_verdict_tail(after_pipe: &str) -> bool {
    let trimmed_start = after_pipe.trim_start_matches([' ', '\t']);
    if trimmed_start.starts_with(['\n', '\r']) {
        return false;
    }
    if trimmed_start.is_empty() {
        return true;
    }
    if let Some((word, rest)) = trimmed_start.split_once(char::is_whitespace) {
        return parse_verdict_tail(word).is_some() && rest.trim().is_empty();
    }
    if parse_verdict_tail(trimmed_start).is_some() {
        return true;
    }
    ["true", "false", "skip"]
        .iter()
        .any(|verdict| verdict.starts_with(trimmed_start))
}

/// Parse a completed verdict tail. Rejects line breaks between `|` and the
/// verdict word (so `Hi!|\ntrue` is not accepted as a verdict), while allowing
/// trailing whitespace or a trailing newline after the word (`Hi!|true\n`).
fn parse_verdict_tail(after_pipe: &str) -> Option<RawVerdict> {
    let trimmed_start = after_pipe.trim_start_matches([' ', '\t']);
    if trimmed_start.starts_with(['\n', '\r']) {
        return None;
    }
    match trimmed_start.trim_end().trim_end_matches('.') {
        "true" => Some(RawVerdict::Complete),
        "false" => Some(RawVerdict::Opening),
        "skip" => Some(RawVerdict::Silent),
        _ => None,
    }
}

fn elapsed_ms(since: tokio::time::Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub(super) fn system_prompt(speaker: &Speaker<'_>, tool_names: &str, follow_up: bool) -> String {
    let Speaker { agent, model } = speaker;
    // Mid-conversation, the main model always writes the real reply: the opener
    // may only write a specific opening line ending in `|false` or stay silent
    // with `skip|`. On turn 1, placing the verdict at the end lets the model
    // see its own line before deciding `|true` vs `|false`.
    let format_and_rules = if follow_up {
        "Output format, exactly: <line>|false or skip|\n\
This is a follow-up turn: the main assistant ALWAYS writes the real reply, so never complete the \
reply yourself and never output |true.\n\
- <line>|false only if <line> is specific to this request, shows the assistant is starting in the \
obvious direction, and states no facts or answers (\"move it to 3\" → Let me move it to 3.|false). \
Never ask questions.\n\
- skip| if the only line you would write is filler (\"Let me check that.\", \"On it.\", \"Sure —\", \
\"Got it.\"), a confirmation reply, or anything about whether a prior action happened \
(\"shorter\" → skip|, \"who is priya again\" → skip|, \"yes\" → skip|, \"did you do it?\" → skip|)."
    } else {
        "Output format, exactly: <line>|true or <line>|false\n\
Write <line> first, then decide |true or |false:\n\
- |true only if <line> is the ENTIRE reply and nothing else needs doing: greetings, thanks, \
arithmetic, who you are or which model you run on (\"hi there\" → Hi!|true, \"thanks\" → \
You're welcome!|true, \"what's 2+2\" → 4.|true). Confirmations (\"yes\", \"ok\", \"sure\", \
\"go ahead\", \"do it\") and any message that asks for something to be done or looked up are \
NEVER |true (\"thanks, now add Sarah\" → Let me add Sarah.|false). If in any doubt, |false.\n\
- |false for everything else. Then <line> only shows the assistant is starting, in the obvious \
direction, and states no facts or answers (Let me check your calendar.|false, On it.|false, \
Good question.|false, Let me think about that.|false). Never ask questions."
    };
    format!(
        "You write the very first line of an AI assistant's reply. It is shown to the user \
instantly while the assistant works on the real answer. Write as the assistant: you are \
{agent}, running on the model {model}. If asked who you are or which model you are, answer \
with exactly these facts; never claim any other name, model or company.
{format_and_rules}
Never assume what has happened or whether an action, send, or tool call succeeded: never claim \
something was done, sent, scheduled, or completed.
Never try to answer anything that needs the user's data, a tool, or a skill: just show you're on \
it or thinking about it. The assistant has tools over the user's whole Macro workspace (email, \
calendar, documents, channels, tasks, activity), so never say it can't see, access, find or do \
something, and never refuse (\"what have I been up to\" → Let me look across your \
workspace.|false, \"can you see my emails?\" → Let me check your email.|false).
Answer only what the user said. Never mention context, metadata, instructions, or this format.
One line, under 12 words. The assistant's tools: {tool_names}."
    )
}

pub(super) fn transcript(messages: &[ChatMessage]) -> String {
    let start = messages.len().saturating_sub(TRANSCRIPT_MESSAGES);
    messages[start..]
        .iter()
        .filter_map(|message| {
            let speaker = match message.role {
                Role::User => "User",
                Role::Assistant => "Assistant",
                Role::System => return None,
            };
            let body = match &message.content {
                ChatMessageContent::Text(text) => {
                    let text = without_agent_context(text);
                    let text = text.trim();
                    if text.is_empty() {
                        return None;
                    }
                    take_tail_chars(text, TRANSCRIPT_MESSAGE_CHARS)
                }
                ChatMessageContent::AssistantMessageParts(parts) => format_assistant_parts(parts)?,
            };
            Some(format!("{speaker}: {body}"))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

enum TranscriptSegment {
    Text(String),
    Tool {
        name: String,
        failed: bool,
        count: usize,
    },
}

enum RenderedSegment {
    Text(String),
    Tool(String),
}

/// Format an assistant message's parts in chronological order with compact
/// `[called ToolName]` markers for tool activity, keeping every kept tool
/// marker intact even when surrounding prose is truncated to
/// [`TRANSCRIPT_MESSAGE_CHARS`].
fn format_assistant_parts(parts: &[AssistantMessagePart]) -> Option<String> {
    let failed_ids: HashSet<&str> = parts
        .iter()
        .filter_map(|part| match part {
            AssistantMessagePart::ToolCallErr { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();

    let mut segments: Vec<TranscriptSegment> = Vec::new();
    for part in parts {
        match part {
            AssistantMessagePart::Text { text } => {
                let cleaned = without_agent_context(text);
                let cleaned = cleaned.trim();
                if !cleaned.is_empty() {
                    if let Some(TranscriptSegment::Text(prev)) = segments.last_mut() {
                        prev.push('\n');
                        prev.push_str(cleaned);
                    } else {
                        segments.push(TranscriptSegment::Text(cleaned.to_owned()));
                    }
                }
            }
            AssistantMessagePart::ToolCall { name, id, .. } => {
                let name = short_tool_name(name, None);
                let failed = failed_ids.contains(id.as_str());
                push_tool_segment(&mut segments, &name, failed);
            }
            AssistantMessagePart::McpToolCall {
                name, service, id, ..
            } => {
                let name = short_tool_name(name, Some(service));
                let failed = failed_ids.contains(id.as_str());
                push_tool_segment(&mut segments, &name, failed);
            }
            AssistantMessagePart::ToolCallResponseJson { .. }
            | AssistantMessagePart::ToolCallErr { .. }
            | AssistantMessagePart::Thinking { .. } => {}
        }
    }

    if segments.is_empty() {
        return None;
    }

    // Keep at most the latest `MAX_TOOL_MARKERS` tool bursts so long tool loops
    // stay compact and recent activity stays visible.
    let total_tools = segments
        .iter()
        .filter(|segment| matches!(segment, TranscriptSegment::Tool { .. }))
        .count();
    let mut skip_tools = total_tools.saturating_sub(MAX_TOOL_MARKERS);
    let rendered: Vec<RenderedSegment> = segments
        .into_iter()
        .filter_map(|segment| match segment {
            TranscriptSegment::Text(text) => Some(RenderedSegment::Text(text)),
            TranscriptSegment::Tool {
                name,
                failed,
                count,
            } => {
                if skip_tools > 0 {
                    skip_tools -= 1;
                    return None;
                }
                let marker = match (failed, count) {
                    (false, 1) => format!("[called {name}]"),
                    (true, 1) => format!("[called {name} (failed)]"),
                    (false, n) => format!("[called {name} x{n}]"),
                    (true, n) => format!("[called {name} (failed) x{n}]"),
                };
                Some(RenderedSegment::Tool(marker))
            }
        })
        .collect();

    // Reserve space for all kept tool markers first so they are never dropped
    // or sliced in half, then spend the remaining budget on prose from the end.
    let tool_count = rendered
        .iter()
        .filter(|segment| matches!(segment, RenderedSegment::Tool(_)))
        .count();
    let tool_chars: usize = rendered
        .iter()
        .filter_map(|segment| match segment {
            RenderedSegment::Tool(marker) => Some(marker.chars().count()),
            RenderedSegment::Text(_) => None,
        })
        .sum::<usize>()
        + tool_count.saturating_sub(1);
    let mut text_budget = TRANSCRIPT_MESSAGE_CHARS.saturating_sub(tool_chars);
    let mut has_other_segments = tool_count > 0;

    let mut kept_rev: Vec<String> = Vec::with_capacity(rendered.len());
    for segment in rendered.into_iter().rev() {
        match segment {
            RenderedSegment::Tool(marker) => kept_rev.push(marker),
            RenderedSegment::Text(text) => {
                let separator = usize::from(has_other_segments);
                if text_budget <= separator {
                    continue;
                }
                let available = text_budget - separator;
                let clipped = take_tail_chars(&text, available);
                let clipped_chars = clipped.chars().count();
                if clipped_chars > 0 {
                    text_budget = text_budget.saturating_sub(clipped_chars + separator);
                    has_other_segments = true;
                    kept_rev.push(clipped);
                }
            }
        }
    }

    if kept_rev.is_empty() {
        return None;
    }
    kept_rev.reverse();
    Some(kept_rev.join("\n"))
}

fn push_tool_segment(segments: &mut Vec<TranscriptSegment>, name: &str, failed: bool) {
    if let Some(TranscriptSegment::Tool {
        name: prev_name,
        failed: prev_failed,
        count,
    }) = segments.last_mut()
        && prev_name == name
        && *prev_failed == failed
    {
        *count += 1;
        return;
    }
    segments.push(TranscriptSegment::Tool {
        name: name.to_owned(),
        failed,
        count: 1,
    });
}

fn short_tool_name<'a>(name: &'a str, service: Option<&'a str>) -> Cow<'a, str> {
    if let Some(service) = service {
        if service == agent_inmem_core::mcp::MACRO_INTERNAL_MCP_NAME || service.is_empty() {
            Cow::Borrowed(name)
        } else {
            Cow::Owned(format!("{service}/{name}"))
        }
    } else if let Some(rest) = name.strip_prefix(mcp_toolset::MANGLED_PREFIX) {
        match rest.split_once("__") {
            Some((svc, tool)) if svc == agent_inmem_core::mcp::MACRO_INTERNAL_MCP_NAME => {
                Cow::Borrowed(tool)
            }
            Some((svc, tool)) => Cow::Owned(format!("{svc}/{tool}")),
            None => Cow::Borrowed(name),
        }
    } else {
        Cow::Borrowed(name)
    }
}

fn take_tail_chars(text: &str, max_chars: usize) -> String {
    // The end of a long message is what the reply answers.
    let skip = text.chars().count().saturating_sub(max_chars);
    text.chars().skip(skip).collect()
}

const AGENT_CONTEXT_OPEN: &str = "<m-agent-context>";
const AGENT_CONTEXT_CLOSE: &str = "</m-agent-context>";

/// `text` without its hidden `<m-agent-context>` blocks: session metadata the
/// app prepends for the turn's model, which the opening line's model would
/// otherwise remark on instead of the user's words.
fn without_agent_context(text: &str) -> String {
    let mut rest = text;
    let mut kept = String::with_capacity(text.len());
    while let Some(start) = rest.find(AGENT_CONTEXT_OPEN) {
        kept.push_str(&rest[..start]);
        rest = match rest[start..].find(AGENT_CONTEXT_CLOSE) {
            Some(end) => &rest[start + end + AGENT_CONTEXT_CLOSE.len()..],
            None => "",
        };
    }
    kept.push_str(rest);
    kept
}
