//! `clipboard.check`: whether a vault secret is on the agent's clipboard,
//! from the marks its secrets capability writes
//! (`packages/teammate/behavior/capabilities/secrets/clipboard.ts`) under
//! `state/shared/clipboard-secrets`, each holding when its time is up in
//! Unix seconds. A mark counts until then by this computer's clock; one that
//! isn't a number of up to 12 digits counts, and so does every mark when the
//! clock can't be read. No marks directory is no secret.

use std::time::{SystemTime, UNIX_EPOCH};

use rustix::fs::Dir;
use teammate_guest_protocol::command::ClipboardOutcome;

use super::{AgentHomeConfig, open_beneath, open_home, read_small};

/// The most of a mark read.
const MAX_MARK_BYTES: u64 = 32;
/// The longest time a mark may hold, in digits.
const MAX_MARK_DIGITS: usize = 12;
/// Marks looked at before the clipboard counts as holding a secret.
const MAX_MARKS: usize = 1024;

/// Now in Unix seconds, if the clock can be read.
pub(super) fn now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

pub(super) fn check(config: &AgentHomeConfig, now: Option<u64>) -> ClipboardOutcome {
    let span = tracing::Span::current();
    let Some(now) = now else {
        tracing::warn!("the clock can't be read: the clipboard counts as holding a secret");
        return ClipboardOutcome::Secret {};
    };
    let marks = match open_home(config)
        .and_then(|home| open_beneath(&home, &config.state.join(&config.clipboard_marks)))
    {
        Ok(marks) => marks,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            span.record("marks", 0);
            return ClipboardOutcome::Clear {};
        }
        Err(error) => {
            tracing::warn!(error = %error, "the clipboard's marks could not be opened");
            return ClipboardOutcome::Failed {};
        }
    };
    let entries = match Dir::read_from(&marks) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(error = %error, "the clipboard's marks could not be listed");
            return ClipboardOutcome::Failed {};
        }
    };
    let mut seen = 0usize;
    let mut outcome = ClipboardOutcome::Clear {};
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(error = %error, "the clipboard's marks could not be listed");
                return ClipboardOutcome::Failed {};
            }
        };
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if name == "." || name == ".." {
            continue;
        }
        seen += 1;
        if seen > MAX_MARKS {
            outcome = ClipboardOutcome::Secret {};
            break;
        }
        let mark = match read_small(&marks, name, MAX_MARK_BYTES) {
            // Not a file: not a mark.
            Ok(None) => continue,
            Ok(Some(mark)) => mark,
            Err(error) => {
                tracing::warn!(error = %error, "a clipboard mark could not be read");
                return ClipboardOutcome::Failed {};
            }
        };
        if holds(&mark, now) {
            outcome = ClipboardOutcome::Secret {};
            break;
        }
    }
    span.record("marks", seen);
    outcome
}

/// Whether `mark` holds at `now`: a time still to come, or not a time.
pub(super) fn holds(mark: &[u8], now: u64) -> bool {
    let digits: Vec<u8> = mark
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if digits.is_empty()
        || digits.len() > MAX_MARK_DIGITS
        || !digits.iter().all(u8::is_ascii_digit)
    {
        return true;
    }
    std::str::from_utf8(&digits)
        .ok()
        .and_then(|digits| digits.parse::<u64>().ok())
        .is_none_or(|ends| ends > now)
}
