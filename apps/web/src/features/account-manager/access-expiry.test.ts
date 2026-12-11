import { describe, expect, it } from 'vitest';
import { accessEndsAt, isLapsedAccess, isRenewable } from './access-expiry';

const active = {
  status: 'active' as const,
  expiresAt: '2027-01-09T00:00:00Z',
  idleExpiresAt: '2026-12-17T00:00:00Z',
  claimedAt: '2026-12-10T00:00:00Z',
};

describe('accessEndsAt', () => {
  it('is the earlier of the absolute expiry and the idle deadline', () => {
    expect(accessEndsAt(active)).toBe('2026-12-17T00:00:00Z');
    expect(
      accessEndsAt({ ...active, idleExpiresAt: '2027-02-01T00:00:00Z' })
    ).toBe('2027-01-09T00:00:00Z');
  });

  it('is undefined for anything but active access', () => {
    expect(accessEndsAt({ ...active, status: 'approved' })).toBeUndefined();
    expect(accessEndsAt({ ...active, status: 'expired' })).toBeUndefined();
  });
});

describe('isRenewable', () => {
  it('covers active access and claimed access that lapsed', () => {
    expect(isRenewable(active)).toBe(true);
    expect(isRenewable({ ...active, status: 'expired' })).toBe(true);
    expect(isLapsedAccess({ ...active, status: 'expired' })).toBe(true);
  });

  it('excludes a lapsed request or approval nobody claimed', () => {
    const unclaimed = {
      ...active,
      status: 'expired' as const,
      claimedAt: null,
    };
    expect(isRenewable(unclaimed)).toBe(false);
    expect(isLapsedAccess(unclaimed)).toBe(false);
    expect(isRenewable({ ...active, status: 'revoked' })).toBe(false);
  });
});
