//! Validated PresentationML newtypes, fractional ordering keys, and OOXML constants.

use std::fmt;
use std::str::FromStr;

use opc_core::{ContentType, ValidationError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// ECMA-376 PresentationML presentation main part content type (`.pptx`).
pub const PRESENTATION_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";

/// ECMA-376 macro-enabled PresentationML main part content type (`.pptm`).
pub const PRESENTATION_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml";

/// ECMA-376 PresentationML slideshow main part content type (`.ppsx`).
pub const SLIDESHOW_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml";

/// ECMA-376 macro-enabled PresentationML slideshow content type (`.ppsm`).
pub const SLIDESHOW_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml";

/// ECMA-376 PresentationML template main part content type (`.potx`).
pub const TEMPLATE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml";

/// ECMA-376 macro-enabled PresentationML template content type (`.potm`).
pub const TEMPLATE_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-powerpoint.template.macroEnabled.main+xml";

/// ECMA-376 PresentationML slide part content type.
pub const SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";

/// ECMA-376 transitional relationship type from presentation to slide.
pub const SLIDE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";

/// ISO/IEC 29500 strict relationship type from presentation to slide.
pub const SLIDE_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/slide";

/// ECMA-376 PresentationML XML namespace.
pub const PML_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// ISO/IEC 29500 strict PresentationML XML namespace.
pub const PML_NS_STRICT: &str = "http://purl.oclc.org/ooxml/presentationml/main";

/// ECMA-376 DrawingML XML namespace.
pub const DML_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// ISO/IEC 29500 strict DrawingML XML namespace.
pub const DML_NS_STRICT: &str = "http://purl.oclc.org/ooxml/drawingml/main";

/// ECMA-376 Markup Compatibility XML namespace (`mc:AlternateContent`).
pub const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// ECMA-376 OfficeDocument relationships XML namespace.
pub const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// ISO/IEC 29500 strict OfficeDocument relationships XML namespace.
pub const REL_NS_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

/// Minimum valid OOXML `p:sldId/@id` per ECMA-376 Part 1 §19.7.13 (`ST_SlideId`).
pub const MIN_OOXML_SLIDE_ID: u32 = 256;

/// Maximum valid OOXML `p:sldId/@id` per ECMA-376 Part 1 §19.7.13 (`ST_SlideId`: `< 2^31`).
pub const MAX_OOXML_SLIDE_ID: u32 = 2_147_483_647;

/// Accepted PresentationML main-part media types.
const PRESENTATION_MEDIA_TYPES: &[&str] = &[
    PRESENTATION_CONTENT_TYPE,
    PRESENTATION_MACRO_CONTENT_TYPE,
    SLIDESHOW_CONTENT_TYPE,
    SLIDESHOW_MACRO_CONTENT_TYPE,
    TEMPLATE_CONTENT_TYPE,
    TEMPLATE_MACRO_CONTENT_TYPE,
];

/// Returns `true` if `content_type` identifies a PresentationML main presentation part.
pub fn is_presentation_content_type(content_type: &ContentType) -> bool {
    let media = content_type.media_type();
    PRESENTATION_MEDIA_TYPES
        .iter()
        .any(|expected| media.eq_ignore_ascii_case(expected))
}

/// Validated non-empty identifier for a slide within a PresentationML deck.
///
/// For imported slides this holds the OOXML `p:sldId/@id` decimal value (e.g. `"256"`),
/// disambiguated with a `~N` suffix only if a malformed input repeats the same id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlideId(String);

impl SlideId {
    /// Parses and validates a non-empty slide identifier.
    ///
    /// Rejects empty strings, whitespace, control characters, path separators (`/` and `\`),
    /// and key delimiters (`|`).
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "SlideId";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "whitespace and control characters are not allowed",
            });
        }
        if raw.contains(['/', '\\', '|']) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "slashes and '|' delimiters are not allowed",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Constructs a `SlideId` from a numeric OOXML `p:sldId/@id` value (`>= 256`).
    pub fn from_ooxml_id(id: u32) -> Result<Self, ValidationError> {
        if !(MIN_OOXML_SLIDE_ID..=MAX_OOXML_SLIDE_ID).contains(&id) {
            return Err(ValidationError::InvalidFormat {
                kind: "SlideId",
                reason: "OOXML slide id must be within 256..=2147483647",
            });
        }
        Ok(Self(id.to_string()))
    }

    /// Underlying slide identifier string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Parses the identifier as a canonical decimal OOXML `p:sldId/@id` integer if it
    /// contains only ASCII digits without leading zeros or signs and fits the ECMA-376 range.
    pub fn ooxml_numeric_id(&self) -> Option<u32> {
        if self.0.is_empty()
            || self.0.starts_with('0')
            || !self.0.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        self.0
            .parse::<u32>()
            .ok()
            .filter(|id| (MIN_OOXML_SLIDE_ID..=MAX_OOXML_SLIDE_ID).contains(id))
    }
}

impl fmt::Display for SlideId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for SlideId {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for SlideId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for SlideId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SlideId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated non-empty identifier for a shape text body within a slide (`p:cNvPr/@id`).
///
/// When malformed decks repeat a `cNvPr/@id` on the same slide, subsequent occurrences are
/// deterministically disambiguated with a `~2`, `~3`, ... suffix.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapeId(String);

impl ShapeId {
    /// Parses and validates a non-empty shape identifier.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "ShapeId";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "whitespace and control characters are not allowed",
            });
        }
        if raw.contains('|') {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "'|' delimiter is not allowed",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Underlying shape identifier string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ShapeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ShapeId {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for ShapeId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for ShapeId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ShapeId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Zero-based index of a paragraph within a shape's text body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParagraphIndex(usize);

impl ParagraphIndex {
    /// Wraps a zero-based paragraph index.
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Returns the underlying zero-based index.
    pub const fn get(self) -> usize {
        self.0
    }
}

impl From<usize> for ParagraphIndex {
    fn from(index: usize) -> Self {
        Self(index)
    }
}

impl fmt::Display for ParagraphIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

const ORDER_DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ORDER_BASE: usize = 62;

/// Validated base-62 fractional ordering key in `(0, 1)` for deterministic slide ordering.
///
/// Keys compare lexicographically as ASCII strings and never end in `'0'`, guaranteeing
/// that a new key can always be generated strictly between any two ordered neighbors.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlideOrderKey(String);

impl SlideOrderKey {
    /// Parses and validates a base-62 fractional ordering key.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "SlideOrderKey";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.ends_with('0') {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "fractional order key must not end with '0'",
            });
        }
        if !raw.bytes().all(|b| ORDER_DIGITS.contains(&b)) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "fractional order key may only contain base-62 ASCII digits [0-9A-Za-z]",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Generates a key strictly between `low` and `high` (`None` denotes an open bound).
    ///
    /// If `low >= high` (possible when concurrent peers mint colliding keys), `high` is
    /// treated as open so the returned key is always valid.
    pub fn between(low: Option<&Self>, high: Option<&Self>) -> Self {
        let low_bytes = low.map_or(&b""[..], |k| k.0.as_bytes());
        let high_bytes = high
            .filter(|h| low.is_none_or(|l| l.0 < h.0))
            .map(|k| k.0.as_bytes());
        let key_bytes = midpoint(low_bytes, high_bytes);
        let key = String::from_utf8(key_bytes).expect("ORDER_DIGITS are valid ASCII");
        Self(key)
    }

    /// Generates `count` strictly ascending keys evenly distributed between `low` and `high`.
    pub fn keys_between(low: Option<&Self>, high: Option<&Self>, count: usize) -> Vec<Self> {
        if count == 0 {
            return Vec::new();
        }
        let middle = Self::between(low, high);
        if count == 1 {
            return vec![middle];
        }
        let before = (count - 1) / 2;
        let mut out = Self::keys_between(low, Some(&middle), before);
        out.push(middle.clone());
        out.extend(Self::keys_between(Some(&middle), high, count - 1 - before));
        out
    }

    /// Underlying base-62 key string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn digit_value(c: u8) -> usize {
    ORDER_DIGITS.iter().position(|&d| d == c).unwrap_or(0)
}

fn midpoint(low: &[u8], high: Option<&[u8]>) -> Vec<u8> {
    if let Some(high) = high {
        let mut shared = 0;
        while shared < high.len()
            && low.get(shared).copied().unwrap_or(ORDER_DIGITS[0]) == high[shared]
        {
            shared += 1;
        }
        if shared > 0 {
            let mut out = high[..shared].to_vec();
            let low_rest = low.get(shared..).unwrap_or(&[]);
            out.extend(midpoint(low_rest, Some(&high[shared..])));
            return out;
        }
    }
    let low_digit = low.first().map_or(0, |&c| digit_value(c));
    let high_digit = high.map_or(ORDER_BASE, |h| h.first().map_or(0, |&c| digit_value(c)));
    if high_digit - low_digit > 1 {
        return vec![ORDER_DIGITS[(low_digit + high_digit) / 2]];
    }
    if let Some(high) = high
        && high.len() > 1
    {
        return vec![high[0]];
    }
    let mut out = vec![ORDER_DIGITS[low_digit]];
    out.extend(midpoint(low.get(1..).unwrap_or(&[]), None));
    out
}

impl fmt::Display for SlideOrderKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for SlideOrderKey {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for SlideOrderKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for SlideOrderKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SlideOrderKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod test;
