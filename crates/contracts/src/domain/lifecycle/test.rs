use uuid::Uuid;

use super::fixtures::{
    AVERY, AVERY_ORDER_SIGNATURE, DANA, MSA, ORDER_FORM, SARAH, SARAH_ORDER_SIGNATURE,
    SARAH_SIGNATURE, SARAH_SIGNS_AT, SARAH_TITLE, SENT_AT, acme_fields, acme_input, at, draft_of,
    event_kinds, field, sent_of, sign_as, signing, text,
};
use super::*;
use crate::domain::models::{DocumentSource, FieldKind, SigningOrder};

fn msa_revision(page_count: u32) -> PacketDocument {
    PacketDocument {
        id: DocumentId(Uuid::from_u128(0xD3)),
        name: "Master Services Agreement".to_owned(),
        page_count,
        source: DocumentSource::Upload,
        converted_from: None,
        sha256: "c".repeat(64),
    }
}

#[test]
fn create_draft_refuses_a_packet_that_lives_in_no_database() {
    let mut input = acme_input();
    input.database_ids = Vec::new();

    let result = create_draft(input, at("2026-11-09T21:02:11Z"));

    assert_eq!(result, Err(PacketError::NoDatabase));
}

#[test]
fn create_draft_starts_a_draft_with_its_window_and_cadence() {
    let now = at("2026-11-09T21:02:11Z");

    let packet = create_draft(acme_input(), now).unwrap();

    assert_eq!(packet_status(&packet, now), PacketStatus::Draft);
    assert_eq!(packet.expiration_days, 30);
    assert_eq!(packet.reminder_days, Some(3));
    assert_eq!(packet.created_at, now);
    assert_eq!(event_kinds(&packet), vec![EventType::Created]);
    assert_eq!(packet.events[0].actor, "Avery Lee");
    assert_eq!(packet.events[0].at, now);
}

#[test]
fn set_fields_refuses_a_field_on_a_page_the_document_does_not_have() {
    let draft = create_draft(acme_input(), at("2026-11-09T21:02:11Z")).unwrap();
    let past_the_last_page = field(
        SARAH_SIGNATURE,
        MSA,
        14,
        SARAH,
        FieldKind::Signature,
        0.1,
        0.7,
    );

    let result = set_fields(&draft, vec![past_the_last_page]);

    assert_eq!(result, Err(PacketError::FieldsMisplaced));
}

#[test]
fn set_fields_refuses_a_field_for_a_document_or_signer_of_another_packet() {
    let draft = create_draft(acme_input(), at("2026-11-09T21:02:11Z")).unwrap();
    let another_document = DocumentId(Uuid::from_u128(0xD9));
    let another_signer = RecipientId(Uuid::from_u128(0xA9));
    let strays = [
        field(
            SARAH_SIGNATURE,
            another_document,
            13,
            SARAH,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        field(
            SARAH_SIGNATURE,
            MSA,
            13,
            another_signer,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        // A copy recipient receives the result; they never fill a field.
        field(
            SARAH_SIGNATURE,
            MSA,
            13,
            DANA,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
    ];

    for stray in strays {
        assert_eq!(
            set_fields(&draft, vec![stray]),
            Err(PacketError::FieldsMisplaced)
        );
    }
}

#[test]
fn set_fields_refuses_a_packet_that_was_sent() {
    let packet = sent_of(acme_input());

    assert_eq!(
        set_fields(&packet, acme_fields()),
        Err(PacketError::NotDraft)
    );
}

#[test]
fn send_packet_opens_a_30_day_window_and_invites_only_the_first_signer_of_a_sequential_packet() {
    let packet = sent_of(acme_input());

    assert_eq!(packet_status(&packet, at(SENT_AT)), PacketStatus::Sent);
    assert_eq!(packet.sent_at, Some(at("2026-11-09T21:05:40Z")));
    assert_eq!(packet.expires_at, Some(at("2026-12-09T21:05:40Z")));
    let access = packet.recipient(SARAH).unwrap().access.clone().unwrap();
    assert_eq!(access.issued_at, at("2026-11-09T21:05:40Z"));
    assert_eq!(packet.recipient(AVERY).unwrap().access, None);
    assert_eq!(
        event_kinds(&packet),
        vec![EventType::Created, EventType::Sent]
    );

    // The invitation is recorded as the sender's, and names the access granted.
    let invitation = &packet.events[1];
    assert_eq!(invitation.actor, "Avery Lee");
    assert_eq!(invitation.recipient_id, Some(SARAH));
    assert_eq!(
        invitation.note,
        Some(access.token_id.0.hyphenated().to_string())
    );
}

#[test]
fn send_packet_invites_every_signer_of_a_parallel_packet_at_once() {
    let mut input = acme_input();
    input.signing_order = SigningOrder::Parallel;

    let packet = sent_of(input);

    let sarah = packet.recipient(SARAH).unwrap().access.clone().unwrap();
    let avery = packet.recipient(AVERY).unwrap().access.clone().unwrap();
    assert_ne!(sarah.token_id, avery.token_id);
    assert_eq!(packet.recipient(DANA).unwrap().access, None);
    assert_eq!(
        event_kinds(&packet),
        vec![EventType::Created, EventType::Sent, EventType::Sent]
    );
}

#[test]
fn send_packet_refuses_a_packet_whose_signer_has_no_signature_field() {
    let draft = create_draft(acme_input(), at("2026-11-09T21:02:11Z")).unwrap();
    let only_sarah = acme_fields()
        .into_iter()
        .filter(|field| field.recipient_id == SARAH)
        .collect();
    let draft = set_fields(&draft, only_sarah).unwrap();

    let result = send_packet(&draft, at("2026-11-09T21:05:40Z"));

    assert_eq!(result, Err(PacketError::CannotSend));
}

#[test]
fn send_packet_refuses_to_send_twice() {
    let packet = sent_of(acme_input());

    let result = send_packet(&packet, at("2026-11-09T21:05:40Z"));

    assert_eq!(result, Err(PacketError::NotDraft));
}

#[test]
fn record_view_records_only_the_first_view() {
    let packet = sent_of(acme_input());
    let safari = ClientTrace {
        user_agent: Some("Safari".to_owned()),
        ip_address: Some("203.0.113.7".to_owned()),
    };
    let chrome = ClientTrace {
        user_agent: Some("Chrome".to_owned()),
        ip_address: Some("198.51.100.4".to_owned()),
    };

    let first = record_view(&packet, SARAH, &safari, at("2026-11-10T19:21:03Z")).unwrap();
    let second = record_view(&first, SARAH, &chrome, at("2026-11-10T19:22:00Z")).unwrap();

    let sarah = second.recipient(SARAH).unwrap();
    assert_eq!(sarah.viewed_at, Some(at("2026-11-10T19:21:03Z")));
    assert_eq!(sarah.user_agent.as_deref(), Some("Safari"));
    assert_eq!(sarah.ip_address.as_deref(), Some("203.0.113.7"));
    assert_eq!(second, first);
    let views: Vec<&PacketEvent> = second
        .events
        .iter()
        .filter(|event| event.kind == EventType::Viewed)
        .collect();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].actor, "Sarah Chen");
    assert_eq!(views[0].recipient_id, Some(SARAH));
}

#[test]
fn record_view_keeps_what_is_known_when_the_caller_knows_nothing_of_the_client() {
    let packet = sent_of(acme_input());

    let viewed = record_view(
        &packet,
        SARAH,
        &ClientTrace::default(),
        at("2026-11-10T19:21:03Z"),
    )
    .unwrap();

    let sarah = viewed.recipient(SARAH).unwrap();
    assert_eq!(sarah.viewed_at, Some(at("2026-11-10T19:21:03Z")));
    assert_eq!(sarah.user_agent, None);
    assert_eq!(sarah.ip_address, None);
}

#[test]
fn a_recipient_acts_only_while_they_hold_access() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-10T19:21:03Z");
    let stranger = RecipientId(Uuid::from_u128(0xA9));
    let trace = ClientTrace::default();

    // Avery signs after Sarah, and Dana only receives a copy.
    for waiting in [AVERY, DANA] {
        assert_eq!(
            record_view(&packet, waiting, &trace, now),
            Err(PacketError::NotYourTurn)
        );
        assert_eq!(
            accept_disclosure(&packet, waiting, now),
            Err(PacketError::NotYourTurn)
        );
        assert_eq!(
            decline_packet(&packet, waiting, "", now),
            Err(PacketError::NotYourTurn)
        );
    }
    assert_eq!(
        record_view(&packet, stranger, &trace, now),
        Err(PacketError::UnknownRecipient)
    );
    assert_eq!(
        accept_disclosure(&packet, stranger, now),
        Err(PacketError::UnknownRecipient)
    );
    assert_eq!(
        decline_packet(&packet, stranger, "", now),
        Err(PacketError::UnknownRecipient)
    );

    // A packet that is not out for signature answers the same to everyone.
    let draft = draft_of(acme_input());
    assert_eq!(
        record_view(&draft, stranger, &trace, now),
        Err(PacketError::NotInFlight)
    );
}

#[test]
fn accept_disclosure_records_consent_once() {
    let packet = sent_of(acme_input());

    let accepted = accept_disclosure(&packet, SARAH, at("2026-11-10T19:22:00Z")).unwrap();
    let again = accept_disclosure(&accepted, SARAH, at("2026-11-10T19:23:00Z")).unwrap();

    assert_eq!(
        again.recipient(SARAH).unwrap().disclosure_accepted_at,
        Some(at("2026-11-10T19:22:00Z"))
    );
    assert_eq!(again, accepted);
    let consent = accepted.events.last().unwrap();
    assert_eq!(consent.kind, EventType::DisclosureAccepted);
    assert_eq!(consent.actor, "Sarah Chen");
    assert_eq!(consent.recipient_id, Some(SARAH));
}

#[test]
fn declining_ends_everyones_access() {
    let mut input = acme_input();
    input.signing_order = SigningOrder::Parallel;
    let packet = sent_of(input);
    let now = at("2026-11-10T19:26:47Z");

    let declined = decline_packet(&packet, SARAH, "  Wrong entity ", now).unwrap();

    assert_eq!(packet_status(&declined, now), PacketStatus::Declined);
    assert!(
        declined
            .recipients
            .iter()
            .all(|recipient| recipient.access.is_none())
    );
    let sarah = declined.recipient(SARAH).unwrap();
    assert_eq!(sarah.declined_at, Some(now));
    assert_eq!(sarah.decline_reason.as_deref(), Some("Wrong entity"));
    let refusal = declined.events.last().unwrap();
    assert_eq!(refusal.kind, EventType::Declined);
    assert_eq!(refusal.actor, "Sarah Chen");
    assert_eq!(refusal.recipient_id, Some(SARAH));
    assert_eq!(refusal.note.as_deref(), Some("Wrong entity"));
}

#[test]
fn declining_without_a_reason_records_none() {
    let packet = sent_of(acme_input());

    let declined = decline_packet(&packet, SARAH, "   ", at("2026-11-10T19:26:47Z")).unwrap();

    assert_eq!(declined.recipient(SARAH).unwrap().decline_reason, None);
    assert_eq!(declined.events.last().unwrap().note, None);
}

#[test]
fn voiding_ends_everyones_access_and_keeps_the_reason() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-10T19:26:47Z");

    let voided = void_packet(&packet, "Superseded", now).unwrap();

    assert_eq!(packet_status(&voided, now), PacketStatus::Voided);
    assert_eq!(voided.voided_at, Some(now));
    assert_eq!(voided.void_reason.as_deref(), Some("Superseded"));
    assert_eq!(voided.recipient(SARAH).unwrap().access, None);
    let withdrawal = voided.events.last().unwrap();
    assert_eq!(withdrawal.kind, EventType::Voided);
    assert_eq!(withdrawal.actor, "Avery Lee");
    assert_eq!(withdrawal.note.as_deref(), Some("Superseded"));
}

#[test]
fn a_draft_cannot_be_voided() {
    let draft = draft_of(acme_input());

    let result = void_packet(&draft, "", at("2026-11-09T21:02:11Z"));

    assert_eq!(result, Err(PacketError::NotInFlight));
}

#[test]
fn expiry_is_recorded_once_at_the_end_of_the_window() {
    let packet = sent_of(acme_input());
    let late = at("2026-12-20T00:00:00Z");

    let expired = expire_if_due(&packet, late).unwrap();

    assert_eq!(packet_status(&expired, late), PacketStatus::Expired);
    assert_eq!(expired.expired_at, Some(at("2026-12-09T21:05:40Z")));
    assert_eq!(expired.recipient(SARAH).unwrap().access, None);
    let closing = expired.events.last().unwrap();
    assert_eq!(closing.kind, EventType::Expired);
    assert_eq!(closing.actor, "Macro");
    assert_eq!(closing.at, late);
    assert_eq!(expire_if_due(&expired, late), None);
}

#[test]
fn a_packet_inside_its_window_is_left_alone() {
    let packet = sent_of(acme_input());

    assert_eq!(expire_if_due(&packet, at("2026-11-10T19:26:47Z")), None);
}

#[test]
fn a_signed_packet_does_not_expire() {
    let packet = sent_of(acme_input());
    let after_sarah = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let done = sign_as(
        &after_sarah,
        AVERY,
        &signing([]),
        at("2026-11-12T22:40:05Z"),
    )
    .unwrap();

    assert_eq!(expire_if_due(&done, at("2026-12-20T00:00:00Z")), None);
}

#[test]
fn marking_signed_offline_closes_the_packet_with_an_audit_tag() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-10T19:26:47Z");

    let overridden = mark_signed_offline(&packet, "Avery Lee", now).unwrap();

    assert_eq!(packet_status(&overridden, now), PacketStatus::Signed);
    assert_eq!(
        overridden.status_override,
        Some(StatusOverride {
            status: OverrideStatus::Signed,
            tag: OverrideTag::Offline,
            by: "Avery Lee".to_owned(),
            at: now,
        })
    );
    assert_eq!(overridden.completed_at, Some(now));
    assert_eq!(overridden.recipient(SARAH).unwrap().access, None);
    let entry = overridden.events.last().unwrap();
    assert_eq!(entry.kind, EventType::StatusOverridden);
    assert_eq!(entry.actor, "Avery Lee");
    assert_eq!(entry.note.as_deref(), Some("Signed (Offline)"));
}

#[test]
fn mark_signed_offline_refuses_a_packet_that_was_never_sent() {
    let draft = draft_of(acme_input());

    let result = mark_signed_offline(&draft, "Avery Lee", at("2026-11-09T21:02:11Z"));

    assert_eq!(result, Err(PacketError::NotInFlight));
}

#[test]
fn replace_document_ends_earlier_access_and_signatures_and_invites_the_first_signer_again() {
    let packet = sent_of(acme_input());
    let first_access = packet.recipient(SARAH).unwrap().access.clone().unwrap();
    let after_sarah = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let revised_at = at("2026-11-11T10:00:00Z");

    let revised = replace_document(&after_sarah, MSA, msa_revision(14), revised_at).unwrap();

    assert_eq!(packet_status(&revised, revised_at), PacketStatus::Sent);
    let sarah = revised.recipient(SARAH).unwrap();
    assert_eq!(sarah.signed_at, None);
    assert_eq!(sarah.signature, None);
    assert_eq!(sarah.disclosure_accepted_at, None);
    let second_access = sarah.access.clone().unwrap();
    assert_ne!(second_access.token_id, first_access.token_id);
    assert_eq!(second_access.issued_at, revised_at);
    assert_eq!(revised.recipient(AVERY).unwrap().access, None);
    assert!(revised.fields.iter().all(|field| field.value.is_none()));
    assert_eq!(
        revised
            .documents
            .iter()
            .map(|document| document.id)
            .collect::<Vec<_>>(),
        vec![ORDER_FORM, DocumentId(Uuid::from_u128(0xD3))]
    );
    assert!(revised.fields.iter().all(|field| field.document_id != MSA));

    let kinds = event_kinds(&revised);
    assert_eq!(
        kinds[kinds.len() - 2..],
        [EventType::DocumentsReplaced, EventType::Sent]
    );
    let replaced = &revised.events[revised.events.len() - 2];
    assert_eq!(replaced.actor, "Avery Lee");
    assert_eq!(replaced.note.as_deref(), Some("Master Services Agreement"));
}

#[test]
fn replace_document_keeps_the_placed_fields_dropping_those_on_pages_the_revision_lost() {
    let packet = sent_of(acme_input());

    let revised =
        replace_document(&packet, MSA, msa_revision(10), at("2026-11-11T10:00:00Z")).unwrap();

    assert_eq!(
        revised
            .fields
            .iter()
            .map(|field| field.id)
            .collect::<Vec<_>>(),
        vec![SARAH_ORDER_SIGNATURE, AVERY_ORDER_SIGNATURE]
    );
}

#[test]
fn replace_document_refuses_a_revision_that_leaves_a_signer_with_nowhere_to_sign() {
    let mut input = acme_input();
    input.documents.remove(0);
    let draft = create_draft(input, at("2026-11-09T21:02:11Z")).unwrap();
    let only_msa = acme_fields()
        .into_iter()
        .filter(|field| field.document_id == MSA)
        .collect();
    let draft = set_fields(&draft, only_msa).unwrap();
    let packet = send_packet(&draft, at("2026-11-09T21:05:40Z")).unwrap();

    let result = replace_document(&packet, MSA, msa_revision(10), at("2026-11-11T10:00:00Z"));

    assert_eq!(result, Err(PacketError::SignatureFieldLost));
}

#[test]
fn replace_document_refuses_a_draft() {
    let draft = draft_of(acme_input());

    let result = replace_document(&draft, MSA, msa_revision(14), at("2026-11-09T21:02:11Z"));

    assert_eq!(result, Err(PacketError::NotInFlight));
}
