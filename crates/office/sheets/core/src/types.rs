//! Validated SpreadsheetML value types and ECMA-376 / ISO 29500 OOXML constants.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use opc_core::{ContentType, ValidationError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Transitional SpreadsheetML main XML namespace (ECMA-376 Part 1).
pub const SML_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// Strict SpreadsheetML main XML namespace (ISO/IEC 29500-1 Strict).
pub const SML_NS_STRICT: &str = "http://purl.oclc.org/ooxml/spreadsheetml/main";

/// Transitional OfficeDocument relationships XML namespace (`r:id`).
pub const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Strict OfficeDocument relationships XML namespace (`r:id`).
pub const REL_NS_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

/// OOXML Markup Compatibility namespace (`mc:AlternateContent`).
pub const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// Standard `.xlsx` workbook main part content type.
pub const WORKBOOK_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";

/// Macro-enabled `.xlsm` workbook main part content type.
pub const WORKBOOK_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-excel.sheet.macroEnabled.main+xml";

/// Template `.xltx` workbook main part content type.
pub const TEMPLATE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";

/// Macro-enabled `.xltm` template workbook main part content type.
pub const TEMPLATE_MACRO_CONTENT_TYPE: &str =
    "application/vnd.ms-excel.template.macroEnabled.main+xml";

/// Macro-enabled `.xlam` add-in workbook main part content type.
pub const ADDIN_MACRO_CONTENT_TYPE: &str = "application/vnd.ms-excel.addin.macroEnabled.main+xml";

/// Standard worksheet part content type.
pub const WORKSHEET_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";

/// Transitional worksheet relationship type.
pub const WORKSHEET_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";

/// Strict worksheet relationship type.
pub const WORKSHEET_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/worksheet";

/// Transitional shared strings table relationship type.
pub const SHARED_STRINGS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";

/// Strict shared strings table relationship type.
pub const SHARED_STRINGS_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/sharedStrings";

/// Transitional styles part relationship type.
pub const STYLES_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

/// Strict styles part relationship type.
pub const STYLES_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/styles";

/// Transitional calculation chain relationship type.
pub const CALC_CHAIN_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain";

/// Strict calculation chain relationship type.
pub const CALC_CHAIN_REL_TYPE_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/calcChain";

/// Standard calculation chain part content type.
pub const CALC_CHAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml";

/// Minimum valid ECMA-376 `<sheet sheetId="..."/>` numeric identifier.
pub const MIN_OOXML_SHEET_ID: u32 = 1;

/// Maximum positive signed 32-bit `<sheet sheetId="..."/>` identifier accepted across Excel builds.
pub const MAX_OOXML_SHEET_ID: u32 = 2_147_483_647;

/// Maximum 1-based Excel column index (`XFD`).
pub const MAX_EXCEL_COL: u32 = 16_384;

/// Maximum 1-based Excel row index.
pub const MAX_EXCEL_ROW: u32 = 1_048_576;

/// Maximum Unicode scalar length of an Excel worksheet name.
pub const MAX_SHEET_NAME_CHARS: usize = 31;

const MAX_SHEET_ID_BYTES: usize = 128;

/// Returns `true` when `ct` is a recognized SpreadsheetML main workbook content type.
pub fn is_workbook_content_type(ct: &ContentType) -> bool {
    let media = ct.media_type();
    media.eq_ignore_ascii_case(WORKBOOK_CONTENT_TYPE)
        || media.eq_ignore_ascii_case(WORKBOOK_MACRO_CONTENT_TYPE)
        || media.eq_ignore_ascii_case(TEMPLATE_CONTENT_TYPE)
        || media.eq_ignore_ascii_case(TEMPLATE_MACRO_CONTENT_TYPE)
        || media.eq_ignore_ascii_case(ADDIN_MACRO_CONTENT_TYPE)
}

/// Returns `true` when `rel_type` identifies a SpreadsheetML worksheet relationship.
pub fn is_worksheet_rel_type(rel_type: &str) -> bool {
    rel_type == WORKSHEET_REL_TYPE || rel_type == WORKSHEET_REL_TYPE_STRICT
}

/// Returns `true` when `rel_type` identifies a SpreadsheetML shared strings relationship.
pub fn is_shared_strings_rel_type(rel_type: &str) -> bool {
    rel_type == SHARED_STRINGS_REL_TYPE || rel_type == SHARED_STRINGS_REL_TYPE_STRICT
}

/// Returns `true` when `rel_type` identifies a SpreadsheetML calculation chain relationship.
pub fn is_calc_chain_rel_type(rel_type: &str) -> bool {
    rel_type == CALC_CHAIN_REL_TYPE || rel_type == CALC_CHAIN_REL_TYPE_STRICT
}

/// Validated stable identifier for a sheet inside a collaborative workbook.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SheetId(String);

impl SheetId {
    /// Parses and validates a non-empty sheet identifier.
    ///
    /// Accepts 1..=128 ASCII graphic characters excluding path separators (`/` and `\`).
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: "SheetId" });
        }
        if raw.len() > MAX_SHEET_ID_BYTES {
            return Err(ValidationError::InvalidFormat {
                kind: "SheetId",
                reason: "exceeds maximum length of 128 bytes",
            });
        }
        if !raw
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'/' && b != b'\\')
        {
            return Err(ValidationError::InvalidFormat {
                kind: "SheetId",
                reason: "must contain only printable ASCII characters excluding slashes",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the underlying validated identifier slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the canonical positive OOXML `sheetId` when this identifier is a decimal
    /// integer within [`MIN_OOXML_SHEET_ID`]..=[`MAX_OOXML_SHEET_ID`].
    pub fn ooxml_numeric_id(&self) -> Option<u32> {
        if self.0.starts_with('0') || !self.0.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = self.0.parse::<u32>().ok()?;
        (MIN_OOXML_SHEET_ID..=MAX_OOXML_SHEET_ID)
            .contains(&n)
            .then_some(n)
    }
}

impl fmt::Display for SheetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for SheetId {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for SheetId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SheetId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated Excel worksheet tab name (1..=31 chars, no `: \ / ? * [ ]`, no edge quotes).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SheetName(String);

impl SheetName {
    /// Parses and validates an Excel worksheet name.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        if raw.trim().is_empty() {
            return Err(ValidationError::Empty { kind: "SheetName" });
        }
        let char_count = raw.chars().count();
        if char_count > MAX_SHEET_NAME_CHARS {
            return Err(ValidationError::InvalidFormat {
                kind: "SheetName",
                reason: "exceeds Excel maximum of 31 characters",
            });
        }
        if raw.starts_with('\'') || raw.ends_with('\'') {
            return Err(ValidationError::InvalidFormat {
                kind: "SheetName",
                reason: "cannot begin or end with a single quote",
            });
        }
        for ch in raw.chars() {
            if matches!(ch, ':' | '\\' | '/' | '?' | '*' | '[' | ']') {
                return Err(ValidationError::InvalidFormat {
                    kind: "SheetName",
                    reason: "contains forbidden Excel sheet name character (: \\ / ? * [ ])",
                });
            }
            if ch.is_control() {
                return Err(ValidationError::InvalidFormat {
                    kind: "SheetName",
                    reason: "cannot contain control characters",
                });
            }
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the underlying validated sheet name slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` when two sheet names match under Excel's case-insensitive uniqueness rule.
    pub fn eq_excel(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl fmt::Display for SheetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for SheetName {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for SheetName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SheetName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated A1-style Excel cell reference (`A1`..=`XFD1048576`), ordered by `(row, col)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellRef {
    col: u32,
    row: u32,
}

impl CellRef {
    /// Constructs a [`CellRef`] from 1-based `(col, row)` coordinates.
    pub fn new(col: u32, row: u32) -> Result<Self, ValidationError> {
        if !(1..=MAX_EXCEL_COL).contains(&col) {
            return Err(ValidationError::InvalidFormat {
                kind: "CellRef",
                reason: "column outside valid Excel range 1..=16384",
            });
        }
        if !(1..=MAX_EXCEL_ROW).contains(&row) {
            return Err(ValidationError::InvalidFormat {
                kind: "CellRef",
                reason: "row outside valid Excel range 1..=1048576",
            });
        }
        Ok(Self { col, row })
    }

    /// Parses an A1-style cell reference (case-insensitive ASCII letters + 1-based row).
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: "CellRef" });
        }
        let bytes = raw.as_bytes();
        let mut idx = 0usize;
        let mut col: u32 = 0;

        while idx < bytes.len() && bytes[idx].is_ascii_alphabetic() {
            let letter = u32::from(bytes[idx].to_ascii_uppercase() - b'A') + 1;
            col = col
                .checked_mul(26)
                .and_then(|c| c.checked_add(letter))
                .ok_or(ValidationError::InvalidFormat {
                    kind: "CellRef",
                    reason: "column overflow",
                })?;
            idx += 1;
        }

        if idx == 0 || idx > 3 || idx == bytes.len() {
            return Err(ValidationError::InvalidFormat {
                kind: "CellRef",
                reason: "invalid A1 cell reference",
            });
        }

        let row_part = &raw[idx..];
        if row_part.starts_with('0') || !row_part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ValidationError::InvalidFormat {
                kind: "CellRef",
                reason: "invalid row in A1 cell reference",
            });
        }
        let row = row_part
            .parse::<u32>()
            .map_err(|_| ValidationError::InvalidFormat {
                kind: "CellRef",
                reason: "row overflow in A1 cell reference",
            })?;

        Self::new(col, row)
    }

    /// Returns the 1-based column index (`1` for `A`, `16_384` for `XFD`).
    pub const fn col(self) -> u32 {
        self.col
    }

    /// Returns the 1-based row index (`1..=1_048_576`).
    pub const fn row(self) -> u32 {
        self.row
    }

    /// Formats the 1-based column index as uppercase Excel letters (`A`..`XFD`).
    pub fn col_letters(self) -> String {
        let mut n = self.col;
        let mut buf = [0u8; 4];
        let mut len = 0usize;
        while n > 0 {
            let rem = ((n - 1) % 26) as u8;
            buf[len] = b'A' + rem;
            len += 1;
            n = (n - 1) / 26;
        }
        buf[..len].reverse();
        std::str::from_utf8(&buf[..len])
            .expect("column letters are always ASCII")
            .to_owned()
    }

    /// Formats this reference in canonical uppercase A1 notation (for example `"B12"`).
    pub fn to_a1(self) -> String {
        format!("{}{}", self.col_letters(), self.row)
    }
}

impl Ord for CellRef {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.row, self.col).cmp(&(other.row, other.col))
    }
}

impl PartialOrd for CellRef {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for CellRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.col_letters(), self.row)
    }
}

impl FromStr for CellRef {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for CellRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_a1())
    }
}

impl<'de> Deserialize<'de> for CellRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Cached evaluation result stored alongside a spreadsheet formula cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CachedValue {
    /// Cached finite IEEE-754 floating-point numeric value.
    Number(f64),
    /// Cached UTF-8 string value (`t="str"`).
    Text(String),
    /// Cached boolean value (`t="b"`).
    Bool(bool),
    /// Cached Excel error token (`t="e"`, for example `"#DIV/0!"`).
    Error(String),
}

impl CachedValue {
    /// Normalizes `-0.0` to `0.0` and rejects non-finite numbers (`NaN` / `Infinity`).
    pub fn normalize(self) -> Result<Self, f64> {
        match self {
            Self::Number(n) => normalize_finite(n).map(Self::Number),
            other => Ok(other),
        }
    }

    /// Formats the cached value as plain display text for search/preview projections.
    pub fn display_text(&self) -> String {
        match self {
            Self::Number(n) => format_excel_number(*n),
            Self::Text(s) => s.clone(),
            Self::Bool(true) => "TRUE".to_owned(),
            Self::Bool(false) => "FALSE".to_owned(),
            Self::Error(e) => e.clone(),
        }
    }
}

/// Closed typed set of SpreadsheetML cell values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CellValue {
    /// Empty cell with no value or formula.
    Empty,
    /// Finite IEEE-754 numeric cell value.
    Number(f64),
    /// UTF-8 text cell value (resolved from `sharedStrings.xml`, `inlineStr`, or `str`).
    Text(String),
    /// Boolean cell value (`TRUE` / `FALSE`).
    Bool(bool),
    /// Excel error literal (for example `#DIV/0!`, `#REF!`, `#VALUE!`, `#NAME?`, `#N/A`, `#NUM!`).
    Error(String),
    /// Formula cell storing the OOXML expression (without leading `=`) and optional cached result.
    Formula {
        /// Formula expression text (stripped of any leading `=` on normalization).
        expression: String,
        /// Optional cached evaluation result (`<v>`).
        cached: Option<Box<CachedValue>>,
    },
}

impl CellValue {
    /// Returns `true` when this cell holds [`CellValue::Empty`].
    pub const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// Returns `true` when this cell is a [`CellValue::Formula`].
    pub const fn is_formula(&self) -> bool {
        matches!(self, Self::Formula { .. })
    }

    /// Normalizes finite numbers (`-0.0` → `0.0`), strips an optional leading `=` on formulas,
    /// and returns `Err(n)` if a number is `NaN` or infinite.
    pub fn normalize(self) -> Result<Self, f64> {
        match self {
            Self::Empty => Ok(Self::Empty),
            Self::Number(n) => normalize_finite(n).map(Self::Number),
            Self::Text(s) => Ok(Self::Text(s)),
            Self::Bool(b) => Ok(Self::Bool(b)),
            Self::Error(e) => Ok(Self::Error(e)),
            Self::Formula { expression, cached } => {
                let normalized_expr = match expression.strip_prefix('=') {
                    Some(stripped) => stripped.to_owned(),
                    None => expression,
                };
                let normalized_cached = match cached {
                    Some(c) => Some(Box::new(c.normalize()?)),
                    None => None,
                };
                Ok(Self::Formula {
                    expression: normalized_expr,
                    cached: normalized_cached,
                })
            }
        }
    }

    /// Formats this cell value as plain display text for search/preview projections.
    pub fn display_text(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(n) => format_excel_number(*n),
            Self::Text(s) => s.clone(),
            Self::Bool(true) => "TRUE".to_owned(),
            Self::Bool(false) => "FALSE".to_owned(),
            Self::Error(e) => e.clone(),
            Self::Formula { expression, cached } => match cached {
                Some(c) => c.display_text(),
                None if !expression.is_empty() => format!("={expression}"),
                None => String::new(),
            },
        }
    }
}

/// Validates that `n` is finite and canonicalizes `-0.0` to `0.0`.
pub(crate) fn normalize_finite(n: f64) -> Result<f64, f64> {
    if !n.is_finite() {
        return Err(n);
    }
    if n == 0.0 { Ok(0.0) } else { Ok(n) }
}

/// Formats a finite `f64` cleanly for SpreadsheetML `<v>` elements (no `-0`).
pub(crate) fn format_excel_number(n: f64) -> String {
    let clean = if n == 0.0 { 0.0 } else { n };
    format!("{clean}")
}

#[cfg(test)]
mod test;
