//! Gmail indexes three physical folders and derives label feeds from All Mail.
use super::*;
use std::collections::BTreeMap;

/// Gmail's special-use paths, whose names are localized.
pub(super) struct SpecialPaths {
    pub(super) all: Option<String>,
    pub(super) starred: Option<String>,
}

pub(super) async fn special_paths(session: &mut Session<Stream>) -> Result<SpecialPaths, Error> {
    let names = session
        .limit_response(ResponseLimit::Catalog)
        .list(Some(""), Some("*"))
        .await
        .map_err(|e| imap_error(e, false))?
        .take(1001)
        .try_collect::<Vec<_>>()
        .await
        .map_err(|e| imap_error(e, false))?;
    if names.len() > 1000 {
        return Err(Error::Throttled);
    }
    let path_with = |attribute: imap_proto::NameAttribute<'static>| {
        names
            .iter()
            .find(|n| n.attributes().contains(&attribute))
            .map(|n| n.name().to_owned())
    };
    Ok(SpecialPaths {
        all: path_with(imap_proto::NameAttribute::All),
        starred: path_with(imap_proto::NameAttribute::Flagged),
    })
}
pub(super) struct Plan {
    all: String,
    labels: BTreeMap<FolderId, String>,
}
impl Plan {
    pub(super) fn new(catalog: &[(Folder, String)], all: String, starred: Option<&str>) -> Self {
        let labels = catalog
            .iter()
            .map(|(f, path)| {
                let label = if path == &all {
                    "\\All".to_owned()
                } else if Some(path.as_str()) == starred {
                    // Gmail reports starred messages as \Starred, whatever the
                    // Starred folder is called in the account's language.
                    "\\Starred".to_owned()
                } else {
                    match f.role {
                        FolderRole::Inbox => "\\Inbox".into(),
                        FolderRole::Sent => "\\Sent".into(),
                        FolderRole::Drafts => "\\Drafts".into(),
                        FolderRole::Junk => "\\Spam".into(),
                        FolderRole::Trash => "\\Trash".into(),
                        _ => folder_roles::display_path(path),
                    }
                };
                (f.id.clone(), label)
            })
            .collect();
        Self { all, labels }
    }
    pub(super) fn label(&self, id: &str) -> Option<String> {
        self.labels.get(id).cloned()
    }
    pub(super) fn physical(&self, id: &str) -> bool {
        self.labels
            .get(id)
            .is_some_and(|l| matches!(l.as_str(), "\\All" | "\\Spam" | "\\Trash"))
    }
    pub(super) fn is_all(&self, path: &str) -> bool {
        path == self.all
    }
    pub(super) fn all_path(&self) -> &str {
        &self.all
    }
}

/// Domain labels are UTF-8; only this outbound boundary encodes wire names.
pub(super) fn wire_labels(labels: &std::collections::BTreeSet<String>) -> Result<String, Error> {
    labels
        .iter()
        .map(|label| quoted(&folder_roles::wire_path(label)))
        .collect::<Result<Vec<_>, _>>()
        .map(|labels| labels.join(" "))
}

#[cfg(test)]
mod test;
