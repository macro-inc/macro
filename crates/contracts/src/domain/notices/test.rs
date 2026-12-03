use chrono::Duration;

use super::*;
use crate::domain::lifecycle::fixtures::{
    AVERY, MSA, ORDER_FORM, SARAH, SARAH_SIGNS_AT, SARAH_TITLE, SENT_AT, acme_input, at, draft_of,
    sent_of, sign_as, signing, text,
};
use crate::domain::lifecycle::{
    decline_packet, expire_if_due, remind_pending, replace_document, send_packet, void_packet,
};
use crate::domain::models::{DocumentId, DocumentSource, DraftInput, PacketDocument, SigningOrder};

const SARAH_EMAIL: &str = "sarah.chen@acme.example";
const DANA_EMAIL: &str = "dana.whitfield@acme.example";

fn kinds(change: &Change) -> Vec<(&str, &MailKind)> {
    change
        .mail
        .iter()
        .map(|message| (message.to_email.as_str(), &message.kind))
        .collect()
}

#[test]
fn sending_in_order_invites_only_the_first_signer() {
    let draft = draft_of(acme_input());
    let sent = send_packet(&draft, at(SENT_AT)).unwrap();

    let change = change_owed(Some(&draft), sent.clone(), at(SENT_AT));

    assert_eq!(kinds(&change), [(SARAH_EMAIL, &MailKind::Invitation)]);
    let access = sent.recipient(SARAH).unwrap().access.clone().unwrap();
    assert_eq!(change.tokens.len(), 1);
    assert_eq!(change.tokens[0].recipient, SARAH);
    assert_eq!(
        change.tokens[0].grant,
        TokenGrant::Sign {
            access: access.token_id
        }
    );
    // The stored hash is the hash of the secret that is mailed.
    let mailed = change.mail[0].link.as_ref().unwrap();
    assert_eq!(change.tokens[0].hash, mailed.hash());
    assert_eq!(change.due_at, Some(at(SENT_AT) + Duration::days(3)));
}

#[test]
fn sending_at_once_invites_every_signer_but_the_sender() {
    let input = DraftInput {
        signing_order: SigningOrder::Parallel,
        ..acme_input()
    };
    let draft = draft_of(input);
    let sent = send_packet(&draft, at(SENT_AT)).unwrap();

    let change = change_owed(Some(&draft), sent.clone(), at(SENT_AT));

    // Avery is the sender: they have access, and sign from inside Macro.
    assert!(sent.recipient(AVERY).unwrap().access.is_some());
    assert_eq!(kinds(&change), [(SARAH_EMAIL, &MailKind::Invitation)]);
}

#[test]
fn a_signature_that_passes_the_turn_to_the_sender_tells_them_without_a_link() {
    let sent = sent_of(acme_input());
    let signed = sign_as(
        &sent,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();

    let change = change_owed(Some(&sent), signed, at(SARAH_SIGNS_AT));

    // The sender signs from inside Macro: they are told, and mailed no secret.
    assert_eq!(kinds(&change), [("owner", &MailKind::YourTurn)]);
    assert!(change.mail[0].link.is_none());
    assert!(change.tokens.is_empty());
}

#[test]
fn a_merge_tells_the_sources_signers_their_links_are_dead() {
    let target = draft_of(acme_input());
    let mut source = sent_of(acme_input());
    source.id = crate::domain::models::PacketId::generate();
    source.title = "Acme NDA".to_owned();
    let merged =
        crate::domain::lifecycle::merge_packets(&target, &source, at(SARAH_SIGNS_AT)).unwrap();

    let change = merge_owed(&target, &source, merged, at(SARAH_SIGNS_AT));

    // The target is a draft, so nobody is asked again: Sarah, who held a
    // link to the source, would otherwise be left with one that opens nothing.
    assert_eq!(kinds(&change), [(SARAH_EMAIL, &MailKind::Superseded)]);
    assert_eq!(change.mail[0].packet_title, "Acme NDA");
    assert!(change.mail[0].link.is_none());
}

#[test]
fn the_last_signature_sends_everyone_a_link_to_the_signed_packet() {
    let sent = sent_of(acme_input());
    let by_sarah = sign_as(
        &sent,
        SARAH,
        &signing([(SARAH_TITLE, text("VP, Operations"))]),
        at(SARAH_SIGNS_AT),
    )
    .unwrap();
    let done = sign_as(&by_sarah, AVERY, &signing([]), at(SARAH_SIGNS_AT)).unwrap();

    let change = change_owed(Some(&by_sarah), done, at(SARAH_SIGNS_AT));

    assert_eq!(
        kinds(&change),
        [
            (SARAH_EMAIL, &MailKind::Completed),
            (DANA_EMAIL, &MailKind::Completed),
            ("owner", &MailKind::CompletedForSender),
        ]
    );
    let expires_at = at(SARAH_SIGNS_AT) + Duration::days(90);
    assert_eq!(change.tokens.len(), 2);
    assert!(
        change
            .tokens
            .iter()
            .all(|token| token.grant == TokenGrant::View { expires_at })
    );
    assert_eq!(change.due_at, None);
}

#[test]
fn a_reminder_mails_a_new_link_for_the_same_access() {
    let sent = sent_of(acme_input());
    let reminded = remind_pending(&sent, "Avery Lee", at(SARAH_SIGNS_AT)).unwrap();

    let change = change_owed(Some(&sent), reminded.clone(), at(SARAH_SIGNS_AT));

    assert_eq!(kinds(&change), [(SARAH_EMAIL, &MailKind::Reminder)]);
    let access = reminded.recipient(SARAH).unwrap().access.clone().unwrap();
    assert_eq!(
        change.tokens[0].grant,
        TokenGrant::Sign {
            access: access.token_id
        }
    );
}

#[test]
fn replaced_documents_are_announced_as_a_revision() {
    let sent = sent_of(acme_input());
    let replacement = PacketDocument {
        id: DocumentId::generate(),
        name: "Order Form v2".to_owned(),
        page_count: 2,
        source: DocumentSource::Upload,
        converted_from: None,
        sha256: "c".repeat(64),
    };
    let replaced = replace_document(&sent, ORDER_FORM, replacement, at(SARAH_SIGNS_AT)).unwrap();

    let change = change_owed(Some(&sent), replaced, at(SARAH_SIGNS_AT));

    assert_eq!(kinds(&change), [(SARAH_EMAIL, &MailKind::Revised)]);
    assert!(sent.documents.iter().any(|document| document.id == MSA));
}

#[test]
fn a_void_tells_only_the_people_already_asked() {
    let sent = sent_of(acme_input());
    let voided = void_packet(&sent, "Terms changed", at(SARAH_SIGNS_AT)).unwrap();

    let change = change_owed(Some(&sent), voided, at(SARAH_SIGNS_AT));

    assert_eq!(
        kinds(&change),
        [(
            SARAH_EMAIL,
            &MailKind::Voided {
                reason: "Terms changed".to_owned()
            }
        )]
    );
    assert!(change.mail[0].link.is_none());
    assert!(change.tokens.is_empty());
    assert_eq!(change.due_at, None);
}

#[test]
fn a_decline_and_an_expiry_each_tell_the_sender() {
    let sent = sent_of(acme_input());

    let declined = decline_packet(&sent, SARAH, "Wrong entity", at(SARAH_SIGNS_AT)).unwrap();
    let decline = change_owed(Some(&sent), declined, at(SARAH_SIGNS_AT));
    assert_eq!(
        kinds(&decline),
        [(
            "owner",
            &MailKind::Declined {
                by: "Sarah Chen".to_owned(),
                reason: "Wrong entity".to_owned()
            }
        )]
    );

    let late = at(SENT_AT) + Duration::days(31);
    let expired = expire_if_due(&sent, late).unwrap();
    let expiry = change_owed(Some(&sent), expired, late);
    assert_eq!(kinds(&expiry), [("owner", &MailKind::Expired)]);
}

#[test]
fn a_link_is_only_issued_to_a_signer_whose_turn_it_is() {
    let sent = sent_of(acme_input());

    let sarah = sent.recipient(SARAH).unwrap();
    let avery = sent.recipient(AVERY).unwrap();

    let (secret, token) = link_for(&sent, sarah).unwrap();
    assert_eq!(token.hash, secret.hash());
    // Avery signs second, so has no access to issue a link for yet.
    assert!(link_for(&sent, avery).is_none());
}

#[test]
fn the_senders_address_comes_from_their_user_id() {
    assert_eq!(
        owner_email("macro|avery.lee@macro.example"),
        "avery.lee@macro.example"
    );
}
