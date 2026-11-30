use std::collections::HashSet;

use uuid::Uuid;

use super::*;
use crate::domain::lifecycle::fixtures::{
    AVERY, CREATED_AT, CUSTOMER_AGREEMENTS, DANA, MSA, ORDER_FORM, SARAH, SARAH_SIGNATURE,
    SARAH_SIGNS_AT, SARAH_TITLE, SENT_AT, acme_input, at, draft_of, field, sent_of, sign_as,
    signing, text,
};
use crate::domain::lifecycle::{create_draft, set_fields, void_packet};
use crate::domain::models::{DocumentSource, DraftInput, DraftRecipient, FieldKind};

const NDA: DocumentId = DocumentId(Uuid::from_u128(0xD4));
const NDAS: DatabaseId = DatabaseId(Uuid::from_u128(0xDB2));
const SARAH_AGAIN: RecipientId = RecipientId(Uuid::from_u128(0xA4));
const LEE: RecipientId = RecipientId(Uuid::from_u128(0xA5));
const NDA_SARAH: FieldId = FieldId(Uuid::from_u128(0xF7));
const NDA_LEE: FieldId = FieldId(Uuid::from_u128(0xF8));

/// A second packet for Acme: Sarah again, under another id and with her
/// email in another case, and a signer the first packet does not have.
fn nda_input() -> DraftInput {
    let mut input = acme_input();
    input.title = "Acme NDA".to_owned();
    input.database_ids = vec![NDAS];
    input.documents = vec![PacketDocument {
        id: NDA,
        name: "Mutual NDA".to_owned(),
        page_count: 3,
        source: DocumentSource::Upload,
        converted_from: None,
        sha256: "d".repeat(64),
    }];
    input.recipients = vec![
        DraftRecipient {
            id: SARAH_AGAIN,
            name: "Sarah Chen".to_owned(),
            email: "Sarah.Chen@acme.example".to_owned(),
            role: RecipientRole::Signer,
            is_sender: false,
        },
        DraftRecipient {
            id: LEE,
            name: "Lee Okafor".to_owned(),
            email: "lee.okafor@acme.example".to_owned(),
            role: RecipientRole::Signer,
            is_sender: false,
        },
    ];
    input
}

fn nda_draft() -> Packet {
    let draft = create_draft(nda_input(), at(CREATED_AT)).unwrap();
    let fields = vec![
        field(
            NDA_SARAH,
            NDA,
            2,
            SARAH_AGAIN,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        field(NDA_LEE, NDA, 2, LEE, FieldKind::Signature, 0.55, 0.7),
    ];
    set_fields(&draft, fields).unwrap()
}

#[test]
fn merging_unifies_the_documents_recipients_fields_and_databases_of_two_drafts() {
    let now = at("2026-11-09T21:02:11Z");
    let target = draft_of(acme_input());

    let merged = merge_packets(&target, &nda_draft(), now).unwrap();

    assert_eq!(merged.id, target.id);
    assert_eq!(
        merged
            .documents
            .iter()
            .map(|document| document.id)
            .collect::<Vec<_>>(),
        vec![ORDER_FORM, MSA, NDA]
    );
    // Sarah is in both packets under one email: she is one recipient. The
    // new signer signs before the sender, who still countersigns last.
    assert_eq!(
        merged
            .recipients
            .iter()
            .map(|recipient| recipient.id)
            .collect::<Vec<_>>(),
        vec![SARAH, LEE, AVERY, DANA]
    );
    let nda_sarah = merged
        .fields
        .iter()
        .find(|field| field.id == NDA_SARAH)
        .unwrap();
    assert_eq!(nda_sarah.recipient_id, SARAH);
    assert_eq!(merged.fields.len(), 8);
    assert_eq!(merged.database_ids, vec![CUSTOMER_AGREEMENTS, NDAS]);
    assert_eq!(packet_status(&merged, now), PacketStatus::Draft);
}

#[test]
fn merging_keeps_the_merged_packets_history_and_records_the_merge() {
    let now = at("2026-11-09T21:02:11Z");
    let source = nda_draft();

    let merged = merge_packets(&draft_of(acme_input()), &source, now).unwrap();

    let entry = merged.events.last().unwrap();
    assert_eq!(entry.kind, EventType::PacketsMerged);
    assert_eq!(entry.actor, "Avery Lee");
    assert_eq!(entry.note.as_deref(), Some("Acme NDA"));
    assert_eq!(
        merged.merged,
        vec![MergedPacket {
            id: source.id,
            title: "Acme NDA".to_owned(),
            merged_at: now,
            recipients: vec![
                MergedRecipient {
                    id: SARAH_AGAIN,
                    name: "Sarah Chen".to_owned(),
                },
                MergedRecipient {
                    id: LEE,
                    name: "Lee Okafor".to_owned(),
                },
            ],
            events: source.events.clone(),
        }]
    );
}

#[test]
fn merging_keeps_one_copy_of_a_document_both_packets_hold() {
    let now = at("2026-11-09T21:02:11Z");
    let mut input = acme_input();
    input.title = "Acme MSA (copy)".to_owned();
    input.documents.remove(0);
    input.documents[0].id = DocumentId(Uuid::from_u128(0xD5));
    let twin = create_draft(input, now).unwrap();

    let merged = merge_packets(&draft_of(acme_input()), &twin, now).unwrap();

    assert_eq!(
        merged
            .documents
            .iter()
            .map(|document| document.id)
            .collect::<Vec<_>>(),
        vec![ORDER_FORM, MSA]
    );
    assert_eq!(merged.recipients.len(), 3);
}

#[test]
fn merging_starts_signing_over_when_the_target_was_already_out_for_signature() {
    let packet = sent_of(acme_input());
    let first_access = packet.recipient(SARAH).unwrap().access.clone().unwrap();
    let after_sarah = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let later = at("2026-11-11T09:00:00Z");

    let merged = merge_packets(&after_sarah, &nda_draft(), later).unwrap();

    // Sarah signed before the NDA was part of the packet: she signs again.
    let sarah = merged.recipient(SARAH).unwrap();
    assert_eq!(sarah.signed_at, None);
    let second_access = sarah.access.clone().unwrap();
    assert_eq!(second_access.issued_at, later);
    assert_ne!(second_access.token_id, first_access.token_id);
    assert_eq!(merged.recipient(LEE).unwrap().access, None);
    assert!(merged.fields.iter().all(|field| field.value.is_none()));
    assert_eq!(packet_status(&merged, later), PacketStatus::Sent);
    let kinds: Vec<EventType> = merged.events.iter().map(|event| event.kind).collect();
    assert_eq!(
        kinds[kinds.len() - 2..],
        [EventType::PacketsMerged, EventType::Sent]
    );
}

#[test]
fn merging_ends_signing_on_a_merged_in_packet_that_was_out_for_signature() {
    let packet = sent_of(acme_input());
    let partly_signed = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let now = at("2026-11-11T09:00:00Z");

    let merged = merge_packets(&nda_draft(), &partly_signed, now).unwrap();

    // The draft stays a draft: nobody has access, and nothing is signed.
    assert_eq!(packet_status(&merged, now), PacketStatus::Draft);
    assert!(merged.recipients.iter().all(|each| each.access.is_none()));
    assert!(
        merged
            .recipients
            .iter()
            .all(|each| each.signed_at.is_none())
    );
    assert!(
        merged
            .recipients
            .iter()
            .all(|each| each.signature.is_none())
    );
    assert!(merged.fields.iter().all(|field| field.value.is_none()));
    // What the merged-in packet had been through is still on record.
    assert!(
        merged.merged[0]
            .events
            .iter()
            .any(|event| event.kind == EventType::SignedByRecipient)
    );
}

#[test]
fn merging_gives_a_joining_recipient_and_field_whose_ids_are_taken_new_ones() {
    let now = at("2026-11-09T21:02:11Z");
    let mut input = nda_input();
    // Lee arrives under the id Avery has in the target.
    input.recipients[1].id = AVERY;
    let source = create_draft(input, now).unwrap();
    let fields = vec![
        field(
            NDA_SARAH,
            NDA,
            2,
            SARAH_AGAIN,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        // And his field under the id of one of Sarah's.
        field(
            SARAH_SIGNATURE,
            NDA,
            2,
            AVERY,
            FieldKind::Signature,
            0.55,
            0.7,
        ),
    ];
    let source = set_fields(&source, fields).unwrap();

    let merged = merge_packets(&draft_of(acme_input()), &source, now).unwrap();

    let lee = merged
        .recipients
        .iter()
        .find(|recipient| recipient.name == "Lee Okafor")
        .unwrap();
    assert!(![SARAH, AVERY, DANA].contains(&lee.id));
    let lee_field = merged
        .fields
        .iter()
        .find(|field| field.recipient_id == lee.id)
        .unwrap();
    assert_eq!(lee_field.document_id, NDA);
    assert_ne!(lee_field.id, SARAH_SIGNATURE);
    let field_ids: HashSet<FieldId> = merged.fields.iter().map(|field| field.id).collect();
    assert_eq!(field_ids.len(), 8);
}

#[test]
fn merging_keeps_a_field_placed_in_both_packets_once_and_the_targets_company() {
    let now = at("2026-11-09T21:02:11Z");
    let mut target_input = acme_input();
    target_input.company = None;
    let mut twin_input = acme_input();
    twin_input.title = "Acme MSA (copy)".to_owned();
    twin_input.company = Some("Acme".to_owned());

    let merged = merge_packets(&draft_of(target_input), &draft_of(twin_input), now).unwrap();

    assert_eq!(merged.fields.len(), 6);
    assert_eq!(merged.recipients.len(), 3);
    assert_eq!(merged.database_ids, vec![CUSTOMER_AGREEMENTS]);
    assert_eq!(merged.company.as_deref(), Some("Acme"));
}

#[test]
fn merging_makes_a_copy_recipient_who_signs_in_the_other_packet_a_signer() {
    let now = at("2026-11-09T21:02:11Z");
    let mut input = nda_input();
    // Dana only receives a copy of the MSA, but she signs the NDA.
    input.recipients[1].name = "Dana Whitfield".to_owned();
    input.recipients[1].email = "dana.whitfield@acme.example".to_owned();
    let source = create_draft(input, now).unwrap();

    let merged = merge_packets(&draft_of(acme_input()), &source, now).unwrap();

    assert_eq!(merged.recipient(DANA).unwrap().role, RecipientRole::Signer);
    assert_eq!(merged.recipients.len(), 3);
}

#[test]
fn merging_refuses_two_different_documents_that_share_an_id() {
    let now = at("2026-11-09T21:02:11Z");
    let mut input = acme_input();
    input.title = "Another packet".to_owned();
    input.documents.truncate(1);
    input.documents[0].page_count = 9;
    input.documents[0].sha256 = "e".repeat(64);
    let other = create_draft(input, now).unwrap();

    let result = merge_packets(&draft_of(acme_input()), &other, now);

    assert_eq!(result, Err(PacketError::CannotMerge));
}

#[test]
fn merging_refuses_a_packet_that_is_closed_and_a_packet_with_itself() {
    let now = at(SENT_AT);
    let voided = void_packet(&sent_of(acme_input()), "Superseded", now).unwrap();
    let draft = nda_draft();

    assert!(can_merge(&draft, now));
    assert!(!can_merge(&voided, now));
    assert_eq!(
        merge_packets(&draft, &voided, now),
        Err(PacketError::CannotMerge)
    );
    assert_eq!(
        merge_packets(&voided, &draft, now),
        Err(PacketError::CannotMerge)
    );
    assert_eq!(
        merge_packets(&draft, &draft, now),
        Err(PacketError::CannotMerge)
    );
}

#[test]
fn merging_refuses_to_bring_a_signer_with_nowhere_to_sign_into_a_sent_packet() {
    let now = at(SENT_AT);
    let unplaced = create_draft(nda_input(), now).unwrap();

    let result = merge_packets(&sent_of(acme_input()), &unplaced, now);

    assert_eq!(result, Err(PacketError::CannotSend));
}
