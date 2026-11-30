use uuid::Uuid;

use super::*;
use crate::domain::lifecycle::fixtures::{
    AVERY, AVERY_SIGNATURE, AVERY_SIGNS_AT, SARAH, SARAH_DATE, SARAH_SIGNATURE, SARAH_SIGNS_AT,
    SARAH_TITLE, SENT_AT, acme_input, at, event_kinds, sent_of, sign_as, signing, text, typed,
};
use crate::domain::lifecycle::{accept_disclosure, record_view};
use crate::domain::models::{AdoptedSignature, MAX_MARK_LENGTH, PacketStatus};
use crate::domain::status::packet_status;

fn value_of(packet: &Packet, field: crate::domain::models::FieldId) -> Option<FieldValue> {
    packet
        .fields
        .iter()
        .find(|each| each.id == field)
        .and_then(|each| each.value.clone())
}

#[test]
fn signing_fills_the_signers_fields_then_invites_the_next_signer() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-10T19:26:47Z");

    let signed = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        now,
    )
    .unwrap();

    assert_eq!(packet_status(&signed, now), PacketStatus::PartiallySigned);
    assert_eq!(
        value_of(&signed, SARAH_DATE),
        Some(text("2026-11-10T19:26:47.000Z"))
    );
    assert_eq!(value_of(&signed, SARAH_TITLE), Some(text("VP, Operations")));
    let sarah = signed.recipient(SARAH).unwrap();
    assert_eq!(sarah.access, None);
    assert_eq!(sarah.signed_at, Some(now));
    assert_eq!(sarah.signature, Some(typed("Sarah Chen")));
    assert_eq!(sarah.initials, Some(typed("SC")));
    let avery = signed.recipient(AVERY).unwrap().access.clone().unwrap();
    assert_eq!(avery.issued_at, now);

    let kinds = event_kinds(&signed);
    assert_eq!(
        kinds[kinds.len() - 2..],
        [EventType::SignedByRecipient, EventType::Sent]
    );
    let signature = &signed.events[signed.events.len() - 2];
    assert_eq!(signature.actor, "Sarah Chen");
    assert_eq!(signature.recipient_id, Some(SARAH));
    let invitation = signed.events.last().unwrap();
    assert_eq!(invitation.actor, "Avery Lee");
    assert_eq!(invitation.recipient_id, Some(AVERY));
    assert_eq!(
        invitation.note,
        Some(avery.token_id.0.hyphenated().to_string())
    );
}

#[test]
fn signing_fills_the_name_and_email_fields_for_the_signer() {
    let packet = sent_of(acme_input());
    let mut placed = packet.clone();
    for field in &mut placed.fields {
        if field.id == SARAH_DATE {
            field.kind = FieldKind::FullName;
        }
        if field.id == SARAH_SIGNATURE {
            field.kind = FieldKind::Email;
        }
    }

    let signed = sign_as(
        &placed,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    assert_eq!(value_of(&signed, SARAH_DATE), Some(text("Sarah Chen")));
    assert_eq!(
        value_of(&signed, SARAH_SIGNATURE),
        Some(text("sarah.chen@acme.example"))
    );
}

#[test]
fn signing_completes_the_packet_after_the_last_signature() {
    let packet = sent_of(acme_input());
    let after_sarah = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let now = at(AVERY_SIGNS_AT);

    let done = sign_as(&after_sarah, AVERY, &signing([]), now).unwrap();

    assert_eq!(packet_status(&done, now), PacketStatus::Signed);
    assert_eq!(done.completed_at, Some(at("2026-11-12T22:40:05Z")));
    assert!(
        done.recipients
            .iter()
            .all(|recipient| recipient.access.is_none())
    );
    let kinds = event_kinds(&done);
    assert_eq!(
        kinds[kinds.len() - 2..],
        [EventType::SignedByRecipient, EventType::Completed]
    );
    let completion = done.events.last().unwrap();
    assert_eq!(completion.actor, "Macro");
    assert_eq!(completion.recipient_id, None);
}

#[test]
fn signing_rejects_a_signature_that_leaves_a_required_field_empty() {
    let packet = sent_of(acme_input());

    let result = sign_as(&packet, SARAH, &signing([]), at(SARAH_SIGNS_AT));

    assert_eq!(
        result,
        Err(PacketError::FieldsIncomplete {
            field_ids: vec![SARAH_TITLE],
        })
    );
}

#[test]
fn signing_rejects_a_required_text_field_left_blank() {
    let packet = sent_of(acme_input());

    let result = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("   "))]),
        at(SARAH_SIGNS_AT),
    );

    assert_eq!(
        result,
        Err(PacketError::FieldsIncomplete {
            field_ids: vec![SARAH_TITLE],
        })
    );
}

#[test]
fn signing_refuses_a_blank_typed_signature() {
    let packet = sent_of(acme_input());
    let mut input = signing([(SARAH_TITLE, text("VP, Operations"))]);
    input.signature = typed("   ");

    let result = sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT));

    assert_eq!(result, Err(PacketError::SignatureMissing));
}

#[test]
fn signing_refuses_a_drawn_mark_larger_than_a_packet_keeps() {
    let packet = sent_of(acme_input());
    let mut input = signing([(SARAH_TITLE, text("VP, Operations"))]);
    input.signature = AdoptedSignature::Image {
        data_url: "x".repeat(MAX_MARK_LENGTH + 1),
    };

    let result = sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT));

    assert_eq!(result, Err(PacketError::SignatureTooLarge));
}

#[test]
fn signing_keeps_a_drawn_mark_that_is_an_image() {
    let packet = sent_of(acme_input());
    let mut input = signing([(SARAH_TITLE, text("VP, Operations"))]);
    input.initials = AdoptedSignature::Drawn {
        data_url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
    };

    let signed = sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT)).unwrap();

    assert_eq!(
        signed.recipient(SARAH).unwrap().initials,
        Some(AdoptedSignature::Drawn {
            data_url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
        })
    );
}

#[test]
fn signing_keeps_only_the_kind_of_value_a_field_takes() {
    let packet = sent_of(acme_input());

    let signed = sign_as(
        &packet,
        SARAH,
        &signing([
            (SARAH_TITLE, text("VP, Operations")),
            // A signature field shows the adopted mark, never typed text.
            (SARAH_SIGNATURE, text("forged text")),
            // Another signer's field is not this signer's to fill.
            (AVERY_SIGNATURE, text("not mine")),
        ]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    assert_eq!(value_of(&signed, SARAH_TITLE), Some(text("VP, Operations")));
    assert_eq!(value_of(&signed, SARAH_SIGNATURE), None);
    assert_eq!(value_of(&signed, AVERY_SIGNATURE), None);
}

#[test]
fn signing_treats_a_tick_sent_to_a_text_field_as_no_answer() {
    let packet = sent_of(acme_input());

    let result = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, FieldValue::Checked(true))]),
        at(SARAH_SIGNS_AT),
    );

    assert_eq!(
        result,
        Err(PacketError::FieldsIncomplete {
            field_ids: vec![SARAH_TITLE],
        })
    );
}

#[test]
fn signing_ticks_a_checkbox_and_requires_a_required_one() {
    let packet = sent_of(acme_input());
    let mut placed = packet.clone();
    for field in &mut placed.fields {
        if field.id == SARAH_TITLE {
            field.kind = FieldKind::Checkbox;
        }
    }

    let unticked = sign_as(
        &placed,
        SARAH,
        &signing([(SARAH_TITLE, FieldValue::Checked(false))]),
        at(SARAH_SIGNS_AT),
    );
    let ticked = sign_as(
        &placed,
        SARAH,
        &signing([(SARAH_TITLE, FieldValue::Checked(true))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    assert_eq!(
        unticked,
        Err(PacketError::FieldsIncomplete {
            field_ids: vec![SARAH_TITLE],
        })
    );
    assert_eq!(
        value_of(&ticked, SARAH_TITLE),
        Some(FieldValue::Checked(true))
    );
}

#[test]
fn signing_refuses_a_signature_before_the_disclosure_is_accepted() {
    let packet = sent_of(acme_input());

    let result = sign_packet(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        &ClientTrace::default(),
        at(SARAH_SIGNS_AT),
    );

    assert_eq!(result, Err(PacketError::DisclosureRequired));
}

#[test]
fn signing_rejects_a_signer_whose_turn_has_not_come() {
    let packet = sent_of(acme_input());

    let result = sign_as(&packet, AVERY, &signing([]), at(SARAH_SIGNS_AT));

    assert_eq!(result, Err(PacketError::NotYourTurn));
}

#[test]
fn signing_rejects_a_signer_who_already_signed() {
    let packet = sent_of(acme_input());
    let input = signing([(SARAH_TITLE, text("VP, Operations"))]);
    let after_sarah = sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT)).unwrap();

    let result = sign_packet(
        &after_sarah,
        SARAH,
        &input,
        &ClientTrace::default(),
        at("2026-11-10T19:30:00Z"),
    );

    assert_eq!(result, Err(PacketError::NotYourTurn));
}

#[test]
fn signing_rejects_someone_who_is_not_on_the_packet() {
    let packet = sent_of(acme_input());
    let stranger = RecipientId(Uuid::from_u128(0xA9));

    let result = sign_packet(
        &packet,
        stranger,
        &signing([]),
        &ClientTrace::default(),
        at(SARAH_SIGNS_AT),
    );

    assert_eq!(result, Err(PacketError::UnknownRecipient));
}

#[test]
fn signing_is_refused_after_the_window_closes() {
    let packet = sent_of(acme_input());

    let result = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at("2026-12-10T00:00:00Z"),
    );

    assert_eq!(result, Err(PacketError::NotInFlight));
}

#[test]
fn signing_records_where_the_signer_signed_from() {
    let packet = sent_of(acme_input());
    let viewed = record_view(
        &packet,
        SARAH,
        &ClientTrace {
            user_agent: Some("Safari".to_owned()),
            ip_address: Some("203.0.113.7".to_owned()),
        },
        at(SENT_AT),
    )
    .unwrap();
    let accepted = accept_disclosure(&viewed, SARAH, at(SARAH_SIGNS_AT)).unwrap();
    let input = signing([(SARAH_TITLE, text("VP, Operations"))]);

    // The address changed; the browser was not reported this time.
    let signed = sign_packet(
        &accepted,
        SARAH,
        &input,
        &ClientTrace {
            user_agent: None,
            ip_address: Some("198.51.100.4".to_owned()),
        },
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    let sarah = signed.recipient(SARAH).unwrap();
    assert_eq!(sarah.user_agent.as_deref(), Some("Safari"));
    assert_eq!(sarah.ip_address.as_deref(), Some("198.51.100.4"));
}
