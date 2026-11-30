import type { ContractPacket } from '../../../generated/storage/types.gen';

/**
 * Where a signing packet stands: `draft` until sent, then `sent`,
 * `partially_signed` once some signers have signed and `signed` when all
 * have (or the sender marked it signed offline); or `declined` by a signer,
 * `voided` by the sender, or `expired` when its signing window closed first.
 */
export type PacketStatus =
  | 'draft'
  | 'sent'
  | 'partially_signed'
  | 'signed'
  | 'declined'
  | 'voided'
  | 'expired';

/** The packet fields its status is derived from. */
type StatusFields = Pick<
  ContractPacket,
  | 'recipients'
  | 'sentAt'
  | 'expiresAt'
  | 'expiredAt'
  | 'voidedAt'
  | 'statusOverride'
>;

/**
 * The packet's status at `now`. The server never stores it: this mirrors
 * `packet_status` in the backend's `contracts` crate and must stay in step
 * with it. Signer progress drives the status; a void, a manual override and
 * expiry take precedence in that order, so a later signature cannot revive a
 * packet someone closed.
 */
export function packetStatus(packet: StatusFields, now: Date): PacketStatus {
  if (packet.voidedAt) return 'voided';

  if (packet.statusOverride) return packet.statusOverride.status;

  if (!packet.sentAt) return 'draft';

  const signers = packet.recipients.filter(
    (recipient) => recipient.role === 'signer',
  );
  if (signers.some((signer) => signer.declinedAt)) return 'declined';

  const signedCount = signers.filter((signer) => signer.signedAt).length;
  if (signers.length > 0 && signedCount === signers.length) return 'signed';

  if (packet.expiredAt || isPastExpiry(packet, now)) return 'expired';

  if (signedCount > 0) return 'partially_signed';

  return 'sent';
}

/** Whether the signing window has closed, whether or not that was recorded. */
function isPastExpiry(packet: Pick<ContractPacket, 'expiresAt'>, now: Date) {
  if (!packet.expiresAt) return false;

  return Date.parse(packet.expiresAt) <= now.getTime();
}
