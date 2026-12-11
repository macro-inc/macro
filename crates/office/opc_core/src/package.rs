//! OPC ZIP package container with raw-bytes passthrough and invariant validation.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::content_types::ContentTypes;
use crate::error::{OpcError, OpcInvariantViolation};
use crate::rels::{RelationshipTarget, Relationships};
use crate::types::{ContentType, PartPath, RelSource, RelType};
use crate::zip_io::{PackageLimits, WriteData, ZipArchive, ZipEntry, ZipWriter, inflate_entry};

/// Already-compressed media extensions that should be stored without re-DEFLATE.
const PRECOMPRESSED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "mp4", "m4a", "mp3", "zip", "docx", "pptx", "xlsx", "wdp",
];

#[derive(Clone, Debug)]
enum PartData {
    /// Original compressed ZIP entry from the opened source archive.
    Original(ZipEntry),
    /// Newly created or modified uncompressed bytes.
    Modified(Arc<Vec<u8>>),
}

#[derive(Clone, Debug)]
struct StoredPart {
    path: PartPath,
    zip_name: String,
    data: PartData,
}

/// Read-only view of an OPC part stored inside an [`OpcPackage`].
#[derive(Clone, Copy, Debug)]
pub struct PartEntry<'a> {
    /// Canonical OPC part path (leading `/`).
    pub path: &'a PartPath,
    /// Original or canonical ZIP entry name (without leading `/`).
    pub zip_name: &'a str,
    /// Uncompressed byte length of the part.
    pub uncompressed_size: u64,
    /// Whether this part has been created or modified since opening.
    pub is_modified: bool,
}

/// In-memory ECMA-376 Open Packaging Conventions container.
///
/// Untouched parts preserve their exact original compressed ZIP payload and
/// exact original uncompressed bytes across [`OpcPackage::open`] → [`OpcPackage::save`].
#[derive(Clone, Debug)]
pub struct OpcPackage {
    source: Arc<Vec<u8>>,
    parts: Vec<StoredPart>,
    /// Case-insensitive `PartPath::opc_key()` -> index into `parts`.
    index: HashMap<String, usize>,
    content_types: ContentTypes,
    limits: PackageLimits,
}

impl Default for OpcPackage {
    fn default() -> Self {
        Self::new()
    }
}

impl OpcPackage {
    /// Creates a new empty OPC package pre-populated with standard OPC defaults (`rels`, `xml`).
    pub fn new() -> Self {
        Self {
            source: Arc::new(Vec::new()),
            parts: Vec::new(),
            index: HashMap::new(),
            content_types: ContentTypes::with_opc_defaults(),
            limits: PackageLimits::default(),
        }
    }

    /// Opens an OPC package from raw ZIP bytes using [`PackageLimits::default()`].
    pub fn open(bytes: &[u8]) -> Result<Self, OpcError> {
        Self::open_with_limits(bytes, PackageLimits::default())
    }

    /// Opens an OPC package from raw ZIP bytes enforcing `limits`.
    pub fn open_with_limits(bytes: &[u8], limits: PackageLimits) -> Result<Self, OpcError> {
        let source = Arc::new(bytes.to_vec());
        let archive = ZipArchive::parse(&source, limits)?;

        let mut parts = Vec::with_capacity(archive.entries().len());
        let mut index = HashMap::with_capacity(archive.entries().len());

        for entry in archive.entries() {
            let path = PartPath::parse(&entry.name)?;
            let key = path.opc_key();
            if index.contains_key(&key) {
                return Err(OpcError::DuplicatePart(path));
            }
            index.insert(key, parts.len());
            parts.push(StoredPart {
                path,
                zip_name: entry.name.clone(),
                data: PartData::Original(entry.clone()),
            });
        }
        drop(archive);

        let mut package = Self {
            source,
            parts,
            index,
            content_types: ContentTypes::new_empty(),
            limits,
        };

        let ct_path = PartPath::content_types();
        let ct_bytes = package.read_raw_stored_part(&ct_path)?;
        package.content_types = ContentTypes::parse(&ct_bytes)?;

        Ok(package)
    }

    /// Active resource limits for this package.
    pub fn limits(&self) -> PackageLimits {
        self.limits
    }

    /// Returns whether `path` exists in the package (case-insensitive per ECMA-376).
    pub fn has_part(&self, path: &PartPath) -> bool {
        self.index.contains_key(&path.opc_key())
    }

    fn stored_part(&self, path: &PartPath) -> Option<&StoredPart> {
        self.index.get(&path.opc_key()).map(|&idx| &self.parts[idx])
    }

    /// Returns the canonical spelling of `path` as stored in the package, if present.
    pub fn canonical_path(&self, path: &PartPath) -> Option<&PartPath> {
        self.stored_part(path).map(|p| &p.path)
    }

    /// Returns metadata for `path`, if present.
    pub fn part_entry(&self, path: &PartPath) -> Option<PartEntry<'_>> {
        self.stored_part(path)
            .map(|part| to_part_entry(part, &self.content_types))
    }

    /// Iterates over all stored parts in package order (including `/[Content_Types].xml`
    /// when opened from an existing archive).
    pub fn parts(&self) -> impl Iterator<Item = PartEntry<'_>> {
        self.parts
            .iter()
            .map(|part| to_part_entry(part, &self.content_types))
    }

    /// Iterates over canonical [`PartPath`]s in package order.
    pub fn part_paths(&self) -> impl Iterator<Item = &PartPath> {
        self.parts.iter().map(|p| &p.path)
    }

    /// Reads the uncompressed bytes of `path`.
    ///
    /// For `/[Content_Types].xml`, returns freshly serialized bytes if the
    /// content-types table was mutated, or the original verbatim bytes otherwise.
    pub fn read_part(&self, path: &PartPath) -> Result<Cow<'_, [u8]>, OpcError> {
        if path.is_content_types() {
            if self.content_types.is_dirty() || !self.has_part(path) {
                return Ok(Cow::Owned(self.content_types.to_bytes()));
            }
            return self.read_raw_stored_part(path);
        }
        self.read_raw_stored_part(path)
    }

    fn read_raw_stored_part(&self, path: &PartPath) -> Result<Cow<'_, [u8]>, OpcError> {
        let part = self
            .stored_part(path)
            .ok_or_else(|| OpcError::MissingPart(path.to_string()))?;
        match &part.data {
            PartData::Original(entry) => {
                let raw = &self.source
                    [entry.data_start..entry.data_start + entry.compressed_size as usize];
                Ok(Cow::Owned(inflate_entry(entry, raw, self.limits)?))
            }
            PartData::Modified(bytes) => Ok(Cow::Borrowed(bytes.as_slice())),
        }
    }

    /// Writes (creates or replaces) a part in the package.
    ///
    /// When `content_type` is `Some`, registers an `Override` entry unless the
    /// part already resolves to that exact content type via an existing default
    /// or override.
    pub fn write_part(
        &mut self,
        path: PartPath,
        bytes: Vec<u8>,
        content_type: Option<ContentType>,
    ) -> Result<(), OpcError> {
        if path.is_content_types() {
            let parsed = ContentTypes::parse(&bytes)?;
            self.content_types = parsed;
            self.write_stored_bytes(path, bytes);
            return Ok(());
        }

        if let Some(ct) = content_type
            && self.content_types.lookup(&path) != Some(&ct)
        {
            self.content_types.set_override(path.clone(), ct);
        }
        self.write_stored_bytes(path, bytes);
        Ok(())
    }

    fn write_stored_bytes(&mut self, path: PartPath, bytes: Vec<u8>) {
        let key = path.opc_key();
        let data = PartData::Modified(Arc::new(bytes));
        match self.index.get(&key).copied() {
            Some(idx) => {
                self.parts[idx].data = data;
            }
            None => {
                let zip_name = path.zip_entry_name().to_owned();
                self.index.insert(key, self.parts.len());
                self.parts.push(StoredPart {
                    path,
                    zip_name,
                    data,
                });
            }
        }
    }

    /// Deletes `path` and removes any `[Content_Types].xml` override for it.
    ///
    /// Returns `true` if the part existed and was removed. Deleting
    /// `/[Content_Types].xml` is refused and returns `false`.
    pub fn delete_part(&mut self, path: &PartPath) -> bool {
        if path.is_content_types() {
            return false;
        }
        let key = path.opc_key();
        let Some(idx) = self.index.remove(&key) else {
            return false;
        };
        let removed = self.parts.remove(idx);
        self.content_types.remove_override(&removed.path);
        for slot in self.index.values_mut() {
            if *slot > idx {
                *slot -= 1;
            }
        }
        true
    }

    /// Read-only access to `[Content_Types].xml`.
    pub fn content_types(&self) -> &ContentTypes {
        &self.content_types
    }

    /// Mutable access to `[Content_Types].xml`.
    pub fn content_types_mut(&mut self) -> &mut ContentTypes {
        &mut self.content_types
    }

    /// Resolves the [`ContentType`] registered for `path`, if any.
    pub fn content_type_of(&self, path: &PartPath) -> Option<&ContentType> {
        self.content_types.lookup(path)
    }

    /// Parses the `.rels` part owned by `source`, returning an empty clean-or-new
    /// [`Relationships`] when no `.rels` part exists yet.
    pub fn rels_for(&self, source: &RelSource) -> Result<Relationships, OpcError> {
        let rels_path = source.rels_part_path();
        if self.has_part(&rels_path) {
            let bytes = self.read_part(&rels_path)?;
            Relationships::parse(source.clone(), &bytes)
        } else {
            Ok(Relationships::empty(source.clone()))
        }
    }

    /// Stores `rels` back into the package.
    ///
    /// If `rels` is unmodified (`!rels.is_dirty()`) and its `.rels` part already
    /// exists in the package, this is a no-op so the original compressed entry
    /// bytes stay untouched.
    pub fn set_rels(&mut self, rels: &Relationships) {
        let rels_path = rels.source().rels_part_path();
        if !rels.is_dirty() && self.has_part(&rels_path) {
            return;
        }
        self.write_stored_bytes(rels_path, rels.to_bytes());
        self.content_types
            .ensure_default("rels", ContentType::relationships())
            .expect("static rels extension is valid");
    }

    /// Resolves the main office document part from `/_rels/.rels` using the
    /// standard ECMA-376 transitional or ISO/IEC 29500 strict `officeDocument` relationship.
    pub fn main_document_part(&self) -> Result<PartPath, OpcError> {
        let pkg_rels = self.rels_for(&RelSource::Package)?;
        let rel = pkg_rels
            .first_of_type(RelType::OFFICE_DOCUMENT)
            .or_else(|| pkg_rels.first_of_type(RelType::OFFICE_DOCUMENT_STRICT))
            .ok_or_else(|| OpcError::MissingPart("officeDocument relationship".into()))?;
        let target = pkg_rels
            .resolve(rel)?
            .ok_or_else(|| OpcError::MissingPart("internal officeDocument target".into()))?;
        if !self.has_part(&target) {
            return Err(OpcError::MissingPart(target.to_string()));
        }
        Ok(self.canonical_path(&target).cloned().unwrap_or(target))
    }

    /// Serializes the package into a ZIP archive.
    ///
    /// Untouched parts (including `[Content_Types].xml` and `.rels` when clean)
    /// are copied directly from their original compressed ZIP entries without
    /// recompression or XML re-serialization.
    pub fn save(&self) -> Result<Vec<u8>, OpcError> {
        let mut writer = ZipWriter::new();
        let ct_path = PartPath::content_types();

        let ct_original = self
            .stored_part(&ct_path)
            .and_then(|part| match &part.data {
                PartData::Original(entry) if !self.content_types.is_dirty() => Some((part, entry)),
                _ => None,
            });

        match ct_original {
            Some((part, entry)) => {
                let raw = &self.source
                    [entry.data_start..entry.data_start + entry.compressed_size as usize];
                writer.add(&part.zip_name, WriteData::Raw { entry, raw })?;
            }
            None => {
                let ct_bytes = self.content_types.to_bytes();
                writer.add(
                    ct_path.zip_entry_name(),
                    WriteData::Fresh {
                        data: &ct_bytes,
                        compress: true,
                    },
                )?;
            }
        }

        for part in &self.parts {
            if part.path.is_content_types() {
                continue;
            }
            match &part.data {
                PartData::Original(entry) => {
                    let raw = &self.source
                        [entry.data_start..entry.data_start + entry.compressed_size as usize];
                    writer.add(&part.zip_name, WriteData::Raw { entry, raw })?;
                }
                PartData::Modified(bytes) => {
                    writer.add(
                        &part.zip_name,
                        WriteData::Fresh {
                            data: bytes,
                            compress: should_compress(&part.path),
                        },
                    )?;
                }
            }
        }

        writer.finish()
    }

    /// Validates structural ECMA-376 OPC invariants across the entire package.
    pub fn validate_invariants(&self) -> Result<(), Vec<OpcInvariantViolation>> {
        let mut violations = Vec::new();

        // 1. Every part (excluding [Content_Types].xml itself) must have a content type.
        for part in &self.parts {
            if part.path.is_content_types() {
                continue;
            }
            if self.content_types.lookup(&part.path).is_none() {
                violations.push(OpcInvariantViolation::MissingPartContentType {
                    part: part.path.clone(),
                });
            }
        }

        // 2. Every Override in [Content_Types].xml must point to an existing part.
        for (override_part, _) in self.content_types.overrides() {
            if !self.has_part(override_part) {
                violations.push(OpcInvariantViolation::DanglingContentTypeOverride {
                    part: override_part.clone(),
                });
            }
        }

        // 3. Every .rels part must parse, have unique RelIds, and resolve all internal targets.
        for part in &self.parts {
            if !part.path.is_rels_part() {
                continue;
            }
            let Some(source) = part.path.rels_source() else {
                violations.push(OpcInvariantViolation::MalformedRelsPart {
                    rels_part: part.path.clone(),
                    reason: "cannot determine owning part for .rels path".into(),
                });
                continue;
            };
            let bytes = match self.read_part(&part.path) {
                Ok(b) => b,
                Err(err) => {
                    violations.push(OpcInvariantViolation::MalformedRelsPart {
                        rels_part: part.path.clone(),
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            let rels = match Relationships::parse(source, &bytes) {
                Ok(r) => r,
                Err(err) => {
                    violations.push(OpcInvariantViolation::MalformedRelsPart {
                        rels_part: part.path.clone(),
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            let mut seen_ids = HashSet::new();
            for rel in rels.iter() {
                if !seen_ids.insert(rel.id.clone()) {
                    violations.push(OpcInvariantViolation::DuplicateRelId {
                        rels_part: part.path.clone(),
                        rel_id: rel.id.clone(),
                    });
                }
                if let RelationshipTarget::Internal(raw_target) = &rel.target {
                    match rels.resolve(rel) {
                        Ok(Some(resolved)) => {
                            if !self.has_part(&resolved) {
                                violations.push(OpcInvariantViolation::DanglingRelTarget {
                                    rels_part: part.path.clone(),
                                    rel_id: rel.id.clone(),
                                    resolved_target: resolved,
                                });
                            }
                        }
                        Ok(None) => {}
                        Err(err) => {
                            violations.push(OpcInvariantViolation::InvalidRelTarget {
                                rels_part: part.path.clone(),
                                rel_id: rel.id.clone(),
                                target: raw_target.clone(),
                                reason: err.to_string(),
                            });
                        }
                    }
                }
            }
        }

        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }
}

fn to_part_entry<'a>(part: &'a StoredPart, content_types: &ContentTypes) -> PartEntry<'a> {
    if part.path.is_content_types() && content_types.is_dirty() {
        return PartEntry {
            path: &part.path,
            zip_name: &part.zip_name,
            uncompressed_size: content_types.to_bytes().len() as u64,
            is_modified: true,
        };
    }
    let (uncompressed_size, is_modified) = match &part.data {
        PartData::Original(entry) => (entry.uncompressed_size, false),
        PartData::Modified(bytes) => (bytes.len() as u64, true),
    };
    PartEntry {
        path: &part.path,
        zip_name: &part.zip_name,
        uncompressed_size,
        is_modified,
    }
}

fn should_compress(path: &PartPath) -> bool {
    let Some(ext) = path.extension() else {
        return true;
    };
    let lower = ext.to_ascii_lowercase();
    !PRECOMPRESSED_EXTENSIONS.contains(&lower.as_str())
}

#[cfg(test)]
mod test;
