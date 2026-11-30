//! What a sender does with their own packets.

use bytes::Bytes;
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use strum::IntoEnumIterator;

use super::{
    ContractsService, MAX_DOCUMENT_BYTES, NewPacket, PAGE_SIZE, PacketChanges, PacketPage,
    Workspace, internal, invalid,
};
use crate::domain::audit;
use crate::domain::lifecycle;
use crate::domain::models::{
    ContractDatabase, DEFAULT_EXPIRATION_DAYS, DatabaseColor, DatabaseId, DocumentId, DraftInput,
    DraftRecipient, Packet, PacketDocument, PacketError, PacketField, PacketId, PacketOwner,
    RecipientId,
};
use crate::domain::notices;
use crate::domain::ports::{
    Change, ContractsError, DocumentUpload, Reach, SigningSecret, StoredDocument,
};
use crate::domain::status;
use crate::domain::views::{self, ListedPacket};

/// Changed packets one poll returns.
const CHANGES_LIMIT: u32 = 100;
/// How far behind now a poll's watermark stays.
const WATERMARK_SECONDS: i64 = 30;
/// Databases one sender may have.
const MAX_DATABASES: u32 = 200;
/// Longest database name.
const MAX_DATABASE_NAME: usize = 100;
/// Longest document name.
const MAX_DOCUMENT_NAME: usize = 200;
/// Most pages a document may claim.
const MAX_PAGES: u32 = 5000;
/// How every PDF begins.
const PDF_MAGIC: &[u8] = b"%PDF-";
/// Bytes of a file searched for the PDF header, which may follow a short preamble.
const PDF_HEADER_WINDOW: usize = 1024;
/// Databases a new workspace starts with.
const STARTER_DATABASES: [(&str, DatabaseColor); 4] = [
    ("Customer Agreements", DatabaseColor::Green),
    ("Vendor MSAs", DatabaseColor::Violet),
    ("NDAs", DatabaseColor::Amber),
    ("Offer Letters", DatabaseColor::Cyan),
];

impl ContractsService {
    /// The sender's databases and the first page of their packets. A sender
    /// opening Contracts for the first time gets the starter databases.
    #[tracing::instrument(name = "contracts.workspace", skip_all, err)]
    pub async fn workspace(&self, user: &str) -> Result<Workspace, ContractsError> {
        self.admit(user).await?;

        let mut databases = self.store.databases(user).await.map_err(internal)?;
        if databases.is_empty() {
            let starters: Vec<ContractDatabase> = STARTER_DATABASES
                .iter()
                .map(|(name, color)| ContractDatabase {
                    id: DatabaseId::generate(),
                    name: (*name).to_owned(),
                    color: *color,
                })
                .collect();
            databases = self
                .store
                .seed_databases(user, &starters)
                .await
                .map_err(internal)?;
        }

        // Taken before the packets are read, so a change made while they are
        // being read is reported by the first poll rather than missed.
        let as_of = self.watermark();
        let page = self.page(user, None).await?;
        Ok(Workspace {
            databases,
            page,
            as_of,
        })
    }

    /// The sender's packets that changed after `since`, for an open workspace
    /// to stay current without reading every packet again.
    #[tracing::instrument(name = "contracts.changes", skip_all, fields(packets = tracing::field::Empty), err)]
    pub async fn changes(
        &self,
        user: &str,
        since: DateTime<Utc>,
    ) -> Result<PacketChanges, ContractsError> {
        self.admit(user).await?;
        let watermark = self.watermark();
        let changed = self
            .store
            .changed_packets(user, since, CHANGES_LIMIT)
            .await
            .map_err(internal)?;
        tracing::Span::current().record("packets", changed.len());

        // A full batch may have more behind it: the next read continues from
        // the last change returned instead of skipping to now.
        let full = changed.len() >= CHANGES_LIMIT as usize;
        let as_of = match changed.last() {
            Some((_, updated_at)) if full => *updated_at,
            _ => watermark,
        };
        Ok(PacketChanges {
            packets: changed
                .into_iter()
                .map(|(packet, _)| views::listed(packet))
                .collect(),
            as_of,
        })
    }

    /// A time safely before any change still being committed: a change is
    /// stamped when its transaction starts, and no transaction here runs
    /// longer than the store's statement timeout.
    fn watermark(&self) -> DateTime<Utc> {
        self.clock.now() - Duration::seconds(WATERMARK_SECONDS)
    }

    /// A page of the sender's packets, newest first.
    #[tracing::instrument(name = "contracts.packets", skip_all, err)]
    pub async fn packets(
        &self,
        user: &str,
        before: Option<PacketId>,
    ) -> Result<PacketPage, ContractsError> {
        self.admit(user).await?;
        self.page(user, before).await
    }

    async fn page(
        &self,
        user: &str,
        before: Option<PacketId>,
    ) -> Result<PacketPage, ContractsError> {
        // One more than a page, to learn whether another page follows.
        let mut packets = self
            .store
            .packets(user, before, PAGE_SIZE + 1)
            .await
            .map_err(internal)?;
        let more = packets.len() > PAGE_SIZE as usize;
        packets.truncate(PAGE_SIZE as usize);
        let next = if more {
            packets.last().map(|packet| packet.id)
        } else {
            None
        };
        Ok(PacketPage {
            packets: packets.into_iter().map(views::listed).collect(),
            next,
        })
    }

    /// One of the sender's packets, whole.
    #[tracing::instrument(name = "contracts.packet", skip_all, fields(packet_id = %id.0), err)]
    pub async fn packet(&self, user: &str, id: PacketId) -> Result<ListedPacket, ContractsError> {
        self.admit(user).await?;
        let packet = self
            .store
            .packet(&Reach::Owner(user.to_owned()), id)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::NotFound)?;
        Ok(views::whole(packet))
    }

    /// Whether every entry of the packet's audit log follows from the last.
    #[tracing::instrument(name = "contracts.verify_log", skip_all, fields(packet_id = %id.0), err)]
    pub async fn verify_log(&self, user: &str, id: PacketId) -> Result<bool, ContractsError> {
        let listed = self.packet(user, id).await?;
        Ok(audit::record_is_intact(&listed.packet))
    }

    /// Add a database to the sender's workspace.
    #[tracing::instrument(name = "contracts.create_database", skip_all, err)]
    pub async fn create_database(
        &self,
        user: &str,
        name: &str,
    ) -> Result<ContractDatabase, ContractsError> {
        self.admit(user).await?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_DATABASE_NAME {
            return Err(invalid("a database name has 1 to 100 characters"));
        }

        let existing = self.store.databases(user).await.map_err(internal)?;
        let database = ContractDatabase {
            id: DatabaseId::generate(),
            name: name.to_owned(),
            color: next_color(&existing),
        };
        let added = self
            .store
            .add_database(user, &database, MAX_DATABASES)
            .await
            .map_err(internal)?;
        if !added {
            return Err(invalid(
                "the workspace has as many databases as it can hold",
            ));
        }
        Ok(database)
    }

    /// Store a PDF for a packet the sender is about to create or change.
    #[tracing::instrument(
        name = "contracts.import_document",
        skip_all,
        fields(bytes = upload.bytes.len(), document_id = tracing::field::Empty),
        err
    )]
    pub async fn import_document(
        &self,
        user: &str,
        upload: DocumentUpload,
    ) -> Result<PacketDocument, ContractsError> {
        self.admit(user).await?;
        if upload.bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(ContractsError::TooLarge);
        }
        if !is_pdf(&upload.bytes) {
            return Err(ContractsError::NotPdf);
        }
        if upload.page_count == 0 || upload.page_count > MAX_PAGES {
            return Err(invalid("a document has 1 to 5000 pages"));
        }
        let name: String = upload.name.trim().chars().take(MAX_DOCUMENT_NAME).collect();
        if name.is_empty() {
            return Err(invalid("a document needs a name"));
        }

        let id = DocumentId::generate();
        tracing::Span::current().record("document_id", tracing::field::display(id.0));
        let sha256 = hex::encode(Sha256::digest(&upload.bytes));
        let byte_size = upload.bytes.len() as u64;
        let file_id = self
            .files
            .put(user, &name, upload.bytes)
            .await
            .map_err(internal)?;

        let document = StoredDocument {
            id,
            file_id,
            name,
            page_count: upload.page_count,
            byte_size,
            sha256,
            source: upload.source,
            converted_from: upload.converted_from,
            packet: None,
        };
        if let Err(report) = self.store.add_document(user, &document).await {
            // Without its record nothing could ever read or clean up the file.
            let _ = self
                .files
                .delete(&document.file_id)
                .await
                .inspect_err(|error| tracing::warn!(?error, "contracts file left behind"));
            return Err(internal(report));
        }
        Ok(document.listed())
    }

    /// The bytes of one of the sender's documents.
    #[tracing::instrument(name = "contracts.read_document", skip_all, fields(document_id = %id.0), err)]
    pub async fn document(&self, user: &str, id: DocumentId) -> Result<Bytes, ContractsError> {
        self.admit(user).await?;
        let stored = self.owned_documents(user, &[id]).await?;
        let document = stored.first().ok_or(ContractsError::NotFound)?;
        self.files.read(&document.file_id).await.map_err(internal)
    }

    /// Forget an imported document that no packet ended up using.
    #[tracing::instrument(name = "contracts.discard_document", skip_all, fields(document_id = %id.0), err)]
    pub async fn discard_document(&self, user: &str, id: DocumentId) -> Result<(), ContractsError> {
        self.admit(user).await?;
        let forgotten = self
            .store
            .forget_document(user, id)
            .await
            .map_err(internal)?;
        if let Some(file_id) = forgotten {
            self.files.delete(&file_id).await.map_err(internal)?;
        }
        Ok(())
    }

    /// Start a packet as a draft.
    #[tracing::instrument(name = "contracts.create_draft", skip_all, fields(packet_id = tracing::field::Empty), err)]
    pub async fn create_draft(&self, user: &str, new: NewPacket) -> Result<Packet, ContractsError> {
        self.admit(user).await?;

        let documents = self.unattached(user, &new.documents).await?;
        let databases = self.store.databases(user).await.map_err(internal)?;
        let known = |id: &DatabaseId| databases.iter().any(|database| database.id == *id);
        if !new.database_ids.iter().all(known) {
            return Err(ContractsError::NotFound);
        }

        let sender = self.accounts.sender(user).await.map_err(internal)?;
        // Who is the sender is decided here, never taken from the caller: a
        // recipient marked as the sender is sent no mail, so the mark must
        // only ever be on the sender's own address.
        let recipients = new
            .recipients
            .into_iter()
            .map(|recipient| DraftRecipient {
                is_sender: recipient.email.trim().eq_ignore_ascii_case(&sender.email),
                ..recipient
            })
            .collect();
        let now = self.clock.now();
        let draft = lifecycle::create_draft(
            DraftInput {
                title: new.title,
                owner: PacketOwner {
                    id: user.to_owned(),
                    name: sender.name,
                },
                documents,
                recipients,
                signing_order: new.signing_order,
                database_ids: new.database_ids,
                company: new.company,
                expiration_days: new.expiration_days.unwrap_or(DEFAULT_EXPIRATION_DAYS),
                reminder_days: new.reminder_days,
            },
            now,
        )?;
        tracing::Span::current().record("packet_id", tracing::field::display(draft.id.0));

        let change = notices::change_owed(None, audit::seal_events(draft), now);
        self.store.create(user, change).await
    }

    /// Replace a draft's fields.
    #[tracing::instrument(name = "contracts.save_fields", skip_all, fields(packet_id = %id.0, fields = fields.len()), err)]
    pub async fn save_fields(
        &self,
        user: &str,
        id: PacketId,
        fields: Vec<PacketField>,
    ) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        self.transition(Reach::Owner(user.to_owned()), id, move |current, _now| {
            Ok(lifecycle::set_fields(current, fields)?)
        })
        .await
    }

    /// Send a draft for signature.
    #[tracing::instrument(name = "contracts.send", skip_all, fields(packet_id = %id.0), err)]
    pub async fn send(&self, user: &str, id: PacketId) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        // Sending commits to mailing every other party sooner or later: a
        // signer their invitation, and everyone the signed packet.
        self.spend_mail(user, id, |current, now, _owed| {
            lifecycle::send_packet(current, now)?;
            Ok(others(current))
        })
        .await?;
        self.transition(Reach::Owner(user.to_owned()), id, |current, now| {
            Ok(lifecycle::send_packet(current, now)?)
        })
        .await
    }

    /// Remind the signers whose turn it is.
    #[tracing::instrument(name = "contracts.remind", skip_all, fields(packet_id = %id.0), err)]
    pub async fn remind(&self, user: &str, id: PacketId) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        self.spend_mail(user, id, |current, now, owed| {
            let reminded = lifecycle::remind_pending(current, &current.owner.name, now)?;
            Ok(owed(current, reminded, now))
        })
        .await?;
        self.transition(Reach::Owner(user.to_owned()), id, |current, now| {
            let actor = current.owner.name.clone();
            Ok(lifecycle::remind_pending(current, &actor, now)?)
        })
        .await
    }

    /// Withdraw a packet that is out for signature.
    #[tracing::instrument(name = "contracts.void", skip_all, fields(packet_id = %id.0), err)]
    pub async fn void(
        &self,
        user: &str,
        id: PacketId,
        reason: String,
    ) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        self.transition(Reach::Owner(user.to_owned()), id, move |current, now| {
            Ok(lifecycle::void_packet(current, &reason, now)?)
        })
        .await
    }

    /// Record that a packet was signed outside Macro.
    #[tracing::instrument(name = "contracts.mark_signed_offline", skip_all, fields(packet_id = %id.0), err)]
    pub async fn mark_signed_offline(
        &self,
        user: &str,
        id: PacketId,
    ) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        self.transition(Reach::Owner(user.to_owned()), id, |current, now| {
            let by = current.owner.name.clone();
            Ok(lifecycle::mark_signed_offline(current, &by, now)?)
        })
        .await
    }

    /// Swap one document of a packet out for signature and start signing over.
    #[tracing::instrument(name = "contracts.replace_document", skip_all, fields(packet_id = %id.0), err)]
    pub async fn replace_document(
        &self,
        user: &str,
        id: PacketId,
        document: DocumentId,
        replacement: DocumentId,
    ) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        let replacement = self
            .unattached(user, &[replacement])
            .await?
            .pop()
            .ok_or(ContractsError::NotFound)?;
        let preview = replacement.clone();
        self.spend_mail(user, id, move |current, now, owed| {
            let replaced = lifecycle::replace_document(current, document, preview, now)?;
            Ok(owed(current, replaced, now))
        })
        .await?;
        self.transition(Reach::Owner(user.to_owned()), id, move |current, now| {
            Ok(lifecycle::replace_document(
                current,
                document,
                replacement,
                now,
            )?)
        })
        .await
    }

    /// Fold `source` into `target` and remove `source`.
    #[tracing::instrument(
        name = "contracts.merge",
        skip_all,
        fields(packet_id = %target.0, source_packet_id = %source.0),
        err
    )]
    pub async fn merge(
        &self,
        user: &str,
        target: PacketId,
        source: PacketId,
    ) -> Result<Packet, ContractsError> {
        self.admit(user).await?;
        let reach = Reach::Owner(user.to_owned());
        let from = self
            .store
            .packet(&reach, source)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::NotFound)?;
        self.spend_mail(user, target, move |into, now, _owed| {
            let merged = lifecycle::merge_packets(into, &from, now)?;
            Ok(notices::outside_mail(&notices::merge_owed(
                into, &from, merged, now,
            )))
        })
        .await?;

        let now = self.clock.now();
        let merged = self
            .store
            .merge(
                user,
                target,
                source,
                Box::new(move |into, from| {
                    let next = audit::seal_events(lifecycle::merge_packets(into, from, now)?);
                    Ok(notices::merge_owed(into, from, next, now))
                }),
            )
            .await?;
        self.mail_queued.notify_one();
        Ok(merged)
    }

    /// Remove a packet that was never sent.
    #[tracing::instrument(name = "contracts.delete_draft", skip_all, fields(packet_id = %id.0), err)]
    pub async fn delete_draft(&self, user: &str, id: PacketId) -> Result<(), ContractsError> {
        self.admit(user).await?;
        let now = self.clock.now();
        self.store
            .delete(
                user,
                id,
                Box::new(move |current| {
                    if status::packet_status(current, now)
                        == crate::domain::models::PacketStatus::Draft
                    {
                        Ok(())
                    } else {
                        Err(PacketError::NotDraft.into())
                    }
                }),
            )
            .await
    }

    /// A fresh signing link for a signer whose turn it is, for the sender to
    /// pass on or to sign with themselves.
    #[tracing::instrument(name = "contracts.signing_link", skip_all, fields(packet_id = %id.0), err)]
    pub async fn signing_link(
        &self,
        user: &str,
        id: PacketId,
        recipient: RecipientId,
    ) -> Result<SigningSecret, ContractsError> {
        self.admit(user).await?;
        // A link the sender hands over is a message they deliver themselves;
        // counting it keeps one sender from minting links without end.
        let allowed = self.accounts.allow_mail(user, 1).await.map_err(internal)?;
        if !allowed {
            return Err(ContractsError::RateLimited);
        }
        let now = self.clock.now();
        let (handed_out, slot) = tokio::sync::oneshot::channel();
        self.store
            .change(
                Reach::Owner(user.to_owned()),
                id,
                Box::new(move |current| {
                    let signer = current
                        .recipient(recipient)
                        .ok_or(PacketError::UnknownRecipient)?;
                    // A link for the sender's own signature is theirs to
                    // use. A link for anyone else goes on the record, so a
                    // signature made with it is never mistaken for one made
                    // from mail the signer received.
                    let next = if signer.is_sender {
                        if !status::is_in_flight(status::packet_status(current, now)) {
                            return Err(PacketError::NotInFlight.into());
                        }
                        current.clone()
                    } else {
                        audit::seal_events(lifecycle::record_link_issued(current, recipient, now)?)
                    };
                    let signer = next
                        .recipient(recipient)
                        .ok_or(PacketError::UnknownRecipient)?;
                    let (secret, token) =
                        notices::link_for(&next, signer).ok_or(PacketError::NotYourTurn)?;
                    // The receiver outlives this closure; a failed send only
                    // means the caller stopped waiting.
                    let _ = handed_out.send(secret);
                    let due_at = lifecycle::next_due_at(&next, now);
                    Ok(Change {
                        packet: next,
                        tokens: vec![token],
                        mail: Vec::new(),
                        due_at,
                    })
                }),
            )
            .await?;
        slot.await.map_err(|_| {
            internal(rootcause::report!("the signing link was not issued").into_dynamic())
        })
    }

    /// Count the mail a change to this packet will send against the
    /// sender's allowance. `cost` tries the change on the packet as it is
    /// now and says how many messages it sends to other people; a change the
    /// packet's rules refuse is refused here, before anything is counted.
    async fn spend_mail<Cost>(
        &self,
        user: &str,
        id: PacketId,
        cost: Cost,
    ) -> Result<(), ContractsError>
    where
        Cost: FnOnce(&Packet, DateTime<Utc>, OwedMail) -> Result<u32, ContractsError>,
    {
        let packet = self
            .store
            .packet(&Reach::Owner(user.to_owned()), id)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::NotFound)?;
        let messages = cost(&packet, self.clock.now(), owed_mail)?;
        if messages == 0 {
            return Ok(());
        }
        let allowed = self
            .accounts
            .allow_mail(user, messages)
            .await
            .map_err(internal)?;
        if allowed {
            Ok(())
        } else {
            Err(ContractsError::RateLimited)
        }
    }

    /// The sender's stored documents with these ids, in this order.
    async fn owned_documents(
        &self,
        user: &str,
        ids: &[DocumentId],
    ) -> Result<Vec<StoredDocument>, ContractsError> {
        let stored = self.store.documents(user, ids).await.map_err(internal)?;
        ids.iter()
            .map(|id| {
                stored
                    .iter()
                    .find(|document| document.id == *id)
                    .cloned()
                    .ok_or(ContractsError::NotFound)
            })
            .collect()
    }

    /// The sender's documents with these ids that no packet holds yet, as a
    /// packet lists them.
    async fn unattached(
        &self,
        user: &str,
        ids: &[DocumentId],
    ) -> Result<Vec<PacketDocument>, ContractsError> {
        let stored = self.owned_documents(user, ids).await?;
        if stored.iter().any(|document| document.packet.is_some()) {
            return Err(ContractsError::NotFound);
        }
        Ok(stored.iter().map(StoredDocument::listed).collect())
    }
}

/// Works out how many messages a packet going from one state to the next
/// sends to people other than the sender.
type OwedMail = fn(&Packet, Packet, DateTime<Utc>) -> u32;

fn owed_mail(before: &Packet, after: Packet, now: DateTime<Utc>) -> u32 {
    notices::outside_mail(&notices::change_owed(Some(before), after, now))
}

/// How many of a packet's recipients are not its sender.
fn others(packet: &Packet) -> u32 {
    let count = packet
        .recipients
        .iter()
        .filter(|recipient| !recipient.is_sender)
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Whether the bytes carry a PDF header near their start.
fn is_pdf(bytes: &[u8]) -> bool {
    let window = bytes
        .get(..PDF_HEADER_WINDOW.min(bytes.len()))
        .unwrap_or(bytes);
    window
        .windows(PDF_MAGIC.len())
        .any(|candidate| candidate == PDF_MAGIC)
}

/// The next unused accent, cycling once every color is taken.
fn next_color(existing: &[ContractDatabase]) -> DatabaseColor {
    let free = DatabaseColor::iter().find(|color| existing.iter().all(|each| each.color != *color));
    let cycled = DatabaseColor::iter().cycle().nth(existing.len());
    free.or(cycled).unwrap_or(DatabaseColor::Green)
}
