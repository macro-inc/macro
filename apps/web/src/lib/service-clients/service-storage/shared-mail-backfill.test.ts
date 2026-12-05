import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createTauriCacheHost } from '@graphql-cache/host/tauri-host';
import type { CacheHost } from '@graphql-cache/host/types';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { GraphqlEmailExpr } from './graphql/generated/graphql';
import {
  createSharedMailBackfillFetcher,
  sharedThreadsFilters,
} from './shared-mail-backfill';

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', async () => {
  const { testAuthority } = await import('@graphql-cache/authority-fixture');
  return {
    invoke: (command: string, args: Record<string, unknown> = {}) => {
      if (command === 'graphql_cache_current_authority')
        return Promise.resolve(testAuthority(String(args.identity)));
      const {
        authority: _,
        authorityGeneration: _generation,
        ...request
      } = args;
      return invokeMock(command, request);
    },
  };
});
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}));

vi.mock('./graphql-soup', () => ({
  getGraphqlSoupCacheHost: vi.fn(),
}));
vi.mock('./graphql-soup-fetch', () => ({
  hydrateGraphqlSoup: vi.fn(),
}));
// The cases the cache's test reads, each with the filters built for its ids,
// and a full page of ids, as a range, that both sides build and check by shape.
type SharedThreadsFixture = {
  cases: { threadIds: string[]; filters: unknown }[];
  fullPage: { ids: { from: number; to: number } };
};
const SHARED_THREADS_FIXTURE = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../../../crates/local_cache/soup_filter_cache_adapter/fixtures',
  'web-shared-threads-email-filter.json'
);

const key = (id: string) => `GraphqlSoupEmailThread:${id}`;
function host() {
  return {
    readQuery: vi.fn(async () => ({
      kind: 'hit',
      data: { user: { id: 'viewer' } },
    })),
    entityFilter: vi.fn<CacheHost['entityFilter']>().mockResolvedValue({
      kind: 'mail-page',
      keys: [key('old'), key('kept')],
      nextCursor: null,
      sortTimestamps: [],
      revision: parseCacheRevision('1'),
      optimistic: false,
    }),
    invalidate: vi.fn(async () => ({ revision: '2', affectedOps: [] })),
    deleteRecords: vi.fn(),
  };
}
const input = { initial: { emailView: 'ALL' as const } };

describe('Shared Mail scope refresh', () => {
  it('continues Shared hydration when native entity filtering is unavailable', async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_init_with_schema') return null;
      if (command === 'graphql_cache_inspect_mutations') return [];
      if (command === 'graphql_cache_read')
        return { kind: 'hit', data: { user: { id: 'viewer' } } };
      if (command === 'graphql_cache_entity_filter')
        throw new Error('Command graphql_cache_entity_filter not found');
      throw new Error(`Unexpected native command: ${command}`);
    });
    const cache = createTauriCacheHost({ scope: 'no-entity-filter' });
    const fetch = vi
      .fn()
      .mockResolvedValueOnce({
        nextCursor: 'network-next',
        entityIds: ['first'],
      })
      .mockResolvedValueOnce({ nextCursor: null, entityIds: ['second'] });
    try {
      const scan = await createSharedMailBackfillFetcher(
        'viewer',
        cache,
        fetch
      );
      await expect(scan(input)).resolves.toEqual({
        nextCursor: 'network-next',
        entityIds: ['first'],
      });
      const continuation = { continuation: { cursor: 'network-next' } };
      await expect(scan(continuation)).resolves.toEqual({
        nextCursor: null,
        entityIds: ['second'],
      });
      expect(fetch.mock.calls).toEqual([
        [input, undefined],
        [continuation, undefined],
      ]);
      await createSharedMailBackfillFetcher('viewer', cache, fetch);
      expect(
        invokeMock.mock.calls.filter(
          ([command]) => command === 'graphql_cache_entity_filter'
        )
      ).toHaveLength(1);
      expect(
        invokeMock.mock.calls.some(
          ([command]) =>
            command === 'graphql_cache_invalidate' ||
            command === 'graphql_cache_delete_records'
        )
      ).toBe(false);
    } finally {
      cache.dispose();
    }
  });

  it('invalidates missing old proof only after a complete successful scan', async () => {
    const cache = host();
    const fetch = vi
      .fn()
      .mockResolvedValueOnce({ nextCursor: 'page2', entityIds: ['kept'] })
      .mockResolvedValueOnce({ nextCursor: null, entityIds: ['new'] });
    const scan = await createSharedMailBackfillFetcher(
      'viewer',
      cache as unknown as CacheHost,
      fetch
    );
    await scan(input);
    expect(cache.invalidate).not.toHaveBeenCalled();
    await scan(input);
    expect(cache.invalidate).toHaveBeenCalledExactlyOnceWith([key('old')]);
    expect(cache.deleteRecords).not.toHaveBeenCalled();
  });
  it('preserves last-known facts on failure, incomplete evidence, cancellation and account change', async () => {
    for (const mode of ['failure', 'missing-ids', 'cancel', 'other-viewer']) {
      const cache = host();
      const fetch = vi.fn(async () => {
        if (mode === 'failure') throw new Error('offline');
        if (mode === 'other-viewer')
          cache.readQuery.mockResolvedValue({
            kind: 'hit',
            data: { user: { id: 'other' } },
          });
        return mode === 'missing-ids'
          ? { nextCursor: null }
          : { nextCursor: null, entityIds: [] };
      });
      const scan = await createSharedMailBackfillFetcher(
        'viewer',
        cache as unknown as CacheHost,
        fetch
      );
      const abort = new AbortController();
      if (mode === 'cancel') abort.abort();
      await scan(input, { signal: abort.signal }).catch(() => undefined);
      expect(cache.invalidate).not.toHaveBeenCalled();
    }
  });
  it('hydrates to completion without revoking partial membership after a stale continuation', async () => {
    const cache = host();
    cache.entityFilter
      .mockResolvedValueOnce({
        kind: 'mail-page',
        keys: [key('old')],
        nextCursor: 'local-next',
        sortTimestamps: [],
        revision: parseCacheRevision('1'),
        optimistic: false,
      })
      .mockResolvedValueOnce({
        kind: 'stale-cursor',
        revision: parseCacheRevision('2'),
      });
    const fetch = vi
      .fn()
      .mockResolvedValueOnce({ nextCursor: 'network-next', entityIds: ['new'] })
      .mockResolvedValueOnce({ nextCursor: null, entityIds: [] });
    const scan = await createSharedMailBackfillFetcher(
      'viewer',
      cache as unknown as CacheHost,
      fetch
    );
    expect(cache.entityFilter.mock.calls[1][0].mail).toEqual({
      view: 'ALL',
      cursor: 'local-next',
    });
    const controller = new AbortController();
    const options = { signal: controller.signal };
    await expect(scan(input, options)).resolves.toEqual({
      nextCursor: 'network-next',
      entityIds: ['new'],
    });
    const continuation = { continuation: { cursor: 'network-next' } };
    await expect(scan(continuation, options)).resolves.toEqual({
      nextCursor: null,
      entityIds: [],
    });
    expect(fetch.mock.calls).toEqual([
      [input, options],
      [continuation, options],
    ]);
    expect(cache.invalidate).not.toHaveBeenCalled();
    expect(cache.deleteRecords).not.toHaveBeenCalled();
  });

  it('a proven empty scope invalidates all old Shared membership', async () => {
    const cache = host();
    const scan = await createSharedMailBackfillFetcher(
      'viewer',
      cache as unknown as CacheHost,
      async () => ({ nextCursor: null, entityIds: [] })
    );
    await scan(input);
    expect(cache.invalidate).toHaveBeenCalledExactlyOnceWith([
      key('old'),
      key('kept'),
    ]);
  });
});

// These suites isolate transport/session behavior; native authority races use the real observer elsewhere.
vi.mock('@graphql-cache/authority', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('@graphql-cache/authority')>();
  return {
    ...actual,
    createAuthorityObserver: (identity: string) => ({
      ...actual.createAuthorityObserver(identity),
      verified: () => true,
    }),
  };
});

describe('Shared Mail filters for given threads', () => {
  const fixture = (): SharedThreadsFixture =>
    JSON.parse(readFileSync(SHARED_THREADS_FIXTURE, 'utf8'));

  // The cache's test (`shared_threads` in soup_filter_cache_adapter) reads this
  // file, builds the same filters and checks the Shared view answers them. A
  // change to the builder rewrites each case's filters with
  // `UPDATE_SHARED_THREADS_FIXTURE=1`, which a CI run ignores so the test still
  // compares; the cases' ids and the full page's range are kept by hand.
  it('builds the filters the cache test reads', () => {
    const { cases, fullPage } = fixture();
    // One id, a few, and enough for several levels of `or`.
    expect(cases.map(({ threadIds }) => threadIds.length)).toEqual([1, 7, 37]);
    const built = cases.map(({ threadIds }) =>
      JSON.stringify({ threadIds, filters: sharedThreadsFilters(threadIds) })
    );
    // A case to a line keeps the file small and a diff to the cases it changes.
    const text = `{"cases":[\n${built.join(',\n')}\n],"fullPage":${JSON.stringify(fullPage)}}\n`;
    const update = process.env.UPDATE_SHARED_THREADS_FIXTURE && !process.env.CI;
    if (update) writeFileSync(SHARED_THREADS_FIXTURE, text);
    expect(readFileSync(SHARED_THREADS_FIXTURE, 'utf8')).toBe(text);
  });

  // Too large to keep as data; the cache's test builds the same page from the
  // range and reads it through the engine.
  it('builds a full page of ids as one balanced filter inside the depth bound', () => {
    const { from, to } = fixture().fullPage.ids;
    const threadIds = Array.from(
      { length: to - from + 1 },
      (_, index) =>
        `00000000-0000-0000-0000-${(from + index).toString(16).padStart(12, '0')}`
    );
    expect(threadIds).toHaveLength(499);
    const filters = sharedThreadsFilters(threadIds);
    const tree = filters.emailFilter?.tree;
    expect(tree?.and?.left).toEqual({ literal: { shared: 'ONLY' } });
    // Each id once, in order, and no `or` splits its ids unevenly.
    expect(balancedThreadIds(tree?.and?.right)).toEqual(threadIds);
    expect(jsonDepth(filters)).toBeLessThanOrEqual(64);
  });
});

/** The thread ids an `or` tree of thread literals matches, in order; fails
 * where the two sides of an `or` differ by more than one id. */
function balancedThreadIds(expr: GraphqlEmailExpr | undefined): unknown[] {
  if (expr?.literal) return [expr.literal.threadId];
  if (!expr?.or) throw new Error('expected an or of thread literals');
  const left = balancedThreadIds(expr.or.left);
  const right = balancedThreadIds(expr.or.right);
  expect(Math.abs(left.length - right.length)).toBeLessThanOrEqual(1);
  return [...left, ...right];
}

/** JSON levels as the server bounds a filter
 * (`graphql_soup_filter_input::MAX_FILTER_DEPTH`): a value is one level, and
 * an object or array one more than its deepest member. */
function jsonDepth(value: unknown): number {
  if (typeof value !== 'object' || value === null) return 1;
  return 1 + Math.max(0, ...Object.values(value).map(jsonDepth));
}
