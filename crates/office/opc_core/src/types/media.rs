//! Validated relationship identifiers, relationship types, content types, and deterministic id sources.

use std::fmt;
use std::ops::Range;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const RANDOM_REL_ID_MIN: u64 = 1_000_000;
const RANDOM_REL_ID_MAX: u64 = 1_000_000_000;

/// Validated OPC relationship identifier (non-empty XML `NCName`, e.g. `rId1`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelId(String);

impl RelId {
    /// Parses and validates an XML `NCName` relationship identifier.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "RelId";
        let mut chars = raw.chars();
        let Some(first) = chars.next() else {
            return Err(ValidationError::Empty { kind: KIND });
        };
        if !is_ncname_start(first) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must start with an XML NCName start character (letter or '_')",
            });
        }
        if !chars.all(is_ncname_char) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "contains characters invalid in an XML NCName",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Underlying relationship id string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_ncname_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && c.is_alphabetic())
}

fn is_ncname_char(c: char) -> bool {
    is_ncname_start(c)
        || c.is_ascii_digit()
        || matches!(c, '-' | '.' | '\u{00B7}')
        || (!c.is_ascii() && c.is_alphanumeric())
}

impl fmt::Display for RelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RelId {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for RelId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for RelId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RelId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Deterministic pseudo-random identifier source for collision-free concurrent CRDT edits.
///
/// Seed each editing peer with a distinct `u64` (e.g. derived from its peer id) so
/// concurrently created relationship ids and part names do not collide on merge.
#[derive(Debug)]
pub struct IdSource(AtomicU64);

impl IdSource {
    /// Creates an id source initialized with `seed`.
    pub fn new(seed: u64) -> Self {
        Self(AtomicU64::new(seed))
    }

    /// Returns the next splitmix64 value.
    pub fn next_u64(&self) -> u64 {
        let state = self
            .0
            .fetch_add(SPLITMIX_GAMMA, Ordering::Relaxed)
            .wrapping_add(SPLITMIX_GAMMA);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns the next pseudo-random integer in `range`.
    pub fn next_in(&self, range: Range<u64>) -> u64 {
        let span = range.end.saturating_sub(range.start).max(1);
        range.start + (self.next_u64() % span)
    }

    /// Allocates a collision-resistant relationship identifier (`rId<random>`).
    pub fn next_rel_id(&self) -> RelId {
        let num = self.next_in(RANDOM_REL_ID_MIN..RANDOM_REL_ID_MAX);
        RelId(format!("rId{num}"))
    }
}

/// Validated OPC relationship type URI.
///
/// Only format-agnostic, package-level OPC relationship type constants are defined here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelType(String);

impl RelType {
    /// Package → main office document part (ECMA-376 transitional).
    pub const OFFICE_DOCUMENT: &'static str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    /// Package → main office document part (ISO/IEC 29500 strict).
    pub const OFFICE_DOCUMENT_STRICT: &'static str =
        "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";
    /// Package → core properties metadata part.
    pub const CORE_PROPERTIES: &'static str =
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
    /// Package → extended properties metadata part.
    pub const EXTENDED_PROPERTIES: &'static str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
    /// Package → thumbnail part.
    pub const THUMBNAIL: &'static str =
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail";

    /// Parses and validates a non-empty URI relationship type.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "RelType";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "whitespace and control characters are not allowed",
            });
        }
        if raw.contains(['<', '>', '"', '\'', '\\']) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "XML markup or backslash characters are not allowed",
            });
        }
        let Some((scheme, rest)) = raw.split_once(':') else {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must be a URI with a scheme prefix",
            });
        };
        let mut scheme_chars = scheme.bytes();
        let valid_scheme = scheme_chars.next().is_some_and(|b| b.is_ascii_alphabetic())
            && scheme_chars.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if !valid_scheme || rest.is_empty() {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "invalid URI scheme",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Constructs the package-level `OFFICE_DOCUMENT` relationship type.
    pub fn office_document() -> Self {
        Self(Self::OFFICE_DOCUMENT.to_owned())
    }

    /// Constructs the package-level `OFFICE_DOCUMENT_STRICT` relationship type.
    pub fn office_document_strict() -> Self {
        Self(Self::OFFICE_DOCUMENT_STRICT.to_owned())
    }

    /// Constructs the package-level `CORE_PROPERTIES` relationship type.
    pub fn core_properties() -> Self {
        Self(Self::CORE_PROPERTIES.to_owned())
    }

    /// Constructs the package-level `EXTENDED_PROPERTIES` relationship type.
    pub fn extended_properties() -> Self {
        Self(Self::EXTENDED_PROPERTIES.to_owned())
    }

    /// Constructs the package-level `THUMBNAIL` relationship type.
    pub fn thumbnail() -> Self {
        Self(Self::THUMBNAIL.to_owned())
    }

    /// Underlying URI string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RelType {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for RelType {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for RelType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RelType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated MIME / OPC media type (`type/subtype` with optional `; key=value` parameters).
///
/// Only format-agnostic, package-level OPC content-type constants are defined here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentType(String);

impl ContentType {
    /// OPC relationships part content type.
    pub const RELATIONSHIPS: &'static str =
        "application/vnd.openxmlformats-package.relationships+xml";
    /// Generic XML content type.
    pub const XML: &'static str = "application/xml";
    /// OPC core properties metadata content type.
    pub const CORE_PROPERTIES: &'static str =
        "application/vnd.openxmlformats-package.core-properties+xml";

    /// Parses and validates a MIME / OPC media type string.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "ContentType";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "control characters and NUL bytes are not allowed",
            });
        }
        if raw.starts_with(char::is_whitespace) || raw.ends_with(char::is_whitespace) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "leading or trailing whitespace is not allowed",
            });
        }

        let mut segments = raw.split(';');
        let media = segments.next().unwrap_or("");
        let Some((ty, subtype)) = media.split_once('/') else {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must have 'type/subtype' form",
            });
        };
        if !is_mime_token(ty) || !is_mime_token(subtype) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "type and subtype must be non-empty MIME tokens without whitespace",
            });
        }

        for param in segments {
            let trimmed = param.trim();
            let Some((key, val)) = trimmed.split_once('=') else {
                return Err(ValidationError::InvalidFormat {
                    kind: KIND,
                    reason: "parameters must have 'key=value' form",
                });
            };
            if !is_mime_token(key) || val.is_empty() {
                return Err(ValidationError::InvalidFormat {
                    kind: KIND,
                    reason: "invalid parameter key or empty value",
                });
            }
        }

        Ok(Self(raw.to_owned()))
    }

    /// Constructs the OPC `RELATIONSHIPS` content type.
    pub fn relationships() -> Self {
        Self(Self::RELATIONSHIPS.to_owned())
    }

    /// Constructs the generic `XML` content type.
    pub fn xml() -> Self {
        Self(Self::XML.to_owned())
    }

    /// Constructs the OPC `CORE_PROPERTIES` content type.
    pub fn core_properties() -> Self {
        Self(Self::CORE_PROPERTIES.to_owned())
    }

    /// Full content-type string including any parameters.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Media type portion (`type/subtype`) before any `;` parameters.
    pub fn media_type(&self) -> &str {
        self.0.split(';').next().unwrap_or(&self.0)
    }
}

fn is_mime_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
            b > 0x20
                && b < 0x7f
                && !matches!(
                    b,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                )
        })
}

impl fmt::Display for ContentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ContentType {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for ContentType {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for ContentType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ContentType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}
