import type { ArtifactCredential } from '@service-storage/artifacts';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { RequestLimiter } from './limiter';
import {
  createArtifactSessionForTest,
  LINK_ONLY,
  type SessionDeps,
} from './session';

const credential = (
  overrides: Partial<ArtifactCredential> = {}
): ArtifactCredential => ({
  token: 't1',
  expiresAt: new Date(100_000).toISOString(),
  scope: 'use',
  level: 'use',
  consent: null,
  ...overrides,
});

function session(deps: Partial<SessionDeps> = {}) {
  let now = 0;
  const all: SessionDeps = {
    fetchCredential: vi.fn(async () => credential()),
    grantConsent: vi.fn(async (_id: string, apps: readonly string[]) => ({
      apps: [...apps],
    })),
    confirmConsent: vi.fn(async () => true),
    now: () => now,
    ...deps,
  };
  const created = createRoot(() =>
    createArtifactSessionForTest('artifact', all)
  );
  return { created, deps: all, advance: (ms: number) => (now += ms) };
}

describe('artifact session', () => {
  it('reuses a credential until most of its life has passed', async () => {
    const { created, deps, advance } = session();
    await created.credential();
    advance(50_000);
    await created.credential();
    expect(deps.fetchCredential).toHaveBeenCalledTimes(1);
    advance(20_000);
    await created.credential();
    expect(deps.fetchCredential).toHaveBeenCalledTimes(2);
    expect(created.level()).toBe('use');
  });

  it('shares one request among callers', async () => {
    const { created, deps } = session();
    await Promise.all([created.credential(), created.credential()]);
    expect(deps.fetchCredential).toHaveBeenCalledTimes(1);
  });

  it('asks a page host at once and records Allow on the server', async () => {
    const { created, deps } = session();
    expect(await created.ensureConsent('page')).toBe(true);
    expect(deps.confirmConsent).toHaveBeenCalledOnce();
    expect(deps.grantConsent).toHaveBeenCalledWith('artifact', []);
    expect(created.consent()).toBe('granted');
    expect(await created.ensureConsent('page')).toBe(true);
    expect(deps.confirmConsent).toHaveBeenCalledOnce();
  });

  it('never asks again once the server holds consent', async () => {
    const { created, deps } = session({
      fetchCredential: vi.fn(async () =>
        credential({
          consent: { grantedAt: '2026-12-01T00:00:00Z', apps: [] },
        })
      ),
    });
    expect(await created.ensureConsent('page')).toBe(true);
    expect(deps.confirmConsent).not.toHaveBeenCalled();
  });

  it('lets an embed wait for Review, and Not now stays until reviewed', async () => {
    const confirmConsent = vi
      .fn<SessionDeps['confirmConsent']>()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);
    const { created } = session({ confirmConsent });
    const waiting = created.ensureConsent('embed');
    await vi.waitFor(() => expect(created.consent()).toBe('pending'));
    expect(confirmConsent).not.toHaveBeenCalled();

    await created.review();
    expect(await waiting).toBe(false);
    expect(created.consent()).toBe('declined');
    expect(await created.ensureConsent('page')).toBe(false);

    expect(await created.review()).toBe(true);
    expect(created.consent()).toBe('granted');
  });
});

describe('connected apps a page uses as the viewer', () => {
  it('asks again only for an app a new version adds, and never for one it does not name', async () => {
    const { created, deps } = session({
      fetchCredential: vi.fn(async () =>
        credential({
          consent: { grantedAt: '2026-12-01T00:00:00Z', apps: ['stripe'] },
        })
      ),
    });
    created.declareApps(['stripe', 'linear']);

    expect(await created.ensureConsent('page', 'stripe')).toBe(true);
    expect(deps.confirmConsent).not.toHaveBeenCalled();

    expect(await created.ensureConsent('page', 'linear')).toBe(true);
    expect(deps.confirmConsent).toHaveBeenCalledWith(['linear'], true);
    expect(deps.grantConsent).toHaveBeenCalledWith('artifact', [
      'stripe',
      'linear',
    ]);

    expect(await created.ensureConsent('page', 'gmail')).toBe(false);
    expect(deps.confirmConsent).toHaveBeenCalledOnce();
  });

  it('keeps the page’s consent when the person declines a new app', async () => {
    const { created } = session({
      fetchCredential: vi.fn(async () =>
        credential({ consent: { grantedAt: '2026-12-01T00:00:00Z', apps: [] } })
      ),
      confirmConsent: vi.fn(async () => false),
    });
    created.declareApps(['linear']);

    expect(await created.ensureConsent('page', 'linear')).toBe(false);
    expect(created.consent()).toBe('granted');
    expect(await created.ensureConsent('page')).toBe(true);
  });
});

describe('a person outside the owner’s organization whom only the link lets in', () => {
  it('gets no credential and is marked link-only, for the visitor’s view', async () => {
    const { created } = session({
      fetchCredential: vi.fn(async (): Promise<typeof LINK_ONLY> => LINK_ONLY),
    });
    await expect(created.credential()).rejects.toThrow();
    expect(created.linkOnly()).toBe(true);
    expect(created.level()).toBeUndefined();
  });
});

describe('RequestLimiter', () => {
  it('allows a burst, then refills over time, per key', () => {
    let now = 0;
    const limiter = new RequestLimiter(
      { capacity: 2, perSecond: 1 },
      () => now
    );
    expect(limiter.take('a')).toBe(true);
    expect(limiter.take('a')).toBe(true);
    expect(limiter.take('a')).toBe(false);
    expect(limiter.take('b')).toBe(true);
    now += 1_000;
    expect(limiter.take('a')).toBe(true);
    expect(limiter.take('a')).toBe(false);
  });
});
