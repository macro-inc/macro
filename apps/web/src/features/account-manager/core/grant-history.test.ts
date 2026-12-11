import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AccountManagerGrantEvent } from '@service-storage/generated/schemas/accountManagerGrantEvent';
import { describe, expect, it } from 'vitest';
import { activeManagerGrant, grantEndedBy, pastGrants } from './grant-history';

const MANAGER = 'macro|agent@example.com';
const OTHER_MANAGER = 'macro|helper@example.com';
const MANAGED = 'macro|person@example.com';

function grant(
  id: string,
  status: AccountManagerGrant['status']
): AccountManagerGrant {
  return {
    id,
    managedUserId: MANAGED,
    managerUserId: MANAGER,
    requestedBy: 'manager',
    status,
    createdAt: '2026-12-01T10:00:00Z',
    scopes: ['documents'],
  };
}

describe('pastGrants', () => {
  it('keeps one entry per ended grant, named by its latest event, across pages', () => {
    // Newest first, as the history serves them; the second page holds the
    // older events of grant `a`, which already ended on the first page.
    const firstPage: AccountManagerGrantEvent[] = [
      {
        grantId: 'a',
        kind: 'revoked',
        managerUserId: MANAGER,
        actorRole: 'managed',
        actorCredential: 'session',
        occurredAt: '2026-12-09T12:00:00Z',
      },
      {
        grantId: 'b',
        kind: 'expired',
        managerUserId: OTHER_MANAGER,
        actorRole: null,
        actorCredential: 'system',
        occurredAt: '2026-12-08T12:00:00Z',
      },
    ];
    const secondPage: AccountManagerGrantEvent[] = [
      {
        grantId: 'a',
        kind: 'claimed',
        managerUserId: MANAGER,
        actorRole: 'manager',
        actorCredential: 'user_api_key',
        occurredAt: '2026-12-02T12:00:00Z',
      },
      {
        grantId: 'a',
        kind: 'requested',
        managerUserId: MANAGER,
        actorRole: 'manager',
        actorCredential: 'user_api_key',
        occurredAt: '2026-12-01T12:00:00Z',
      },
    ];

    const past = pastGrants([...firstPage, ...secondPage], []);

    expect(past.map((entry) => [entry.grantId, entry.ending.kind])).toEqual([
      ['a', 'revoked'],
      ['b', 'expired'],
    ]);
    expect(past.map((entry) => entry.managerUserId)).toEqual([
      MANAGER,
      OTHER_MANAGER,
    ]);
  });

  it('leaves out current grants and requests that have not ended', () => {
    const events: AccountManagerGrantEvent[] = [
      {
        grantId: 'current',
        kind: 'claimed',
        managerUserId: MANAGER,
        actorRole: 'manager',
        actorCredential: 'user_api_key',
        occurredAt: '2026-12-09T12:00:00Z',
      },
      {
        grantId: 'pending',
        kind: 'requested',
        managerUserId: MANAGER,
        actorRole: 'manager',
        actorCredential: 'user_api_key',
        occurredAt: '2026-12-08T12:00:00Z',
      },
      {
        grantId: 'old',
        kind: 'replaced',
        managerUserId: MANAGER,
        actorRole: null,
        actorCredential: 'system',
        relatedGrantId: 'current',
        occurredAt: '2026-12-07T12:00:00Z',
      },
    ];

    const past = pastGrants(events, [grant('current', 'active')]);

    expect(past.map((entry) => entry.grantId)).toEqual(['old']);
  });

  it('finds the manager on an older event when the ending one lost it', () => {
    const events: AccountManagerGrantEvent[] = [
      {
        grantId: 'a',
        kind: 'revoked',
        managerUserId: null,
        actorRole: 'manager',
        actorCredential: 'user_api_key',
        occurredAt: '2026-12-09T12:00:00Z',
      },
      {
        grantId: 'a',
        kind: 'approved',
        managerUserId: MANAGER,
        actorRole: 'managed',
        actorCredential: 'session',
        occurredAt: '2026-12-01T12:00:00Z',
      },
    ];

    expect(pastGrants(events, [])[0]?.managerUserId).toBe(MANAGER);
  });
});

describe('grantEndedBy', () => {
  it('reads the side that acted, and a system change as automatic', () => {
    const base: AccountManagerGrantEvent = {
      grantId: 'a',
      kind: 'revoked',
      actorCredential: 'session',
      occurredAt: '2026-12-09T12:00:00Z',
    };

    expect(grantEndedBy({ ...base, actorRole: 'managed' })).toBe('you');
    expect(grantEndedBy({ ...base, actorRole: 'manager' })).toBe('agent');
    expect(
      grantEndedBy({ ...base, actorRole: null, actorCredential: 'system' })
    ).toBe('automatically');
    expect(
      grantEndedBy({ ...base, actorRole: null, actorCredential: 'internal' })
    ).toBe('other');
  });
});

describe('activeManagerGrant', () => {
  it('is the active grant, never an approved one whose token is unclaimed', () => {
    expect(activeManagerGrant([grant('approved', 'approved')])).toBeUndefined();
    expect(
      activeManagerGrant([
        grant('approved', 'approved'),
        grant('active', 'active'),
      ])?.id
    ).toBe('active');
    expect(activeManagerGrant(undefined)).toBeUndefined();
  });
});
