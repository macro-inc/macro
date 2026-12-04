//! Stable identities and resumable folder journals.
use super::*;
#[derive(Serialize, Deserialize)]
struct Cursor {
    folder_id: FolderId,
    epoch: Option<UidValidity>,
    /// The feed projection generation; a rebuild outdates both cursor kinds.
    generation: FolderGeneration,
    sequence: u64,
    initial_after: Option<String>,
}
pub(super) fn selection(op: &Operation) -> Result<StateSelection, Error> {
    Ok(match op {
        Operation::Sync { .. } => StateSelection::Sync,
        Operation::Apply { id, .. } => StateSelection::Message(id.clone()),
        Operation::Folders => StateSelection::Catalog,
        Operation::Message { id }
        | Operation::Organization { id }
        | Operation::LiveOrganization { id }
        | Operation::Attachment { id, .. } => StateSelection::Message(id.clone()),
        Operation::RecentInbox { limit } => StateSelection::Recent((*limit).min(100)),
        Operation::Changes { folder, position } => {
            let cursor = position
                .as_ref()
                .map(|p| {
                    let bytes = STANDARD
                        .decode(p.as_str())
                        .map_err(|_| Error::CursorOutdated)?;
                    serde_json::from_slice::<Cursor>(&bytes).map_err(|_| Error::CursorOutdated)
                })
                .transpose()?;
            StateSelection::Changes {
                folder: folder.clone(),
                after: cursor
                    .as_ref()
                    .map(|c| c.initial_after.clone())
                    .unwrap_or(Some(String::new())),
                sequence: cursor.map(|c| c.sequence).unwrap_or(0),
            }
        }
        Operation::CreateDraft { input } => StateSelection::Draft {
            id: MessageId::new(format!("m:{}", input.correlation))?,
            reply_to: input.reply_to.clone(),
        },
        Operation::UpdateDraft { id, input, .. } => StateSelection::Draft {
            id: id.clone(),
            reply_to: input.reply_to.clone(),
        },
        Operation::FindDrafts { correlation } => StateSelection::Draft {
            id: MessageId::new(format!("m:{correlation}"))?,
            reply_to: None,
        },
        Operation::GetDraft { id }
        | Operation::DeleteDraft { id, .. }
        | Operation::Attachments { id }
        | Operation::AddAttachment { id, .. }
        | Operation::DeleteAttachment { id, .. }
        | Operation::CreateUpload { id, .. }
        | Operation::Submit { id } => StateSelection::Draft {
            id: id.clone(),
            reply_to: None,
        },
        Operation::InspectUpload { id } | Operation::UploadRange { id, .. } => {
            StateSelection::Upload(*id)
        }
    })
}

pub(super) fn changes(
    state: &AccountState,
    folder: &FolderId,
    position: Option<&JournalPosition>,
) -> Result<ChangePage, Error> {
    let folder = state.folders.get(folder).ok_or(Error::NotFound)?;
    let cursor = if let Some(position) = position {
        serde_json::from_slice::<Cursor>(
            &STANDARD
                .decode(position.as_str())
                .map_err(|_| Error::CursorOutdated)?,
        )
        .map_err(|_| Error::CursorOutdated)?
    } else {
        Cursor {
            folder_id: folder.folder.id.clone(),
            epoch: folder.uid_validity,
            generation: folder.projection.generation,
            sequence: folder.sequence,
            initial_after: Some(String::new()),
        }
    };
    if cursor.folder_id != folder.folder.id
        || cursor.epoch != folder.uid_validity
        || cursor.generation != folder.projection.generation
        || cursor.sequence > folder.sequence
    {
        return Err(Error::CursorOutdated);
    }
    let (changed, removed, next, more) = if let Some(after) = cursor.initial_after {
        let ids = state
            .locations
            .iter()
            // Membership is the folder's current incarnation only.
            .filter(|l| l.folder_id == folder.folder.id && l.uid_validity == folder.uid_validity)
            .map(|l| l.message_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|id| id.as_str() > after.as_str())
            .take(PAGE_SIZE + 1)
            .collect::<Vec<_>>();
        let more = ids.len() > PAGE_SIZE;
        let changed = ids.into_iter().take(PAGE_SIZE).collect::<Vec<_>>();
        let next = Cursor {
            folder_id: cursor.folder_id,
            epoch: cursor.epoch,
            generation: cursor.generation,
            sequence: cursor.sequence,
            initial_after: if more {
                changed.last().map(MessageId::to_string)
            } else {
                None
            },
        };
        (changed, Vec::new(), next, more)
    } else {
        // A gap before the oldest retained entry, or entries a projection reset
        // dropped entirely, outdates the cursor.
        let oldest = folder
            .journal
            .first()
            .map_or(folder.sequence, |c| c.sequence.saturating_sub(1));
        if cursor.sequence < oldest {
            return Err(Error::CursorOutdated);
        }
        let records = folder
            .journal
            .iter()
            .filter(|c| c.sequence > cursor.sequence)
            .take(PAGE_SIZE + 1)
            .collect::<Vec<_>>();
        let more = records.len() > PAGE_SIZE;
        let records = records.into_iter().take(PAGE_SIZE).collect::<Vec<_>>();
        let mut latest = BTreeMap::new();
        for r in &records {
            latest.insert(r.id.clone(), r.removed);
        }
        let changed = latest
            .iter()
            .filter(|(_, removed)| !**removed)
            .map(|(id, _)| id.clone())
            .collect();
        let removed = latest
            .iter()
            .filter(|(_, removed)| **removed)
            .map(|(id, _)| id.clone())
            .collect();
        let next = Cursor {
            folder_id: cursor.folder_id,
            epoch: cursor.epoch,
            generation: cursor.generation,
            sequence: records
                .last()
                .map(|r| r.sequence)
                .unwrap_or(folder.sequence),
            initial_after: None,
        };
        (changed, removed, next, more)
    };
    Ok(ChangePage {
        changed,
        removed,
        position: JournalPosition::new(
            STANDARD.encode(serde_json::to_vec(&next).map_err(|_| Error::Invalid)?),
        ),
        has_more: more,
        reader_revision: 1,
    })
}

/// Canonical organization concurrency token shared by sync and point writes.
pub(super) fn organization_version(
    folder: &str,
    flags: &[String],
    modseq: Option<ModSeq>,
) -> Result<String, Error> {
    let mut flags = flags
        .iter()
        .filter(|flag| flag.as_str() != "\\Recent")
        .cloned()
        .collect::<Vec<_>>();
    flags.sort();
    Ok(format!(
        "v1:{}:{:x}",
        modseq.map_or(0, ModSeq::get),
        Sha256::digest(serde_json::to_vec(&(folder, flags)).map_err(|_| Error::Invalid)?)
    ))
}

pub(super) fn gmail_members(label: &str, labels: &[String]) -> bool {
    if labels
        .iter()
        .any(|l| matches!(l.as_str(), "\\Trash" | "\\Spam"))
        && !matches!(label, "\\Trash" | "\\Spam")
    {
        return false;
    }
    if label == "\\All" {
        !labels
            .iter()
            .any(|l| matches!(l.as_str(), "\\Trash" | "\\Spam"))
    } else {
        labels.iter().any(|l| l == label)
    }
}
pub(super) fn gmail_target<'a>(
    folders: impl Iterator<Item = (&'a str, FolderRole, &'a str)>,
    labels: &[String],
    fallback: &str,
) -> String {
    folders
        .filter(|(_, _, label)| gmail_members(label, labels))
        .min_by_key(|(id, role, _)| {
            (
                match role {
                    FolderRole::Trash => 0,
                    FolderRole::Junk => 1,
                    FolderRole::Inbox => 2,
                    FolderRole::Archive => 3,
                    FolderRole::Sent => 4,
                    FolderRole::Drafts => 5,
                    FolderRole::Other => 6,
                },
                *id,
            )
        })
        .map(|(id, _, _)| id.to_owned())
        .unwrap_or_else(|| fallback.to_owned())
}
pub(super) fn gmail_tags(labels: &[String]) -> Vec<String> {
    let mut tags = labels
        .iter()
        .filter(|l| !l.starts_with('\\'))
        .cloned()
        .collect::<Vec<_>>();
    tags.sort();
    tags.dedup();
    tags
}
/// Include Gmail label membership in optimistic concurrency even on servers without MODSEQ.
pub(super) fn remote_organization_version(
    folder: &str,
    facts: &RemoteMessage,
) -> Result<String, Error> {
    organization_version_with_labels(
        folder,
        &facts.flags,
        facts.modseq,
        facts.gmail_labels.as_deref(),
    )
}
pub(super) fn organization_version_with_labels(
    folder: &str,
    flags: &[String],
    modseq: Option<ModSeq>,
    labels: Option<&[String]>,
) -> Result<String, Error> {
    let base = organization_version(folder, flags, modseq)?;
    let Some(labels) = labels else {
        return Ok(base);
    };
    let mut labels = labels.to_vec();
    labels.sort();
    labels.dedup();
    Ok(format!(
        "{base}:{:x}",
        Sha256::digest(serde_json::to_vec(&labels).map_err(|_| Error::Invalid)?)
    ))
}
/// Apply fresh Gmail label facts to every derived feed, keeping its physical UID readable.
pub(super) fn gmail_projection(
    state: &mut AccountState,
    id: &MessageId,
    facts: &RemoteMessage,
    physical: &Location,
) -> Result<(), Error> {
    let Some(labels) = facts.gmail_labels.as_ref() else {
        return Ok(());
    };
    let target = gmail_target(
        state.folders.iter().filter_map(|(id, f)| {
            f.virtual_label
                .as_deref()
                .map(|l| (id.as_str(), f.folder.role, l))
        }),
        labels,
        physical.folder_id.as_str(),
    );
    let message = state.messages.get_mut(id).ok_or(Error::NotFound)?;
    message.folder_id = FolderId::new(target.clone())?;
    message.tags = gmail_tags(labels);
    message.flags = facts.flags.clone();
    message.flags.retain(|f| f != "\\Recent");
    message.flags.sort();
    message.is_sent |= labels.iter().any(|l| l == "\\Sent");
    message.version = remote_organization_version(&target, facts)?;
    for (folder_id, folder) in &mut state.folders {
        let Some(label) = folder.virtual_label.as_deref() else {
            continue;
        };
        let live = gmail_members(label, labels);
        let previous = state
            .locations
            .iter()
            .any(|l| l.folder_id == *folder_id && l.message_id == *id);
        state
            .locations
            .retain(|l| l.folder_id != *folder_id || l.message_id != *id);
        if live {
            let mut location = physical.clone();
            location.folder_id = folder_id.clone();
            // Every derived membership uses the freshly acknowledged physical incarnation and UID.
            folder.uid_validity = physical.uid_validity;
            state.locations.push(location);
        }
        if previous || live {
            folder.sequence = folder.sequence.saturating_add(1);
            folder.journal.push(Change {
                sequence: folder.sequence,
                id: id.to_owned(),
                removed: !live,
            });
            if folder.journal.len() > JOURNAL_RETAINED as usize {
                folder
                    .journal
                    .drain(..folder.journal.len() - JOURNAL_RETAINED as usize);
            }
        }
    }
    Ok(())
}
