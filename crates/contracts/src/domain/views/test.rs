use super::*;
use crate::domain::lifecycle::fixtures::{
    AVERY, DANA, SARAH, SARAH_SIGNS_AT, SARAH_TITLE, acme_input, at, sent_of, sign_as, signing,
    text,
};
use crate::domain::lifecycle::{accept_disclosure, record_view, sign_packet};
use crate::domain::models::{ClientTrace, SigningInput};

fn drawn() -> AdoptedSignature {
    AdoptedSignature::Drawn {
        data_url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
    }
}

/// The Acme packet after Sarah signed with a drawn signature from a known
/// browser and address.
fn signed_by_sarah() -> Packet {
    let sent = sent_of(acme_input());
    let trace = ClientTrace {
        user_agent: Some("Mozilla/5.0".to_owned()),
        ip_address: Some("203.0.113.9".to_owned()),
    };
    let viewed = record_view(&sent, SARAH, &trace, at(SARAH_SIGNS_AT)).unwrap();
    let accepted = accept_disclosure(&viewed, SARAH, at(SARAH_SIGNS_AT)).unwrap();
    let input = SigningInput {
        signature: drawn(),
        ..signing([(SARAH_TITLE, text("VP, Operations"))])
    };
    sign_packet(&accepted, SARAH, &input, &trace, at(SARAH_SIGNS_AT)).unwrap()
}

#[test]
fn a_list_drops_signature_images_and_says_so() {
    let listed = listed(signed_by_sarah());

    assert!(listed.marks_elided);
    let sarah = listed.packet.recipient(SARAH).unwrap();
    assert_eq!(
        sarah.signature,
        Some(AdoptedSignature::Drawn {
            data_url: String::new()
        })
    );
    // A typed mark is a few characters and stays.
    assert!(matches!(
        sarah.initials,
        Some(AdoptedSignature::Typed { .. })
    ));
}

#[test]
fn a_packet_with_no_images_is_listed_whole() {
    let sent = sent_of(acme_input());
    let signed = sign_as(
        &sent,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    assert!(!listed(signed.clone()).marks_elided);
    assert_eq!(whole(signed.clone()).packet, signed);
}

#[test]
fn the_next_signer_sees_who_signed_but_not_how_to_reach_them() {
    let packet = signed_by_sarah();

    let view = for_signer(&packet, AVERY);

    let sarah = view.recipient(SARAH).unwrap();
    assert_eq!(sarah.name, "Sarah Chen");
    assert!(sarah.email.is_empty());
    assert!(sarah.user_agent.is_none());
    assert!(sarah.ip_address.is_none());
    assert!(sarah.disclosure_accepted_at.is_none());
    // Her signature and the day she signed show on the documents.
    assert_eq!(sarah.signature, Some(drawn()));
    assert!(sarah.signed_at.is_some());

    let avery = view.recipient(AVERY).unwrap();
    assert_eq!(avery.email, "avery.lee@macro.example");
    assert!(avery.access.is_some());
    assert!(view.recipient(DANA).unwrap().email.is_empty());

    assert!(view.events.is_empty());
    assert!(view.database_ids.is_empty());
    assert!(view.owner.id.is_empty());
    assert_eq!(view.fields, packet.fields);
    assert_eq!(view.documents, packet.documents);
}

#[test]
fn a_party_to_a_completed_packet_reads_its_whole_record() {
    let packet = signed_by_sarah();

    let view = for_party(&packet);

    assert_eq!(view.events, packet.events);
    assert_eq!(view.recipients, packet.recipients);
    assert!(view.database_ids.is_empty());
}
