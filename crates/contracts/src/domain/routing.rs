//! Who may sign a packet now.

use super::models::{Packet, Recipient, SigningOrder};

/// The signers who may sign now. A parallel packet invites every unsigned
/// signer; a sequential packet invites only the first unsigned signer, so a
/// later signer waits until everyone before them has signed.
pub fn signers_to_invite(packet: &Packet) -> Vec<&Recipient> {
    let waiting = packet.signers().filter(|signer| signer.signed_at.is_none());

    match packet.signing_order {
        SigningOrder::Parallel => waiting.collect(),
        SigningOrder::Sequential => waiting.take(1).collect(),
    }
}
