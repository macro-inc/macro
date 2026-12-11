import { emailToId } from '@core/user';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';

/** The id the account of an address invited from a picker will have:
 * signup lowercases the address. */
export function inviteeId(email: string): string {
  return emailToId(email.toLowerCase());
}

/** Whether a send reached the invited address, whatever its letter case. */
export function reachedInvitee(
  userIds: readonly string[],
  email: string
): boolean {
  const invitee = inviteeId(email);
  return userIds.some((id) => id.toLowerCase() === invitee);
}

/** `refs` with the invited address added, or undefined when they already
 * name it in any letter case. */
export function withInvitee(
  refs: readonly EntityReference[],
  email: string
): EntityReference[] | undefined {
  const named = reachedInvitee(
    refs.map((ref) => ref.entity_id),
    email
  );
  if (named) return undefined;
  return [...refs, { entity_id: inviteeId(email), entity_type: 'USER' }];
}
