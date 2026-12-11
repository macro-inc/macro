//! Validated WordprocessingML / Lexical value types and OOXML constants.

use std::fmt;
use std::ops::{BitAnd, BitOr, BitOrAssign};
use std::str::FromStr;

use opc_core::{ContentType, ValidationError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// ECMA-376 WordprocessingML document main part content type (`.docx`).
pub const DOCUMENT_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

/// ECMA-376 macro-enabled WordprocessingML main part content type (`.docm`).
pub const DOCUMENT_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-word.document.macroEnabled.main+xml";

/// ECMA-376 WordprocessingML template main part content type (`.dotx`).
pub const TEMPLATE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";

/// ECMA-376 macro-enabled WordprocessingML template content type (`.dotm`).
pub const TEMPLATE_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-word.template.macroEnabledTemplate.main+xml";

/// ECMA-376 WordprocessingML styles part content type.
pub const STYLES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";

/// ECMA-376 WordprocessingML numbering part content type.
pub const NUMBERING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";

/// ECMA-376 relationship type from document to styles.
pub const STYLES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

/// ISO/IEC 29500 strict relationship type from document to styles.
pub const STYLES_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/styles";

/// ECMA-376 relationship type from document to numbering.
pub const NUMBERING_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";

/// ISO/IEC 29500 strict relationship type from document to numbering.
pub const NUMBERING_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/numbering";

/// ECMA-376 relationship type from document to embedded image.
pub const IMAGE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// ECMA-376 relationship type from document to hyperlink.
pub const HYPERLINK_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";

/// ISO/IEC 29500 strict relationship type from document to hyperlink.
pub const HYPERLINK_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/hyperlink";

/// ECMA-376 WordprocessingML XML namespace.
pub const WML_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// ISO/IEC 29500 strict WordprocessingML XML namespace.
pub const WML_NS_STRICT: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";

/// ECMA-376 DrawingML XML namespace.
pub const DML_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// ISO/IEC 29500 strict DrawingML XML namespace.
pub const DML_NS_STRICT: &str = "http://purl.oclc.org/ooxml/drawingml/main";

/// ECMA-376 WordprocessingDrawing XML namespace.
pub const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";

/// ISO/IEC 29500 strict WordprocessingDrawing XML namespace.
pub const WP_NS_STRICT: &str = "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing";

/// ECMA-376 Markup Compatibility XML namespace (`mc:AlternateContent`).
pub const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// ECMA-376 OfficeDocument relationships XML namespace.
pub const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// ISO/IEC 29500 strict OfficeDocument relationships XML namespace.
pub const REL_NS_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

/// Legacy VML XML namespace (used for `<w:pict><v:imagedata .../>`).
pub const VML_NS: &str = "urn:schemas-microsoft-com:vml";

/// Accepted WordprocessingML main-part media types.
const WORD_MEDIA_TYPES: &[&str] = &[
    DOCUMENT_CONTENT_TYPE,
    DOCUMENT_MACRO_CONTENT_TYPE,
    TEMPLATE_CONTENT_TYPE,
    TEMPLATE_MACRO_CONTENT_TYPE,
];

/// Returns `true` if `content_type` identifies a WordprocessingML main document part.
pub fn is_word_content_type(content_type: &ContentType) -> bool {
    let media = content_type.media_type();
    WORD_MEDIA_TYPES
        .iter()
        .any(|expected| media.eq_ignore_ascii_case(expected))
}

/// Validated non-empty stable identifier for a top-level block in a Word/Lexical document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(String);

impl BlockId {
    /// Parses and validates a non-empty block identifier.
    ///
    /// Rejects empty strings, ASCII control characters, whitespace, path separators (`/` and `\`),
    /// and key delimiters (`|`).
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "BlockId";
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

    /// Returns the underlying string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for BlockId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for BlockId {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for BlockId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for BlockId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated heading level in the closed range `1..=6` matching Lexical (`h1`..`h6`) and
/// WordprocessingML (`Heading1`..`Heading6`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeadingLevel(u8);

impl HeadingLevel {
    /// Heading level 1 (`h1` / `Heading1`).
    pub const H1: Self = Self(1);
    /// Heading level 2 (`h2` / `Heading2`).
    pub const H2: Self = Self(2);
    /// Heading level 3 (`h3` / `Heading3`).
    pub const H3: Self = Self(3);
    /// Heading level 4 (`h4` / `Heading4`).
    pub const H4: Self = Self(4);
    /// Heading level 5 (`h5` / `Heading5`).
    pub const H5: Self = Self(5);
    /// Heading level 6 (`h6` / `Heading6`).
    pub const H6: Self = Self(6);

    /// Validates and constructs a heading level in `1..=6`.
    pub fn new(level: u8) -> Result<Self, ValidationError> {
        if (1..=6).contains(&level) {
            Ok(Self(level))
        } else {
            Err(ValidationError::InvalidFormat {
                kind: "HeadingLevel",
                reason: "heading level must be between 1 and 6",
            })
        }
    }

    /// Returns the numeric heading level (`1..=6`).
    pub const fn get(self) -> u8 {
        self.0
    }

    /// Returns the Lexical heading tag (`"h1"`..`"h6"`).
    pub const fn lexical_tag(self) -> &'static str {
        match self.0 {
            1 => "h1",
            2 => "h2",
            3 => "h3",
            4 => "h4",
            5 => "h5",
            _ => "h6",
        }
    }

    /// Returns the canonical WordprocessingML paragraph style ID (`"Heading1"`..`"Heading6"`).
    pub const fn wml_style_id(self) -> &'static str {
        match self.0 {
            1 => "Heading1",
            2 => "Heading2",
            3 => "Heading3",
            4 => "Heading4",
            5 => "Heading5",
            _ => "Heading6",
        }
    }
}

impl fmt::Display for HeadingLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.lexical_tag())
    }
}

impl Serialize for HeadingLevel {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.0)
    }
}

impl<'de> Deserialize<'de> for HeadingLevel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = u8::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}

/// Bitmask of inline text formatting flags matching Lexical's `TextNode` `format` bitfield.
///
/// Bit assignments match `packages/lexical-core`:
/// - `BOLD` = `1`
/// - `ITALIC` = `2`
/// - `STRIKETHROUGH` = `4`
/// - `UNDERLINE` = `8`
/// - `CODE` = `16`
/// - `SUBSCRIPT` = `32`
/// - `SUPERSCRIPT` = `64`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextFormatMask(u32);

impl TextFormatMask {
    /// No inline formatting flags set (`0`).
    pub const NONE: Self = Self(0);
    /// Bold text (`1 << 0 = 1`).
    pub const BOLD: Self = Self(1);
    /// Italic text (`1 << 1 = 2`).
    pub const ITALIC: Self = Self(2);
    /// Strikethrough text (`1 << 2 = 4`).
    pub const STRIKETHROUGH: Self = Self(4);
    /// Underlined text (`1 << 3 = 8`).
    pub const UNDERLINE: Self = Self(8);
    /// Inline code text (`1 << 4 = 16`).
    pub const CODE: Self = Self(16);
    /// Subscript text (`1 << 5 = 32`).
    pub const SUBSCRIPT: Self = Self(32);
    /// Superscript text (`1 << 6 = 64`).
    pub const SUPERSCRIPT: Self = Self(64);

    /// Union of all defined Lexical format bits (`127`).
    const KNOWN_BITS: u32 = Self::BOLD.0
        | Self::ITALIC.0
        | Self::STRIKETHROUGH.0
        | Self::UNDERLINE.0
        | Self::CODE.0
        | Self::SUBSCRIPT.0
        | Self::SUPERSCRIPT.0;

    /// Returns an empty mask with no bits set.
    pub const fn empty() -> Self {
        Self::NONE
    }

    /// Constructs a mask if `bits` contains only known Lexical format flags.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits & !Self::KNOWN_BITS == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// Constructs a mask by truncating any unknown bits outside the defined Lexical format flags.
    pub const fn from_bits_truncate(bits: u32) -> Self {
        Self(bits & Self::KNOWN_BITS)
    }

    /// Returns the raw Lexical bitmask value.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Returns `true` when no formatting flags are set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if all bits in `other` are set in `self`.
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Sets all bits from `other` into `self`.
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Clears all bits from `other` in `self`.
    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }

    /// Returns the bitwise union of `self` and `other`.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOr for TextFormatMask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for TextFormatMask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for TextFormatMask {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl Serialize for TextFormatMask {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(self.0)
    }
}

impl<'de> Deserialize<'de> for TextFormatMask {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bits = u32::deserialize(deserializer)?;
        Self::from_bits(bits).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown Lexical text format bits: {bits:#x}"))
        })
    }
}

#[cfg(test)]
mod test;
