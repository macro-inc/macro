//! Conservative native control decisions, independent of terminal I/O.

use super::acp_agent::TuiAgent;
use super::cli::AgentStatus;

#[cfg(test)]
mod test;

/// Only dialogs with an explicit, known affirmative shortcut can be answered
/// remotely. Other questions remain interactive in the native TUI.
pub(crate) fn approve_key(kind: TuiAgent, screen: &str) -> Option<&'static str> {
    match kind {
        TuiAgent::Codex
            if screen.contains("Would you like to") && screen.contains("1. Yes, proceed (y)") =>
        {
            Some("y")
        }
        TuiAgent::Claude
            if screen.contains("Do you want to proceed?") && screen.contains("1. Yes") =>
        {
            Some("1")
        }
        _ => None,
    }
}

/// One answer of a Claude Code select dialog that has no "Do you want to
/// proceed?" question, such as its app access request ("Claude wants to use
/// Device Hub"), and the keys that pick it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuChoice {
    pub name: String,
    pub keys: Vec<String>,
}

/// The allowing answers of a Claude Code select dialog ("Enter to confirm ·
/// Esc to cancel"), with the keys that pick each. Its denying answers are
/// left out: Esc cancels the dialog, which denies. Only a dialog whose answers
/// sit one per line, aligned under the cursor, is read; anything else stays
/// interactive in the native TUI.
pub(crate) fn select_menu(kind: TuiAgent, screen: &str) -> Option<Vec<MenuChoice>> {
    if kind != TuiAgent::Claude || exit_confirmation(kind, screen) {
        return None;
    }
    let lines: Vec<&str> = screen.lines().collect();
    let footer = lines.iter().rposition(|line| {
        let line = line.trim();
        line.starts_with("Enter to confirm") && line.contains("Esc to cancel")
    })?;
    let end = lines[..footer]
        .iter()
        .rposition(|line| !line.trim().is_empty())?
        + 1;
    let start = lines[..end]
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |blank| blank + 1);
    let block = &lines[start..end];
    let mut cursors = block
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim_start().starts_with('❯'));
    let (cursor, cursor_line) = cursors.next()?;
    if cursors.next().is_some() {
        return None;
    }
    let (marker, label) = cursor_line.split_once('❯')?;
    let indent =
        marker.chars().count() + 1 + (label.chars().count() - label.trim_start().chars().count());
    let mut choices = Vec::new();
    for (index, line) in block.iter().enumerate() {
        let name = if index == cursor {
            label.trim()
        } else {
            let leading = line.chars().count() - line.trim_start().chars().count();
            if leading != indent {
                return None;
            }
            line.trim()
        };
        let (number, name) = match lazy_regex::regex_captures!(r"^(\d)\. (.+)$", name) {
            Some((_, number, name)) => (Some(number), name),
            None => (None, name),
        };
        if name.is_empty() || name.starts_with("Deny") || name.starts_with("No") {
            continue;
        }
        let keys = match number {
            Some(number) => vec![number.to_owned()],
            None => {
                let step = if index > cursor { "down" } else { "up" };
                let mut keys = vec![step.to_owned(); index.abs_diff(cursor)];
                keys.push("enter".to_owned());
                keys
            }
        };
        choices.push(MenuChoice {
            name: name.to_owned(),
            keys,
        });
    }
    (!choices.is_empty()).then_some(choices)
}

/// Claude Code's exit confirmation, shown when Ctrl-C is pressed again while
/// background work runs. Its Esc answer is "Stay", which keeps the session.
pub(crate) fn exit_confirmation(kind: TuiAgent, screen: &str) -> bool {
    kind == TuiAgent::Claude
        && screen.contains("Exit and stop tasks")
        && screen.contains("Stay")
        && screen.contains("Esc to cancel")
}

/// A dialog's own "don't ask again" answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NativeAlways {
    /// The key that picks it.
    pub key: String,
    /// The dialog's wording, which says what it will remember.
    pub name: String,
}

/// The dialog's own "don't ask again" answer, when it shows one with a known
/// shortcut: Codex labels each answer `(key)`, Claude Code takes its number.
pub(crate) fn always_choice(kind: TuiAgent, screen: &str) -> Option<NativeAlways> {
    screen.lines().find_map(|line| {
        let (_, number, name, shortcut) = lazy_regex::regex_captures!(
            r"^\s*[›❯>]?\s*(\d+)\. (Yes, (?:and don't ask again|allow all).*?)(?: \(([^()]+)\))?\s*$",
            line
        )?;
        let key = match kind {
            TuiAgent::Codex if shortcut.chars().count() == 1 => shortcut,
            TuiAgent::Codex => return None,
            TuiAgent::Claude => number,
        };
        Some(NativeAlways {
            key: key.to_owned(),
            name: name.to_owned(),
        })
    })
}

/// A reply may affect only the same visible dialog and native state generation.
pub(crate) fn same_dialog(
    before: &str,
    after: &str,
    expected_seq: u64,
    actual_seq: u64,
    status: AgentStatus,
) -> bool {
    status == AgentStatus::Blocked && expected_seq == actual_seq && before == after
}
