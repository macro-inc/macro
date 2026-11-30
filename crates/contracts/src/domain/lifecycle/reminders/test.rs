use super::*;
use crate::domain::lifecycle::fixtures::{
    SARAH, SARAH_SIGNS_AT, SARAH_TITLE, SENT_AT, acme_input, at, draft_of, sent_of, sign_as,
    signing, text,
};
use crate::domain::lifecycle::{expire_if_due, void_packet};

#[test]
fn remind_pending_reminds_only_the_signer_whose_turn_it_is() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-12T21:05:40Z");

    let reminded = remind_pending(&packet, "Avery Lee", now).unwrap();

    let reminders: Vec<_> = reminded
        .events
        .iter()
        .filter(|event| event.kind == EventType::ReminderSent)
        .collect();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].recipient_id, Some(SARAH));
    assert_eq!(reminders[0].actor, "Avery Lee");
    assert_eq!(reminded.last_reminder_at, Some(now));
}

#[test]
fn remind_pending_refuses_a_packet_that_is_not_out_for_signature() {
    let draft = draft_of(acme_input());

    let result = remind_pending(&draft, "Avery Lee", at("2026-11-12T21:05:40Z"));

    assert_eq!(result, Err(PacketError::NotInFlight));
}

#[test]
fn the_next_reminder_counts_from_the_latest_contact_with_a_pending_signer() {
    let packet = sent_of(acme_input());
    assert_eq!(
        next_reminder_at(&packet, at(SENT_AT)),
        Some(at("2026-11-12T21:05:40Z"))
    );

    // Avery is invited when Sarah signs, so his three days start then.
    let after_sarah = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    assert_eq!(
        next_reminder_at(&after_sarah, at(SARAH_SIGNS_AT)),
        Some(at("2026-11-13T19:26:47Z"))
    );
}

#[test]
fn there_is_no_next_reminder_when_the_cadence_is_off() {
    let mut input = acme_input();
    input.reminder_days = None;
    let packet = sent_of(input);

    assert_eq!(next_reminder_at(&packet, at(SENT_AT)), None);
}

#[test]
fn there_is_no_next_reminder_for_a_packet_that_is_not_out_for_signature() {
    let draft = draft_of(acme_input());
    let voided = void_packet(&sent_of(acme_input()), "Superseded", at(SENT_AT)).unwrap();

    assert_eq!(next_reminder_at(&draft, at(SENT_AT)), None);
    assert_eq!(next_reminder_at(&voided, at(SENT_AT)), None);
}

#[test]
fn remind_if_due_reminds_pending_signers_once_the_cadence_has_passed_as_macro() {
    let packet = sent_of(acme_input());

    // Three days is the cadence; nothing is due before it.
    assert_eq!(remind_if_due(&packet, at("2026-11-11T21:05:40Z")), None);

    let reminded = remind_if_due(&packet, at("2026-11-12T21:05:40Z")).unwrap();
    let reminder = reminded.events.last().unwrap();
    assert_eq!(reminder.kind, EventType::ReminderSent);
    assert_eq!(reminder.actor, "Macro");
    assert_eq!(reminder.recipient_id, Some(SARAH));

    // The next one counts from this reminder.
    assert_eq!(remind_if_due(&reminded, at("2026-11-13T21:05:40Z")), None);
    assert!(remind_if_due(&reminded, at("2026-11-15T21:05:40Z")).is_some());
}

#[test]
fn remind_if_due_leaves_a_packet_alone_when_reminders_are_off_or_it_is_closed() {
    let later = at("2026-11-20T00:00:00Z");
    let mut input = acme_input();
    input.reminder_days = None;
    let silent = sent_of(input);
    let voided = void_packet(&sent_of(acme_input()), "Superseded", later).unwrap();

    assert_eq!(remind_if_due(&silent, later), None);
    assert_eq!(remind_if_due(&voided, later), None);
}

#[test]
fn a_packet_out_for_signature_is_due_at_its_next_reminder_or_its_expiry_whichever_is_first() {
    let packet = sent_of(acme_input());
    let mut input = acme_input();
    input.reminder_days = None;
    let silent = sent_of(input);

    assert_eq!(
        next_due_at(&packet, at(SENT_AT)),
        Some(at("2026-11-12T21:05:40Z"))
    );
    assert_eq!(
        next_due_at(&silent, at(SENT_AT)),
        Some(at("2026-12-09T21:05:40Z"))
    );

    // Reminded the day before the window closes: the expiry comes first.
    let reminded = remind_pending(&packet, "Avery Lee", at("2026-12-08T21:05:40Z")).unwrap();
    assert_eq!(
        next_due_at(&reminded, at("2026-12-08T21:05:40Z")),
        Some(at("2026-12-09T21:05:40Z"))
    );
}

#[test]
fn a_packet_that_is_not_out_for_signature_is_never_due() {
    let draft = draft_of(acme_input());
    let voided = void_packet(&sent_of(acme_input()), "Superseded", at(SENT_AT)).unwrap();

    assert_eq!(next_due_at(&draft, at(SENT_AT)), None);
    assert_eq!(next_due_at(&voided, at("2026-11-20T00:00:00Z")), None);
}

#[test]
fn an_expiry_that_was_missed_stays_due_until_it_is_recorded() {
    let packet = sent_of(acme_input());
    let late = at("2026-12-20T00:00:00Z");

    assert_eq!(next_due_at(&packet, late), Some(at("2026-12-09T21:05:40Z")));

    let expired = expire_if_due(&packet, late).unwrap();
    assert_eq!(next_due_at(&expired, late), None);
}
