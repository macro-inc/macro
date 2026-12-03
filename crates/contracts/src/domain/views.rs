//! What of a packet each reader is shown.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::models::{AdoptedSignature, Packet, PacketOwner, Recipient, RecipientId};

/// A packet as a list shows it. Signature images are left out of lists so a
/// page of packets stays small; one packet read by its id has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractListedPacket)]
pub struct ListedPacket {
    /// The packet.
    #[serde(flatten)]
    pub packet: Packet,
    /// Whether drawn and uploaded signatures were left out.
    pub marks_elided: bool,
}

/// A packet for a list, without its signature images.
pub fn listed(mut packet: Packet) -> ListedPacket {
    let mut elided = false;
    for recipient in &mut packet.recipients {
        elided |= elide(&mut recipient.signature);
        elided |= elide(&mut recipient.initials);
    }
    ListedPacket {
        packet,
        marks_elided: elided,
    }
}

/// A packet with nothing left out.
pub fn whole(packet: Packet) -> ListedPacket {
    ListedPacket {
        packet,
        marks_elided: false,
    }
}

/// Empty an image mark, reporting whether there was one.
fn elide(mark: &mut Option<AdoptedSignature>) -> bool {
    match mark {
        Some(AdoptedSignature::Drawn { data_url } | AdoptedSignature::Image { data_url }) => {
            data_url.clear();
            true
        }
        Some(AdoptedSignature::Typed { .. }) | None => false,
    }
}

/// What a link opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractSessionMode)]
pub enum SessionMode {
    /// The recipient may sign or decline.
    Sign,
    /// The packet is complete and may be read and downloaded.
    View,
}

/// A packet as the holder of a link sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractSigningSession)]
pub struct SigningSession {
    /// What the link opens.
    pub mode: SessionMode,
    /// Who the link belongs to.
    pub recipient_id: RecipientId,
    /// The packet, with what this reader may not see left out.
    pub packet: Packet,
}

/// The packet as one of its signers sees it while signing: the documents,
/// the fields, and who else is on it by name. Other people's addresses, where
/// anyone acted from, the audit log, and the sender's own filing are left out.
pub fn for_signer(packet: &Packet, recipient: RecipientId) -> Packet {
    let recipients = packet
        .recipients
        .iter()
        .map(|each| {
            if each.id == recipient {
                Recipient {
                    user_agent: None,
                    ip_address: None,
                    ..each.clone()
                }
            } else {
                Recipient {
                    id: each.id,
                    name: each.name.clone(),
                    email: String::new(),
                    role: each.role,
                    is_sender: each.is_sender,
                    access: None,
                    viewed_at: None,
                    disclosure_accepted_at: None,
                    signed_at: each.signed_at,
                    declined_at: None,
                    decline_reason: None,
                    signature: each.signature.clone(),
                    initials: each.initials.clone(),
                    user_agent: None,
                    ip_address: None,
                }
            }
        })
        .collect();

    Packet {
        owner: PacketOwner {
            id: String::new(),
            name: packet.owner.name.clone(),
        },
        recipients,
        database_ids: Vec::new(),
        company: None,
        events: Vec::new(),
        merged: Vec::new(),
        ..packet.clone()
    }
}

/// A completed packet as each of its parties may read it: everything the
/// Certificate of Completion states, without the sender's own filing.
pub fn for_party(packet: &Packet) -> Packet {
    Packet {
        owner: PacketOwner {
            id: String::new(),
            name: packet.owner.name.clone(),
        },
        database_ids: Vec::new(),
        company: None,
        merged: Vec::new(),
        ..packet.clone()
    }
}

#[cfg(test)]
mod test;
