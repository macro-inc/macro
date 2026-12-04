import type { EmailEntity } from '@entity';
import type { CacheChangeListener } from '@graphql-cache/host/types';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  followSearchReadStates,
  NO_SEARCH_READ_STATES,
  type SearchReadStates,
  withCachedReadState,
} from './search-read-state';

const revision = parseCacheRevision('1');

function email(id: string, isRead: boolean): EmailEntity {
  return {
    type: 'email',
    id,
    name: `Thread ${id}`,
    ownerId: 'macro|owner@example.com',
    isRead,
    isDraft: false,
    isImportant: false,
    done: false,
  };
}

function fakeCache(readStates: Record<string, boolean>) {
  const listeners = new Set<CacheChangeListener>();
  const reads: string[][] = [];
  const host = {
    readRecordsByKeys: async ({ keys }: { keys: string[] }) => {
      reads.push(keys);
      return {
        revision,
        records: keys.flatMap((recordKey) => {
          const id = recordKey.replace('GraphqlSoupEmailThread:', '');
          return id in readStates
            ? [
                {
                  recordKey,
                  record: {
                    __typename: 'GraphqlSoupEmailThread',
                    id,
                    isRead: readStates[id],
                  },
                },
              ]
            : [];
        }),
      };
    },
    onCacheChanged: (listener: CacheChangeListener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  return {
    host,
    readStates,
    reads,
    listeners,
    change: (buckets: string[]) => {
      for (const listener of listeners)
        listener(revision, { searchChangedBuckets: buckets });
    },
  };
}

const disposers: Array<() => void> = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  vi.useRealTimers();
});

function follow(
  cache: ReturnType<typeof fakeCache>,
  listed: readonly EmailEntity[]
) {
  const [entities, setEntities] = createSignal(listed);
  const [states, setStates] = createSignal<SearchReadStates>(
    NO_SEARCH_READ_STATES
  );
  createRoot((dispose) => {
    disposers.push(dispose);
    followSearchReadStates(cache.host, entities, setStates);
  });
  return { states, setEntities };
}

it("shows the cache's read state in place of the one the search returned", () => {
  const row = email('opened', false);

  expect(withCachedReadState(row, new Map([['opened', true]]))).toEqual({
    ...row,
    isRead: true,
  });
});

it('keeps the row it was given when the cache agrees or does not hold the thread', () => {
  const row = email('opened', true);

  expect(withCachedReadState(row, new Map([['opened', true]]))).toBe(row);
  expect(withCachedReadState(row, new Map([['other', false]]))).toBe(row);
});

it('follows the cache as a listed thread is opened and marked unread again', async () => {
  const cache = fakeCache({ opened: false });
  const search = follow(cache, [
    email('opened', false),
    email('not-cached', false),
  ]);

  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );

  cache.readStates.opened = true;
  cache.change(['email']);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', true]]))
  );

  cache.readStates.opened = false;
  cache.change(['email']);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );
});

it('does not read again for a change to another kind of entity', async () => {
  vi.useFakeTimers();
  const cache = fakeCache({ opened: false });
  follow(cache, [email('opened', false)]);
  await vi.advanceTimersByTimeAsync(0);
  expect(cache.reads).toHaveLength(1);

  cache.change(['document']);
  await vi.advanceTimersByTimeAsync(1_000);

  expect(cache.reads).toHaveLength(1);
});

it('stops following once the search lists no threads', async () => {
  const cache = fakeCache({ opened: false });
  const search = follow(cache, [email('opened', false)]);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );
  expect(cache.listeners.size).toBe(1);

  search.setEntities([]);

  await vi.waitFor(() => expect(search.states()).toEqual(new Map()));
  expect(cache.listeners.size).toBe(0);
});

it.each([300, 600])(
  'reads only the %i threads a search lists, and updates its rows only when one of them changes',
  async (listed) => {
    vi.useFakeTimers();
    const ids = Array.from({ length: listed }, (_, index) => `thread-${index}`);
    const cache = fakeCache(Object.fromEntries(ids.map((id) => [id, true])));
    cache.readStates['not-listed'] = false;
    const updates: SearchReadStates[] = [];
    const [entities] = createSignal(ids.map((id) => email(id, true)));
    createRoot((dispose) => {
      disposers.push(dispose);
      followSearchReadStates(cache.host, entities, (states) =>
        updates.push(states)
      );
    });
    await vi.advanceTimersByTimeAsync(0);

    expect(cache.reads.map((keys) => keys.length)).toEqual(
      listed > 500 ? [500, listed - 500] : [listed]
    );
    expect(updates.at(-1)?.size).toBe(listed);

    const settle = async (buckets: string[]) => {
      const reads = cache.reads.length;
      const shown = updates.length;
      cache.change(buckets);
      await vi.advanceTimersByTimeAsync(1_000);
      return {
        batches: cache.reads.length - reads,
        updates: updates.length - shown,
      };
    };

    expect(await settle(['document'])).toEqual({ batches: 0, updates: 0 });
    cache.readStates['not-listed'] = true;
    expect(await settle(['email'])).toEqual({
      batches: Math.ceil(listed / 500),
      updates: 0,
    });
    cache.readStates['thread-0'] = false;
    expect(await settle(['email'])).toEqual({
      batches: Math.ceil(listed / 500),
      updates: 1,
    });
    expect(updates.at(-1)?.get('thread-0')).toBe(false);
  }
);
