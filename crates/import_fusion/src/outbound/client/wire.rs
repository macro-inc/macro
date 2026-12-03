//! APS Data Management v2 answers (JSON:API documents), kept to the fields a
//! read uses, and the pure decisions over them: which entry is a file's
//! latest version, its name and type, and whether a page may be followed.
//!
//! Every shape follows Autodesk's reference pages:
//! - `GET /project/v1/hubs`:
//!   <https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-GET/>
//! - `GET /project/v1/hubs/{hub}/projects`:
//!   <https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-hub_id-projects-GET/>
//! - `GET /project/v1/hubs/{hub}/projects/{project}/topFolders`:
//!   <https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-hub_id-projects-project_id-topFolders-GET/>
//! - `GET /data/v1/projects/{project}/folders/{folder}/contents`:
//!   <https://aps.autodesk.com/en/docs/data/v2/reference/http/projects-project_id-folders-folder_id-contents-GET/>
//!
//! Errors never quote an answer: serde's messages can carry names.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::domain::{ApiBase, FusionError, FusionFile, NodeId, StorageObject};

#[cfg(test)]
mod test;

/// A Fusion design version's extension type: its stored file is an `.f3d`
/// archive whose object key may carry no extension.
const FUSION_DESIGN: &str = "versions:autodesk.fusion360:Design";

/// The file type a Fusion design gets when nothing else names one.
const FUSION_DESIGN_TYPE: &str = "f3d";

/// Decode one answer into its documented shape, saying only `what` failed.
pub(super) fn decode<T: DeserializeOwned>(
    what: &'static str,
    value: serde_json::Value,
) -> Result<T, FusionError> {
    serde_json::from_value(value).map_err(|_| FusionError::Decode(what))
}

/// Every listing's JSON:API document: `data` is required, `included` and
/// `links` are not.
#[derive(Debug, Deserialize)]
pub(super) struct Document {
    pub data: Vec<Resource>,
    #[serde(default)]
    pub included: Vec<Resource>,
    #[serde(default)]
    pub links: Links,
}

/// A document's paging links; only `next` is read.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Links {
    #[serde(default)]
    pub next: Option<Link>,
}

/// A JSON:API link.
#[derive(Debug, Deserialize)]
pub(super) struct Link {
    pub href: String,
}

/// A resource's `type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Hubs,
    Projects,
    Folders,
    Items,
    Versions,
    /// Any type a read does not use (commands, collections, ...).
    #[serde(other)]
    Other,
}

/// One hub, project, folder, item or version.
#[derive(Debug, Deserialize)]
pub(super) struct Resource {
    #[serde(rename = "type")]
    pub kind: Kind,
    pub id: String,
    #[serde(default)]
    pub attributes: Attributes,
    #[serde(default)]
    pub relationships: Relationships,
}

/// The attributes a read uses, across every resource type.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Attributes {
    pub name: Option<String>,
    pub display_name: Option<String>,
    pub hidden: Option<bool>,
    pub version_number: Option<u32>,
    pub file_type: Option<String>,
    pub storage_size: Option<u64>,
    pub extension: Option<Extension>,
}

/// A resource's extension; only its `type` is read.
#[derive(Debug, Deserialize)]
pub(super) struct Extension {
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// The relationships a read uses: an item's tip, a version's storage and a
/// project's root folder.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Relationships {
    pub tip: Option<Relation>,
    pub storage: Option<Relation>,
    #[serde(rename = "rootFolder")]
    pub root_folder: Option<Relation>,
}

/// A to-one relationship.
#[derive(Debug, Deserialize)]
pub(super) struct Relation {
    pub data: Option<Identifier>,
}

/// A resource identifier.
#[derive(Debug, Deserialize)]
pub(super) struct Identifier {
    pub id: String,
}

impl Resource {
    /// Hidden in Fusion (`attributes.hidden`); skipped by a read.
    pub fn hidden(&self) -> bool {
        self.attributes.hidden == Some(true)
    }

    /// A project's root folder (`relationships.rootFolder`), when given.
    pub fn root_folder(&self) -> Option<&str> {
        self.relationships
            .root_folder
            .as_ref()
            .and_then(|root| root.data.as_ref())
            .map(|root| root.id.as_str())
    }

    /// Its display name, else its name.
    pub fn name(&self) -> Option<&str> {
        let attributes = &self.attributes;
        [&attributes.display_name, &attributes.name]
            .into_iter()
            .find_map(|name| name.as_deref().filter(|name| !name.is_empty()))
    }
}

/// Refuse a page that would keep a read paging forever: one that links to a
/// next page with nothing on it, or one whose every entry an earlier page of
/// the same listing already held (an answer that ignores its page).
pub(super) fn check_page(
    page: &Document,
    seen: &HashSet<String>,
    what: &'static str,
) -> Result<(), FusionError> {
    if page.data.is_empty() {
        return match page.links.next {
            Some(_) => Err(FusionError::Decode(what)),
            None => Ok(()),
        };
    }
    if page.data.iter().all(|entry| seen.contains(&entry.id)) {
        return Err(FusionError::Decode(what));
    }
    Ok(())
}

/// A projects page's `links.next`, resolved against `base`. It must keep the
/// base's origin and name a projects listing: anything else is never
/// requested.
pub(super) fn next_projects_page(href: &str, base: &ApiBase) -> Result<url::Url, FusionError> {
    let origin = base.endpoint(&[]);
    let next = origin
        .join(href)
        .map_err(|_| FusionError::Decode("a projects next link is not a URL"))?;
    if next.origin() != origin.origin() || !next.username().is_empty() || next.password().is_some()
    {
        return Err(FusionError::Decode(
            "a projects next link points away from the APS base",
        ));
    }
    if !next.path().contains("/project/v1/hubs/") || !next.path().ends_with("/projects") {
        return Err(FusionError::Decode(
            "a projects next link points to another listing",
        ));
    }
    Ok(next)
}

/// What a project's top folder becomes. The project's root folder is the
/// project itself: a Fusion Team project lists its root, named like the
/// project, as its one top folder, and mirroring it would nest a folder of
/// the project's name inside the project. Any other top folder (a BIM 360 or
/// ACC project's "Project Files", whose root is hidden) is a folder of its
/// own.
pub(super) fn top_node(project: &str, root: Option<&str>, top: &str) -> NodeId {
    match root == Some(top) {
        true => NodeId::Project(project.to_owned()),
        false => NodeId::Folder(top.to_owned()),
    }
}

/// The file an item in `folder` is, from its tip version in `included`.
/// `None` (with a warning naming only ids) when the tip is missing or has no
/// name. A storage id that is not an OSS object is kept as no storage, with a
/// warning.
pub(super) fn latest_file(
    item: &Resource,
    included: &[Resource],
    folder: &NodeId,
    warnings: &mut Vec<String>,
) -> Option<FusionFile> {
    let tip = item
        .relationships
        .tip
        .as_ref()
        .and_then(|tip| tip.data.as_ref())
        .and_then(|tip| {
            included
                .iter()
                .find(|entry| entry.kind == Kind::Versions && entry.id == tip.id)
        });
    let Some(version) = tip else {
        warnings.push(format!(
            "Fusion item {} was skipped: its latest version was not in the answer.",
            item.id
        ));
        return None;
    };
    let Some(name) = version.name() else {
        warnings.push(format!(
            "Fusion item {} was skipped: its latest version {} has no name.",
            item.id, version.id
        ));
        return None;
    };

    let storage_id = version
        .relationships
        .storage
        .as_ref()
        .and_then(|storage| storage.data.as_ref())
        .map(|storage| storage.id.as_str());
    let storage = storage_id.and_then(StorageObject::parse);
    if storage_id.is_some() && storage.is_none() {
        warnings.push(format!(
            "Fusion version {} names storage that is not an OSS object, so it cannot be downloaded.",
            version.id
        ));
    }

    Some(FusionFile {
        item_id: item.id.clone(),
        folder: folder.clone(),
        version_id: version.id.clone(),
        version_number: version.attributes.version_number,
        name: name.to_owned(),
        file_type: file_type(&version.attributes, storage.as_ref(), name),
        size: version.attributes.storage_size,
        storage,
    })
}

/// A version's file extension, lowercased and without a dot: its
/// `fileType`, else its stored object key's extension, else `f3d` for a
/// Fusion design, else its name's extension.
pub(super) fn file_type(
    attributes: &Attributes,
    storage: Option<&StorageObject>,
    name: &str,
) -> Option<String> {
    let design = attributes
        .extension
        .as_ref()
        .and_then(|extension| extension.kind.as_deref())
        == Some(FUSION_DESIGN);

    attributes
        .file_type
        .as_deref()
        .and_then(normalize)
        .or_else(|| storage.and_then(|storage| extension_of(&storage.object)))
        .or_else(|| design.then(|| FUSION_DESIGN_TYPE.to_owned()))
        .or_else(|| extension_of(name))
}

/// The extension of a name or object key's last path segment.
fn extension_of(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(normalize)
}

/// A type lowercased without a leading dot; `None` when that leaves nothing.
fn normalize(file_type: &str) -> Option<String> {
    let file_type = file_type.trim().trim_start_matches('.');
    (!file_type.is_empty()).then(|| file_type.to_lowercase())
}
