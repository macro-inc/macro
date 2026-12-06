//! A tool call the model wrote as reply text instead of calling the tool.
//!
//! Gemini sometimes writes a call in its own internal syntax as plain text,
//! a line starting `call:default_api:ExecuteCode{...}`, and ends the turn. No
//! tool runs and the reader gets the call as the answer. The stream holds
//! back any line that could be such a call until it can tell, so a call the
//! loop retries never reaches the reader.
//!
//! Only the `call:default_api:` line shape is caught; Gemini's other text
//! shape, a `tool_code` block printing `default_api.Tool(...)`, is not.

use rig_core::OneOrMany;
use rig_core::message::AssistantContent;

#[cfg(test)]
mod test;

/// How Gemini starts a function call it writes as text: its tools sit in a
/// namespace it calls `default_api`.
const TEXT_TOOL_CALL_MARKER: &str = "call:default_api:";

/// Whether a line of reply text is a tool call written as text.
fn is_call_line(line: &str) -> bool {
    line.trim_start().starts_with(TEXT_TOOL_CALL_MARKER)
}

/// Whether a model reply is only text and writes a tool call in it: a reply
/// that called nothing, so the loop would end the turn on it.
pub(crate) fn is_text_tool_call(content: &OneOrMany<AssistantContent>) -> bool {
    let mut text = String::new();
    for part in content.iter() {
        match part {
            AssistantContent::Text(part) => text.push_str(&part.text),
            AssistantContent::ToolCall(_) => return false,
            AssistantContent::Reasoning(_) | AssistantContent::Image(_) => {}
        }
    }
    text.lines().any(is_call_line)
}

/// Holds back reply text that may be a tool call written as text, one model
/// reply at a time.
///
/// Text passes through line by line. A line is held while it could still
/// start with [`TEXT_TOOL_CALL_MARKER`]; once it does, the rest of the reply
/// is held too, until the loop either retries the reply ([`Self::discard`])
/// or keeps it ([`Self::flush`]).
#[derive(Default)]
pub(crate) struct TextCallGuard {
    /// Text not yet passed on: the start of the current line, or everything
    /// from a call line on.
    held: String,
    /// The current line has been passed on: it is not a call.
    line_passed: bool,
    /// A call line started; everything after it is held.
    holding_call: bool,
}

impl TextCallGuard {
    /// Take a text delta and return the text that can be passed on now.
    pub(crate) fn push(&mut self, delta: &str) -> String {
        if self.holding_call {
            self.held.push_str(delta);
            return String::new();
        }
        let mut out = String::new();
        let mut rest = delta;
        while !rest.is_empty() {
            let (chunk, ends_line) = match rest.find('\n') {
                Some(end) => (&rest[..=end], true),
                None => (rest, false),
            };
            rest = &rest[chunk.len()..];
            if self.line_passed {
                out.push_str(chunk);
            } else {
                self.held.push_str(chunk);
                if is_call_line(&self.held) {
                    self.holding_call = true;
                    self.held.push_str(rest);
                    return out;
                }
                if !ends_line && TEXT_TOOL_CALL_MARKER.starts_with(self.held.trim_start()) {
                    // Still a possible call: wait for more of the line.
                    continue;
                }
                out.push_str(&self.held);
                self.held.clear();
                self.line_passed = true;
            }
            if ends_line {
                self.line_passed = false;
            }
        }
        out
    }

    /// The reply stands: return what was held, and start the next reply.
    pub(crate) fn flush(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        *self = Self::default();
        held
    }

    /// The reply was thrown away: drop what was held, and start the next one.
    pub(crate) fn discard(&mut self) {
        *self = Self::default();
    }

    /// The loop threw the reply away for another reason (it called a tool
    /// that was not loaded) without asking whether it stands: return what
    /// was held unless it is a call written as text, which never reaches the
    /// reader, and start the next reply.
    pub(crate) fn abandon(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        let holding_call = self.holding_call;
        *self = Self::default();
        if holding_call { String::new() } else { held }
    }
}
