use super::*;
use crate::domain::ports::{MailKind, SigningSecret};

fn message(kind: MailKind, link: bool) -> MailMessage {
    MailMessage {
        kind,
        to_name: "Sarah Chen".to_owned(),
        to_email: "sarah.chen@acme.example".to_owned(),
        packet_title: "Acme MSA".to_owned(),
        sender_name: "Avery Lee".to_owned(),
        sender_email: "avery.lee@macro.example".to_owned(),
        link: link.then(SigningSecret::generate),
        recipient_id: None,
    }
}

#[test]
fn an_invitation_names_the_sender_and_links_to_the_signing_page() {
    let invitation = message(MailKind::Invitation, true);
    let secret = invitation.link.clone().unwrap();

    let words = wording::of(&invitation, "https://macro.example");
    let html = render(&words);

    assert_eq!(words.subject, "Avery Lee sent you \"Acme MSA\" to sign");
    let url = format!("https://macro.example/app/sign#{}", secret.expose());
    assert_eq!(words.action.as_ref().unwrap().url, url);
    assert!(html.contains(&format!("href=\"{url}\"")));
    assert!(html.contains("Review and sign"));
    assert!(!html.contains("{{"));
}

#[test]
fn a_message_without_a_link_has_no_button() {
    let voided = message(
        MailKind::Voided {
            reason: "Terms changed".to_owned(),
        },
        false,
    );

    let words = wording::of(&voided, "https://macro.example");
    let html = render(&words);

    assert!(words.action.is_none());
    assert!(html.contains("Their reason: Terms changed"));
    assert!(!html.contains("{{"));
    assert!(!html.contains("/app/sign"));
}

#[test]
fn every_kind_of_message_fills_the_whole_template() {
    let kinds = [
        MailKind::Invitation,
        MailKind::Revised,
        MailKind::Reminder,
        MailKind::Completed,
        MailKind::CompletedForSender,
        MailKind::Declined {
            by: "Sarah Chen".to_owned(),
            reason: String::new(),
        },
        MailKind::Voided {
            reason: String::new(),
        },
        MailKind::Expired,
        MailKind::YourTurn,
        MailKind::Superseded,
    ];

    for kind in kinds {
        let words = wording::of(&message(kind, true), "https://macro.example");
        let html = render(&words);

        assert!(!words.subject.is_empty());
        assert!(!html.contains("{{"), "{}", words.subject);
    }
}

#[test]
fn text_a_sender_or_signer_wrote_cannot_add_markup() {
    let hostile = MailMessage {
        packet_title: "<script>alert(1)</script>".to_owned(),
        sender_name: "Avery <b>Lee</b>".to_owned(),
        ..message(
            MailKind::Voided {
                reason: "\"><img src=x onerror=alert(1)>".to_owned(),
            },
            false,
        )
    };

    let html = render(&wording::of(&hostile, "https://macro.example"));

    assert!(!html.contains("<script>alert(1)"));
    assert!(!html.contains("<b>Lee"));
    assert!(!html.contains("<img src=x"));
    assert!(html.contains("&lt;script&gt;"));

    // Nor can it spell one of the template's own placeholders.
    let sneaky = MailMessage {
        packet_title: "{{ACTION}} {{NOTE}}".to_owned(),
        ..message(MailKind::Invitation, true)
    };
    let html = render(&wording::of(&sneaky, "https://macro.example"));
    assert!(!html.contains("{{"));
    assert_eq!(html.matches("Review and sign").count(), 1);
}

#[test]
fn a_display_name_cannot_add_a_header_or_an_address() {
    assert_eq!(
        display_name("Avery Lee via Macro"),
        "\"Avery Lee via Macro\""
    );

    // Quotes, angle brackets, and line breaks never reach the header as written.
    let hostile = display_name("Eve\" <eve@evil.example>\r\nBcc: x@evil.example");
    assert!(hostile.starts_with("=?UTF-8?B?"));
    assert!(!hostile.contains('<'));
    assert!(!hostile.contains('\n'));
    assert!(!hostile.contains('\r'));

    let accented = display_name("Zoë Müller via Macro");
    assert!(accented.starts_with("=?UTF-8?B?"));
    assert!(accented.split(' ').all(|word| word.len() <= 75));
}
