//! The audit trail: a digest of what was signed, and the hash chain that
//! ties each event of a packet's log to the one before it.
//!
//! The chain shows that the entries present are consistent with each other.
//! It is not proof of authenticity or completeness: whoever holds the log can
//! rewrite entries and recompute every later hash, or cut entries from the
//! end. Both need the last hash kept somewhere the holder cannot change.
//!
//! Everything hashed is first written as JSON arrays whose items have a
//! fixed order, so the same state always gives the same text. The arrays are
//! built by hand from plain values: building them cannot fail, and the names
//! hashed for a field kind or a signature style stay what they are here even
//! if the packet's wire format renames them.

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::models::{
    AdoptedSignature, FieldKind, FieldValue, Packet, PacketEvent, PacketField, Recipient,
    RecipientRole, SignatureStyle,
};

#[cfg(test)]
mod test;

/// The hash that starts every packet's event chain: 64 zeros, the length of
/// a SHA-256 digest in hex.
const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// SHA-256 of a JSON value's text, in lowercase hex.
fn digest(canonical: &Value) -> String {
    hex::encode(Sha256::digest(canonical.to_string()))
}

fn id_json(id: Uuid) -> Value {
    Value::String(id.hyphenated().to_string())
}

/// The instant with every digit of precision it has, so two different
/// instants never hash alike.
fn time_json(at: DateTime<Utc>) -> Value {
    Value::String(at.to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

/// The name a field kind is hashed under. Changing one changes every digest.
fn field_kind_name(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Signature => "signature",
        FieldKind::Initials => "initials",
        FieldKind::DateSigned => "date_signed",
        FieldKind::FullName => "full_name",
        FieldKind::Email => "email",
        FieldKind::Text => "text",
        FieldKind::Checkbox => "checkbox",
    }
}

/// The name a signature face is hashed under. Changing one changes every digest.
fn signature_style_name(style: SignatureStyle) -> &'static str {
    match style {
        SignatureStyle::Script1 => "script-1",
        SignatureStyle::Script2 => "script-2",
        SignatureStyle::Script3 => "script-3",
    }
}

/// A signature or initials as hashed: how it was made, then what it is.
fn mark_json(mark: &AdoptedSignature) -> Value {
    match mark {
        AdoptedSignature::Typed { text, style } => Value::Array(vec![
            Value::from("typed"),
            Value::from(text.as_str()),
            Value::from(signature_style_name(*style)),
        ]),
        AdoptedSignature::Drawn { data_url } => {
            Value::Array(vec![Value::from("drawn"), Value::from(data_url.as_str())])
        }
        AdoptedSignature::Image { data_url } => {
            Value::Array(vec![Value::from("image"), Value::from(data_url.as_str())])
        }
    }
}

/// A field as hashed: who completes it, where it sits, and what it holds.
fn field_json(field: &PacketField) -> Value {
    let area = Value::Array(vec![
        Value::from(field.area.x_pct),
        Value::from(field.area.y_pct),
        Value::from(field.area.width_pct),
        Value::from(field.area.height_pct),
    ]);
    let value = match &field.value {
        Some(FieldValue::Text(text)) => Value::from(text.as_str()),
        Some(FieldValue::Checked(checked)) => Value::from(*checked),
        None => Value::Null,
    };

    Value::Array(vec![
        id_json(field.id.0),
        id_json(field.document_id.0),
        Value::from(field.page),
        id_json(field.recipient_id.0),
        Value::from(field_kind_name(field.kind)),
        Value::from(field.required),
        area,
        value,
    ])
}

/// A signer as hashed: when they signed and the marks they signed with.
/// `None` for a recipient who has not signed.
fn signature_json(recipient: &Recipient) -> Option<Value> {
    let signed_at = recipient.signed_at?;

    Some(Value::Array(vec![
        id_json(recipient.id.0),
        time_json(signed_at),
        recipient.signature.as_ref().map_or(Value::Null, mark_json),
        recipient.initials.as_ref().map_or(Value::Null, mark_json),
    ]))
}

/// The signable state of a packet: each document's bytes hash, every field's
/// owner, position, and value, and the mark each signer signed with. Two
/// packets with the same state have the same documents, the same placement,
/// the same answers, and the same signatures.
fn signable_state(packet: &Packet) -> Value {
    let documents = packet
        .documents
        .iter()
        .map(|document| {
            Value::Array(vec![
                id_json(document.id.0),
                Value::from(document.sha256.as_str()),
            ])
        })
        .collect();

    // Ordered by id, so the order fields were placed in does not matter.
    let mut fields: Vec<&PacketField> = packet.fields.iter().collect();
    fields.sort_by_key(|field| field.id);
    let fields = fields.into_iter().map(field_json).collect();

    let signatures = packet
        .recipients
        .iter()
        .filter_map(signature_json)
        .collect();

    // Who each recipient is, so a signature cannot be moved to another
    // name or address without changing the digest.
    let parties = packet
        .recipients
        .iter()
        .map(|recipient| {
            Value::Array(vec![
                id_json(recipient.id.0),
                Value::from(recipient.name.as_str()),
                Value::from(recipient.email.as_str()),
                Value::from(recipient.role == RecipientRole::Signer),
            ])
        })
        .collect();

    Value::Array(vec![
        id_json(packet.id.0),
        Value::Array(documents),
        Value::Array(fields),
        Value::Array(signatures),
        Value::Array(parties),
    ])
}

/// Digest of what was signed: documents (id, sha256) and every field with
/// its value and the signer's adopted marks. Lowercase hex SHA-256.
pub fn state_digest(packet: &Packet) -> String {
    digest(&signable_state(packet))
}

/// The hash an event has when it follows an event whose hash is
/// `previous_hash`. It covers that hash and the event without its own hash.
fn event_hash(event: &PacketEvent, previous_hash: &str) -> String {
    digest(&Value::Array(vec![
        Value::from(previous_hash),
        id_json(event.id.0),
        Value::from(event.kind.as_ref()),
        time_json(event.at),
        Value::from(event.actor.as_str()),
        event
            .recipient_id
            .map_or(Value::Null, |recipient| id_json(recipient.0)),
        Value::from(event.note.as_deref()),
        Value::from(event.state_hash.as_deref()),
    ]))
}

/// Seal every event that has no `hash` yet. Each one records the digest of
/// the packet's state as it is now and a hash chaining it to the event
/// before it, so removing or editing an earlier entry breaks every later
/// hash. Events already sealed are left untouched.
pub fn seal_events(mut packet: Packet) -> Packet {
    if packet.events.iter().all(|event| event.hash.is_some()) {
        return packet;
    }

    let state_hash = state_digest(&packet);
    let mut previous_hash = GENESIS.to_owned();

    for event in &mut packet.events {
        if let Some(hash) = &event.hash {
            previous_hash.clone_from(hash);
            continue;
        }

        event.state_hash = Some(state_hash.clone());
        let hash = event_hash(event, &previous_hash);
        event.hash = Some(hash.clone());
        previous_hash = hash;
    }
    packet
}

/// Index of the first event whose hash does not follow from the one before
/// it, if any. That catches an entry edited, inserted, or removed while the
/// later hashes were left as they were. An event with no hash does not
/// follow either.
pub fn first_broken_event(events: &[PacketEvent]) -> Option<usize> {
    let mut previous_hash = GENESIS;

    for (index, event) in events.iter().enumerate() {
        let Some(hash) = &event.hash else {
            return Some(index);
        };
        if event_hash(event, previous_hash) != *hash {
            return Some(index);
        }
        previous_hash = hash;
    }
    None
}

/// Whether a packet's record is consistent with itself: every entry of its
/// log follows from the one before it, so does every entry of each log it
/// took in by a merge, and, once it has been sent, what it holds now is what
/// its last entry recorded. An edited entry, a removed entry, or a changed
/// document, field value, signature, or signer after the last entry all
/// make this false.
pub fn record_is_intact(packet: &Packet) -> bool {
    if first_broken_event(&packet.events).is_some() {
        return false;
    }
    let merged_logs_follow = packet
        .merged
        .iter()
        .all(|merged| first_broken_event(&merged.events).is_none());
    if !merged_logs_follow {
        return false;
    }

    // A draft's fields change without an entry; from sending on, every
    // change to what is signed comes with one.
    if packet.sent_at.is_none() {
        return true;
    }
    let recorded = packet
        .events
        .last()
        .and_then(|event| event.state_hash.as_deref());
    recorded == Some(state_digest(packet).as_str())
}
