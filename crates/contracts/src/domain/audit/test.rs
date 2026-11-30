use super::*;
use crate::domain::lifecycle::fixtures::{
    SARAH, SARAH_SIGNS_AT, SARAH_TITLE, SENT_AT, acme_input, at, draft_of, sign_as, signing, text,
};
use crate::domain::lifecycle::send_packet;

/// The Acme packet sealed as a draft, again once sent, and again once Sarah signed.
fn sent_then_signed_by_sarah() -> (Packet, Packet) {
    let draft = seal_events(draft_of(acme_input()));
    let sent = seal_events(send_packet(&draft, at(SENT_AT)).unwrap());
    let signed = sign_as(
        &sent,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    (sent, seal_events(signed))
}

#[test]
fn sealing_chains_every_event_and_leaves_sealed_ones_untouched() {
    let (sent, signed) = sent_then_signed_by_sarah();

    assert!(
        signed
            .events
            .iter()
            .all(|event| event.hash.as_ref().is_some_and(|hash| hash.len() == 64))
    );
    assert_eq!(signed.events.len(), 5);
    assert_eq!(signed.events[..sent.events.len()], sent.events[..]);
    assert_eq!(first_broken_event(&signed.events), None);
}

#[test]
fn sealing_a_sealed_packet_changes_nothing() {
    let (_, signed) = sent_then_signed_by_sarah();

    assert_eq!(seal_events(signed.clone()), signed);
}

#[test]
fn events_sealed_together_record_the_state_they_were_sealed_at() {
    let (_, signed) = sent_then_signed_by_sarah();

    // Accepting the disclosure, signing, and inviting Avery were sealed in
    // one go: all three carry the packet's state after the signature.
    let digest_after_signing = Some(state_digest(&signed));
    for event in &signed.events[2..] {
        assert_eq!(event.state_hash, digest_after_signing);
    }
}

#[test]
fn the_packet_has_a_new_state_digest_once_a_signer_has_signed() {
    let (sent, signed) = sent_then_signed_by_sarah();
    let sent_hash = sent.events.last().unwrap().state_hash.clone().unwrap();
    let signed_hash = signed.events.last().unwrap().state_hash.clone().unwrap();

    assert_eq!(sent_hash.len(), 64);
    assert!(sent_hash.chars().all(|digit| digit.is_ascii_hexdigit()));
    assert_ne!(signed_hash, sent_hash);
}

#[test]
fn the_state_digest_follows_what_was_signed_not_how_it_is_listed() {
    let (sent, _) = sent_then_signed_by_sarah();
    let mut reordered = sent.clone();
    reordered.fields.reverse();
    let mut other_bytes = sent.clone();
    other_bytes.documents[0].sha256 = "c".repeat(64);
    let mut moved = sent.clone();
    moved.fields[0].area.x_pct = 0.2;
    let mut optional = sent.clone();
    optional.fields[0].required = false;

    assert_eq!(state_digest(&reordered), state_digest(&sent));
    assert_ne!(state_digest(&other_bytes), state_digest(&sent));
    assert_ne!(state_digest(&moved), state_digest(&sent));
    assert_ne!(state_digest(&optional), state_digest(&sent));
}

#[test]
fn an_edited_entry_is_detected() {
    let (_, signed) = sent_then_signed_by_sarah();
    let mut tampered = signed.events.clone();
    tampered[1].at = at("2026-11-01T00:00:00Z");

    assert_eq!(first_broken_event(&tampered), Some(1));
}

#[test]
fn an_entry_whose_recorded_state_was_edited_is_detected() {
    let (_, signed) = sent_then_signed_by_sarah();
    let mut tampered = signed.events.clone();
    tampered[4].state_hash = tampered[0].state_hash.clone();

    assert_eq!(first_broken_event(&tampered), Some(4));
}

#[test]
fn an_entry_removed_from_the_middle_is_detected() {
    let (_, signed) = sent_then_signed_by_sarah();
    let mut shortened = signed.events.clone();
    shortened.remove(1);

    assert_eq!(first_broken_event(&shortened), Some(1));
}

#[test]
fn an_inserted_entry_is_detected() {
    let (_, signed) = sent_then_signed_by_sarah();
    // A sealed entry from elsewhere in the log, slipped in after the second.
    let mut padded = signed.events.clone();
    padded.insert(2, signed.events[4].clone());

    assert_eq!(first_broken_event(&padded), Some(2));
}

#[test]
fn an_entry_that_was_never_sealed_is_detected() {
    let (sent, _) = sent_then_signed_by_sarah();
    let unsealed = sign_as(
        &sent,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    assert_eq!(
        first_broken_event(&unsealed.events),
        Some(sent.events.len())
    );
}
