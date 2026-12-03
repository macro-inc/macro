//! What a packet change owes its people: signing secrets and mail.
//!
//! The lifecycle only changes the packet. Comparing the packet before and
//! after a change says who must now be written to, so every path that
//! changes a packet (a route, the worker, an agent tool) owes the same mail.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::lifecycle;
use super::models::{EventId, EventType, Packet, Recipient, RecipientRole};
use super::ports::{Change, MailKind, MailMessage, NewToken, SigningSecret, TokenGrant};

/// Days a link to a completed packet keeps working.
const VIEW_LINK_DAYS: i64 = 90;

/// The address a Macro user id is built on.
pub fn owner_email(owner_id: &str) -> String {
    MacroUserIdStr::parse_from_str(owner_id)
        .map(|id| id.email_str().to_owned())
        .unwrap_or_else(|_| owner_id.to_owned())
}

/// The stored change for a packet that went from `before` to `after`:
/// the packet, the secrets to store, and the mail to queue.
pub fn change_owed(before: Option<&Packet>, after: Packet, now: DateTime<Utc>) -> Change {
    let mut owed = Owed {
        after: &after,
        tokens: Vec::new(),
        mail: Vec::new(),
    };

    let new_events = new_events(before, &after);
    let revised = new_events.iter().any(|kind| {
        matches!(
            kind,
            EventType::DocumentsReplaced | EventType::PacketsMerged
        )
    });
    let reminded = new_events.contains(&EventType::ReminderSent);

    for recipient in &after.recipients {
        let Some(access) = &recipient.access else {
            continue;
        };
        let had = before
            .and_then(|packet| packet.recipient(recipient.id))
            .and_then(|earlier| earlier.access.as_ref())
            .map(|earlier| earlier.token_id);
        let newly_invited = had != Some(access.token_id);

        // The sender signs from inside Macro and needs no link by mail. When
        // their turn comes later, after someone else signed, they are told.
        if recipient.is_sender {
            let already_sent = before.is_some_and(|packet| packet.sent_at.is_some());
            if newly_invited && already_sent && !revised {
                owed.write_to_sender(MailKind::YourTurn);
            }
            continue;
        }

        let kind = match (newly_invited, revised, reminded) {
            (true, true, _) => MailKind::Revised,
            (true, false, _) => MailKind::Invitation,
            (false, _, true) => MailKind::Reminder,
            (false, _, false) => continue,
        };
        let grant = TokenGrant::Sign {
            access: access.token_id,
        };
        owed.write_with_link(recipient, kind, grant);
    }

    let was_complete = before.is_some_and(|packet| packet.completed_at.is_some());
    // A packet marked signed offline was not signed here; nobody is told it was.
    if after.completed_at.is_some() && !was_complete && after.status_override.is_none() {
        let grant = TokenGrant::View {
            expires_at: now + Duration::days(VIEW_LINK_DAYS),
        };
        for recipient in after.recipients.iter().filter(|each| !each.is_sender) {
            owed.write_with_link(recipient, MailKind::Completed, grant);
        }
        owed.write_to_sender(MailKind::CompletedForSender);
    }

    for recipient in &after.recipients {
        let declined_before = before
            .and_then(|packet| packet.recipient(recipient.id))
            .is_some_and(|earlier| earlier.declined_at.is_some());
        if recipient.declined_at.is_some() && !declined_before {
            owed.write_to_sender(MailKind::Declined {
                by: recipient.name.clone(),
                reason: recipient.decline_reason.clone().unwrap_or_default(),
            });
        }
    }

    let was_voided = before.is_some_and(|packet| packet.voided_at.is_some());
    if after.voided_at.is_some() && !was_voided {
        let reason = after.void_reason.clone().unwrap_or_default();
        // Only people who were already asked to sign, or had signed, hear of it.
        let reached = before
            .into_iter()
            .flat_map(|packet| packet.recipients.iter())
            .filter(|earlier| !earlier.is_sender)
            .filter(|earlier| earlier.access.is_some() || earlier.signed_at.is_some());
        for earlier in reached {
            let mut message = owed.message(
                MailKind::Voided {
                    reason: reason.clone(),
                },
                &earlier.name,
                &earlier.email,
                None,
            );
            message.recipient_id = Some(earlier.id);
            owed.mail.push(message);
        }
    }

    let was_expired = before.is_some_and(|packet| packet.expired_at.is_some());
    if after.expired_at.is_some() && !was_expired {
        owed.write_to_sender(MailKind::Expired);
    }

    let Owed { tokens, mail, .. } = owed;
    let due_at = lifecycle::next_due_at(&after, now);
    Change {
        packet: after,
        tokens,
        mail,
        due_at,
    }
}

/// The stored change for `source` folded into `into`, giving `merged`. As
/// [`change_owed`], and the people the source had already asked to sign, or
/// who had signed it, are told it was withdrawn unless the merged packet now
/// asks them itself: their links stop working when the source is removed.
pub fn merge_owed(into: &Packet, source: &Packet, merged: Packet, now: DateTime<Utc>) -> Change {
    let mut change = change_owed(Some(into), merged, now);

    let asked_again: HashSet<String> = change
        .mail
        .iter()
        .filter(|message| message.link.is_some())
        .map(|message| message.to_email.to_lowercase())
        .collect();
    let stranded = source
        .recipients
        .iter()
        .filter(|recipient| !recipient.is_sender)
        .filter(|recipient| recipient.access.is_some() || recipient.signed_at.is_some())
        .filter(|recipient| !asked_again.contains(&recipient.email.to_lowercase()));
    for recipient in stranded {
        change.mail.push(MailMessage {
            kind: MailKind::Superseded,
            to_name: recipient.name.clone(),
            to_email: recipient.email.clone(),
            packet_title: source.title.clone(),
            sender_name: source.owner.name.clone(),
            sender_email: owner_email(&source.owner.id),
            link: None,
            recipient_id: None,
        });
    }
    change
}

/// How many messages a change would send to people other than the sender,
/// for the sender's mail allowance.
pub fn outside_mail(change: &Change) -> u32 {
    let sender = owner_email(&change.packet.owner.id);
    let count = change
        .mail
        .iter()
        .filter(|message| message.to_email != sender)
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// A secret for a recipient who already has signing access, such as the link
/// a sender copies. `None` when it is not the recipient's turn.
pub fn link_for(packet: &Packet, recipient: &Recipient) -> Option<(SigningSecret, NewToken)> {
    let access = recipient.access.as_ref()?;
    if recipient.role != RecipientRole::Signer || packet.recipient(recipient.id).is_none() {
        return None;
    }
    let secret = SigningSecret::generate();
    let token = NewToken {
        hash: secret.hash(),
        recipient: recipient.id,
        grant: TokenGrant::Sign {
            access: access.token_id,
        },
    };
    Some((secret, token))
}

/// The kinds of the events `after` has that `before` did not.
fn new_events(before: Option<&Packet>, after: &Packet) -> Vec<EventType> {
    let known: HashSet<EventId> = before
        .into_iter()
        .flat_map(|packet| packet.events.iter())
        .map(|event| event.id)
        .collect();
    after
        .events
        .iter()
        .filter(|event| !known.contains(&event.id))
        .map(|event| event.kind)
        .collect()
}

/// The secrets and mail gathered for one change.
struct Owed<'a> {
    after: &'a Packet,
    tokens: Vec<NewToken>,
    mail: Vec<MailMessage>,
}

impl Owed<'_> {
    fn message(
        &self,
        kind: MailKind,
        to_name: &str,
        to_email: &str,
        link: Option<SigningSecret>,
    ) -> MailMessage {
        MailMessage {
            kind,
            to_name: to_name.to_owned(),
            to_email: to_email.to_owned(),
            packet_title: self.after.title.clone(),
            sender_name: self.after.owner.name.clone(),
            sender_email: owner_email(&self.after.owner.id),
            link,
            recipient_id: None,
        }
    }

    fn write_with_link(&mut self, recipient: &Recipient, kind: MailKind, grant: TokenGrant) {
        let secret = SigningSecret::generate();
        self.tokens.push(NewToken {
            hash: secret.hash(),
            recipient: recipient.id,
            grant,
        });
        let mut message = self.message(kind, &recipient.name, &recipient.email, Some(secret));
        message.recipient_id = Some(recipient.id);
        self.mail.push(message);
    }

    fn write_to_sender(&mut self, kind: MailKind) {
        let owner = &self.after.owner;
        let message = self.message(kind, &owner.name, &owner_email(&owner.id), None);
        self.mail.push(message);
    }
}

#[cfg(test)]
mod test;
