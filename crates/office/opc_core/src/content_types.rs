//! Parsing, lookup, mutation, and raw-preserving serialization of `[Content_Types].xml`.

use quick_xml::escape::escape;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use crate::error::{OpcError, ValidationError};
use crate::types::{ContentType, PartPath, percent_decode};

const CONTENT_TYPES_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Parsed `[Content_Types].xml` mapping extensions (`Default`) and parts (`Override`)
/// to validated [`ContentType`] values.
///
/// Retains the original XML bytes when parsed and emits them verbatim from
/// [`ContentTypes::to_bytes`] unless mutated.
#[derive(Clone, Debug)]
pub struct ContentTypes {
    defaults: Vec<(String, ContentType)>,
    overrides: Vec<(PartPath, ContentType)>,
    raw_source: Option<Vec<u8>>,
    dirty: bool,
}

impl Default for ContentTypes {
    fn default() -> Self {
        Self::new_empty()
    }
}

fn validate_extension(ext: &str) -> Result<String, ValidationError> {
    const KIND: &str = "Extension";
    if ext.is_empty() {
        return Err(ValidationError::Empty { kind: KIND });
    }
    if ext.bytes().any(|b| b <= 0x20 || b == 0x7f) || ext.contains(['/', '\\', '.']) {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "extension must not contain whitespace, control chars, slashes, or '.'",
        });
    }
    Ok(ext.to_ascii_lowercase())
}

impl ContentTypes {
    /// Creates an empty, dirty `ContentTypes` table.
    pub fn new_empty() -> Self {
        Self {
            defaults: Vec::new(),
            overrides: Vec::new(),
            raw_source: None,
            dirty: true,
        }
    }

    /// Creates a minimal `ContentTypes` table with standard OPC defaults (`rels`, `xml`).
    pub fn with_opc_defaults() -> Self {
        let mut ct = Self::new_empty();
        ct.ensure_default("rels", ContentType::relationships())
            .expect("static rels extension is valid");
        ct.ensure_default("xml", ContentType::xml())
            .expect("static xml extension is valid");
        ct
    }

    /// Parses `[Content_Types].xml` bytes and stores them for verbatim passthrough when clean.
    pub fn parse(bytes: &[u8]) -> Result<Self, OpcError> {
        let parse_bytes = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
        let mut reader = Reader::from_reader(parse_bytes);
        reader.config_mut().trim_text(true);

        let mut saw_root = false;
        let mut depth: usize = 0;
        let mut defaults: Vec<(String, ContentType)> = Vec::new();
        let mut overrides: Vec<(PartPath, ContentType)> = Vec::new();

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    depth += 1;
                    parse_content_types_element(&e, &mut saw_root, &mut defaults, &mut overrides)?;
                }
                Ok(Event::Empty(e)) => {
                    parse_content_types_element(&e, &mut saw_root, &mut defaults, &mut overrides)?;
                }
                Ok(Event::End(_)) => {
                    depth = depth.checked_sub(1).ok_or_else(|| OpcError::Xml {
                        part: PartPath::content_types().to_string(),
                        message: "unexpected closing XML tag".into(),
                    })?;
                }
                Ok(Event::Eof) => break,
                Err(err) => {
                    return Err(OpcError::Xml {
                        part: PartPath::content_types().to_string(),
                        message: err.to_string(),
                    });
                }
                _ => {}
            }
        }

        if depth != 0 {
            return Err(OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "truncated XML: unclosed element before EOF".into(),
            });
        }
        if !saw_root {
            return Err(OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "missing <Types> root element".into(),
            });
        }

        Ok(Self {
            defaults,
            overrides,
            raw_source: Some(bytes.to_vec()),
            dirty: false,
        })
    }

    /// Iterates over all `(lowercased_extension, content_type)` defaults.
    pub fn defaults(&self) -> impl Iterator<Item = (&str, &ContentType)> {
        self.defaults.iter().map(|(ext, ct)| (ext.as_str(), ct))
    }

    /// Iterates over all `(part_path, content_type)` overrides.
    pub fn overrides(&self) -> impl Iterator<Item = (&PartPath, &ContentType)> {
        self.overrides.iter().map(|(path, ct)| (path, ct))
    }

    /// Whether any default or override has been mutated since parsing.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Resolves the [`ContentType`] for `part` (case-insensitive Override first, then Default).
    pub fn lookup(&self, part: &PartPath) -> Option<&ContentType> {
        if let Some((_, ct)) = self.overrides.iter().find(|(p, _)| p.eq_opc(part)) {
            return Some(ct);
        }
        let ext = part.extension()?.to_ascii_lowercase();
        self.defaults
            .iter()
            .find(|(e, _)| *e == ext)
            .map(|(_, ct)| ct)
    }

    /// Looks up the default [`ContentType`] registered for `extension` (case-insensitive).
    pub fn default_for(&self, extension: &str) -> Option<&ContentType> {
        let lower = extension.to_ascii_lowercase();
        self.defaults
            .iter()
            .find(|(e, _)| *e == lower)
            .map(|(_, ct)| ct)
    }

    /// Registers or replaces an `Override` entry for `part`.
    ///
    /// Leaves the table clean only when a single matching override with the
    /// exact same content type is already present.
    pub fn set_override(&mut self, part: PartPath, content_type: ContentType) {
        let mut matching = self.overrides.iter().filter(|(p, _)| p.eq_opc(&part));
        if let (Some((_, existing_ct)), None) = (matching.next(), matching.next())
            && existing_ct == &content_type
        {
            return;
        }
        self.overrides.retain(|(p, _)| !p.eq_opc(&part));
        self.overrides.push((part, content_type));
        self.dirty = true;
    }

    /// Removes any `Override` entry matching `part` (case-insensitive).
    pub fn remove_override(&mut self, part: &PartPath) -> bool {
        let before = self.overrides.len();
        self.overrides.retain(|(p, _)| !p.eq_opc(part));
        if self.overrides.len() != before {
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Registers a `Default` content type for `extension` only if none is present yet.
    pub fn ensure_default(
        &mut self,
        extension: &str,
        content_type: ContentType,
    ) -> Result<(), ValidationError> {
        let lower = validate_extension(extension)?;
        if self.defaults.iter().any(|(e, _)| *e == lower) {
            return Ok(());
        }
        self.defaults.push((lower, content_type));
        self.dirty = true;
        Ok(())
    }

    /// Registers or replaces the `Default` content type for `extension`.
    ///
    /// Leaves the table clean only when a single matching default with the
    /// exact same content type is already present.
    pub fn set_default(
        &mut self,
        extension: &str,
        content_type: ContentType,
    ) -> Result<(), ValidationError> {
        let lower = validate_extension(extension)?;
        let mut matching = self.defaults.iter().filter(|(e, _)| *e == lower);
        if let (Some((_, existing_ct)), None) = (matching.next(), matching.next())
            && existing_ct == &content_type
        {
            return Ok(());
        }
        self.defaults.retain(|(e, _)| *e != lower);
        self.defaults.push((lower, content_type));
        self.dirty = true;
        Ok(())
    }

    /// Serializes `[Content_Types].xml`, returning original bytes verbatim when unmodified.
    pub fn to_bytes(&self) -> Vec<u8> {
        if !self.dirty
            && let Some(raw) = &self.raw_source
        {
            return raw.clone();
        }
        let mut out = String::with_capacity(256);
        out.push_str(XML_DECLARATION);
        out.push_str("<Types xmlns=\"");
        out.push_str(CONTENT_TYPES_NS);
        out.push_str("\">");
        for (ext, ct) in &self.defaults {
            out.push_str("<Default Extension=\"");
            out.push_str(&escape(ext));
            out.push_str("\" ContentType=\"");
            out.push_str(&escape(ct.as_str()));
            out.push_str("\"/>");
        }
        for (part, ct) in &self.overrides {
            out.push_str("<Override PartName=\"");
            out.push_str(&escape(part.as_str()));
            out.push_str("\" ContentType=\"");
            out.push_str(&escape(ct.as_str()));
            out.push_str("\"/>");
        }
        out.push_str("</Types>");
        out.into_bytes()
    }
}

fn parse_content_types_element(
    e: &quick_xml::events::BytesStart<'_>,
    saw_root: &mut bool,
    defaults: &mut Vec<(String, ContentType)>,
    overrides: &mut Vec<(PartPath, ContentType)>,
) -> Result<(), OpcError> {
    let local = e.local_name();
    match local.as_ref() {
        b"Types" => {
            *saw_root = true;
        }
        b"Default" => {
            let (mut ext, mut ct) = (None, None);
            for attr_res in e.attributes() {
                let attr = attr_res.map_err(|err| OpcError::Xml {
                    part: PartPath::content_types().to_string(),
                    message: err.to_string(),
                })?;
                let val = attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|err| OpcError::Xml {
                        part: PartPath::content_types().to_string(),
                        message: err.to_string(),
                    })?
                    .into_owned();
                match attr.key.local_name().as_ref() {
                    b"Extension" => ext = Some(val),
                    b"ContentType" => ct = Some(val),
                    _ => {}
                }
            }
            let ext = ext.ok_or_else(|| OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "<Default> element missing Extension attribute".into(),
            })?;
            let ext_lower = validate_extension(&ext)?;
            let ct_raw = ct.ok_or_else(|| OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "<Default> element missing ContentType attribute".into(),
            })?;
            let content_type = ContentType::parse(&ct_raw)?;
            defaults.push((ext_lower, content_type));
        }
        b"Override" => {
            let (mut part_name, mut ct) = (None, None);
            for attr_res in e.attributes() {
                let attr = attr_res.map_err(|err| OpcError::Xml {
                    part: PartPath::content_types().to_string(),
                    message: err.to_string(),
                })?;
                let val = attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|err| OpcError::Xml {
                        part: PartPath::content_types().to_string(),
                        message: err.to_string(),
                    })?
                    .into_owned();
                match attr.key.local_name().as_ref() {
                    b"PartName" => part_name = Some(val),
                    b"ContentType" => ct = Some(val),
                    _ => {}
                }
            }
            let part_raw = part_name.ok_or_else(|| OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "<Override> element missing PartName attribute".into(),
            })?;
            let ct_raw = ct.ok_or_else(|| OpcError::Xml {
                part: PartPath::content_types().to_string(),
                message: "<Override> element missing ContentType attribute".into(),
            })?;
            let part_path = PartPath::parse(&percent_decode(&part_raw))?;
            let content_type = ContentType::parse(&ct_raw)?;
            overrides.push((part_path, content_type));
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod test;
