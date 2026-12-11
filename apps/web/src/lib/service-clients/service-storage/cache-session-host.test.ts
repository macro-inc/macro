import type {
  CacheAuthority,
  CacheAuthorityHost,
} from '@graphql-cache/authority';
import { cacheSession } from '@graphql-cache/cache-session';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { focusManager, onlineManager } from '@tanstack/query-core';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  retire: vi.fn(),
  refetch: vi.fn(),
  cancel: vi.fn(),
}));
vi.mock('@queries/auth/user-info', () => ({ fetchUserInfo: vi.fn() }));
vi.mock('@queries/client', () => ({
  queryPersistence: { retire: mocks.retire },
  queryClient: {
    refetchQueries: mocks.refetch,
    cancelQueries: mocks.cancel,
  },
}));

import {
  initializeCacheSessionOwner,
  installCacheSessionHost,
  setCacheSessionAccount,
} from './cache-session-host';

function owner(generation: string = crypto.randomUUID()) {
  const state: CacheAuthority = {
    identity: 'profile',
    account: 'viewer',
    generation,
    policy: null,
    ready: false,
  };
  const authority: CacheAuthorityHost = {
    current: async () => state,
    snapshot: () => state,
    onChanged: () => () => {},
  };
  return { ...createNoopCacheHost(), disabled: false, authority };
}

beforeEach(() => {
  for (const mock of Object.values(mocks))
    mock.mockReset().mockResolvedValue(undefined);
});
afterEach(async () => {
  setCacheSessionAccount(undefined);
  installCacheSessionHost(undefined);
  await cacheSessionGeneration.transition(async () => {});
});

it('keeps active read generations across repeated cache transport failures', async () => {
  const host = owner();
  installCacheSessionHost(host);
  setCacheSessionAccount('viewer');
  await initializeCacheSessionOwner();
  const generation = cacheSessionGeneration.capture();
  expect(generation).toBe(host.authority.snapshot()?.generation);

  for (let restart = 0; restart < 3; restart++) {
    installCacheSessionHost(undefined);
    await initializeCacheSessionOwner();
    expect(cacheSessionGeneration.isCurrent(generation)).toBe(true);

    installCacheSessionHost(host);
    await initializeCacheSessionOwner();
    expect(cacheSessionGeneration.isCurrent(generation)).toBe(true);
  }

  // Retiring identity would unmount every authenticated route, even though
  // the account did not change with the transport.
  expect(mocks.retire).not.toHaveBeenCalled();
  expect(mocks.cancel).not.toHaveBeenCalled();
  expect(mocks.refetch).not.toHaveBeenCalled();
});

it('adopts a replacement owner that starts a new generation for the same account', async () => {
  installCacheSessionHost(owner());
  setCacheSessionAccount('viewer');
  await initializeCacheSessionOwner();
  const before = cacheSessionGeneration.capture();

  installCacheSessionHost(undefined);
  await initializeCacheSessionOwner();
  const replacement = owner();
  installCacheSessionHost(replacement);
  await initializeCacheSessionOwner();

  const generation = replacement.authority.snapshot()?.generation;
  expect(cacheSessionGeneration.capture()).toBe(generation);
  expect(cacheSessionGeneration.isCurrent(before)).toBe(true);
  expect(cacheSessionGeneration.state().paused).toBe(false);
  expect(mocks.retire).not.toHaveBeenCalled();
  expect(mocks.cancel).not.toHaveBeenCalled();
  expect(mocks.refetch).not.toHaveBeenCalled();
});

it('retires everything when another account signs in', async () => {
  installCacheSessionHost(owner());
  setCacheSessionAccount('viewer');
  await initializeCacheSessionOwner();
  const before = cacheSessionGeneration.capture();

  setCacheSessionAccount('someone-else');
  expect(cacheSessionGeneration.isCurrent(before)).toBe(false);
  await vi.waitFor(() => expect(mocks.retire).toHaveBeenCalledOnce());
  expect(mocks.cancel).toHaveBeenCalledOnce();
});

it('binds the owner again as the page regains focus or the network', () => {
  installCacheSessionHost(owner());
  const rebind = vi.spyOn(cacheSession, 'rebind');
  focusManager.setFocused(false);
  focusManager.setFocused(true);
  expect(rebind).toHaveBeenCalledOnce();
  onlineManager.setOnline(false);
  onlineManager.setOnline(true);
  expect(rebind).toHaveBeenCalledTimes(2);
  rebind.mockRestore();
  focusManager.setFocused(undefined);
});
