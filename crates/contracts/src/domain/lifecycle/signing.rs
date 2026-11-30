//! A signer signing their part of a packet.

use chrono::{DateTime, SecondsFormat, Utc};

use super::{
    SYSTEM_ACTOR, active_recipient, invite, new_event, record_trace, replace_recipient, validation,
};
use crate::domain::fields::remaining_fields;
use crate::domain::models::{
    ClientTrace, EventType, FieldKind, FieldValue, Packet, PacketError, PacketField, Recipient,
    RecipientId, SigningInput,
};

#[cfg(test)]
mod test;

/// Apply a signer's signature. They must have accepted the disclosure and
/// completed their required fields; the date, name, and email fields are
/// filled for them. Signing invites the next signer of a sequential packet
/// and completes the packet after the last one.
pub fn sign_packet(
    packet: &Packet,
    recipient: RecipientId,
    input: &SigningInput,
    trace: &ClientTrace,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let found = active_recipient(packet, recipient, now)?;
    // Consent to sign electronically is its own recorded step, never implied.
    if found.disclosure_accepted_at.is_none() {
        return Err(PacketError::DisclosureRequired);
    }
    validation::check_signing(input)?;

    let mut signer = found.clone();
    signer.access = None;
    signer.signature = Some(input.signature.clone());
    signer.initials = Some(input.initials.clone());
    signer.signed_at = Some(now);
    record_trace(&mut signer, trace);

    let mut signed = packet.clone();
    for field in &mut signed.fields {
        fill_field(field, &signer, input, now);
    }

    let missing = remaining_fields(&signed, &signer);
    if !missing.is_empty() {
        return Err(PacketError::FieldsIncomplete {
            field_ids: missing.iter().map(|field| field.id).collect(),
        });
    }

    signed.events.push(new_event(
        EventType::SignedByRecipient,
        now,
        &signer.name,
        Some(signer.id),
        None,
    ));
    replace_recipient(&mut signed, signer);

    let everyone_signed = signed.signers().all(|each| each.signed_at.is_some());
    if !everyone_signed {
        invite(&mut signed, now);
        return Ok(signed);
    }

    signed.completed_at = Some(now);
    signed.events.push(new_event(
        EventType::Completed,
        now,
        SYSTEM_ACTOR,
        None,
        None,
    ));
    Ok(signed)
}

/// Give one of the signer's fields its value. The date, name, and email are
/// filled for them. Of what they entered, only what the field's kind takes
/// is kept: text for a text field, a tick for a checkbox. Signature and
/// initials fields show the adopted mark, so they hold no value.
fn fill_field(
    field: &mut PacketField,
    signer: &Recipient,
    input: &SigningInput,
    now: DateTime<Utc>,
) {
    if field.recipient_id != signer.id {
        return;
    }

    let entered = input.values.get(&field.id);
    match (field.kind, entered) {
        (FieldKind::DateSigned, _) => {
            // The instant as the web app writes one, so it reads the field
            // the way it reads any other time.
            let signed_at = now.to_rfc3339_opts(SecondsFormat::Millis, true);
            field.value = Some(FieldValue::Text(signed_at));
        }
        (FieldKind::FullName, _) => {
            field.value = Some(FieldValue::Text(signer.name.clone()));
        }
        (FieldKind::Email, _) => {
            field.value = Some(FieldValue::Text(signer.email.clone()));
        }
        (FieldKind::Text, Some(FieldValue::Text(text))) => {
            field.value = Some(FieldValue::Text(text.clone()));
        }
        (FieldKind::Checkbox, Some(FieldValue::Checked(checked))) => {
            field.value = Some(FieldValue::Checked(*checked));
        }
        (FieldKind::Text | FieldKind::Checkbox | FieldKind::Signature | FieldKind::Initials, _) => {
        }
    }
}
