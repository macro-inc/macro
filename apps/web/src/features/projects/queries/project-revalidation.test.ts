import type { Client } from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

type Invalidation = ReadonlySet<string> | null;
const activity = vi.hoisted(() => ({
  listener: undefined as
    | ((entities: ReadonlySet<string> | null) => Promise<void> | undefined)
    | undefined,
  revalidate: vi.fn(async () => {}),
  refreshSoup: vi.fn(async () => {}),
}));
vi.mock('@queries/activity/push-registry', () => ({
  registerActivityRevalidator: (entry: {
    refresh: (entities: Invalidation) => Promise<void> | undefined;
  }) => {
    activity.listener = entry.refresh;
    return () => {
      activity.listener = undefined;
    };
  },
  revalidateActivityQueries: activity.revalidate,
}));
vi.mock('@queries/client', () => ({ queryClient: {} }));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: activity.refreshSoup,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => undefined,
  getGraphqlSoupClient: () => {
    throw new Error('The test must inject a client');
  },
}));

import type { QueryClient } from '@tanstack/solid-query';
import {
  namesAnyProject,
  refreshProjectQueries,
  refreshProjectReferences,
  registerProjectReferencesReader,
  registerProjectRevalidation,
} from './project-revalidation';

const PROJECT = 'project-a';
/** The activity registry naming `PROJECT`, as a push about it would. */
const aboutProject = () => activity.listener?.(new Set([PROJECT]));

let visibility: DocumentVisibilityState = 'visible';

beforeEach(() => {
  vi.useFakeTimers();
  visibility = 'visible';
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(
    () => visibility
  );
});

afterEach(() => {
  vi.clearAllMocks();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

function setVisibility(value: DocumentVisibilityState) {
  visibility = value;
  document.dispatchEvent(new Event('visibilitychange'));
}

/** A project read that stays in flight until the test answers it. */
function register(enabled = () => true) {
  const answers: (() => void)[] = [];
  const read = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        answers.push(resolve);
      })
  );
  const dispose = createRoot((dispose) => {
    registerProjectRevalidation(
      () => ({}) as Client,
      enabled,
      () => [PROJECT],
      read
    );
    return dispose;
  });
  const answer = async () => {
    for (const resolve of answers.splice(0)) resolve();
    await vi.advanceTimersByTimeAsync(0);
  };
  return { read, answer, dispose };
}

it('sends no read 30 s, or any time, after the last one', async () => {
  const { read, answer, dispose } = register();

  await vi.advanceTimersByTimeAsync(30_000);
  expect(read).not.toHaveBeenCalled();

  // Not after a push's read either.
  const pushed = aboutProject();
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

  const first = aboutProject();
  await vi.advanceTimersByTimeAsync(0);
  expect(read).toHaveBeenCalledOnce();

  // Pushes that arrive while the read is in flight share one trailing read.
  const second = aboutProject();
  const third = aboutProject();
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
  await aboutProject();
  expect(disabled.read).not.toHaveBeenCalled();
  disabled.dispose();

  const disposed = register();
  disposed.dispose();
  expect(activity.listener).toBeUndefined();
  await vi.advanceTimersByTimeAsync(60_000);
  window.dispatchEvent(new Event('focus'));
  await vi.advanceTimersByTimeAsync(0);
  expect(disposed.read).not.toHaveBeenCalled();
});

it('drops a queued read when disposed during the one in flight', async () => {
  const { read, answer, dispose } = register();
  const refresh = activity.listener;
  const first = refresh?.(new Set([PROJECT]));
  await vi.advanceTimersByTimeAsync(0);
  const queued = refresh?.(new Set([PROJECT]));
  expect(read).toHaveBeenCalledOnce();

  dispose();
  await answer();
  await Promise.all([first, queued]);
  expect(read).toHaveBeenCalledOnce();
});

it('reads nothing for activity about other entities', async () => {
  const { read, dispose } = register();

  await activity.listener?.(new Set(['channel', 'document', 'project-b']));
  await activity.listener?.(new Set());
  await vi.advanceTimersByTimeAsync(60_000);
  expect(read).not.toHaveBeenCalled();
  dispose();
});

it('reads for activity naming the project, or for a reconnect naming everything', async () => {
  const { read, answer, dispose } = register();

  const named = activity.listener?.(new Set(['channel', PROJECT]));
  await vi.advanceTimersByTimeAsync(0);
  await answer();
  await named;
  expect(read).toHaveBeenCalledOnce();

  const reconnect = activity.listener?.(null);
  await vi.advanceTimersByTimeAsync(0);
  await answer();
  await reconnect;
  expect(read).toHaveBeenCalledTimes(2);
  dispose();
});

it('names a project only when the invalidation holds one of its ids', () => {
  expect(namesAnyProject(null, [])).toBe(true);
  expect(namesAnyProject(new Set(['a']), ['b', 'a'])).toBe(true);
  expect(namesAnyProject(new Set(['a']), ['b'])).toBe(false);
  expect(namesAnyProject(new Set(['a']), [])).toBe(false);
});

function soupCache() {
  const invalidateQueries = vi.fn(async () => {});
  return {
    cache: { invalidateQueries } as unknown as QueryClient,
    invalidateQueries,
  };
}

it('refreshes a written project by id, reading only lists the cache cannot keep', async () => {
  const client = {} as Client;
  const { cache, invalidateQueries } = soupCache();
  await refreshProjectQueries(
    [PROJECT],
    client,
    cache,
    () =>
      ({
        disabled: false,
      }) as never
  );

  expect(activity.refreshSoup).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
  });
  expect(activity.revalidate).toHaveBeenCalledExactlyOnceWith(
    client,
    new Set([PROJECT])
  );
  // With a live cache only search, which the cache cannot answer, reads again.
  expect(invalidateQueries).toHaveBeenCalledExactlyOnceWith({
    queryKey: ['soup', 'search'],
  });
});

it('names every project only for a write that cannot name them, and none for no ids', async () => {
  const client = {} as Client;
  const { cache } = soupCache();
  await refreshProjectQueries(null, client, cache, () => undefined);
  expect(activity.revalidate).toHaveBeenCalledExactlyOnceWith(client, null);

  activity.revalidate.mockClear();
  await refreshProjectQueries([], client, cache, () => undefined);
  expect(activity.revalidate).not.toHaveBeenCalled();
});

it('reads only project references readers for a references change', async () => {
  const references = vi.fn(async () => {});
  const { read, dispose } = register();
  const disposeReferences = createRoot((dispose) => {
    registerProjectReferencesReader(references);
    return dispose;
  });

  await refreshProjectReferences();
  expect(references).toHaveBeenCalledOnce();
  expect(read).not.toHaveBeenCalled();
  expect(activity.revalidate).not.toHaveBeenCalled();

  disposeReferences();
  await refreshProjectReferences();
  expect(references).toHaveBeenCalledOnce();
  dispose();
});
