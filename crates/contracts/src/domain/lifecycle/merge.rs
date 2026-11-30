//! Folding one packet into another.

use std::collections::HashMap;

use chrono::{DateTime, Utc};

use super::{invite, new_event, reset_recipient, validation, without_value};
use crate::domain::fields::{blocks_sending, placement_problems};
use crate::domain::models::{
    DatabaseId, DocumentId, EventType, FieldId, MergedPacket, MergedRecipient, Packet,
    PacketDocument, PacketError, PacketField, PacketStatus, Recipient, RecipientId, RecipientRole,
};
use crate::domain::status::{is_in_flight, packet_status};

#[cfg(test)]
mod test;

/// Whether a packet can still take part in a merge: a draft, or out for signature.
pub fn can_merge(packet: &Packet, now: DateTime<Utc>) -> bool {
    let status = packet_status(packet, now);
    status == PacketStatus::Draft || is_in_flight(status)
}

/// Fold `source` into `target`, for a packet that was created by mistake
/// instead of updating an existing one. The target gains the source's
/// documents, recipients, fields, and databases; a document with the same
/// bytes and a recipient with the same email are kept once. The source's log
/// is kept whole under `merged`, and the caller removes the source.
///
/// A draft target stays a draft. A target out for signature now covers
/// documents its signers have not seen, so, as when a document is replaced,
/// every signer's access ends, signatures are cleared, and the first signers
/// are invited again; that is refused if a signer would have nowhere to sign.
pub fn merge_packets(
    target: &Packet,
    source: &Packet,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    if target.id == source.id {
        return Err(PacketError::CannotMerge);
    }
    if !can_merge(target, now) || !can_merge(source, now) {
        return Err(PacketError::CannotMerge);
    }
    let in_flight = packet_status(target, now) != PacketStatus::Draft;

    let (documents, document_ids) =
        merge_documents(target, source).ok_or(PacketError::CannotMerge)?;
    let (recipients, recipient_ids) = merge_recipients(target, source, in_flight);

    let kept = target.fields.iter().cloned().map(|field| {
        if in_flight {
            without_value(field)
        } else {
            field
        }
    });
    // The source's fields follow its documents and recipients to the ids
    // those have in the merged packet.
    let added = source.fields.iter().cloned().map(|field| {
        let mut moved = without_value(field);
        if let Some(document_id) = document_ids.get(&moved.document_id) {
            moved.document_id = *document_id;
        }
        if let Some(recipient_id) = recipient_ids.get(&moved.recipient_id) {
            moved.recipient_id = *recipient_id;
        }
        moved
    });

    let mut merged = target.clone();
    merged.documents = documents;
    merged.recipients = recipients;
    merged.fields = merge_fields(kept.collect(), added);
    merged.database_ids = merge_database_ids(target, source);
    merged.company = target.company.clone().or_else(|| source.company.clone());
    merged.events.push(new_event(
        EventType::PacketsMerged,
        now,
        &target.owner.name,
        None,
        Some(source.title.clone()),
    ));
    merged.merged.extend(source.merged.iter().cloned());
    merged.merged.push(MergedPacket {
        id: source.id,
        title: source.title.clone(),
        merged_at: now,
        recipients: source
            .recipients
            .iter()
            .map(|recipient| MergedRecipient {
                id: recipient.id,
                name: recipient.name.clone(),
            })
            .collect(),
        events: source.events.clone(),
    });

    validation::check_merged(&merged)?;
    if !in_flight {
        return Ok(merged);
    }

    if placement_problems(&merged).iter().any(blocks_sending) {
        return Err(PacketError::CannotSend);
    }
    invite(&mut merged, now);
    Ok(merged)
}

/// The target's documents plus the source's, and the id each of the source's
/// documents has in the merged packet. The same bytes are kept once. Two
/// different documents under one id cannot both be kept, since fields and
/// stored bytes are found by that id, so such a pair is `None`: not merged.
fn merge_documents(
    target: &Packet,
    source: &Packet,
) -> Option<(Vec<PacketDocument>, HashMap<DocumentId, DocumentId>)> {
    let mut documents = target.documents.clone();
    let mut document_ids = HashMap::new();

    for document in &source.documents {
        let clashes = documents
            .iter()
            .any(|each| each.id == document.id && each.sha256 != document.sha256);
        if clashes {
            return None;
        }

        let same = documents.iter().find(|each| each.sha256 == document.sha256);
        match same {
            Some(same) => {
                document_ids.insert(document.id, same.id);
            }
            None => {
                document_ids.insert(document.id, document.id);
                documents.push(document.clone());
            }
        }
    }
    Some((documents, document_ids))
}

/// Both packets' recipients, and the id each of the source's recipients has
/// in the merged packet. One email is one recipient.
fn merge_recipients(
    target: &Packet,
    source: &Packet,
    in_flight: bool,
) -> (Vec<Recipient>, HashMap<RecipientId, RecipientId>) {
    let mut recipients: Vec<Recipient> = if in_flight {
        target.recipients.iter().map(reset_recipient).collect()
    } else {
        target.recipients.clone()
    };
    let mut recipient_ids = HashMap::new();

    for joining in &source.recipients {
        let same = recipients
            .iter_mut()
            .find(|each| is_same_email(&each.email, &joining.email));
        if let Some(same) = same {
            recipient_ids.insert(joining.id, same.id);
            // Someone who signs in either packet signs the merged one.
            if joining.role == RecipientRole::Signer {
                same.role = RecipientRole::Signer;
            }
            continue;
        }

        let id_is_taken = recipients.iter().any(|each| each.id == joining.id);
        let id = if id_is_taken {
            RecipientId::generate()
        } else {
            joining.id
        };
        recipient_ids.insert(joining.id, id);

        let mut joined = reset_recipient(joining);
        joined.id = id;
        let index = insertion_index(&recipients, joining.role);
        recipients.insert(index, joined);
    }
    (recipients, recipient_ids)
}

fn is_same_email(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Where a recipient joining a packet goes in its order, never past the end.
/// A signer signs after the signers already there, but before a sender who
/// countersigns last; a copy recipient goes to the end.
fn insertion_index(recipients: &[Recipient], role: RecipientRole) -> usize {
    if role == RecipientRole::Copy {
        return recipients.len();
    }

    let last_signer = recipients
        .iter()
        .enumerate()
        .rfind(|(_, each)| each.role == RecipientRole::Signer);
    match last_signer {
        None => 0,
        Some((index, signer)) if signer.is_sender => index,
        Some((index, _)) => index + 1,
    }
}

/// `fields` plus those of `added` not already among them. The same field
/// placed in both packets is one field, and a field whose id is taken gets a
/// new one.
fn merge_fields(
    fields: Vec<PacketField>,
    added: impl Iterator<Item = PacketField>,
) -> Vec<PacketField> {
    let mut merged = fields;

    for mut field in added {
        let is_duplicate = merged.iter().any(|each| {
            each.document_id == field.document_id
                && each.page == field.page
                && each.recipient_id == field.recipient_id
                && each.kind == field.kind
                && each.area == field.area
        });
        if is_duplicate {
            continue;
        }

        let id_is_taken = merged.iter().any(|each| each.id == field.id);
        if id_is_taken {
            field.id = FieldId::generate();
        }
        merged.push(field);
    }
    merged
}

/// The databases of both packets, each once, the target's first.
fn merge_database_ids(target: &Packet, source: &Packet) -> Vec<DatabaseId> {
    let mut database_ids: Vec<DatabaseId> = Vec::new();

    for id in target.database_ids.iter().chain(&source.database_ids) {
        if !database_ids.contains(id) {
            database_ids.push(*id);
        }
    }
    database_ids
}
