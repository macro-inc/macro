//! The packet the domain tests start from: an order form and a services
//! agreement that Sarah signs first and Avery, the sender, countersigns,
//! with a copy to Dana.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{accept_disclosure, create_draft, send_packet, set_fields, sign_packet};
use crate::domain::models::{
    AdoptedSignature, ClientTrace, ConvertedFrom, DatabaseId, DocumentId, DocumentSource,
    DraftInput, DraftRecipient, EventType, FieldBox, FieldId, FieldKind, FieldValue, Packet,
    PacketDocument, PacketError, PacketField, PacketOwner, RecipientId, RecipientRole,
    SignatureStyle, SigningInput, SigningOrder,
};

pub(crate) const SARAH: RecipientId = RecipientId(Uuid::from_u128(0xA1));
pub(crate) const AVERY: RecipientId = RecipientId(Uuid::from_u128(0xA2));
pub(crate) const DANA: RecipientId = RecipientId(Uuid::from_u128(0xA3));

pub(crate) const ORDER_FORM: DocumentId = DocumentId(Uuid::from_u128(0xD1));
pub(crate) const MSA: DocumentId = DocumentId(Uuid::from_u128(0xD2));

pub(crate) const CUSTOMER_AGREEMENTS: DatabaseId = DatabaseId(Uuid::from_u128(0xDB1));

pub(crate) const SARAH_SIGNATURE: FieldId = FieldId(Uuid::from_u128(0xF1));
pub(crate) const SARAH_TITLE: FieldId = FieldId(Uuid::from_u128(0xF2));
pub(crate) const SARAH_DATE: FieldId = FieldId(Uuid::from_u128(0xF3));
pub(crate) const SARAH_ORDER_SIGNATURE: FieldId = FieldId(Uuid::from_u128(0xF4));
pub(crate) const AVERY_SIGNATURE: FieldId = FieldId(Uuid::from_u128(0xF5));
pub(crate) const AVERY_ORDER_SIGNATURE: FieldId = FieldId(Uuid::from_u128(0xF6));

pub(crate) const CREATED_AT: &str = "2026-11-09T21:02:11Z";
pub(crate) const SENT_AT: &str = "2026-11-09T21:05:40Z";
pub(crate) const SARAH_SIGNS_AT: &str = "2026-11-10T19:26:47Z";
pub(crate) const AVERY_SIGNS_AT: &str = "2026-11-12T22:40:05Z";

/// The instant an RFC 3339 literal names.
pub(crate) fn at(time: &str) -> DateTime<Utc> {
    time.parse().expect("the test's time is RFC 3339")
}

pub(crate) fn acme_input() -> DraftInput {
    DraftInput {
        title: "Acme MSA".to_owned(),
        owner: PacketOwner {
            id: "owner".to_owned(),
            name: "Avery Lee".to_owned(),
        },
        documents: vec![
            PacketDocument {
                id: ORDER_FORM,
                name: "Order Form".to_owned(),
                page_count: 2,
                source: DocumentSource::Drive,
                converted_from: None,
                sha256: "a".repeat(64),
            },
            PacketDocument {
                id: MSA,
                name: "Master Services Agreement".to_owned(),
                page_count: 14,
                source: DocumentSource::Drive,
                converted_from: Some(ConvertedFrom::Docx),
                sha256: "b".repeat(64),
            },
        ],
        recipients: vec![
            DraftRecipient {
                id: SARAH,
                name: "Sarah Chen".to_owned(),
                email: "sarah.chen@acme.example".to_owned(),
                role: RecipientRole::Signer,
                is_sender: false,
            },
            DraftRecipient {
                id: AVERY,
                name: "Avery Lee".to_owned(),
                email: "avery.lee@macro.example".to_owned(),
                role: RecipientRole::Signer,
                is_sender: true,
            },
            DraftRecipient {
                id: DANA,
                name: "Dana Whitfield".to_owned(),
                email: "dana.whitfield@acme.example".to_owned(),
                role: RecipientRole::Copy,
                is_sender: false,
            },
        ],
        signing_order: SigningOrder::Sequential,
        database_ids: vec![CUSTOMER_AGREEMENTS],
        company: None,
        expiration_days: 30,
        reminder_days: Some(3),
    }
}

/// A required field in the lower half of a page.
pub(crate) fn field(
    id: FieldId,
    document_id: DocumentId,
    page: u32,
    recipient_id: RecipientId,
    kind: FieldKind,
    x_pct: f64,
    y_pct: f64,
) -> PacketField {
    PacketField {
        id,
        document_id,
        page,
        recipient_id,
        kind,
        required: true,
        area: FieldBox {
            x_pct,
            y_pct,
            width_pct: 0.3,
            height_pct: 0.05,
        },
        value: None,
    }
}

pub(crate) fn acme_fields() -> Vec<PacketField> {
    vec![
        field(
            SARAH_SIGNATURE,
            MSA,
            13,
            SARAH,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        field(SARAH_TITLE, MSA, 13, SARAH, FieldKind::Text, 0.1, 0.8),
        field(SARAH_DATE, MSA, 13, SARAH, FieldKind::DateSigned, 0.1, 0.85),
        field(
            SARAH_ORDER_SIGNATURE,
            ORDER_FORM,
            1,
            SARAH,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        field(
            AVERY_SIGNATURE,
            MSA,
            13,
            AVERY,
            FieldKind::Signature,
            0.55,
            0.7,
        ),
        field(
            AVERY_ORDER_SIGNATURE,
            ORDER_FORM,
            1,
            AVERY,
            FieldKind::Signature,
            0.55,
            0.7,
        ),
    ]
}

/// A draft made from `input` with the Acme fields placed for both signers.
pub(crate) fn draft_of(input: DraftInput) -> Packet {
    let draft = create_draft(input, at(CREATED_AT)).unwrap();
    set_fields(&draft, acme_fields()).unwrap()
}

/// `draft_of(input)`, sent.
pub(crate) fn sent_of(input: DraftInput) -> Packet {
    send_packet(&draft_of(input), at(SENT_AT)).unwrap()
}

pub(crate) fn typed(text: &str) -> AdoptedSignature {
    AdoptedSignature::Typed {
        text: text.to_owned(),
        style: SignatureStyle::Script1,
    }
}

/// Sarah's typed signature and initials, with what she entered in fields.
pub(crate) fn signing<const N: usize>(values: [(FieldId, FieldValue); N]) -> SigningInput {
    SigningInput {
        signature: typed("Sarah Chen"),
        initials: typed("SC"),
        values: BTreeMap::from(values),
    }
}

pub(crate) fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_owned())
}

/// Accept the disclosure and sign, as the signing page does on Finish.
pub(crate) fn sign_as(
    packet: &Packet,
    recipient: RecipientId,
    input: &SigningInput,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    let accepted = accept_disclosure(packet, recipient, now)?;
    sign_packet(&accepted, recipient, input, &ClientTrace::default(), now)
}

pub(crate) fn event_kinds(packet: &Packet) -> Vec<EventType> {
    packet.events.iter().map(|event| event.kind).collect()
}
