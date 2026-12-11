import { expect, it, vi } from 'vitest';
import {
  authorityClearedStorage,
  createAuthorityObserver,
  StaleCacheAuthorityError,
} from './authority';

it('does not let a tagged read undo the first proof or account witness', () => {
  const owner = createAuthorityObserver('profile');
  const initial = {
    identity: 'profile',
    account: null,
    generation: crypto.randomUUID(),
    policy: null,
    ready: false,
  };
  owner.observe(initial);
  const version = owner.version();
  const bound = { ...initial, account: 'viewer' };
  owner.observe(bound);
  expect(() => owner.observe(initial, version)).toThrow(
    StaleCacheAuthorityError
  );
  const ready = { ...bound, policy: 'none', ready: true };
  const beforeProof = owner.version();
  owner.observe(ready);
  expect(() => owner.observe(bound, beforeProof)).toThrow(
    StaleCacheAuthorityError
  );
  expect(owner.snapshot()).toEqual(ready);
  expect(owner.observe(ready, beforeProof)).toEqual(ready);
});

it('announces storage clear on allowed-to-allowed visibility-revision advances without clearing zero baselines', () => {
  const team = '00000000-0000-4000-8000-000000000001';
  const observer = createAuthorityObserver('profile');
  const cleared = vi.fn();
  observer.onStorageCleared(cleared);

  const legacyReady = {
    identity: 'profile',
    account: 'viewer',
    generation: crypto.randomUUID(),
    policy: `${team}:allowed`,
    ready: true,
  };
  observer.observe(legacyReady);
  expect(cleared).not.toHaveBeenCalled();

  // Adopting baseline revision 0 on the existing generation preserves storage.
  const baselineZero = { ...legacyReady, visibilityRevision: 0 };
  expect(authorityClearedStorage(legacyReady, baselineZero)).toBe(false);
  observer.observe(baselineZero);
  expect(cleared).not.toHaveBeenCalled();

  // Advancing 0 -> 1 on the same team rotates generation and announces storage reset.
  const advanced = {
    ...baselineZero,
    generation: crypto.randomUUID(),
    visibilityRevision: 1,
  };
  expect(authorityClearedStorage(baselineZero, advanced)).toBe(true);
  observer.observe(advanced);
  expect(cleared).toHaveBeenCalledTimes(1);

  // Upgrading a legacy ready snapshot directly into a nonzero revision also announces storage reset.
  const upgradedNonzero = {
    ...legacyReady,
    generation: crypto.randomUUID(),
    visibilityRevision: 2,
  };
  expect(authorityClearedStorage(legacyReady, upgradedNonzero)).toBe(true);
});

it('accepts current replies that enrich visibilityRevision after a stripped native broadcast', () => {
  const team = '00000000-0000-4000-8000-000000000001';
  const observer = createAuthorityObserver('profile');
  const cleared = vi.fn();
  observer.onStorageCleared(cleared);

  const initial = {
    identity: 'profile',
    account: 'viewer',
    generation: crypto.randomUUID(),
    policy: `${team}:allowed`,
    ready: true,
  };
  observer.observe(initial);
  const versionBeforeBootProof = observer.version();

  // Native broadcast event omits visibilityRevision for rolled-back OTA bundles.
  observer.reset();
  observer.observe(initial);
  const bootReply = { ...initial, visibilityRevision: 0 };
  expect(
    observer.observe(bootReply, versionBeforeBootProof, 'current')
  ).toEqual(bootReply);
  expect(observer.snapshot()?.visibilityRevision).toBe(0);
  expect(cleared).not.toHaveBeenCalled();

  // Advancing 0 -> 1 where the stripped broadcast lands before the reply.
  const versionBeforeAdvance = observer.version();
  const nextGeneration = crypto.randomUUID();
  observer.reset();
  observer.observe({ ...initial, generation: nextGeneration });
  const advanceReply = {
    ...initial,
    generation: nextGeneration,
    visibilityRevision: 1,
  };
  expect(
    observer.observe(advanceReply, versionBeforeAdvance, 'current')
  ).toEqual(advanceReply);
  expect(observer.snapshot()?.visibilityRevision).toBe(1);
  expect(cleared).not.toHaveBeenCalled();

  // A stale reply for an older generation keeps the newer observation.
  expect(observer.observe(bootReply, versionBeforeAdvance, 'current')).toEqual(
    advanceReply
  );
});
