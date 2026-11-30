//! Reminders to pending signers, and when the scheduler is next needed.

use chrono::{DateTime, Utc};

use super::{SYSTEM_ACTOR, add_days, expiry_is_unrecorded, new_event};
use crate::domain::models::{EventType, Packet, PacketError};
use crate::domain::routing::signers_to_invite;
use crate::domain::status::{is_in_flight, packet_status};

#[cfg(test)]
mod test;

/// Nudge every signer whose turn it is, on behalf of `actor`.
pub fn remind_pending(
    packet: &Packet,
    actor: &str,
    now: DateTime<Utc>,
) -> Result<Packet, PacketError> {
    if !is_in_flight(packet_status(packet, now)) {
        return Err(PacketError::NotInFlight);
    }

    let mut reminded = packet.clone();
    reminded.last_reminder_at = Some(now);
    for signer in signers_to_invite(packet) {
        reminded.events.push(new_event(
            EventType::ReminderSent,
            now,
            actor,
            Some(signer.id),
            None,
        ));
    }
    Ok(reminded)
}

/// Remind the pending signers, as the system, when the packet's cadence says
/// a reminder is due. `None` when no reminder is due.
pub fn remind_if_due(packet: &Packet, now: DateTime<Utc>) -> Option<Packet> {
    let due = next_reminder_at(packet, now)?;
    if due > now {
        return None;
    }
    remind_pending(packet, SYSTEM_ACTOR, now).ok()
}

/// When the next automatic reminder is due: the packet's cadence after the
/// latest moment a pending signer was contacted. `None` when the packet sends
/// no reminders or is not out for signature.
pub fn next_reminder_at(packet: &Packet, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if !is_in_flight(packet_status(packet, now)) {
        return None;
    }
    let reminder_days = packet.reminder_days?;
    let sent_at = packet.sent_at?;

    let invited_at = signers_to_invite(packet)
        .into_iter()
        .filter_map(|signer| signer.access.as_ref())
        .map(|access| access.issued_at);
    let latest_contact = invited_at
        .chain(packet.last_reminder_at)
        .fold(sent_at, DateTime::max);

    add_days(latest_contact, reminder_days)
}

/// When the scheduler must look at this packet next: the earlier of its
/// expiry and its next reminder while it is out for signature, else `None`.
/// An expiry that has passed without being recorded is still owed, so it is
/// returned even though it is in the past.
pub fn next_due_at(packet: &Packet, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if expiry_is_unrecorded(packet, now) {
        return packet.expires_at;
    }
    if !is_in_flight(packet_status(packet, now)) {
        return None;
    }

    let reminder_at = next_reminder_at(packet, now);
    [packet.expires_at, reminder_at].into_iter().flatten().min()
}
