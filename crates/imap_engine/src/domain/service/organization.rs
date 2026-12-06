//! Bounded organization writes: refresh one UID, acknowledge its exact destination when available.
use super::*;
impl Engine {
    /// Conditional writers need the current provider version, not the sync cache's version.
    #[tracing::instrument(skip_all, name = "imap.organization.read", fields(organization.live_snapshot_calls = tracing::field::Empty), err)]
    pub(super) async fn read_organization(
        &self,
        a: &Account,
        id: &MessageId,
    ) -> Result<Option<Message>, Error> {
        let Some(mut message) = a.state.messages.get(id).cloned() else {
            return Ok(None);
        };
        let location = a
            .state
            .locations
            .iter()
            .find(|location| {
                location.message_id == *id
                    && location.folder_id == message.folder_id
                    && location.uid.is_some()
            })
            // A MOVE awaiting its destination UID remains retryable until sync reconciles it.
            .ok_or(Error::ConnectionUnavailable)?;
        let folder = a
            .state
            .folders
            .get(&location.folder_id)
            .ok_or(Error::ConnectionUnavailable)?;
        let credentials = self
            .cipher
            .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
            .await?;
        tracing::Span::current().record("organization.live_snapshot_calls", 1);
        let facts = self
            .transport
            .message(
                &credentials,
                &folder.path,
                location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                location.uid.ok_or(Error::ConnectionUnavailable)?,
            )
            .instrument(tracing::info_span!("imap.organization.fetch"))
            .await?;
        let Some(facts) = facts else {
            return Ok(None);
        };
        apply_facts(&mut message, &facts)?;
        // This is a read snapshot. Only the subsequent fenced write publishes state.
        Ok(Some(message))
    }

    pub(super) async fn apply_organization(
        &self,
        a: &mut Account,
        id: MessageId,
        request: ActionRequest,
    ) -> Result<WriteReceipt, Error> {
        let previous = a.state.messages.get(&id).cloned().ok_or(Error::NotFound)?;
        let location = a
            .state
            .locations
            .iter()
            .find(|l| l.message_id == id && l.folder_id == previous.folder_id && l.uid.is_some())
            .cloned()
            .ok_or(Error::ConnectionUnavailable)?;
        let source = a
            .state
            .folders
            .get(&location.folder_id)
            .cloned()
            .ok_or(Error::NotFound)?;
        let credentials = self
            .cipher
            .decrypt(a.binding.link_id, &a.user_id, &a.ciphertext)
            .await?;
        let current = self
            .transport
            .message(
                &credentials,
                &source.path,
                location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                location.uid.ok_or(Error::ConnectionUnavailable)?,
            )
            .await?
            .ok_or(Error::NotFound)?;
        let version = sync::remote_organization_version(location.folder_id.as_str(), &current)?;
        if request
            .expected_version
            .as_ref()
            .is_some_and(|v| v != &version)
        {
            return Err(Error::Conflict);
        }
        let action = request.action;
        let destination = match &action {
            MessageAction::MoveToFolder(target) => Some(
                a.state
                    .folders
                    .get(target.as_str())
                    .cloned()
                    .ok_or(Error::NotFound)?,
            ),
            MessageAction::Archive => Some(
                a.state
                    .folders
                    .values()
                    .find(|f| f.folder.role == FolderRole::Archive)
                    .cloned()
                    .ok_or(Error::Forbidden)?,
            ),
            _ => None,
        };
        let (remote, physical_move) =
            remote_action(&action, &source, destination.as_ref(), &current)?;
        let remote = if let Some(modseq) = current.modseq {
            RemoteAction::IfUnchanged {
                modseq,
                action: Box::new(remote),
            }
        } else {
            remote
        };
        let receipt = self
            .transport
            .apply(
                &credentials,
                &source.path,
                location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                location.uid.ok_or(Error::ConnectionUnavailable)?,
                remote,
            )
            .await
            .map_err(ApplyError::into_error)?;
        // Once a provider write has succeeded, no busy follow-up may cause a
        // replay of the whole action. It must settle through reconciliation.
        let result = async {
            if current.gmail_labels.is_some() && !physical_move {
                let facts = self
                    .transport
                    .message(
                        &credentials,
                        &source.path,
                        location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                        location.uid.ok_or(Error::ConnectionUnavailable)?,
                    )
                    .await?
                    .ok_or(Error::ConnectionUnavailable)?;
                sync::gmail_projection(&mut a.state, &id, &facts, &location)?;
                let version = a.state.messages.get(&id).map(|m| m.version.clone());
                a.state.mark_notification_pending();
                self.repository.save(a).await?;
                return Ok(WriteReceipt { id, version });
            }
            let mut message = previous;
            let mut observed_version = None;
            if let Some(destination) = destination {
                if destination.folder.id != source.folder.id && current.gmail_labels.is_none() {
                    push_change(&mut a.state, source.folder.id.as_str(), &id, true)?;
                }
                message.folder_id = destination.folder.id.clone();
                message.is_sent |= destination.folder.role == FolderRole::Sent;
                if let Some((epoch, uid)) = receipt
                    .destination_uid
                    .filter(|(epoch, _)| Some(*epoch) == destination.uid_validity)
                {
                    if current.gmail_labels.is_some()
                        && let Some(label) = destination
                            .virtual_label
                            .as_deref()
                            .filter(|l| !matches!(*l, "\\All" | "\\Trash" | "\\Spam"))
                    {
                        self.transport
                            .apply(
                                &credentials,
                                &destination.path,
                                epoch,
                                uid,
                                RemoteAction::GmailLabels {
                                    add: vec![label.to_owned()],
                                    remove: if label != "\\Inbox" {
                                        vec!["\\Inbox".into()]
                                    } else {
                                        Vec::new()
                                    },
                                },
                            )
                            .await
                            .map_err(ApplyError::into_error)?;
                    }
                    let facts = self
                        .transport
                        .message(&credentials, &destination.path, epoch, uid)
                        .await?
                        .ok_or(Error::ConnectionUnavailable)?;
                    apply_facts(&mut message, &facts)?;
                    a.state
                        .locations
                        .retain(|l| !(l.message_id == id && l.folder_id == source.folder.id));
                    let mut moved = Location::new(
                        destination.folder.id.clone(),
                        epoch,
                        uid,
                        id.clone(),
                        location.fingerprint,
                    );
                    moved.flags = message.flags.clone();
                    moved.modseq = facts.modseq;
                    moved.gmail_labels = facts.gmail_labels.clone();
                    a.state.locations.push(moved.clone());
                    if facts.gmail_labels.is_some() {
                        a.state.messages.insert(id.clone(), message);
                        let physical = moved;
                        sync::gmail_projection(&mut a.state, &id, &facts, &physical)?;
                        let version = a.state.messages.get(&id).map(|m| m.version.clone());
                        a.state.mark_notification_pending();
                        self.repository.save(a).await?;
                        return Ok(WriteReceipt { id, version });
                    }
                    observed_version = Some(message.version.clone());
                } else {
                    // Preserve the old locator as move-identity evidence for the next sync. UID zero is
                    // an explicit unreadable destination membership, never sent to the remote server.
                    if !a
                        .state
                        .locations
                        .iter()
                        .any(|l| l.message_id == id && l.folder_id == destination.folder.id)
                    {
                        a.state.locations.push(Location::reserved(
                            destination.folder.id.clone(),
                            id.clone(),
                            location.fingerprint,
                        ));
                    }
                    if current.gmail_labels.is_some() && destination.folder.id != source.folder.id {
                        push_change(&mut a.state, source.folder.id.as_str(), &id, true)?;
                    }
                    message.version = format!("pending:{}", Uuid::now_v7());
                }
                push_change(&mut a.state, destination.folder.id.as_str(), &id, false)?;
            } else {
                let facts = self
                    .transport
                    .message(
                        &credentials,
                        &source.path,
                        location.uid_validity.ok_or(Error::ConnectionUnavailable)?,
                        location.uid.ok_or(Error::ConnectionUnavailable)?,
                    )
                    .await?
                    .ok_or(Error::ConnectionUnavailable)?;
                apply_facts(&mut message, &facts)?;
                if let Some(stored) = a.state.locations.iter_mut().find(|l| {
                    l.folder_id == location.folder_id
                        && l.uid_validity == location.uid_validity
                        && l.uid == location.uid
                }) {
                    stored.flags = message.flags.clone();
                    stored.modseq = facts.modseq;
                }
                observed_version = Some(message.version.clone());
                push_change(&mut a.state, source.folder.id.as_str(), &id, false)?;
            }
            a.state.messages.insert(id.clone(), message);
            a.state.mark_notification_pending();
            self.repository.save(a).await?;
            Ok(WriteReceipt {
                id,
                version: observed_version,
            })
        }
        .await;
        result.map_err(|error| match error {
            Error::AccountBusy => {
                tracing::warn!(
                    mail.stage = "organization-after-write",
                    "Mailbox busy after a provider write; reconciliation required"
                );
                Error::ConnectionUnavailable
            }
            error => error,
        })
    }
}
fn apply_facts(message: &mut Message, facts: &RemoteMessage) -> Result<(), Error> {
    message.flags = facts
        .flags
        .iter()
        .filter(|f| !f.eq_ignore_ascii_case("\\Recent"))
        .cloned()
        .collect();
    message.flags.sort();
    message.tags = message
        .flags
        .iter()
        .filter(|f| is_user_keyword(f))
        .cloned()
        .collect();
    message.version = sync::remote_organization_version(message.folder_id.as_str(), facts)?;
    Ok(())
}
fn push_change(
    state: &mut AccountState,
    folder: &str,
    id: &MessageId,
    removed: bool,
) -> Result<(), Error> {
    let folder = state.folders.get_mut(folder).ok_or(Error::NotFound)?;
    folder.sequence = folder.sequence.checked_add(1).ok_or(Error::Invalid)?;
    folder.journal.push(Change {
        sequence: folder.sequence,
        id: id.clone(),
        removed,
    });
    Ok(())
}

/// Resolve Gmail label changes explicitly; plain IMAP always keeps physical MOVE semantics.
fn remote_action(
    action: &MessageAction,
    source: &FolderState,
    destination: Option<&FolderState>,
    current: &RemoteMessage,
) -> Result<(RemoteAction, bool), Error> {
    let action = match action {
        MessageAction::SetRead(enabled) => RemoteAction::Flag {
            flag: "\\Seen".into(),
            enabled: *enabled,
        },
        MessageAction::SetFlagged(enabled) => RemoteAction::Flag {
            flag: "\\Flagged".into(),
            enabled: *enabled,
        },
        MessageAction::SetTags(tags) => {
            if let Some(labels) = &current.gmail_labels {
                if tags.iter().any(|tag| tag.starts_with('\\')) {
                    return Err(Error::Invalid);
                }
                let existing = labels
                    .iter()
                    .filter(|tag| !tag.starts_with('\\'))
                    .collect::<BTreeSet<_>>();
                let desired = tags.iter().collect::<BTreeSet<_>>();
                RemoteAction::GmailLabels {
                    add: desired
                        .difference(&existing)
                        .map(|s| (**s).clone())
                        .collect(),
                    remove: existing
                        .difference(&desired)
                        .map(|s| (**s).clone())
                        .collect(),
                }
            } else {
                if tags.iter().any(|tag| tag.starts_with('\\')) {
                    return Err(Error::Invalid);
                }
                // A `$` keyword is never a person's tag: dropping it keeps a tag
                // list that still carries one from blocking the edit.
                RemoteAction::Keywords(
                    tags.iter()
                        .filter(|tag| is_user_keyword(tag))
                        .cloned()
                        .collect(),
                )
            }
        }
        MessageAction::MoveToFolder(_) | MessageAction::Archive => {
            let destination = destination.ok_or(Error::Invalid)?;
            if current.gmail_labels.is_some() && source.path == destination.path {
                let target = destination.virtual_label.as_deref().ok_or(Error::Invalid)?;
                let mut add = Vec::new();
                let mut remove = Vec::new();
                if target == "\\All" {
                    remove.push("\\Inbox".into());
                } else {
                    add.push(target.to_owned());
                    if let Some(label) = source.virtual_label.as_deref().filter(|label| {
                        *label != target && (*label == "\\Inbox" || !label.starts_with('\\'))
                    }) {
                        remove.push(label.to_owned());
                    }
                }
                return Ok((RemoteAction::GmailLabels { add, remove }, false));
            }
            return Ok((RemoteAction::Move(destination.path.clone()), true));
        }
    };
    Ok((action, false))
}

#[cfg(test)]
mod test;
