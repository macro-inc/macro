use super::*;
use crate::domain::lifecycle::fixtures::{
    AVERY, AVERY_ORDER_SIGNATURE, CREATED_AT, DANA, ORDER_FORM, SARAH, SARAH_DATE,
    SARAH_ORDER_SIGNATURE, SARAH_SIGNATURE, SARAH_TITLE, acme_fields, acme_input, at, draft_of,
};
use crate::domain::lifecycle::{create_draft, set_fields};
use crate::domain::models::FieldId;

#[test]
fn nothing_is_wrong_when_every_signer_signs_every_document() {
    let packet = draft_of(acme_input());

    assert_eq!(placement_problems(&packet), vec![]);
}

#[test]
fn a_signer_who_misses_one_document_is_a_warning_that_does_not_block_sending() {
    let draft = create_draft(acme_input(), at(CREATED_AT)).unwrap();
    let fields = acme_fields()
        .into_iter()
        .filter(|field| field.id != AVERY_ORDER_SIGNATURE)
        .collect();
    let packet = set_fields(&draft, fields).unwrap();

    let problems = placement_problems(&packet);

    assert_eq!(
        problems,
        vec![PlacementProblem::NoSignatureField {
            recipient_id: AVERY,
            document_id: Some(ORDER_FORM),
        }]
    );
    assert!(!problems.iter().any(blocks_sending));
}

#[test]
fn a_signer_with_no_signature_field_at_all_blocks_sending() {
    let draft = create_draft(acme_input(), at(CREATED_AT)).unwrap();
    let fields = acme_fields()
        .into_iter()
        .filter(|field| field.recipient_id == SARAH)
        .collect();
    let packet = set_fields(&draft, fields).unwrap();

    let problems = placement_problems(&packet);

    assert_eq!(
        problems,
        vec![PlacementProblem::NoSignatureField {
            recipient_id: AVERY,
            document_id: None,
        }]
    );
    assert!(problems.iter().any(blocks_sending));
}

#[test]
fn a_packet_with_only_copy_recipients_is_blocked() {
    let mut input = acme_input();
    input.recipients.retain(|recipient| recipient.id == DANA);
    let packet = create_draft(input, at(CREATED_AT)).unwrap();

    let problems = placement_problems(&packet);

    assert_eq!(problems, vec![PlacementProblem::NoSigners]);
    assert!(problems.iter().any(blocks_sending));
}

#[test]
fn a_packet_without_documents_is_blocked() {
    let mut packet = draft_of(acme_input());
    packet.documents = Vec::new();

    let problems = placement_problems(&packet);

    assert_eq!(problems, vec![PlacementProblem::NoDocuments]);
    assert!(problems.iter().any(blocks_sending));
}

#[test]
fn the_fields_a_signer_still_owes_come_in_document_order() {
    let packet = draft_of(acme_input());
    let sarah = packet.recipient(SARAH).unwrap();

    let remaining: Vec<FieldId> = remaining_fields(&packet, sarah)
        .iter()
        .map(|field| field.id)
        .collect();

    // The order form comes before the agreement, and the date fills itself.
    assert_eq!(
        remaining,
        vec![SARAH_ORDER_SIGNATURE, SARAH_SIGNATURE, SARAH_TITLE]
    );
    assert!(is_auto_filled(packet.fields[2].kind));
    assert_eq!(packet.fields[2].id, SARAH_DATE);
}

#[test]
fn an_optional_field_is_never_owed() {
    let mut packet = draft_of(acme_input());
    for field in &mut packet.fields {
        field.required = field.id == SARAH_SIGNATURE;
    }
    let sarah = packet.recipient(SARAH).unwrap();

    let remaining: Vec<FieldId> = remaining_fields(&packet, sarah)
        .iter()
        .map(|field| field.id)
        .collect();

    assert_eq!(remaining, vec![SARAH_SIGNATURE]);
}
