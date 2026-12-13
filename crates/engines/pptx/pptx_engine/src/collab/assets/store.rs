//! Storing and fetching offloaded binary parts through an
//! [`opc_core::AssetStore`] (the server's private document storage).

use super::{PENDING_ASSET_PREFIX, decode_pending, is_pending, part_name};
use crate::collab::{CollabChange, Entries, EntryChange, Layout, container};
use crate::error::{Error, Result};
use crate::model::presentation::Presentation;
use opc_core::{AssetDescriptor, AssetStore, ContentType, PartPath};
use std::collections::BTreeMap;

/// Content type of a binary part no entry types.
const OCTET_STREAM: &str = "application/octet-stream";

fn asset_error(error: impl std::fmt::Display) -> Error {
    Error::InvalidEdit(format!("offloaded binary part: {error}"))
}

/// A binary part waiting to be stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAsset {
    /// Its canonical part name.
    pub part: String,
    /// Its content type.
    pub content_type: ContentType,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// The content type of part `name`: from content-type changes among
/// `changes` first (they are newer), else from `entries`.
fn content_type_for(name: &str, changes: &[CollabChange], entries: &Entries) -> ContentType {
    let override_key = format!("override|{name}");
    let default_key =
        super::extension(name).map(|ext| format!("default|{}", ext.to_ascii_lowercase()));
    let mut from_changes = None;
    for change in changes {
        let CollabChange::Entry(EntryChange {
            container: changed,
            key,
            value: Some(value),
        }) = change
        else {
            continue;
        };
        if changed != container::TYPES {
            continue;
        }
        if *key == override_key {
            from_changes = Some(value.as_str());
            break;
        }
        if default_key.as_deref() == Some(key.as_str()) {
            from_changes = Some(value.as_str());
        }
    }
    from_changes
        .or_else(|| entries.content_type_of(name))
        .and_then(|ct| ContentType::parse(ct).ok())
        .unwrap_or_else(|| {
            ContentType::parse(OCTET_STREAM)
                .expect("application/octet-stream is a valid ContentType")
        })
}

/// The pending assets among `changes`, with their content types (from the
/// changes, else `entries`), for a writer to store before [`offload`].
pub fn pending_assets(entries: &Entries, changes: &[CollabChange]) -> Vec<PendingAsset> {
    changes
        .iter()
        .filter_map(|change| {
            let CollabChange::Entry(entry) = change else {
                return None;
            };
            if entry.container != container::OPC_ASSETS {
                return None;
            }
            let bytes = decode_pending(entry.value.as_deref()?)?;
            let part = part_name(&entry.key);
            Some(PendingAsset {
                content_type: content_type_for(&part, changes, entries),
                part,
                bytes,
            })
        })
        .collect()
}

/// `changes` with every pending asset stored in `store` and replaced by its
/// descriptor JSON, so nothing binary reaches the shared document.
/// Content types come from the changes, else `entries`.
pub fn offload(
    changes: Vec<CollabChange>,
    entries: &Entries,
    store: &mut dyn AssetStore,
) -> Result<Vec<CollabChange>> {
    let pending = pending_assets(entries, &changes);
    let mut descriptors = BTreeMap::new();
    for asset in pending {
        let descriptor = store
            .put_asset(&asset.bytes, &asset.content_type)
            .map_err(asset_error)?;
        let json = serde_json::to_string(&descriptor).map_err(asset_error)?;
        descriptors.insert(asset.part, json);
    }
    changes
        .into_iter()
        .map(|change| match change {
            CollabChange::Entry(entry)
                if entry.container == container::OPC_ASSETS
                    && entry.value.as_deref().is_some_and(is_pending) =>
            {
                let part = part_name(&entry.key);
                let canonical = PartPath::parse(&part).map_err(asset_error)?;
                let value = descriptors.get(&part).cloned().ok_or_else(|| {
                    asset_error(format!(
                        "`{part}` is not valid {PENDING_ASSET_PREFIX} base64"
                    ))
                })?;
                Ok(CollabChange::Entry(EntryChange {
                    container: entry.container,
                    key: canonical.as_str().to_owned(),
                    value: Some(value),
                }))
            }
            other => Ok(other),
        })
        .collect()
}

/// The descriptor an `opcAssets` value names.
fn descriptor(name: &str, value: &str) -> Result<AssetDescriptor> {
    serde_json::from_str(value)
        .map_err(|error| asset_error(format!("invalid descriptor for `{name}`: {error}")))
}

/// The bytes of every offloaded part `entries` names whose descriptor
/// `include` accepts, fetched from `store` (which verifies their SHA-256)
/// and checked against the descriptor's length. Pending values carry their
/// own bytes.
pub fn resolve(
    entries: &Entries,
    store: &dyn AssetStore,
    include: impl Fn(&AssetDescriptor) -> bool,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for (name, value) in entries.map(container::OPC_ASSETS) {
        if let Some(bytes) = decode_pending(value) {
            out.insert(part_name(name), bytes);
            continue;
        }
        let descriptor = descriptor(name, value)?;
        if !include(&descriptor) {
            continue;
        }
        let bytes = store
            .get_asset(&descriptor.blob_ref, &descriptor.sha256)
            .map_err(asset_error)?;
        if bytes.len() as u64 != descriptor.byte_len {
            return Err(asset_error(format!(
                "`{name}` holds {} bytes, its descriptor says {}",
                bytes.len(),
                descriptor.byte_len
            )));
        }
        out.insert(part_name(name), bytes);
    }
    Ok(out)
}

/// The format-3 entries of a `.pptx` file, its binary parts stored in
/// `store`.
pub fn import_package(bytes: &[u8], store: &mut dyn AssetStore) -> Result<Entries> {
    let mut pres = Presentation::open(bytes.to_vec())?;
    pres.enable_collab_with(0, Layout::Assets);
    let changes = pres.collab_changes()?;
    let changes = offload(changes, &Entries::default(), store)?;
    Entries::from_changes(&changes)
}

/// The `.pptx` file the entries describe, every offloaded part fetched from
/// `store` (compressed, for download).
pub fn export_package(entries: &Entries, store: &dyn AssetStore) -> Result<Vec<u8>> {
    entries.layout()?;
    let assets = resolve(entries, store, |_| true)?;
    super::super::assemble::package(entries, &assets, true)
}

/// The changes that move entries in format 1 or 2 (binary parts inline in
/// `pptxParts`) to format 3: text bodies as shared texts, every inline
/// binary part removed from `pptxParts` and offered as a pending asset, and
/// `format = 3`. Empty when the entries are current already.
pub fn migration_changes(entries: Entries) -> Result<Vec<CollabChange>> {
    // Older formats kept binary parts inline, base64 behind the same prefix; one that does
    // not decode fails the migration rather than migrating an empty part.
    let mut inline_binaries = false;
    for (name, value) in entries.map(container::PARTS) {
        if !value.starts_with(PENDING_ASSET_PREFIX) {
            continue;
        }
        if decode_pending(value).is_none() {
            return Err(asset_error(format!("`{name}` holds invalid inline base64")));
        }
        inline_binaries = true;
    }
    if entries.layout()? == Layout::Assets && !inline_binaries {
        return Ok(Vec::new());
    }
    let mut pres = Presentation::from_entries(entries, 0)?;
    pres.rewrite_collab_entries()?;
    pres.collab_changes()
}
