//! Every packet transition, as a pure function: it reads a packet and returns
//! the packet that follows, or the reason the change is refused. The caller
//! supplies the time; new ids are generated here.

use chrono::{DateTime, TimeDelta, Utc};

use super::fields::{blocks_sending, fields_belong, placement_problems};
use super::models::{
    AccessId, ClientTrace, DocumentId, DraftInput, EventId, EventType, OverrideStatus, OverrideTag,
    Packet, PacketDocument, PacketError, PacketEvent, PacketField, PacketId, PacketStatus,
    Recipient, RecipientAccess, RecipientId, RecipientRole, StatusOverride,
};
use super::routing::signers_to_invite;
use super::status::{is_in_flight, is_past_expiry, packet_status};

mod merge;
mod reminders;
mod signing;
mod validation;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod test;

pub use merge::{can_merge, merge_packets};
pub use reminders::{next_due_at, next_reminder_at, remind_if_due, remind_pending};
pub use signing::sign_packet;

/// Who an automatic step is recorded as, where no person caused it.
const SYSTEM_ACTOR: &str = "Macro";

/// The note on the event that records a packet marked signed outside Macro.
const SIGNED_OFFLINE_NOTE: &str = "Signed (Offline)";

/// A new draft. Every packet lives in at least one Contracts database.
pub fn create_draft(input: DraftInput, now: DateTime<Utc>) -> Result<Packet, PacketError> {
    if input.database_ids.is_empty() {
        return Err(PacketError::NoDatabase);
    }
    validation::check_draft(&input)?;

    let recipients = input
        .recipients
        .into_iter()
        .map(|recipient| Recipient {
            id: recipient.id,
            name: recipient.name.trim().to_owned(),
            email: recipient.email,
            role: recipient.role,
            is_sender: recipient.is_sender,
            access: None,
            viewed_at: None,
            disclosure_accepted_at: None,
            signed_at: None,
            declined_at: None,
            decline_reason: None,
            signature: None,
            initials: None,
            user_agent: None,
            ip_address: None,
        })
        .collect();
    let created = new_event(EventType::Created, now, &input.owner.name, None, None);

    Ok(Packet {
        id: PacketId::generate(),
        title: input.title.trim().to_owned(),
        owner: input.owner,
        documents: input.documents,
        recipients,
        fields: Vec::new(),
        signing_order: input.signing_order,
        database_ids: input.database_ids,
        company: input.company,
        expiration_days: input.expiration_days,
        reminder_days: input.reminder_days,
        created_at: now,
        sent_at: None,
        expires_at: None,
        completed_at: None,
        expired_at: None,
        voided_at: None,
        void_reason: None,
        last_reminder_at: None,
        status_override: None,
        events: vec![created],
        merged: Vec::new(),
    })
}

/// Replace the placed fields of a draft. Senders do not pre-fill, so a field
/// that arrives with a value is stored without it.
pub fn set_fields(packet: &Packet, fields: Vec<PacketField>) -> Result<Packet, PacketError> {
    // Whether a packet is a draft does not depend on the clock, so any time
    // gives the same answer here.
    if packet_status(packet, packet.created_at) != PacketStatus::Draft {
        return Err(PacketError::NotDraft);
    }
    validation::check_field_count(&fields)?;
    if !fields_belong(packet, &fields) {
        return Err(PacketError::FieldsMisplaced);
    }
    validation::check_fields(&fields)?;

    let mut placed = packet.clone();
    placed.fields = fields.into_iter().map(without_value).collect();
    Ok(placed)
}

/// Send a draft: open the signing window and invite whoever signs first.
/// A packet with no documents, no signers, or a signer who has no signature
/// field cannot be sent.
pub fn send_packet(packet: &Packet, now: DateTime<Utc>) -> Result<Packet, PacketError> {
    if packet_status(packet, now) != PacketStatus::Draft {
        return Err(PacketError::NotDraft);
    }
    if placement_problems(packet).iter().any(blocks_sending) {
        return Err(PacketError::CannotSend);
    }
    let expires_at = add_days(now, packet.expiration_days).ok_or(PacketError::Invalid(
        "the signing window ends later than a date can hold",
    ))?;

    let mut sent = packet.clone();
    sent.sent_at = Some(now);
    sent.expires_at = Some(expires_at);
    invite(&mut sent, now);
    Ok(sent)
}

/// The signer opened the packet. Only the first view is recorded.
pub fn record_view(
    packet: &Packet,
    recipient: RecipientId,
    trace: &ClientTrace,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let viewer = active_recipient(packet, recipient, now)?;
    if viewer.viewed_at.is_some() {
        return Ok(packet.clone());
    }

    let mut viewed_by = viewer.clone();
    viewed_by.viewed_at = Some(now);
    record_trace(&mut viewed_by, trace);

    let mut viewed = packet.clone();
    viewed.events.push(new_event(
        EventType::Viewed,
        now,
        &viewer.name,
        Some(viewer.id),
        None,
    ));
    replace_recipient(&mut viewed, viewed_by);
    Ok(viewed)
}

/// The signer agreed to sign electronically. Only the first consent is recorded.
pub fn accept_disclosure(
    packet: &Packet,
    recipient: RecipientId,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let signer = active_recipient(packet, recipient, now)?;
    if signer.disclosure_accepted_at.is_some() {
        return Ok(packet.clone());
    }

    let mut consenting = signer.clone();
    consenting.disclosure_accepted_at = Some(now);

    let mut accepted = packet.clone();
    accepted.events.push(new_event(
        EventType::DisclosureAccepted,
        now,
        &signer.name,
        Some(signer.id),
        None,
    ));
    replace_recipient(&mut accepted, consenting);
    Ok(accepted)
}

/// The signer refused. Their access and everyone else's ends.
pub fn decline_packet(
    packet: &Packet,
    recipient: RecipientId,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let decliner = active_recipient(packet, recipient, now)?;
    let reason = validation::checked_reason(reason)?;

    let mut refusing = decliner.clone();
    refusing.declined_at = Some(now);
    refusing.decline_reason = reason.clone();

    let mut declined = packet.clone();
    declined.events.push(new_event(
        EventType::Declined,
        now,
        &decliner.name,
        Some(decliner.id),
        reason,
    ));
    replace_recipient(&mut declined, refusing);
    revoke_access(&mut declined);
    Ok(declined)
}

/// The sender withdrew a packet that was out for signature.
pub fn void_packet(
    packet: &Packet,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    if !is_in_flight(packet_status(packet, now)) {
        return Err(PacketError::NotInFlight);
    }
    let reason = validation::checked_reason(reason)?;

    let mut voided = packet.clone();
    revoke_access(&mut voided);
    voided.voided_at = Some(now);
    voided.void_reason = reason.clone();
    voided.events.push(new_event(
        EventType::Voided,
        now,
        &packet.owner.name,
        None,
        reason,
    ));
    Ok(voided)
}

/// Record that the signing window closed. Safe to call on every read:
/// `None` when nothing changed, because the packet has not expired or its
/// expiry is already on record.
pub fn expire_if_due(packet: &Packet, now: DateTime<Utc>) -> Option<Packet> {
    if !expiry_is_unrecorded(packet, now) {
        return None;
    }

    let mut expired = packet.clone();
    revoke_access(&mut expired);
    expired.expired_at = packet.expires_at;
    expired
        .events
        .push(new_event(EventType::Expired, now, SYSTEM_ACTOR, None, None));
    Some(expired)
}

/// Swap one document of a packet out for signature for a revised one.
/// Earlier signatures no longer apply to the new text, so every signer's
/// access ends, signatures and entered values are cleared, and the first
/// signers are invited again. The document's fields stay where they were
/// placed, except those on pages the revision no longer has; a revision that
/// would leave a signer with no signature field at all is refused.
pub fn replace_document(
    packet: &Packet,
    document: DocumentId,
    replacement: PacketDocument,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    if !is_in_flight(packet_status(packet, now)) {
        return Err(PacketError::NotInFlight);
    }
    if !packet.documents.iter().any(|each| each.id == document) {
        return Err(PacketError::Invalid("the document is not on the packet"));
    }
    // Fields and stored bytes are found by document id, so the revision
    // cannot take the id of another document the packet keeps.
    let id_is_taken = packet
        .documents
        .iter()
        .any(|each| each.id == replacement.id && each.id != document);
    if id_is_taken {
        return Err(PacketError::Invalid(
            "the replacement is already on the packet",
        ));
    }

    let mut revised = packet.clone();
    revised.fields = packet
        .fields
        .iter()
        .filter(|field| field.document_id != document || field.page < replacement.page_count)
        .map(|field| {
            let mut kept = without_value(field.clone());
            if kept.document_id == document {
                kept.document_id = replacement.id;
            }
            kept
        })
        .collect();
    revised.recipients = packet.recipients.iter().map(reset_recipient).collect();
    revised.events.push(new_event(
        EventType::DocumentsReplaced,
        now,
        &packet.owner.name,
        None,
        Some(replacement.name.clone()),
    ));
    for each in &mut revised.documents {
        if each.id == document {
            *each = replacement.clone();
        }
    }

    // A shorter revision can drop the page a signer's only signature sat on.
    // Sending it would ask them to sign a packet with nowhere to sign.
    if placement_problems(&revised).iter().any(blocks_sending) {
        return Err(PacketError::SignatureFieldLost);
    }

    invite(&mut revised, now);
    Ok(revised)
}

/// Mark a packet signed outside Macro, such as in wet ink. Only a packet
/// that was sent and is not already signed or voided can be.
pub fn mark_signed_offline(
    packet: &Packet,
    by: &str,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let status = packet_status(packet, now);
    if matches!(
        status,
        PacketStatus::Draft | PacketStatus::Signed | PacketStatus::Voided
    ) {
        return Err(PacketError::NotInFlight);
    }

    let mut overridden = packet.clone();
    revoke_access(&mut overridden);
    overridden.status_override = Some(StatusOverride {
        status: OverrideStatus::Signed,
        tag: OverrideTag::Offline,
        by: by.to_owned(),
        at: now,
    });
    overridden.completed_at = Some(now);
    overridden.events.push(new_event(
        EventType::StatusOverridden,
        now,
        by,
        None,
        Some(SIGNED_OFFLINE_NOTE.to_owned()),
    ));
    Ok(overridden)
}

/// An unsealed audit entry for something that happened at `at`.
fn new_event(
    kind: EventType,
    at: DateTime<Utc>,
    actor: &str,
    recipient_id: Option<RecipientId>,
    note: Option<String>,
) -> PacketEvent {
    PacketEvent {
        id: EventId::generate(),
        kind,
        at,
        actor: actor.to_owned(),
        recipient_id,
        note,
        state_hash: None,
        hash: None,
    }
}

/// `days` whole 24-hour days after `at`, whatever the time zone. `None` when
/// the result is later than a date can hold.
fn add_days(at: DateTime<Utc>, days: u16) -> Option<DateTime<Utc>> {
    let window = TimeDelta::try_days(i64::from(days))?;
    at.checked_add_signed(window)
}

/// Grant signing access to every signer whose turn it is and who has none,
/// and record that each was invited. The event notes the grant's public id,
/// so the certificate can name the access a signer used.
fn invite(packet: &mut Packet, now: DateTime<Utc>) {
    let invited: Vec<RecipientId> = signers_to_invite(packet)
        .into_iter()
        .filter(|signer| signer.access.is_none())
        .map(|signer| signer.id)
        .collect();

    for recipient in &mut packet.recipients {
        if !invited.contains(&recipient.id) {
            continue;
        }

        let token_id = AccessId::generate();
        recipient.access = Some(RecipientAccess {
            token_id,
            issued_at: now,
        });
        packet.events.push(new_event(
            EventType::Sent,
            now,
            &packet.owner.name,
            Some(recipient.id),
            Some(token_id.0.hyphenated().to_string()),
        ));
    }
}

/// End every recipient's signing access, as a void, decline, or expiry requires.
fn revoke_access(packet: &mut Packet) {
    for recipient in &mut packet.recipients {
        recipient.access = None;
    }
}

/// Put `next` in place of the recipient with the same id.
fn replace_recipient(packet: &mut Packet, next: Recipient) {
    let slot = packet
        .recipients
        .iter_mut()
        .find(|recipient| recipient.id == next.id);

    if let Some(slot) = slot {
        *slot = next;
    }
}

/// Keep where the recipient acted from, when the caller knows it.
fn record_trace(recipient: &mut Recipient, trace: &ClientTrace) {
    if let Some(user_agent) = &trace.user_agent {
        recipient.user_agent = Some(user_agent.clone());
    }
    if let Some(ip_address) = &trace.ip_address {
        recipient.ip_address = Some(ip_address.clone());
    }
}

/// The recipient as they were before anything was sent: who they are, with
/// no access, signature, or record of what they did.
fn reset_recipient(recipient: &Recipient) -> Recipient {
    Recipient {
        id: recipient.id,
        name: recipient.name.clone(),
        email: recipient.email.clone(),
        role: recipient.role,
        is_sender: recipient.is_sender,
        access: None,
        viewed_at: None,
        disclosure_accepted_at: None,
        signed_at: None,
        declined_at: None,
        decline_reason: None,
        signature: None,
        initials: None,
        user_agent: None,
        ip_address: None,
    }
}

/// The field as placed, without what a signer entered.
fn without_value(mut field: PacketField) -> PacketField {
    field.value = None;
    field
}

/// Whether the signing window has closed without that being recorded yet.
fn expiry_is_unrecorded(packet: &Packet, now: DateTime<Utc>) -> bool {
    packet.expired_at.is_none()
        && is_past_expiry(packet, now)
        && packet_status(packet, now) == PacketStatus::Expired
}

/// Record that the sender took a signing link for a signer whose turn it is,
/// so a signature that follows is never mistaken for one made from mail the
/// signer received.
pub fn record_link_issued(
    packet: &Packet,
    recipient: RecipientId,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let signer = active_recipient(packet, recipient, now)?;
    if signer.role != RecipientRole::Signer {
        return Err(PacketError::NotYourTurn);
    }

    let mut next = packet.clone();
    next.events.push(new_event(
        EventType::LinkIssued,
        now,
        &packet.owner.name,
        Some(recipient),
        None,
    ));
    Ok(next)
}

/// Record that mail to a recipient could not be delivered, so the sender can
/// see it and reach them another way. `None` when the recipient is no longer
/// on the packet.
pub fn record_undelivered(
    packet: &Packet,
    recipient: RecipientId,
    now: DateTime<Utc>,
) -> Option<Packet> {
    packet.recipient(recipient)?;

    let mut next = packet.clone();
    next.events.push(new_event(
        EventType::MailUndelivered,
        now,
        SYSTEM_ACTOR,
        Some(recipient),
        None,
    ));
    Some(next)
}

/// The recipient with this id, if they may act now. A packet that is not out
/// for signature has no active access, whoever asks; a recipient without
/// access is waiting their turn, has signed, or only receives a copy.
fn active_recipient(
    packet: &Packet,
    recipient: RecipientId,
    now: DateTime<Utc>,
) -> Result<&Recipient, PacketError> {
    if !is_in_flight(packet_status(packet, now)) {
        return Err(PacketError::NotInFlight);
    }

    let found = packet
        .recipient(recipient)
        .ok_or(PacketError::UnknownRecipient)?;
    if found.access.is_none() {
        return Err(PacketError::NotYourTurn);
    }
    Ok(found)
}
