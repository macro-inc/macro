import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';

type Expiry = Pick<
  AccountManagerGrant,
  'status' | 'expiresAt' | 'idleExpiresAt' | 'claimedAt'
>;

/**
 * When active access stops working if nothing changes: its absolute expiry or
 * its idle deadline, whichever comes first. `undefined` unless active.
 */
export function accessEndsAt(grant: Expiry): string | undefined {
  if (grant.status !== 'active') return undefined;
  const deadlines = [grant.expiresAt, grant.idleExpiresAt].filter(
    (at): at is string => typeof at === 'string'
  );
  if (deadlines.length === 0) return undefined;
  return deadlines.reduce((earliest, at) =>
    new Date(at) < new Date(earliest) ? at : earliest
  );
}

/** Access the manager claimed that has lapsed, by date or by going unused. */
export function isLapsedAccess(grant: Expiry): boolean {
  return grant.status === 'expired' && Boolean(grant.claimedAt);
}

/** The managed person can renew active access, or access that lapsed. */
export function isRenewable(grant: Expiry): boolean {
  return grant.status === 'active' || isLapsedAccess(grant);
}
