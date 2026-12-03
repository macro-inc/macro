//! A Fusion plan, decided when it is staged: one Macro folder per hub,
//! project and folder, and one file document per file Macro can open. No
//! decision model runs.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use import_fusion::domain::{Folder, FusionFile, Inventory, MAX_DOWNLOAD_BYTES};
use model_file_type::FileType;
use serde::{Deserialize, Serialize};

use crate::domain::models::{
    ImportEntity, ImportKind, ImportStatus, NotionAlreadyImported, NotionDecision, NotionPlanItem,
    NotionSharing,
};
use crate::domain::ports::{PlanRow, Result};

#[cfg(test)]
mod test;

/// The most ancestor names a row's path keeps, nearest last.
const MAX_PATH: usize = 12;

/// What one planned Fusion row becomes. Writing never reads the tree again,
/// so the approved review is exactly what is written; only a file's bytes
/// are downloaded then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub(in crate::domain::service) enum FusionObject {
    /// A hub, project or folder: a Macro folder.
    Folder(Folder),
    /// A file's latest version: a file document.
    File(Box<FusionFile>),
}

/// A Fusion ledger row's metadata. `title`, `url`, `plan` and `warnings` are
/// the shared report's fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct FusionMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub title: String,
    pub url: Option<String>,
    pub plan: NotionPlanItem,
    pub object: FusionObject,
    /// The key of the folder row it sits in; `None` for a hub.
    pub parent: Option<String>,
    /// How deep it sits (a hub is 0), so a write makes every folder before
    /// what goes in it.
    pub depth: u32,
}

/// Why a file is left in Fusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::domain::service) enum Skipped {
    /// Fusion stores no file for this version (a drawing, for one).
    NoStorage,
    /// Macro has no file type for it.
    Unsupported,
    /// Its stored size is over what an import downloads.
    TooLarge,
}

impl Skipped {
    /// The reason the review shows.
    pub(in crate::domain::service) fn reason(self) -> &'static str {
        match self {
            Self::NoStorage => "Fusion keeps no file of its own for this item, such as a drawing.",
            Self::Unsupported => "Macro can't open this kind of file.",
            Self::TooLarge => "It is larger than the 100 MiB an import downloads.",
        }
    }
}

/// The Macro file type a file is imported as, or why it is left in Fusion.
/// Markdown is not a file type an import uploads.
pub(in crate::domain::service) fn file_verdict(
    file: &FusionFile,
) -> std::result::Result<FileType, Skipped> {
    if file.storage.is_none() {
        return Err(Skipped::NoStorage);
    }
    let file_type = file
        .file_type
        .as_deref()
        .and_then(|file_type| FileType::from_str(file_type).ok())
        .filter(|file_type| *file_type != FileType::Md)
        .ok_or(Skipped::Unsupported)?;
    if file.size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
        return Err(Skipped::TooLarge);
    }
    Ok(file_type)
}

/// A file document's name: the file's name without a trailing extension of
/// its own type, which Macro shows apart.
pub(in crate::domain::service) fn document_name(name: &str, file_type: FileType) -> String {
    let trimmed = name.trim();
    let stem = trimmed
        .rsplit_once('.')
        .filter(|(stem, extension)| {
            !stem.trim().is_empty() && extension.eq_ignore_ascii_case(file_type.as_str())
        })
        .map_or(trimmed, |(stem, _)| stem.trim_end());
    match stem.is_empty() {
        true => format!("Untitled.{}", file_type.as_str()),
        false => stem.to_owned(),
    }
}

/// Every row of the plan: folders before what sits in them, files after
/// every folder. A folder is copied when a file Macro can open sits in it
/// or below it, else left out; a file is copied when Macro can open it.
pub(in crate::domain::service) fn rows(
    inventory: &Inventory,
    sharing: NotionSharing,
    team: bool,
) -> Result<Vec<PlanRow>> {
    let shared = sharing != NotionSharing::Personal && team;
    let mut placed: HashMap<String, (u32, Vec<String>)> = HashMap::new();
    let mut folders: Vec<(&Folder, Option<String>)> = Vec::new();
    for folder in &inventory.folders {
        let key = folder.id.key();
        if placed.contains_key(&key) {
            continue;
        }
        // A folder whose parent was not read is planned at the top.
        let parent = folder
            .parent
            .as_ref()
            .map(|parent| parent.key())
            .filter(|parent| placed.contains_key(parent));
        let (depth, path) = match parent.as_ref().and_then(|parent| placed.get(parent)) {
            Some((depth, path)) => (depth + 1, with(path, &folder.name)),
            None => (0, vec![folder.name.clone()]),
        };
        placed.insert(key, (depth, path));
        folders.push((folder, parent));
    }

    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut copied_in: HashSet<String> = HashSet::new();
    for file in &inventory.files {
        let folder = file.folder.key();
        let Some((depth, path)) = placed.get(&folder) else {
            continue;
        };
        if !seen.insert(file.item_id.clone()) {
            continue;
        }
        let verdict = file_verdict(file);
        if verdict.is_ok() {
            copied_in.insert(folder.clone());
        }
        files.push((file, folder, depth + 1, path.clone(), verdict));
    }
    // A folder holding a copied file keeps every folder above it.
    let parents: HashMap<String, Option<String>> = folders
        .iter()
        .map(|(folder, parent)| (folder.id.key(), parent.clone()))
        .collect();
    let mut kept: HashSet<String> = HashSet::new();
    for folder in &copied_in {
        let mut current = Some(folder.clone());
        while let Some(key) = current {
            if !kept.insert(key.clone()) {
                break;
            }
            current = parents.get(&key).cloned().flatten();
        }
    }

    let mut rows = Vec::with_capacity(folders.len() + files.len());
    for (folder, parent) in folders {
        let key = folder.id.key();
        let (depth, path) = placed.get(&key).cloned().unwrap_or_default();
        let decision = match kept.contains(&key) {
            true => (NotionDecision::Copy, None),
            false => (
                NotionDecision::Skip,
                Some("Nothing in it is a file Macro can open.".to_owned()),
            ),
        };
        rows.push(row(
            ImportKind::FusionFolder,
            key,
            parent,
            folder.name.clone(),
            ancestors(&path),
            FusionObject::Folder(folder.clone()),
            depth,
            decision,
            shared,
        )?);
    }
    for (file, folder, depth, path, verdict) in files {
        let decision = match verdict {
            Ok(_) => (NotionDecision::Copy, None),
            Err(skipped) => (NotionDecision::Skip, Some(skipped.reason().to_owned())),
        };
        rows.push(row(
            ImportKind::FusionFile,
            file.item_id.clone(),
            Some(folder),
            file.name.clone(),
            path,
            FusionObject::File(Box::new(file.clone())),
            depth,
            decision,
            shared,
        )?);
    }
    Ok(rows)
}

/// `path` with `name` added, keeping the nearest [`MAX_PATH`] names.
fn with(path: &[String], name: &str) -> Vec<String> {
    let mut path = path.to_vec();
    path.push(name.to_owned());
    if path.len() > MAX_PATH {
        path.drain(..path.len() - MAX_PATH);
    }
    path
}

/// A folder's path without its own name.
fn ancestors(path: &[String]) -> Vec<String> {
    path.split_last()
        .map(|(_, ancestors)| ancestors.to_vec())
        .unwrap_or_default()
}

#[expect(
    clippy::too_many_arguments,
    reason = "a row carries its kind, key, parent, title, path, object, depth, decision and sharing"
)]
fn row(
    kind: ImportKind,
    key: String,
    parent: Option<String>,
    title: String,
    path: Vec<String>,
    object: FusionObject,
    depth: u32,
    (decision, reason): (NotionDecision, Option<String>),
    shared: bool,
) -> Result<PlanRow> {
    let plan = NotionPlanItem {
        dependency_of: Vec::new(),
        inline_on: Vec::new(),
        decision: Some(decision),
        reason,
        path,
        rows: None,
        sample_titles: Vec::new(),
        task_fields: None,
        shared,
        shared_reason: None,
        // One sharing for the whole plan: a folder shared with the team
        // shares everything in it, so no item may differ from its folder.
        shareable: false,
        already_imported: None,
    };
    Ok(PlanRow {
        kind,
        foreign_id: key,
        parent_foreign_id: parent.clone(),
        metadata: serde_json::to_value(FusionMeta {
            warnings: Vec::new(),
            title,
            url: None,
            plan,
            object,
            parent,
            depth,
        })?,
    })
}

/// Mark each shared, copied row a teammate already imported for the team:
/// the write links their copy instead of making another.
pub(in crate::domain::service) fn link_existing(
    rows: &mut [PlanRow],
    copies: &[ImportEntity],
) -> Result<()> {
    for row in rows {
        let mut meta: FusionMeta = serde_json::from_value(row.metadata.clone())?;
        if meta.plan.shared
            && meta.plan.decision == Some(NotionDecision::Copy)
            && let Some(copy) = copies.iter().find(|copy| {
                copy.foreign_id == row.foreign_id && copy.status == ImportStatus::Imported
            })
            && let (Some(entity_id), Some(entity_type)) = (&copy.entity_id, &copy.entity_type)
        {
            meta.plan.already_imported = Some(NotionAlreadyImported {
                by: copy.user_id.clone(),
                entity_id: entity_id.clone(),
                entity_type: entity_type.clone(),
            });
            row.metadata = serde_json::to_value(meta)?;
        }
    }
    Ok(())
}

/// The order a write takes its rows in: every folder before what sits in
/// it, then the files.
pub(in crate::domain::service) fn write_order(meta: &FusionMeta) -> (bool, u32) {
    (matches!(meta.object, FusionObject::File(_)), meta.depth)
}
