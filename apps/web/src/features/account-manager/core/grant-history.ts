import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AccountManagerGrantEvent } from '@service-storage/generated/schemas/accountManagerGrantEvent';

/** The event kinds that end a grant for good. */
const ENDING_KINDS = ['revoked', 'declined', 'expired', 'replaced'] as const;

type EndingKind = (typeof ENDING_KINDS)[number];

/** A grant event that ended its grant. */
export type EndingEvent = AccountManagerGrantEvent & { kind: EndingKind };

function isEnding(event: AccountManagerGrantEvent): event is EndingEvent {
  return ENDING_KINDS.some((kind) => kind === event.kind);
}

/** A grant that no longer gives access, and the event that ended it. */
export type PastGrant = {
  grantId: string;
  /** `null` once the agent account is deleted. */
  managerUserId: string | null;
  ending: EndingEvent;
};

/** Who ended a grant, as the viewer reads it. */
export type GrantEndedBy = 'you' | 'agent' | 'automatically' | 'other';

/**
 * Turns the history's events (newest first, across every loaded page) into
 * one entry per grant that has ended, newest first. Grants in `current` still
 * give access, and a grant whose newest event doesn't end it (a request still
 * pending) isn't past yet, so both are left out.
 */
export function pastGrants(
  events: readonly AccountManagerGrantEvent[],
  current: readonly AccountManagerGrant[]
): PastGrant[] {
  const currentIds = new Set(current.map((grant) => grant.id));
  const seen = new Set<string>();
  const past: PastGrant[] = [];

  for (const event of events) {
    if (seen.has(event.grantId)) continue;
    seen.add(event.grantId);

    // Events come newest first, so the first one seen is the grant's latest.
    if (currentIds.has(event.grantId) || !isEnding(event)) continue;

    past.push({
      grantId: event.grantId,
      managerUserId: managerOf(events, event.grantId),
      ending: event,
    });
  }

  return past;
}

/** The manager named on any of the grant's events. */
function managerOf(
  events: readonly AccountManagerGrantEvent[],
  grantId: string
): string | null {
  const named = events.find(
    (event) => event.grantId === grantId && event.managerUserId
  );
  return named?.managerUserId ?? null;
}

export function grantEndedBy(event: AccountManagerGrantEvent): GrantEndedBy {
  if (event.actorRole === 'managed') return 'you';
  if (event.actorRole === 'manager') return 'agent';
  if (event.actorCredential === 'system') return 'automatically';
  return 'other';
}

/** The grant through which an agent is acting as the viewer right now. */
export function activeManagerGrant(
  grants: readonly AccountManagerGrant[] | undefined
): AccountManagerGrant | undefined {
  return grants?.find((grant) => grant.status === 'active');
}
