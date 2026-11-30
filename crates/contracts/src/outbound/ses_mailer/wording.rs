//! What each message says.

use crate::domain::ports::{MailKind, MailMessage};

/// A button a message carries.
pub(super) struct Action {
    /// Where it leads.
    pub(super) url: String,
    /// What it says.
    pub(super) label: String,
}

/// The words of one message.
pub(super) struct Words {
    /// The subject line.
    pub(super) subject: String,
    /// The heading inside the message.
    pub(super) heading: String,
    /// The body, one entry per paragraph.
    pub(super) paragraphs: Vec<String>,
    /// The button, if the message has one.
    pub(super) action: Option<Action>,
    /// The small print under the button.
    pub(super) note: String,
}

/// What recipients are told about replying.
const REPLY_NOTE: &str = "Questions about this document? Reply to this email to reach the sender.";
/// What a recipient with a signing link is told about it.
const LINK_NOTE: &str =
    "This link is yours alone. Don't forward this email: anyone with the link can sign as you.";

/// The words of `message`, with links into the web app at `app_origin`.
pub(super) fn of(message: &MailMessage, app_origin: &str) -> Words {
    let title = &message.packet_title;
    let sender = &message.sender_name;
    let link = message
        .link
        .as_ref()
        // The secret rides in the fragment, which a browser never sends to
        // a server, so it reaches no access log on its way to the page.
        .map(|secret| format!("{app_origin}/app/sign#{}", secret.expose()));
    let workspace = format!("{app_origin}/app/contracts");
    let signing = |label: &str| {
        link.clone().map(|url| Action {
            url,
            label: label.to_owned(),
        })
    };

    match &message.kind {
        MailKind::Invitation => Words {
            subject: format!("{sender} sent you \"{title}\" to sign"),
            heading: format!("{sender} sent you a document to sign"),
            paragraphs: vec![format!(
                "{sender} ({}) is asking you to review and sign \"{title}\".",
                message.sender_email
            )],
            action: signing("Review and sign"),
            note: LINK_NOTE.to_owned(),
        },
        MailKind::Revised => Words {
            subject: format!("{sender} updated \"{title}\": please sign the new version"),
            heading: "The documents were updated".to_owned(),
            paragraphs: vec![
                format!("{sender} changed the documents in \"{title}\"."),
                "Earlier signing links no longer work, and any signature already given was cleared. Please review and sign the new version.".to_owned(),
            ],
            action: signing("Review and sign"),
            note: LINK_NOTE.to_owned(),
        },
        MailKind::Reminder => Words {
            subject: format!("Reminder: \"{title}\" is waiting for your signature"),
            heading: "A document is waiting for your signature".to_owned(),
            paragraphs: vec![format!(
                "{sender} is still waiting for you to sign \"{title}\"."
            )],
            action: signing("Review and sign"),
            note: LINK_NOTE.to_owned(),
        },
        MailKind::Completed => Words {
            subject: format!("\"{title}\" is complete"),
            heading: "Everyone has signed".to_owned(),
            paragraphs: vec![format!(
                "Every signer has signed \"{title}\". You can read the signed documents and download a copy with its Certificate of Completion."
            )],
            action: signing("View the signed documents"),
            note: "The link works for 90 days. Download a copy to keep.".to_owned(),
        },
        MailKind::CompletedForSender => Words {
            subject: format!("\"{title}\" is complete"),
            heading: "Everyone has signed".to_owned(),
            paragraphs: vec![format!(
                "Every signer has signed \"{title}\". Each recipient was sent a link to the signed documents."
            )],
            action: Some(Action {
                url: workspace,
                label: "Open Contracts".to_owned(),
            }),
            note: String::new(),
        },
        MailKind::Declined { by, reason } => Words {
            subject: format!("{by} declined to sign \"{title}\""),
            heading: format!("{by} declined to sign"),
            paragraphs: {
                let mut paragraphs = vec![format!(
                    "{by} declined to sign \"{title}\". No one else can sign it now."
                )];
                if !reason.is_empty() {
                    paragraphs.push(format!("Their reason: {reason}"));
                }
                paragraphs
            },
            action: Some(Action {
                url: workspace,
                label: "Open Contracts".to_owned(),
            }),
            note: String::new(),
        },
        MailKind::Voided { reason } => Words {
            subject: format!("{sender} withdrew \"{title}\""),
            heading: "This document was withdrawn".to_owned(),
            paragraphs: {
                let mut paragraphs = vec![format!(
                    "{sender} withdrew \"{title}\". It can no longer be signed, and its signing links no longer work."
                )];
                if !reason.is_empty() {
                    paragraphs.push(format!("Their reason: {reason}"));
                }
                paragraphs
            },
            action: None,
            note: REPLY_NOTE.to_owned(),
        },
        MailKind::YourTurn => Words {
            subject: format!("It is your turn to sign \"{title}\""),
            heading: "It is your turn to sign".to_owned(),
            paragraphs: vec![format!(
                "Everyone before you has signed \"{title}\". Open Contracts to add your signature."
            )],
            action: Some(Action {
                url: workspace,
                label: "Open Contracts".to_owned(),
            }),
            note: String::new(),
        },
        MailKind::Superseded => Words {
            subject: format!("{sender} withdrew \"{title}\""),
            heading: "This document was withdrawn".to_owned(),
            paragraphs: vec![format!(
                "{sender} combined \"{title}\" with another packet. Its signing links no longer work, and any signature already given on it was discarded. If your signature is still needed, you will get a new request."
            )],
            action: None,
            note: REPLY_NOTE.to_owned(),
        },
        MailKind::Expired => Words {
            subject: format!("\"{title}\" expired before everyone signed"),
            heading: "The signing window closed".to_owned(),
            paragraphs: vec![format!(
                "\"{title}\" expired before every signer signed. Its signing links no longer work. To finish it, send a new packet."
            )],
            action: Some(Action {
                url: workspace,
                label: "Open Contracts".to_owned(),
            }),
            note: String::new(),
        },
    }
}
