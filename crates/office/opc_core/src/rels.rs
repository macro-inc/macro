//! Parsing, resolution, mutation, and raw-preserving serialization of OPC `.rels` parts.

use quick_xml::escape::escape;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};

use crate::error::{OpcError, ValidationError};
use crate::types::{IdSource, PartPath, RelId, RelSource, RelType};

const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Target of an OPC relationship: either an internal package URI or an external URI.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RelationshipTarget {
    /// Internal package target as written in XML (resolved relative to the source part).
    Internal(String),
    /// External resource (`TargetMode="External"`).
    External(String),
}

impl RelationshipTarget {
    /// Raw target URI string as written in XML.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Internal(s) | Self::External(s) => s,
        }
    }

    /// Whether this target is external (`TargetMode="External"`).
    pub fn is_external(&self) -> bool {
        matches!(self, Self::External(_))
    }
}

/// A single `<Relationship>` entry inside a `.rels` part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relationship {
    /// Unique identifier within its `.rels` part (e.g. `rId1`).
    pub id: RelId,
    /// Relationship type URI.
    pub rel_type: RelType,
    /// Internal or external target.
    pub target: RelationshipTarget,
}

/// Relationships graph for a single [`RelSource`] (package root or part).
///
/// Retains the original `.rels` XML bytes when parsed and emits them verbatim
/// from [`Relationships::to_bytes`] unless mutated.
#[derive(Clone, Debug)]
pub struct Relationships {
    source: RelSource,
    rels: Vec<Relationship>,
    raw_source: Option<Vec<u8>>,
    dirty: bool,
}

impl Relationships {
    /// Creates an empty, dirty relationships collection for `source`.
    pub fn empty(source: RelSource) -> Self {
        Self {
            source,
            rels: Vec::new(),
            raw_source: None,
            dirty: true,
        }
    }

    /// Parses a `.rels` XML payload owned by `source`, preserving raw bytes for passthrough.
    pub fn parse(source: RelSource, bytes: &[u8]) -> Result<Self, OpcError> {
        let part_label = source.rels_part_path().to_string();
        let parse_bytes = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
        let mut reader = Reader::from_reader(parse_bytes);
        reader.config_mut().trim_text(true);

        let mut saw_root = false;
        let mut depth: usize = 0;
        let mut rels = Vec::new();

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    depth += 1;
                    parse_rel_element(&e, &part_label, &mut saw_root, &mut rels)?;
                }
                Ok(Event::Empty(e)) => {
                    parse_rel_element(&e, &part_label, &mut saw_root, &mut rels)?;
                }
                Ok(Event::End(_)) => {
                    depth = depth.checked_sub(1).ok_or_else(|| OpcError::Xml {
                        part: part_label.clone(),
                        message: "unexpected closing XML tag".into(),
                    })?;
                }
                Ok(Event::Eof) => break,
                Err(err) => {
                    return Err(OpcError::Xml {
                        part: part_label,
                        message: err.to_string(),
                    });
                }
                _ => {}
            }
        }

        if depth != 0 {
            return Err(OpcError::Xml {
                part: part_label,
                message: "truncated XML: unclosed element before EOF".into(),
            });
        }
        if !saw_root {
            return Err(OpcError::Xml {
                part: part_label,
                message: "missing <Relationships> root element".into(),
            });
        }

        Ok(Self {
            source,
            rels,
            raw_source: Some(bytes.to_vec()),
            dirty: false,
        })
    }

    /// Owner of this relationships part.
    pub fn source(&self) -> &RelSource {
        &self.source
    }

    /// Whether these relationships were mutated since parsing.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Number of relationships in this part.
    pub fn len(&self) -> usize {
        self.rels.len()
    }

    /// Whether this part contains no relationships.
    pub fn is_empty(&self) -> bool {
        self.rels.is_empty()
    }

    /// Iterates over all relationships in document order.
    pub fn iter(&self) -> impl Iterator<Item = &Relationship> {
        self.rels.iter()
    }

    /// Looks up a relationship by exact [`RelId`].
    pub fn get(&self, id: &RelId) -> Option<&Relationship> {
        self.rels.iter().find(|r| &r.id == id)
    }

    /// Returns the first relationship matching `rel_type`.
    pub fn first_of_type(&self, rel_type: &str) -> Option<&Relationship> {
        self.rels.iter().find(|r| r.rel_type.as_str() == rel_type)
    }

    /// Iterates over all relationships matching `rel_type`.
    pub fn of_type<'a>(&'a self, rel_type: &'a str) -> impl Iterator<Item = &'a Relationship> {
        self.rels
            .iter()
            .filter(move |r| r.rel_type.as_str() == rel_type)
    }

    /// Resolves `rel` to a canonical [`PartPath`] when internal, or `Ok(None)` when external.
    pub fn resolve(&self, rel: &Relationship) -> Result<Option<PartPath>, ValidationError> {
        match &rel.target {
            RelationshipTarget::Internal(target) => self.source.resolve_target(target).map(Some),
            RelationshipTarget::External(_) => Ok(None),
        }
    }

    /// Resolves the target [`PartPath`] for `id` if present and internal.
    pub fn target_part(&self, id: &RelId) -> Result<Option<PartPath>, ValidationError> {
        match self.get(id) {
            Some(rel) => self.resolve(rel),
            None => Ok(None),
        }
    }

    /// Adds an internal relationship to `target_part`, computing a relative URI and allocating
    /// a fresh [`RelId`] (random when `ids` is provided, sequential otherwise).
    pub fn add_internal(
        &mut self,
        rel_type: RelType,
        target_part: &PartPath,
        ids: Option<&IdSource>,
    ) -> RelId {
        let relative = self.source.relative_target(target_part);
        self.add_with_target(rel_type, RelationshipTarget::Internal(relative), ids)
    }

    /// Adds an external relationship (`TargetMode="External"`) and allocates a fresh [`RelId`].
    pub fn add_external(
        &mut self,
        rel_type: RelType,
        target_uri: impl Into<String>,
        ids: Option<&IdSource>,
    ) -> RelId {
        self.add_with_target(
            rel_type,
            RelationshipTarget::External(target_uri.into()),
            ids,
        )
    }

    fn add_with_target(
        &mut self,
        rel_type: RelType,
        target: RelationshipTarget,
        ids: Option<&IdSource>,
    ) -> RelId {
        let id = self.allocate_id(ids);
        self.rels.push(Relationship {
            id: id.clone(),
            rel_type,
            target,
        });
        self.dirty = true;
        id
    }

    fn allocate_id(&self, ids: Option<&IdSource>) -> RelId {
        if let Some(source) = ids {
            loop {
                let candidate = source.next_rel_id();
                if self.get(&candidate).is_none() {
                    return candidate;
                }
            }
        }
        let mut seq: u64 = 1;
        loop {
            let candidate =
                RelId::parse(&format!("rId{seq}")).expect("rId<u64> is always a valid NCName");
            if self.get(&candidate).is_none() {
                return candidate;
            }
            seq += 1;
        }
    }

    /// Inserts a relationship with an explicit [`RelId`], failing if that id already exists.
    pub fn insert(&mut self, rel: Relationship) -> Result<(), OpcError> {
        if self.get(&rel.id).is_some() {
            return Err(OpcError::DuplicateRelId(rel.id));
        }
        self.rels.push(rel);
        self.dirty = true;
        Ok(())
    }

    /// Removes the relationship with `id`, returning whether an entry was removed.
    pub fn remove(&mut self, id: &RelId) -> bool {
        let before = self.rels.len();
        self.rels.retain(|r| &r.id != id);
        if self.rels.len() != before {
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Serializes the `.rels` XML part, returning original bytes verbatim when unmodified.
    pub fn to_bytes(&self) -> Vec<u8> {
        if !self.dirty
            && let Some(raw) = &self.raw_source
        {
            return raw.clone();
        }
        let mut out = String::with_capacity(256);
        out.push_str(XML_DECLARATION);
        out.push_str("<Relationships xmlns=\"");
        out.push_str(RELS_NS);
        out.push_str("\">");
        for rel in &self.rels {
            out.push_str("<Relationship Id=\"");
            out.push_str(&escape(rel.id.as_str()));
            out.push_str("\" Type=\"");
            out.push_str(&escape(rel.rel_type.as_str()));
            out.push_str("\" Target=\"");
            out.push_str(&escape(rel.target.as_str()));
            out.push('"');
            if rel.target.is_external() {
                out.push_str(" TargetMode=\"External\"");
            }
            out.push_str("/>");
        }
        out.push_str("</Relationships>");
        out.into_bytes()
    }
}

fn parse_rel_element(
    e: &quick_xml::events::BytesStart<'_>,
    part_label: &str,
    saw_root: &mut bool,
    rels: &mut Vec<Relationship>,
) -> Result<(), OpcError> {
    let local = e.local_name();
    match local.as_ref() {
        b"Relationships" => {
            *saw_root = true;
        }
        b"Relationship" => {
            let (mut id, mut rel_type, mut target, mut external) = (None, None, None, false);
            for attr_res in e.attributes() {
                let attr = attr_res.map_err(|err| OpcError::Xml {
                    part: part_label.to_owned(),
                    message: err.to_string(),
                })?;
                let val = attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|err| OpcError::Xml {
                        part: part_label.to_owned(),
                        message: err.to_string(),
                    })?
                    .into_owned();
                match attr.key.local_name().as_ref() {
                    b"Id" => id = Some(val),
                    b"Type" => rel_type = Some(val),
                    b"Target" => target = Some(val),
                    b"TargetMode" => {
                        if val.eq_ignore_ascii_case("External") {
                            external = true;
                        } else if val.eq_ignore_ascii_case("Internal") {
                            external = false;
                        } else {
                            return Err(OpcError::Xml {
                                part: part_label.to_owned(),
                                message: format!("invalid TargetMode `{val}`"),
                            });
                        }
                    }
                    _ => {}
                }
            }
            let id_raw = id.ok_or_else(|| OpcError::Xml {
                part: part_label.to_owned(),
                message: "<Relationship> missing Id attribute".into(),
            })?;
            let type_raw = rel_type.ok_or_else(|| OpcError::Xml {
                part: part_label.to_owned(),
                message: "<Relationship> missing Type attribute".into(),
            })?;
            let target_raw = target.ok_or_else(|| OpcError::Xml {
                part: part_label.to_owned(),
                message: "<Relationship> missing Target attribute".into(),
            })?;
            rels.push(Relationship {
                id: RelId::parse(&id_raw)?,
                rel_type: RelType::parse(&type_raw)?,
                target: if external {
                    RelationshipTarget::External(target_raw)
                } else {
                    RelationshipTarget::Internal(target_raw)
                },
            });
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod test;
