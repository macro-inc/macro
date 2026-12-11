//! Canonical OPC part paths, relationship sources, and relative target resolution.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

const CONTENT_TYPES_CANONICAL: &str = "/[Content_Types].xml";
const PACKAGE_RELS_CANONICAL: &str = "/_rels/.rels";

/// Canonical ECMA-376 OPC part path (always starts with `/`, e.g. `/word/document.xml`).
///
/// Use [`PartPath::zip_entry_name`] to obtain the corresponding ZIP entry name
/// without a leading slash, and [`PartPath::opc_key`] for case-insensitive
/// comparisons per ECMA-376 Part 2 §A.3.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartPath(String);

impl PartPath {
    /// Parses and validates an OPC part path, normalizing an optional single
    /// leading `/` to the canonical leading-`/` form.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "PartPath";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "control characters and NUL bytes are not allowed",
            });
        }
        if raw.contains('\\') {
            return Err(ValidationError::PathTraversal {
                kind: KIND,
                reason: "backslashes are not allowed",
            });
        }
        if raw.contains('?') || raw.contains('#') {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "query (?) and fragment (#) characters are not allowed",
            });
        }

        let stripped = raw.strip_prefix('/').unwrap_or(raw);
        if stripped.is_empty() {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "root '/' is not a part path",
            });
        }
        if stripped.starts_with('/') {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "duplicate leading slash",
            });
        }
        if stripped.ends_with('/') {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "trailing slash is not allowed",
            });
        }

        for segment in stripped.split('/') {
            if segment.is_empty() {
                return Err(ValidationError::InvalidFormat {
                    kind: KIND,
                    reason: "duplicate slash (empty segment)",
                });
            }
            if segment == "." || segment == ".." {
                return Err(ValidationError::PathTraversal {
                    kind: KIND,
                    reason: "dot segments ('.' or '..') are not allowed",
                });
            }
        }

        Ok(Self(format!("/{stripped}")))
    }

    /// The canonical `/[Content_Types].xml` part path.
    pub fn content_types() -> Self {
        Self(CONTENT_TYPES_CANONICAL.to_owned())
    }

    /// The canonical package-level `/_rels/.rels` part path.
    pub fn package_rels() -> Self {
        Self(PACKAGE_RELS_CANONICAL.to_owned())
    }

    /// Canonical path string starting with `/`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// ZIP entry name (without the leading `/`).
    pub fn zip_entry_name(&self) -> &str {
        &self.0[1..]
    }

    /// ASCII-lowercased lookup key per ECMA-376 Part 2 §A.3.
    pub fn opc_key(&self) -> String {
        self.0.to_ascii_lowercase()
    }

    /// Case-insensitive OPC part name equality per ECMA-376 Part 2 §A.3.
    pub fn eq_opc(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(&other.0)
    }

    /// Parent directory with leading `/` (or `""` for root-level parts).
    pub fn dir(&self) -> &str {
        match self.0.rfind('/') {
            Some(0) | None => "",
            Some(idx) => &self.0[..idx],
        }
    }

    /// Final path segment (file name).
    pub fn file_name(&self) -> &str {
        match self.0.rfind('/') {
            Some(idx) => &self.0[idx + 1..],
            None => &self.0,
        }
    }

    /// File extension after the last `.` in the file name, if non-empty.
    pub fn extension(&self) -> Option<&str> {
        self.file_name()
            .rsplit_once('.')
            .map(|(_, ext)| ext)
            .filter(|ext| !ext.is_empty())
    }

    /// Path of the `.rels` part owned by this part (`<dir>/_rels/<file>.rels`).
    pub fn rels_part_path(&self) -> Self {
        let dir = self.dir();
        let file = self.file_name();
        Self(format!("{dir}/_rels/{file}.rels"))
    }

    /// Whether this path is `/[Content_Types].xml` (case-insensitive).
    pub fn is_content_types(&self) -> bool {
        self.0.eq_ignore_ascii_case(CONTENT_TYPES_CANONICAL)
    }

    /// Whether this path is an OPC relationships part (`.../_rels/*.rels`).
    pub fn is_rels_part(&self) -> bool {
        let lower = self.0.to_ascii_lowercase();
        lower.ends_with(".rels") && lower.contains("/_rels/")
    }

    /// Derives the [`RelSource`] that owns this `.rels` part, if this path is a `.rels` part.
    pub fn rels_source(&self) -> Option<RelSource> {
        if !self.is_rels_part() {
            return None;
        }
        if self.0.eq_ignore_ascii_case(PACKAGE_RELS_CANONICAL) {
            return Some(RelSource::Package);
        }
        let dir = self.dir();
        let parent_dir = dir.strip_suffix("/_rels").or_else(|| {
            let lower = dir.to_ascii_lowercase();
            if lower.ends_with("/_rels") {
                Some(&dir[..dir.len() - "/_rels".len()])
            } else {
                None
            }
        })?;
        let file = self.file_name();
        let owner_file = &file[..file.len() - ".rels".len()];
        if owner_file.is_empty() {
            return None;
        }
        let owner_path = format!("{parent_dir}/{owner_file}");
        Self::parse(&owner_path).ok().map(RelSource::Part)
    }

    /// Resolves an internal OPC relationship target relative to this part's directory.
    pub fn resolve_relative(&self, target: &str) -> Result<Self, ValidationError> {
        resolve_opc_target(self.dir(), target)
    }

    /// Computes a relative target path from this part's directory to `target`.
    pub fn relative_to(&self, target: &Self) -> String {
        compute_relative_target(self.dir(), target)
    }
}

impl fmt::Display for PartPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for PartPath {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for PartPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for PartPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for PartPath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Owner of an OPC `.rels` relationships part: either the package root or a specific part.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RelSource {
    /// Package-level relationships (`/_rels/.rels`).
    Package,
    /// Part-level relationships (`<dir>/_rels/<file>.rels`).
    Part(PartPath),
}

impl RelSource {
    /// Canonical path of the `.rels` part for this source.
    pub fn rels_part_path(&self) -> PartPath {
        match self {
            Self::Package => PartPath::package_rels(),
            Self::Part(part) => part.rels_part_path(),
        }
    }

    /// Base directory used when resolving relative relationship targets.
    pub fn base_dir(&self) -> &str {
        match self {
            Self::Package => "",
            Self::Part(part) => part.dir(),
        }
    }

    /// Resolves an internal relationship target URI relative to this source.
    pub fn resolve_target(&self, target: &str) -> Result<PartPath, ValidationError> {
        resolve_opc_target(self.base_dir(), target)
    }

    /// Computes a relative relationship target string from this source to `target`.
    pub fn relative_target(&self, target: &PartPath) -> String {
        compute_relative_target(self.base_dir(), target)
    }
}

/// Decodes `%XX` percent-escapes in an OPC URI segment/target.
pub fn percent_decode(input: &str) -> String {
    if !input.contains('%') {
        return input.to_owned();
    }
    let hex_digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%'
            && idx + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_digit(bytes[idx + 1]), hex_digit(bytes[idx + 2]))
        {
            out.push((hi << 4) | lo);
            idx += 3;
            continue;
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve_opc_target(base_dir: &str, raw_target: &str) -> Result<PartPath, ValidationError> {
    const KIND: &str = "PartPath";
    let without_fragment = raw_target.split('#').next().unwrap_or("");
    if without_fragment.is_empty() {
        return Err(ValidationError::Empty { kind: KIND });
    }
    let decoded = percent_decode(without_fragment);
    if decoded.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "control characters and NUL bytes are not allowed in relationship target",
        });
    }
    if decoded.contains('\\') {
        return Err(ValidationError::PathTraversal {
            kind: KIND,
            reason: "backslashes are not allowed in relationship target",
        });
    }
    if decoded.contains('?') {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "query (?) is not allowed in internal relationship target",
        });
    }

    let mut segments: Vec<&str> = if decoded.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };

    let path_str = decoded.strip_prefix('/').unwrap_or(&decoded);
    if path_str.ends_with('/') {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "trailing slash is not allowed in relationship target",
        });
    }

    for seg in path_str.split('/') {
        match seg {
            "" => {
                return Err(ValidationError::InvalidFormat {
                    kind: KIND,
                    reason: "duplicate slash in relationship target",
                });
            }
            "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Err(ValidationError::PathTraversal {
                        kind: KIND,
                        reason: "relationship target traverses above package root",
                    });
                }
            }
            other => segments.push(other),
        }
    }

    if segments.is_empty() {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "relationship target resolves to package root",
        });
    }
    PartPath::parse(&format!("/{}", segments.join("/")))
}

fn compute_relative_target(base_dir: &str, target: &PartPath) -> String {
    let from: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    let to: Vec<&str> = target
        .as_str()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let max_common = to.len().saturating_sub(1);
    let common = from
        .iter()
        .zip(&to[..max_common])
        .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
        .count();
    let mut parts: Vec<&str> = std::iter::repeat_n("..", from.len() - common).collect();
    parts.extend(&to[common..]);
    parts.join("/")
}
