//! Terminal screen snapshots, dialog state-matching tokens, and type-safe
//! logical keypresses.

use std::borrow::Cow;

use super::harness::AgentStatus;

/// Maximum retained bytes for a normalized terminal screen snapshot (256 KiB).
pub const MAX_SCREEN_BYTES: usize = 256 * 1024;

/// Normalized terminal screen text (CRLF normalized to LF, bounded to
/// [`MAX_SCREEN_BYTES`]).
///
/// Using a distinct type prevents accidentally confusing user prompts or raw
/// transcript lines with visible TUI screen contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenSnapshot(String);

impl ScreenSnapshot {
    /// Normalize CRLF line endings to LF and bound the snapshot size at a
    /// valid UTF-8 character boundary.
    #[must_use]
    pub fn new(raw: impl AsRef<str>) -> Self {
        let normalized = raw.as_ref().replace("\r\n", "\n");
        if normalized.len() <= MAX_SCREEN_BYTES {
            return Self(normalized);
        }
        let mut end = MAX_SCREEN_BYTES;
        while end > 0 && !normalized.is_char_boundary(end) {
            end -= 1;
        }
        Self(normalized[..end].to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Iterate over every line with surrounding whitespace trimmed.
    pub fn lines_trimmed(&self) -> impl Iterator<Item = &str> {
        self.0.lines().map(str::trim)
    }

    /// Explicit equality check used to verify a dialog did not change between
    /// inspection and keypress delivery.
    #[must_use]
    pub fn matches_unchanged(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl From<&str> for ScreenSnapshot {
    fn from(raw: &str) -> Self {
        Self::new(raw)
    }
}

impl From<String> for ScreenSnapshot {
    fn from(raw: String) -> Self {
        Self::new(raw)
    }
}

/// Monotonic dialog-asking generation counter owned by a turn follower.
///
/// Distinct from [`StateChangeSeq`] so the two `u64` counters can never be
/// swapped at a call site.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DialogGeneration(u64);

impl DialogGeneration {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Monotonic multiplexer state-change sequence number reported by Herdr.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateChangeSeq(u64);

impl StateChangeSeq {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// Captures the exact visible dialog and multiplexer sequence number so a
/// delayed remote reply only presses keys when the exact same blocked dialog
/// is still on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogIdentity {
    pub seq: StateChangeSeq,
    pub screen: ScreenSnapshot,
}

impl DialogIdentity {
    #[must_use]
    pub fn new(seq: StateChangeSeq, screen: ScreenSnapshot) -> Self {
        Self { seq, screen }
    }

    /// Returns `true` only when the agent is still [`AgentStatus::Blocked`],
    /// its state-change sequence has not advanced, and the visible screen is
    /// byte-for-byte unchanged.
    #[must_use]
    pub fn matches(
        &self,
        current_seq: StateChangeSeq,
        current_screen: &ScreenSnapshot,
        status: AgentStatus,
    ) -> bool {
        status == AgentStatus::Blocked
            && self.seq == current_seq
            && self.screen.matches_unchanged(current_screen)
    }
}

/// Type-safe logical terminal keypress sent to a steering backend.
///
/// Constraining keypresses to an enum prevents arbitrary shell/control
/// sequences from slipping into `send_keys`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogicalKey {
    Char(char),
    Number(u8),
    Enter,
    Esc,
    Custom(&'static str),
}

impl LogicalKey {
    /// Render the key name understood by Herdr (`hc send-keys` / `herdr send-keys`).
    #[must_use]
    pub fn as_herdr_key(self) -> Cow<'static, str> {
        match self {
            Self::Char(ch) => Cow::Owned(ch.to_string()),
            Self::Number(digit) => Cow::Owned(digit.to_string()),
            Self::Enter => Cow::Borrowed("enter"),
            Self::Esc => Cow::Borrowed("esc"),
            Self::Custom(name) => Cow::Borrowed(name),
        }
    }
}
