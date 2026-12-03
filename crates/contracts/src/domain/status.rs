//! A packet's status. It is derived from the packet, never stored.

use chrono::{DateTime, Utc};

use super::models::{OverrideStatus, Packet, PacketStatus};

/// The packet's status at `now`. Signer progress drives it; a void, a manual
/// override, and expiry take precedence in that order, so a later signature
/// cannot silently revive a packet someone closed.
pub fn packet_status(packet: &Packet, now: DateTime<Utc>) -> PacketStatus {
    if packet.voided_at.is_some() {
        return PacketStatus::Voided;
    }

    if let Some(overridden) = &packet.status_override {
        return match overridden.status {
            OverrideStatus::Signed => PacketStatus::Signed,
        };
    }

    if packet.sent_at.is_none() {
        return PacketStatus::Draft;
    }

    if packet.signers().any(|signer| signer.declined_at.is_some()) {
        return PacketStatus::Declined;
    }

    let signer_count = packet.signers().count();
    let signed_count = packet
        .signers()
        .filter(|signer| signer.signed_at.is_some())
        .count();
    if signer_count > 0 && signed_count == signer_count {
        return PacketStatus::Signed;
    }

    if packet.expired_at.is_some() || is_past_expiry(packet, now) {
        return PacketStatus::Expired;
    }

    if signed_count > 0 {
        return PacketStatus::PartiallySigned;
    }

    PacketStatus::Sent
}

/// Whether the signing window has closed, whether or not that was recorded.
pub fn is_past_expiry(packet: &Packet, now: DateTime<Utc>) -> bool {
    packet
        .expires_at
        .is_some_and(|expires_at| expires_at <= now)
}

/// Whether recipients can still act on a packet with this status.
pub fn is_in_flight(status: PacketStatus) -> bool {
    matches!(status, PacketStatus::Sent | PacketStatus::PartiallySigned)
}
