//! IMAP identifiers and counters as distinct types, each validated where IMAP
//! has a rule. The raw value is read only at the wire and database edges.
use serde::{Deserialize, Serialize};
use std::num::{NonZeroU32, NonZeroU64};

/// A value outside an identifier's protocol range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{0} out of range")]
pub struct OutOfRange(pub &'static str);

macro_rules! nonzero_u32 {
    ($(#[$doc:meta])* $name:ident, $label:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(NonZeroU32);

        impl $name {
            /// The smallest valid value.
            pub const MIN: Self = Self(NonZeroU32::MIN);
            /// The largest valid value.
            pub const MAX: Self = Self(NonZeroU32::MAX);
            /// `None` for zero, which IMAP does not allow.
            pub const fn new(value: u32) -> Option<Self> {
                match NonZeroU32::new(value) {
                    Some(value) => Some(Self(value)),
                    None => None,
                }
            }
            /// The wire and database value.
            pub const fn get(self) -> u32 {
                self.0.get()
            }
        }
        impl TryFrom<u32> for $name {
            type Error = OutOfRange;
            fn try_from(value: u32) -> Result<Self, OutOfRange> {
                Self::new(value).ok_or(OutOfRange($label))
            }
        }
        /// PostgreSQL stores the unsigned 32-bit value in a BIGINT.
        impl TryFrom<i64> for $name {
            type Error = OutOfRange;
            fn try_from(value: i64) -> Result<Self, OutOfRange> {
                u32::try_from(value)
                    .ok()
                    .and_then(Self::new)
                    .ok_or(OutOfRange($label))
            }
        }
        impl From<$name> for i64 {
            fn from(value: $name) -> i64 {
                i64::from(value.get())
            }
        }
        impl From<$name> for u32 {
            fn from(value: $name) -> u32 {
                value.get()
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

nonzero_u32!(
    /// A message's UID within one UIDVALIDITY epoch (RFC 3501 §2.3.1.1): nonzero
    /// and strictly ascending as messages are added.
    Uid,
    "UID"
);
nonzero_u32!(
    /// A folder's UIDVALIDITY epoch (RFC 3501 §2.3.1.1): nonzero. UIDs are only
    /// comparable within one epoch.
    UidValidity,
    "UIDVALIDITY"
);
nonzero_u32!(
    /// The UID the server will assign next (RFC 3501 §2.3.1.1, UIDNEXT): every
    /// existing message's UID is below it.
    UidNext,
    "UIDNEXT"
);

impl Uid {
    /// The UID after this one, unless this is the largest.
    pub fn next(self) -> Option<Self> {
        self.get().checked_add(1).and_then(Self::new)
    }
    /// The UID before this one, unless this is the first.
    pub fn previous(self) -> Option<Self> {
        Self::new(self.get() - 1)
    }
}

impl UidNext {
    /// The highest UID an existing message can have, or `None` for an empty
    /// folder that has never assigned one.
    pub fn last_assigned(self) -> Option<Uid> {
        Uid::new(self.get() - 1)
    }
    /// Whether `uid` was assigned before this UIDNEXT was observed.
    pub fn covers(self, uid: Uid) -> bool {
        uid.get() < self.get()
    }
}

/// Longest folder id the engine issues or accepts.
pub const MAX_FOLDER_ID_BYTES: usize = 1024;

/// A folder's account-scoped identity: stable across renames, distinct from its
/// wire path. Nonempty, bounded and free of control characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FolderId(String);

impl FolderId {
    /// Validate a folder id.
    pub fn new(value: impl Into<String>) -> Result<Self, OutOfRange> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_FOLDER_ID_BYTES
            || value.chars().any(char::is_control)
        {
            return Err(OutOfRange("folder id"));
        }
        Ok(Self(value))
    }
    /// The id as stored and as hosts see it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for FolderId {
    type Error = OutOfRange;
    fn try_from(value: String) -> Result<Self, OutOfRange> {
        Self::new(value)
    }
}
impl From<FolderId> for String {
    fn from(value: FolderId) -> String {
        value.0
    }
}
/// Folder id literals in tests.
#[cfg(test)]
impl From<&str> for FolderId {
    fn from(value: &str) -> Self {
        Self::new(value).expect("test folder ids are valid")
    }
}
/// Maps keyed by folder id are read with a borrowed id.
impl std::borrow::Borrow<str> for FolderId {
    fn borrow(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for FolderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Longest message id the engine issues or accepts.
pub const MAX_MESSAGE_ID_BYTES: usize = 1024;

/// A message's account-scoped identity, stable across moves. A draft keeps
/// its id when it is sent, so one type names both. Nonempty, bounded and free
/// of control characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MessageId(String);

impl MessageId {
    /// Validate a message id.
    pub fn new(value: impl Into<String>) -> Result<Self, OutOfRange> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_MESSAGE_ID_BYTES
            || value.chars().any(char::is_control)
        {
            return Err(OutOfRange("message id"));
        }
        Ok(Self(value))
    }
    /// The id as stored and as hosts see it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for MessageId {
    type Error = OutOfRange;
    fn try_from(value: String) -> Result<Self, OutOfRange> {
        Self::new(value)
    }
}
impl From<MessageId> for String {
    fn from(value: MessageId) -> String {
        value.0
    }
}
/// Message id literals in tests.
#[cfg(test)]
impl From<&str> for MessageId {
    fn from(value: &str) -> Self {
        Self::new(value).expect("test message ids are valid")
    }
}
/// Message id comparisons and lookups with literals in tests.
#[cfg(test)]
impl PartialEq<&str> for MessageId {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}
#[cfg(test)]
impl PartialEq<str> for MessageId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}
#[cfg(test)]
impl PartialEq<String> for MessageId {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}
#[cfg(test)]
impl PartialEq<MessageId> for String {
    fn eq(&self, other: &MessageId) -> bool {
        *self == other.0
    }
}
#[cfg(test)]
impl std::borrow::Borrow<String> for MessageId {
    fn borrow(&self) -> &String {
        &self.0
    }
}
/// Maps keyed by message id are read with a borrowed id.
impl std::borrow::Borrow<str> for MessageId {
    fn borrow(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for MessageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// An opaque journal position the engine issued for one folder. Hosts store it
/// and hand it back; only the engine reads it, and an outdated one is refused.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JournalPosition(String);

impl JournalPosition {
    /// A position the host stored earlier.
    pub fn new(value: String) -> Self {
        Self(value)
    }
    /// The stored form.
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// The stored form, owned.
    pub fn into_string(self) -> String {
        self.0
    }
}

/// Deepest MIME part path an attachment read accepts.
pub const MAX_PART_DEPTH: usize = 32;

/// A MIME part addressed by its 1-based position at each level, as in
/// `1.2.3`; `0` is the whole message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PartPath {
    /// The message itself.
    Whole,
    /// A nested part, at most `MAX_PART_DEPTH` levels deep.
    Nested(Vec<std::num::NonZeroU16>),
}

impl std::str::FromStr for PartPath {
    type Err = OutOfRange;
    fn from_str(value: &str) -> Result<Self, OutOfRange> {
        use nom::{
            Parser,
            character::complete::{char, u16},
            combinator::all_consuming,
            multi::separated_list1,
        };
        if value == "0" {
            return Ok(Self::Whole);
        }
        let parsed: nom::IResult<&str, Vec<u16>> =
            all_consuming(separated_list1(char('.'), u16)).parse(value);
        let (_, levels) = parsed.map_err(|_| OutOfRange("MIME part"))?;
        if levels.len() > MAX_PART_DEPTH {
            return Err(OutOfRange("MIME part"));
        }
        levels
            .into_iter()
            .map(|level| std::num::NonZeroU16::new(level).ok_or(OutOfRange("MIME part")))
            .collect::<Result<Vec<_>, _>>()
            .map(Self::Nested)
    }
}

impl std::fmt::Display for PartPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Whole => f.write_str("0"),
            Self::Nested(levels) => {
                for (index, level) in levels.iter().enumerate() {
                    if index > 0 {
                        f.write_str(".")?;
                    }
                    write!(f, "{level}")?;
                }
                Ok(())
            }
        }
    }
}

/// A folder projection's generation. A rebuild advances it, which outdates
/// every journal position issued before; it never goes back.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct FolderGeneration(u32);

impl FolderGeneration {
    /// The generation after a rebuild, saturating at the largest.
    pub fn advanced(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// A CONDSTORE mod-sequence (RFC 7162 §3.1.1): a nonzero 63-bit counter that
/// only grows within one UIDVALIDITY epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct ModSeq(NonZeroU64);

impl ModSeq {
    /// The largest value RFC 7162 allows, 2^63 - 1.
    pub const MAX_VALUE: u64 = i64::MAX as u64;
    /// `None` for zero or a value above `MAX_VALUE`.
    pub const fn new(value: u64) -> Option<Self> {
        if value > Self::MAX_VALUE {
            return None;
        }
        match NonZeroU64::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
    /// The wire value.
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}
impl TryFrom<u64> for ModSeq {
    type Error = OutOfRange;
    fn try_from(value: u64) -> Result<Self, OutOfRange> {
        Self::new(value).ok_or(OutOfRange("MODSEQ"))
    }
}
/// PostgreSQL stores it in a BIGINT; every valid value fits.
impl TryFrom<i64> for ModSeq {
    type Error = OutOfRange;
    fn try_from(value: i64) -> Result<Self, OutOfRange> {
        u64::try_from(value)
            .ok()
            .and_then(Self::new)
            .ok_or(OutOfRange("MODSEQ"))
    }
}
impl From<ModSeq> for u64 {
    fn from(value: ModSeq) -> u64 {
        value.get()
    }
}
impl From<ModSeq> for i64 {
    fn from(value: ModSeq) -> i64 {
        // `new` caps the value at i64::MAX.
        value.get() as i64
    }
}
impl std::fmt::Display for ModSeq {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A UID literal in a test.
#[cfg(test)]
pub(crate) fn test_uid(value: u32) -> Uid {
    Uid::new(value).expect("test UIDs are nonzero")
}

/// UID literals in a test.
#[cfg(test)]
pub(crate) fn test_uids(values: &[u32]) -> Vec<Uid> {
    values.iter().copied().map(test_uid).collect()
}

#[cfg(test)]
mod test;
