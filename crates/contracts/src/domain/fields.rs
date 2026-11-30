//! Rules about the fields placed on a packet's documents.

use std::collections::{HashMap, HashSet};

use super::models::{
    DocumentId, FieldKind, FieldValue, Packet, PacketField, Recipient, RecipientId,
};

#[cfg(test)]
mod test;

/// Whether the system fills a field of this kind at signing, so the signer
/// never types it.
pub fn is_auto_filled(kind: FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::DateSigned | FieldKind::FullName | FieldKind::Email
    )
}

/// The packet's fields that this recipient completes, in the order they were placed.
pub fn fields_for(packet: &Packet, recipient: RecipientId) -> impl Iterator<Item = &PacketField> {
    packet
        .fields
        .iter()
        .filter(move |field| field.recipient_id == recipient)
}

/// Whether the signer has done their part for this field. A signature or
/// initials field needs the adopted mark, a checkbox must be ticked, and text
/// needs content. Fields filled at signing are always complete.
fn is_field_complete(field: &PacketField, recipient: &Recipient) -> bool {
    match field.kind {
        FieldKind::DateSigned | FieldKind::FullName | FieldKind::Email => true,
        FieldKind::Signature => recipient.signature.is_some(),
        FieldKind::Initials => recipient.initials.is_some(),
        FieldKind::Checkbox => field.value == Some(FieldValue::Checked(true)),
        FieldKind::Text => match &field.value {
            Some(FieldValue::Text(text)) => !text.trim().is_empty(),
            Some(FieldValue::Checked(_)) | None => false,
        },
    }
}

/// The required fields the signer still has to complete, in document order.
pub fn remaining_fields<'a>(packet: &'a Packet, recipient: &Recipient) -> Vec<&'a PacketField> {
    let theirs = fields_for(packet, recipient.id).collect();

    in_document_order(packet, theirs)
        .into_iter()
        .filter(|field| field.required && !is_field_complete(field, recipient))
        .collect()
}

/// Order fields by document, page, then top to bottom and left to right.
pub fn in_document_order<'a>(
    packet: &Packet,
    mut fields: Vec<&'a PacketField>,
) -> Vec<&'a PacketField> {
    let document_index: HashMap<DocumentId, usize> = packet
        .documents
        .iter()
        .enumerate()
        .map(|(index, document)| (document.id, index))
        .collect();
    // A field on a document the packet lacks sorts with the first document.
    let index_of =
        |field: &PacketField| document_index.get(&field.document_id).copied().unwrap_or(0);

    // The sort is stable: fields at the same spot keep the order they were placed in.
    fields.sort_by(|a, b| {
        index_of(a)
            .cmp(&index_of(b))
            .then(a.page.cmp(&b.page))
            .then(a.area.y_pct.total_cmp(&b.area.y_pct))
            .then(a.area.x_pct.total_cmp(&b.area.x_pct))
    });
    fields
}

/// Something about a packet's documents, signers, or fields that a sender
/// should know before sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementProblem {
    /// The packet has no documents.
    NoDocuments,
    /// Nobody signs the packet.
    NoSigners,
    /// A signer has no signature field.
    NoSignatureField {
        /// The signer.
        recipient_id: RecipientId,
        /// The one document they do not sign, or `None` when they sign none.
        document_id: Option<DocumentId>,
    },
}

/// What stands in the way of sending a packet. A signer with no signature
/// field at all blocks sending; a signer missing one in a single document is
/// reported with that document, so the sender can decide.
pub fn placement_problems(packet: &Packet) -> Vec<PlacementProblem> {
    if packet.documents.is_empty() {
        return vec![PlacementProblem::NoDocuments];
    }

    if packet.signers().next().is_none() {
        return vec![PlacementProblem::NoSigners];
    }

    let mut problems = Vec::new();
    for signer in packet.signers() {
        let signed_documents: HashSet<DocumentId> = fields_for(packet, signer.id)
            .filter(|field| field.kind == FieldKind::Signature)
            .map(|field| field.document_id)
            .collect();

        if signed_documents.is_empty() {
            problems.push(PlacementProblem::NoSignatureField {
                recipient_id: signer.id,
                document_id: None,
            });
            continue;
        }

        for document in &packet.documents {
            if signed_documents.contains(&document.id) {
                continue;
            }

            problems.push(PlacementProblem::NoSignatureField {
                recipient_id: signer.id,
                document_id: Some(document.id),
            });
        }
    }
    problems
}

/// Whether a problem must be fixed before sending, as opposed to a warning.
pub fn blocks_sending(problem: &PlacementProblem) -> bool {
    match problem {
        PlacementProblem::NoDocuments | PlacementProblem::NoSigners => true,
        PlacementProblem::NoSignatureField { document_id, .. } => document_id.is_none(),
    }
}

/// Whether every field sits on a page of one of the packet's documents and
/// belongs to one of its signers. Placement saved for another packet fails.
pub fn fields_belong(packet: &Packet, fields: &[PacketField]) -> bool {
    let page_counts: HashMap<DocumentId, u32> = packet
        .documents
        .iter()
        .map(|document| (document.id, document.page_count))
        .collect();
    let signer_ids: HashSet<RecipientId> = packet.signers().map(|signer| signer.id).collect();

    fields.iter().all(|field| {
        let on_a_page = page_counts
            .get(&field.document_id)
            .is_some_and(|page_count| field.page < *page_count);

        on_a_page && signer_ids.contains(&field.recipient_id)
    })
}
