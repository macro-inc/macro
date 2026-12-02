import { refreshInitiativePatchReaders } from '@queries/soup/graphql/initiative-patch-revalidation';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const activity = vi.hoisted(() => ({
  refresh: undefined as
    | ((ids?: ReadonlySet<string>) => Promise<void>)
    | undefined,
  hasCache: true,
}));
vi.mock('@queries/activity/push-registry', () => ({
  registerActivityRevalidator: (entry: {
    refresh: (ids?: ReadonlySet<string>) => Promise<void>;
  }) => {
    activity.refresh = entry.refresh;
    return () => {
      activity.refresh = undefined;
    };
  },
  revalidateActivityQueries: async () => {},
}));
vi.mock('@queries/client', () => ({ queryClient: {} }));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: async () => {},
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => (activity.hasCache ? {} : undefined),
  getGraphqlSoupClient: () => {
    throw new Error('The test must inject a client');
  },
}));

import { registerProjectRevalidation } from './project-revalidation';

let visibility: DocumentVisibilityState = 'visible';

beforeEach(() => {
  vi.useFakeTimers();
  visibility = 'visible';
  activity.hasCache = true;
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(
    () => visibility
  );
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
});

function setVisibility(value: DocumentVisibilityState) {
  visibility = value;
  document.dispatchEvent(new Event('visibilitychange'));
}

/** A project read that stays in flight until the test answers it. */
function register(enabled = () => true, projectId?: string) {
  const client = {} as Client;
  const answers: (() => void)[] = [];
  const read = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        answers.push(resolve);
      })
  );
  const dispose = createRoot((dispose) => {
    registerProjectRevalidation(
      () => client,
      enabled,
      read,
      projectId
        ? ({ updated, deleted }) =>
            updated.has(projectId) || deleted.has(projectId)
        : undefined
    );
    return dispose;
  });
  const answer = async () => {
    for (const resolve of answers.splice(0)) resolve();
    await vi.advanceTimersByTimeAsync(0);
  };
  return { read, answer, dispose, client };
}

it('sends no read 30 s, or any time, after the last one', async () => {
  const { read, answer, dispose } = register();

  await vi.advanceTimersByTimeAsync(30_000);
  expect(read).not.toHaveBeenCalled();

  // Not after a push's read either.
  const pushed = activity.refresh?.();
  await vi.advanceTimersByTimeAsync(0);
  await answer();
  await pushed;
  expect(read).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  expect(read).toHaveBeenCalledOnce();
  dispose();
});

it('sends no read when the window gains focus or the tab is shown', async () => {
  const { read, dispose } = register();

  window.dispatchEvent(new Event('focus'));
  await vi.advanceTimersByTimeAsync(0);
  expect(read).not.toHaveBeenCalled();

  setVisibility('hidden');
  await vi.advanceTimersByTimeAsync(5 * 60_000);
  setVisibility('visible');
  window.dispatchEvent(new Event('focus'));
  await vi.advanceTimersByTimeAsync(0);
  expect(read).not.toHaveBeenCalled();
  dispose();
});

it('reads once per activity revalidation, and once more for those during it', async () => {
  const { read, answer, dispose } = register();

  const first = activity.refresh?.();
  await vi.advanceTimersByTimeAsync(0);
  expect(read).toHaveBeenCalledOnce();

  // Pushes that arrive while the read is in flight share one trailing read.
  const second = activity.refresh?.();
  const third = activity.refresh?.();
  await answer();
  expect(read).toHaveBeenCalledTimes(2);
  await answer();
  await Promise.all([first, second, third]);
  expect(read).toHaveBeenCalledTimes(2);
  dispose();
});

it('stays quiet when disabled or disposed', async () => {
  const disabled = register(() => false);
  await disabled.answer();
  await activity.refresh?.();
  expect(disabled.read).not.toHaveBeenCalled();
  disabled.dispose();

  const disposed = register();
  disposed.dispose();
  expect(activity.refresh).toBeUndefined();
  await vi.advanceTimersByTimeAsync(60_000);
  window.dispatchEvent(new Event('focus'));
  await vi.advanceTimersByTimeAsync(0);
  expect(disposed.read).not.toHaveBeenCalled();
});

it('drops a queued read when disposed during the one in flight', async () => {
  const { read, answer, dispose } = register();
  const refresh = activity.refresh;
  const first = refresh?.();
  await vi.advanceTimersByTimeAsync(0);
  const queued = refresh?.();
  expect(read).toHaveBeenCalledOnce();

  dispose();
  await answer();
  await Promise.all([first, queued]);
  expect(read).toHaveBeenCalledOnce();
});

it('reads project edges only for their Soup key while the cache is live', async () => {
  const { read, answer, dispose, client } = register(() => true, 'project');
  const otherKey = {
    __typename: 'GraphqlCacheDeletion',
    graphqlTypeName: 'GraphqlSoupInitiative',
    entityId: 'other-project',
  } as const;
  const thisKey = {
    __typename: 'GraphqlCacheDeletion',
    graphqlTypeName: 'GraphqlSoupInitiative',
    entityId: 'project',
  } as const;
  const updated = {
    __typename: 'SoupUpdated',
    item: { __typename: 'GraphqlSoupInitiative', id: 'project' },
  } as SoupUpdatesSubscription['soupUpdates'][number];

  await activity.refresh?.(new Set(['project']));
  await refreshInitiativePatchReaders(client, [otherKey]);
  await refreshInitiativePatchReaders({} as Client, [updated]);
  expect(read).not.toHaveBeenCalled();

  const update = refreshInitiativePatchReaders(client, [updated, updated]);
  await vi.advanceTimersByTimeAsync(0);
  expect(read).toHaveBeenCalledOnce();
  const deletion = refreshInitiativePatchReaders(client, [thisKey]);
  await answer();
  expect(read).toHaveBeenCalledTimes(2);
  await answer();
  await Promise.all([update, deletion]);

  dispose();
  await refreshInitiativePatchReaders(client, [thisKey]);
  expect(read).toHaveBeenCalledTimes(2);
});

it('keeps the activity fallback without a Soup cache', async () => {
  activity.hasCache = false;
  const { read, answer, dispose } = register(() => true, 'project');
  const pushed = activity.refresh?.(new Set(['task']));
  await vi.advanceTimersByTimeAsync(0);
  expect(read).toHaveBeenCalledOnce();
  await answer();
  await pushed;
  dispose();
});
