import type {
  SearchCacheArgs,
  SearchCachePage,
  SearchDocumentWire,
} from '@graphql-cache/index';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { SpanStatusCode, trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import {
  createProjectedList,
  MAX_BROWSE_PAGES_PER_LOAD,
  searchRowHost,
  UNANSWERED_SEARCH_LIMIT_MS,
} from './projected-list';
import { type Bucket, exclude } from './types';

const exporter = new InMemorySpanExporter();
trace.setGlobalTracerProvider(
  new BasicTracerProvider({
    spanProcessors: [new SimpleSpanProcessor(exporter)],
  })
);
beforeAll(() =>
  Telemetry.init({
    serviceName: 'test',
    environment: 'test',
    enabled: async () => true,
  })
);

const cleanups: (() => void)[] = [];
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  exporter.reset();
});

function searchSpanAttributes() {
  return exporter
    .getFinishedSpans()
    .filter((span) => span.name === 'quick_access.search')
    .map((span) => ({
      status: span.status.code,
      kind: span.attributes['search.failure_kind'],
      phase: span.attributes['search.failure_phase'],
    }));
}

function root<T>(fn: () => T): T {
  return createRoot((dispose) => {
    cleanups.push(dispose);
    return fn();
  });
}
function document(id: string, bucket = 'note'): SearchDocumentWire {
  return {
    profile: 'quick-access-v1',
    recordKey: `GraphqlSoupDocument:${id}`,
    bucket,
    searchText: id,
    timestampMs: 1,
    sourceHash: 'hash',
  };
}
function page(ids: string[], more = false): SearchCachePage {
  return {
    documents: ids.map((id) => document(id)),
    nextCursor: more
      ? { recordKey: `GraphqlSoupDocument:${ids.at(-1)}`, timestampMs: 1 }
      : null,
  };
}
const materialize = async (documents: SearchDocumentWire[]) =>
  documents.map((document) => ({ id: document.recordKey }));
const ids = (count: number, start = 0) =>
  Array.from({ length: count }, (_, i) => `${start + i}`);

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

describe('Quick Access local projection', () => {
  it('retains visible results while refreshing after a same-access baseline correction', async () => {
    const refresh = Promise.withResolvers<SearchCachePage>();
    const started = Promise.withResolvers<void>();
    const [revision, setRevision] = createSignal(0);
    const search = vi
      .fn()
      .mockResolvedValueOnce(page(['kept']))
      .mockImplementationOnce(() => {
        started.resolve();
        return refresh.promise;
      });
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize,
      })
    );
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:kept' }])
    );
    cacheSessionGeneration.initialize('corrected-owner-generation');
    setRevision(1);
    await started.promise;
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:kept' }]);
    refresh.resolve(page(['updated']));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:updated' }]);
  });

  it('drops email-only results and a delayed materialization when access is revoked', async () => {
    const delayed = deferred<{ id: string }[]>();
    const [revision, setRevision] = createSignal(0);
    const project = vi
      .fn()
      .mockResolvedValueOnce([{ id: 'old mail' }])
      .mockImplementationOnce(() => delayed.promise)
      .mockResolvedValue([]);
    const list = root(() =>
      createProjectedList({
        host: {
          search: async () => ({
            documents: [document('mail', 'email')],
            nextCursor: null,
          }),
        },
        buckets: ['email'],
        revision,
        materialize: project,
      })
    );
    await vi.waitFor(() => expect(list.items()).toEqual([{ id: 'old mail' }]));
    setRevision(1);
    await vi.waitFor(() => expect(project).toHaveBeenCalledTimes(2));
    const retirement = deferred<void>();
    const transition = cacheSessionGeneration.transition(
      () => retirement.promise
    );
    try {
      await vi.waitFor(() => expect(list.items()).toEqual([]));
      delayed.resolve([{ id: 'stale delayed mail' }]);
      await Promise.resolve();
      expect(list.items()).toEqual([]);
    } finally {
      retirement.resolve();
      await transition;
    }
    await vi.waitFor(() => expect(project).toHaveBeenCalledTimes(3));
    expect(list.items()).toEqual([]);
  });
  it('ranks the row reads of a typed search with it, and leaves browsing reads alone', async () => {
    const readRecordsByKeys = vi.fn(async () => ({
      revision: 0 as never,
      records: [],
    }));
    const args = {
      document: 'fragment Item on GraphqlSoupDocument { id }',
      fragmentName: 'Item',
      keys: ['GraphqlSoupDocument:one'],
    };
    const host = { readRecordsByKeys };

    expect(searchRowHost(host, '')).toBe(host);
    await searchRowHost(host, 'todo').readRecordsByKeys(args);
    expect(readRecordsByKeys).toHaveBeenCalledExactlyOnceWith({
      ...args,
      priority: 'typed-search',
    });
  });

  it('tells the row loader which typed query its documents answer', async () => {
    const project = vi.fn(materialize);
    const list = root(() =>
      createProjectedList({
        host: { search: async () => page(['first']) },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => ' fir ',
        materialize: project,
      })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(project).toHaveBeenCalledExactlyOnceWith(
      [expect.objectContaining({ recordKey: 'GraphqlSoupDocument:first' })],
      'fir',
      expect.any(AbortSignal)
    );
  });

  it('keeps the listed rows when a cache revision replays the same search result', async () => {
    const [revision, setRevision] = createSignal(0);
    const search = vi
      .fn()
      .mockResolvedValueOnce(page(['a', 'b']))
      .mockResolvedValueOnce(page(['a', 'b']))
      .mockResolvedValueOnce(page(['a', 'c']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(2));
    const listed = list.items();

    setRevision(1);
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toBe(listed);

    setRevision(2);
    await vi.waitFor(() =>
      expect(list.items().map((item) => item.id)).toEqual([
        'GraphqlSoupDocument:a',
        'GraphqlSoupDocument:c',
      ])
    );
    expect(list.items()[0]).toBe(listed[0]);
  });

  it('publishes a new list after a load-more that found no new row', async () => {
    const search = vi
      .fn()
      .mockResolvedValueOnce(page(['a', 'b'], true))
      .mockResolvedValue(page(['a', 'b']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(2));
    const listed = list.items();

    await list.loadMore();

    expect(list.items()).not.toBe(listed);
    expect(list.items().map((item) => item.id)).toEqual([
      'GraphqlSoupDocument:a',
      'GraphqlSoupDocument:b',
    ]);
  });

  it('distinguishes a failed initial read from a successful empty retry', async () => {
    const [revision, setRevision] = createSignal(0);
    const error = new Error('Cache unavailable');
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const search = vi
      .fn()
      .mockRejectedValueOnce(error)
      .mockResolvedValueOnce(page([]));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.error()).toBe(error);
    expect(list.items()).toEqual([]);
    expect(list.hasMore()).toBe(false);
    setRevision(1);
    expect(list.isLoading()).toBe(true);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.error()).toBeUndefined();
    expect(list.items()).toEqual([]);
  });

  it('reports an initial read as pending before mount effects start it', () => {
    const search = vi.fn().mockResolvedValue(page([]));
    root(() => {
      const list = createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        materialize,
      });
      // Consumers restore history from eager memos before createEffect runs.
      expect(list.isLoading()).toBe(true);
      expect(list.items()).toEqual([]);
    });
  });

  it('retains matching rows until the next query commits, without retaining its cursor', async () => {
    const [query, setQuery] = createSignal('sea');
    const pending = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['seamus', 'sean'], true))
      .mockReturnValueOnce(pending.promise);
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: query,
        filterPreviousItems: (items, term) =>
          items.filter((item) => item.id.includes(term)),
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(2));
    const retained = list.items()[0];
    setQuery('seam');
    expect(list.items()).toEqual([retained]);
    expect(list.items()[0]).toBe(retained);
    expect(list.isLoading()).toBe(true);
    expect(list.hasMore()).toBe(false);
    await list.loadMore();
    expect(search).toHaveBeenCalledTimes(2);
    expect(search.mock.calls[1][0].cursor).toBeUndefined();
    pending.resolve(page(['seamus', 'seamless']));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([
      { id: 'GraphqlSoupDocument:seamus' },
      { id: 'GraphqlSoupDocument:seamless' },
    ]);
  });

  it('reports searching until the current query answers, but not while a loaded window replays', async () => {
    const [query, setQuery] = createSignal('sea');
    const [revision, setRevision] = createSignal(0);
    const first = deferred<SearchCachePage>();
    const replay = deferred<SearchCachePage>();
    const next = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(replay.promise)
      .mockReturnValueOnce(next.promise)
      .mockRejectedValueOnce(new Error('Cache unavailable'));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        searchTerm: query,
        filterPreviousItems: (items, term) =>
          items.filter((item) => item.id.includes(term)),
        materialize,
      })
    );
    expect(list.isSearching()).toBe(true);
    first.resolve(page(['seamus', 'sean']));
    await vi.waitFor(() => expect(list.isSearching()).toBe(false));

    setRevision(1);
    expect(list.isLoading()).toBe(true);
    expect(list.isSearching()).toBe(false);
    replay.resolve(page(['seamus', 'sean']));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));

    setQuery('seam');
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seamus' }]);
    expect(list.isSearching()).toBe(true);
    next.resolve(page(['seamus', 'seamless']));
    await vi.waitFor(() => expect(list.isSearching()).toBe(false));
    expect(list.items()).toHaveLength(2);

    setQuery('seaml');
    expect(list.isSearching()).toBe(true);
    await vi.waitFor(() => expect(list.error()).toBeDefined());
    expect(list.isSearching()).toBe(false);
  });

  it('replays a search refused while the cache changes owner once the replacement engine arrives', async () => {
    const refused = Object.assign(new Error('cache reads unavailable'), {
      errorCode: 'owner-handoff-blocked',
    });
    let engineReplaced = () => {};
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(refused)
      .mockResolvedValueOnce(page(['seamus']));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: {
          search,
          onCacheGenerationChanged: (listener) => {
            engineReplaced = () =>
              listener({ storage: 'preserved', queue: 'preserved' });
            return () => {};
          },
        },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.error()).toBe(refused));
    expect(list.isLoading()).toBe(false);
    expect(list.isSearching()).toBe(true);
    expect(search).toHaveBeenCalledTimes(1);

    engineReplaced();
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seamus' }])
    );
    expect(list.isSearching()).toBe(false);
    expect(list.error()).toBeUndefined();

    engineReplaced();
    await Promise.resolve();
    expect(search).toHaveBeenCalledTimes(2);
  });

  it('replays a search lost with its engine once the replacement arrives', async () => {
    const lost = Object.assign(new Error('owner epoch lost'), {
      errorCode: 'owner-epoch-lost',
    });
    let engineReplaced = () => {};
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(lost)
      .mockResolvedValueOnce(page(['seamus']));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: {
          search,
          onCacheGenerationChanged: (listener) => {
            engineReplaced = () =>
              listener({ storage: 'preserved', queue: 'preserved' });
            return () => {};
          },
        },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.error()).toBe(lost));
    expect(list.isSearching()).toBe(true);

    engineReplaced();
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seamus' }])
    );
    expect(list.isSearching()).toBe(false);
  });

  it('asks again for a first answer that ended before any owner was ready', async () => {
    const timedOut = new Error('cache search timeout');
    let ownerReady = () => {};
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(timedOut)
      .mockResolvedValueOnce(page(['seamus']));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: {
          search,
          onOwnerReady: (listener) => {
            ownerReady = listener;
            return () => {};
          },
        },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.error()).toBe(timedOut));

    ownerReady();
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seamus' }])
    );
    ownerReady();
    await Promise.resolve();
    expect(search).toHaveBeenCalledTimes(2);
  });

  it('stops reporting a refused search as pending after the limit, and still replays it when the engine arrives', async () => {
    vi.useFakeTimers();
    const refused = Object.assign(new Error('cache reads unavailable'), {
      errorCode: 'owner-handoff-blocked',
    });
    let engineReplaced = () => {};
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(refused)
      .mockResolvedValueOnce(page(['seamus']));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: {
          search,
          onCacheGenerationChanged: (listener) => {
            engineReplaced = () =>
              listener({ storage: 'preserved', queue: 'preserved' });
            return () => {};
          },
        },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.advanceTimersByTimeAsync(0);
    expect(list.error()).toBe(refused);
    expect(list.isSearching()).toBe(true);

    await vi.advanceTimersByTimeAsync(UNANSWERED_SEARCH_LIMIT_MS - 1);
    expect(list.isSearching()).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(list.isSearching()).toBe(false);

    engineReplaced();
    await vi.advanceTimersByTimeAsync(0);
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seamus' }]);
  });

  it('stops reporting a search the host never answers as pending after the limit', async () => {
    vi.useFakeTimers();
    const search = vi.fn(() => new Promise<SearchCachePage>(() => {}));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.advanceTimersByTimeAsync(UNANSWERED_SEARCH_LIMIT_MS - 1);
    expect(list.isSearching()).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(list.isSearching()).toBe(false);
  });

  it('lists the rows a page has before the ones a slower read adds, then lists them in rank order', async () => {
    const [revision, setRevision] = createSignal(0);
    const late = deferred<{ id: string }[]>();
    const search = vi.fn(async () => page(['a', 'b', 'c']));
    const project = vi
      .fn()
      .mockResolvedValueOnce({
        rows: [{ id: 'a' }, { id: 'c' }],
        complete: late.promise,
      })
      .mockResolvedValue([{ id: 'a' }, { id: 'b' }, { id: 'c' }]);
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note', 'email'],
        revision,
        searchTerm: () => 'sea',
        materialize: project,
      })
    );
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'a' }, { id: 'c' }])
    );
    expect(list.isSearching()).toBe(false);
    // A cache change waits for the page's late rows, then replays.
    setRevision(1);
    expect(search).toHaveBeenCalledOnce();

    late.resolve([{ id: 'a' }, { id: 'b' }, { id: 'c' }]);
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'a' }, { id: 'b' }, { id: 'c' }])
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(search).toHaveBeenCalledTimes(2);
    expect(
      exporter
        .getFinishedSpans()
        .filter((span) => span.name === 'quick_access.complete_rows')
        .map(({ attributes }) => [
          attributes['search.completion_count'],
          attributes['search.result_count'],
          attributes['search.page_count'],
        ])
    ).toEqual([[1, 3, undefined]]);
  });

  it('records how many cached rows each search page read, when the engine says', async () => {
    const [term, setTerm] = createSignal('sea');
    const search = vi
      .fn()
      .mockResolvedValueOnce({ ...page(['a']), scannedRows: 23_000 })
      .mockResolvedValue(page(['a']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['channel'],
        revision: () => 0,
        searchTerm: term,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    setTerm('sean');
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(
      exporter
        .getFinishedSpans()
        .filter((span) => span.name === 'quick_access.search_page')
        .map(({ attributes }) => attributes['search.scanned_rows'])
    ).toEqual([23_000, undefined]);
  });

  it('keeps a shown row its pending late read may list again through a replay and a new query, until that read answers', async () => {
    const [revision, setRevision] = createSignal(0);
    const [term, setTerm] = createSignal('sea');
    const first = deferred<{ id: string; v?: number }[]>();
    const replay = deferred<{ id: string; v?: number }[]>();
    const typed = deferred<{ id: string; v?: number }[]>();
    const search = vi.fn(async () => page(['a', 'b', 'c']));
    // Each answer lists a and c at once; only the late read says whether b
    // joins them.
    const project = vi
      .fn()
      .mockResolvedValueOnce({
        rows: [{ id: 'a' }, { id: 'c' }],
        complete: first.promise,
        pendingIds: ['b'],
      })
      .mockResolvedValueOnce({
        rows: [{ id: 'a', v: 2 }, { id: 'c' }],
        complete: replay.promise,
        pendingIds: ['b'],
      })
      .mockResolvedValueOnce({
        rows: [{ id: 'a', v: 3 }, { id: 'c' }],
        complete: typed.promise,
        pendingIds: ['b'],
      });
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note', 'email'],
        revision,
        searchTerm: term,
        filterPreviousItems: (items) => items,
        materialize: project,
      })
    );
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'a' }, { id: 'c' }])
    );
    first.resolve([{ id: 'a' }, { id: 'b' }, { id: 'c' }]);
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'a' }, { id: 'b' }, { id: 'c' }])
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));

    // A cache change replays the search; its own rows arrive before its
    // late read, and b stays where it was meanwhile.
    setRevision(1);
    await vi.waitFor(() => expect(list.items()[0]).toEqual({ id: 'a', v: 2 }));
    expect(list.items()).toEqual([{ id: 'a', v: 2 }, { id: 'b' }, { id: 'c' }]);
    replay.resolve([{ id: 'a', v: 2 }, { id: 'b' }, { id: 'c' }]);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([{ id: 'a', v: 2 }, { id: 'b' }, { id: 'c' }]);

    // So does a new query, which starts from the rows still matching it.
    setTerm('sear');
    await vi.waitFor(() => expect(list.items()[0]).toEqual({ id: 'a', v: 3 }));
    expect(list.items()).toEqual([{ id: 'a', v: 3 }, { id: 'b' }, { id: 'c' }]);
    // This late read leaves b out, so b goes.
    typed.resolve([{ id: 'a', v: 3 }, { id: 'c' }]);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([{ id: 'a', v: 3 }, { id: 'c' }]);
  });

  it("drops a superseded query's late rows and tells its row loader it was superseded", async () => {
    const [query, setQuery] = createSignal('sea');
    const late = deferred<{ id: string }[]>();
    const signals: AbortSignal[] = [];
    const list = root(() =>
      createProjectedList({
        host: {
          search: async ({ query }: SearchCacheArgs) => page([query ?? '']),
        },
        buckets: ['note', 'email'],
        revision: () => 0,
        searchTerm: query,
        materialize: async (documents, _query, signal) => {
          signals.push(signal);
          const rows = documents.map((document) => ({
            id: document.recordKey,
          }));
          return signals.length === 1 ? { rows, complete: late.promise } : rows;
        },
      })
    );
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:sea' }])
    );
    setQuery('seam');
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seam' }])
    );
    expect(signals.map((signal) => signal.aborted)).toEqual([true, false]);
    // Only the new query's search has ended; the superseded one waits on its
    // late read.
    expect(searchSpanAttributes()).toHaveLength(1);

    late.resolve([{ id: 'shared' }, { id: 'GraphqlSoupDocument:sea' }]);
    // Its search ends once it has handled that answer.
    await vi.waitFor(() => expect(searchSpanAttributes()).toHaveLength(2));
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:seam' }]);
  });

  it('tells the host to release a search once another query supersedes it', async () => {
    const [query, setQuery] = createSignal('to');
    const signals: (AbortSignal | undefined)[] = [];
    const search = vi.fn(
      (_args: SearchCacheArgs, options?: { signal?: AbortSignal }) => {
        signals.push(options?.signal);
        return new Promise<SearchCachePage>(() => {});
      }
    );
    const dispose = createRoot((disposeRoot) => {
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: query,
        materialize,
      });
      return disposeRoot;
    });
    await vi.waitFor(() => expect(signals).toHaveLength(1));
    expect(signals[0]?.aborted).toBe(false);

    setQuery('todo');
    await vi.waitFor(() => expect(signals).toHaveLength(2));
    expect(signals[0]?.aborted).toBe(true);
    expect(signals[1]?.aborted).toBe(false);

    dispose();
    expect(signals[1]?.aborted).toBe(true);
  });

  it('does not replay other failed searches when the engine is replaced', async () => {
    let engineReplaced = () => {};
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(new Error('Cache unavailable'));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const list = root(() =>
      createProjectedList({
        host: {
          search,
          onCacheGenerationChanged: (listener) => {
            engineReplaced = () =>
              listener({ storage: 'preserved', queue: 'preserved' });
            return () => {};
          },
        },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: () => 'sea',
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.error()).toBeDefined());
    expect(list.isSearching()).toBe(false);
    engineReplaced();
    await Promise.resolve();
    expect(search).toHaveBeenCalledTimes(1);
  });

  it.each(['buckets', 'disable'] as const)(
    'does not retain matches when %s changes',
    async (change) => {
      const [buckets, setBuckets] = createSignal<Bucket[]>(['note']);
      const [enabled, setEnabled] = createSignal(true);
      const pending = deferred<SearchCachePage>();
      const search = vi
        .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
        .mockResolvedValueOnce(page(['seamus']))
        .mockReturnValueOnce(pending.promise);
      const list = root(() =>
        createProjectedList({
          host: { search },
          get buckets() {
            return buckets();
          },
          revision: () => 0,
          enabled,
          filterPreviousItems: (items) => items,
          materialize,
        })
      );
      await vi.waitFor(() => expect(list.items()).toHaveLength(1));
      if (change === 'buckets') setBuckets(['task']);
      else setEnabled(false);
      expect(list.items()).toEqual([]);
    }
  );

  it('removes nonmatches immediately and ignores an obsolete query completion', async () => {
    const [query, setQuery] = createSignal('sea');
    const obsolete = deferred<SearchCachePage>();
    const latest = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['seamus']))
      .mockReturnValueOnce(obsolete.promise)
      .mockReturnValueOnce(latest.promise);
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: query,
        filterPreviousItems: (items, term) =>
          items.filter((item) => item.id.includes(term)),
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    setQuery('seam');
    expect(list.items()).toHaveLength(1);
    setQuery('xyz');
    expect(list.items()).toEqual([]);
    obsolete.resolve(page(['seamus']));
    await obsolete.promise;
    expect(list.items()).toEqual([]);
    expect(list.isLoading()).toBe(true);
    latest.resolve(page([]));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([]);
  });

  it('follows the local browse cursor, deduplicates hits, and stops at the last page', async () => {
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(ids(50), true))
      .mockResolvedValueOnce(page(['49', ...ids(30, 50)]));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(50));
    expect(list.hasMore()).toBe(true);
    await list.loadMore();
    expect(search.mock.calls[1][0]).toMatchObject({
      query: '',
      limit: 50,
      cursor: { recordKey: 'GraphqlSoupDocument:49', timestampMs: 1 },
    });
    expect(list.items()).toHaveLength(80);
    expect(list.hasMore()).toBe(false);
    await list.loadMore();
    expect(search).toHaveBeenCalledTimes(2);
  });

  it.each(['search', 'materialize'] as const)(
    'publishes a slow %s during continuous revisions and coalesces a follow-up',
    async (stage) => {
      const [revision, setRevision] = createSignal(0);
      const first = deferred<SearchCachePage>();
      const firstMaterialization = deferred<{ id: string }[]>();
      const followUp = deferred<SearchCachePage>();
      const search = vi
        .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
        .mockReturnValueOnce(
          stage === 'search' ? first.promise : Promise.resolve(page(['first']))
        )
        .mockReturnValueOnce(followUp.promise);
      const project = vi.fn(materialize);
      if (stage === 'materialize')
        project.mockReturnValueOnce(firstMaterialization.promise);
      const list = root(() =>
        createProjectedList({
          host: { search },
          buckets: ['note'],
          revision,
          materialize: project,
        })
      );
      if (stage === 'materialize')
        await vi.waitFor(() => expect(project).toHaveBeenCalledOnce());
      for (let i = 1; i <= 8; i++) setRevision(i);
      expect(search).toHaveBeenCalledOnce();
      first.resolve(page(['first']));
      firstMaterialization.resolve([{ id: 'GraphqlSoupDocument:first' }]);
      await vi.waitFor(() =>
        expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:first' }])
      );
      expect(search).toHaveBeenCalledTimes(2);
      expect(list.isLoading()).toBe(true);
      followUp.resolve(page(['latest']));
      await vi.waitFor(() => expect(list.isLoading()).toBe(false));
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:latest' }]);
      expect(search).toHaveBeenCalledTimes(2);
    }
  );

  it('commits a load-more page before replaying the enlarged window after hydration', async () => {
    const [revision, setRevision] = createSignal(0);
    const next = deferred<SearchCachePage>();
    const replay = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['one'], true))
      .mockReturnValueOnce(next.promise)
      .mockReturnValueOnce(replay.promise)
      .mockResolvedValueOnce(page(['two', 'new']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    const append = list.loadMore();
    setRevision(1);
    setRevision(2);
    expect(search).toHaveBeenCalledTimes(2);
    next.resolve(page(['two'], true));
    await append;
    expect(list.items()).toHaveLength(2);
    expect(search).toHaveBeenCalledTimes(3);
    expect(search.mock.calls[2][0].cursor).toBeUndefined();
    replay.resolve(page(['one'], true));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toHaveLength(3);
    expect(search).toHaveBeenCalledTimes(4);
  });

  it.each(['query', 'buckets', 'disable', 'dispose'] as const)(
    'drops a queued refresh and late results on %s changes',
    async (change) => {
      const [revision, setRevision] = createSignal(0);
      const [query, setQuery] = createSignal('old');
      const [buckets, setBuckets] = createSignal<Bucket[]>(['note']);
      const [enabled, setEnabled] = createSignal(true);
      const obsolete = deferred<SearchCachePage>();
      const search = vi
        .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
        .mockReturnValueOnce(obsolete.promise)
        .mockResolvedValue(page(['new']));
      const list = root(() =>
        createProjectedList({
          host: { search },
          get buckets() {
            return buckets();
          },
          revision,
          searchTerm: query,
          enabled,
          materialize,
        })
      );
      setRevision(1);
      expect(search).toHaveBeenCalledOnce();
      if (change === 'query') setQuery('new');
      if (change === 'buckets') setBuckets(['task']);
      if (change === 'disable') setEnabled(false);
      if (change === 'dispose')
        cleanups.splice(0).forEach((cleanup) => cleanup());
      obsolete.resolve(page(['old']));
      const replaced = change === 'query' || change === 'buckets';
      await vi.waitFor(() =>
        expect(list.items()).toEqual(
          replaced ? [{ id: 'GraphqlSoupDocument:new' }] : []
        )
      );
      await obsolete.promise;
      await Promise.resolve();
      expect(search).toHaveBeenCalledTimes(replaced ? 2 : 1);
    }
  );

  it('resets the loaded window and cursor when reactive buckets change', async () => {
    const [buckets, setBuckets] = createSignal<Bucket[]>([
      'note',
      'crm_company',
    ]);
    const refresh = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['one'], true))
      .mockResolvedValueOnce(page(['two'], true))
      .mockReturnValueOnce(refresh.promise)
      .mockResolvedValueOnce(page(['last']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        get buckets() {
          return buckets();
        },
        revision: () => 0,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    await list.loadMore();
    expect(list.items()).toHaveLength(2);

    setBuckets(['note']);
    expect(list.items()).toEqual([]);
    expect(search.mock.calls[2][0]).toMatchObject({ buckets: ['note'] });
    expect(search.mock.calls[2][0].cursor).toBeUndefined();
    refresh.resolve(page(['new'], true));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(search).toHaveBeenCalledTimes(3);
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:new' }]);
    await list.loadMore();
    expect(search.mock.calls[3][0].cursor?.recordKey).toBe(
      'GraphqlSoupDocument:new'
    );
    expect(list.items()).toHaveLength(2);
  });

  it('ignores in-flight results for buckets that are no longer enabled', async () => {
    const [buckets, setBuckets] = createSignal<Bucket[]>([
      'crm_company',
      'note',
    ]);
    const pending = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce(page(['note']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        get buckets() {
          return buckets();
        },
        revision: () => 0,
        materialize,
      })
    );
    setBuckets(['note']);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    pending.resolve({
      documents: [document('company', 'crm_company')],
      nextCursor: null,
    });
    await pending.promise;
    await Promise.resolve();
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:note' }]);
    expect(search).toHaveBeenCalledTimes(2);
  });

  it('replays the loaded window after hydration, retaining visible rows while it refreshes', async () => {
    const [revision, setRevision] = createSignal(0);
    const refresh = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['one'], true))
      .mockResolvedValueOnce(page(['two']))
      .mockReturnValueOnce(refresh.promise)
      .mockResolvedValueOnce(page(['two', 'newly-hydrated']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    await list.loadMore();
    setRevision(1);
    expect(list.items()).toHaveLength(2);
    refresh.resolve(page(['one'], true));
    await vi.waitFor(() => expect(list.items()).toHaveLength(3));
    expect(search).toHaveBeenCalledTimes(4);
  });

  it.each([
    { stage: 'search', failurePage: 1 },
    { stage: 'search', failurePage: 2 },
    { stage: 'materialize', failurePage: 1 },
    { stage: 'materialize', failurePage: 2 },
  ])(
    'retains the committed window after $stage fails on replay page $failurePage',
    async ({ stage, failurePage }) => {
      const [revision, setRevision] = createSignal(0);
      let replaying = false;
      let replayPage = 0;
      vi.spyOn(console, 'warn').mockImplementation(() => {});
      const search = vi.fn(
        async (args: SearchCacheArgs): Promise<SearchCachePage> => {
          if (replaying) {
            replayPage += 1;
            if (stage === 'search' && replayPage === failurePage)
              throw new Error('cache search unavailable');
            return page([`refreshed-${replayPage}`], true);
          }
          if (!args.cursor) return page(['one'], true);
          if (args.cursor.recordKey === 'GraphqlSoupDocument:one')
            return page(['two'], true);
          if (args.cursor.recordKey === 'GraphqlSoupDocument:two')
            return page(['three']);
          throw new Error('pagination used an uncommitted cursor');
        }
      );
      const list = root(() =>
        createProjectedList({
          host: { search },
          buckets: ['note'],
          revision,
          materialize: async (documents) => {
            if (
              replaying &&
              stage === 'materialize' &&
              replayPage === failurePage
            )
              throw new Error('cache materialization unavailable');
            return materialize(documents);
          },
        })
      );
      await vi.waitFor(() => expect(list.hasMore()).toBe(true));
      await list.loadMore();
      const committedRows = list.items();
      expect(committedRows).toEqual([
        { id: 'GraphqlSoupDocument:one' },
        { id: 'GraphqlSoupDocument:two' },
      ]);

      // Repeated failures must retain the same committed cursor, including when
      // part of a multi-page replay already succeeded before the error.
      replaying = true;
      for (const revision of [1, 2]) {
        replayPage = 0;
        setRevision(revision);
        await vi.waitFor(() => expect(list.isLoading()).toBe(false));
        expect(replayPage).toBe(failurePage);
        expect(list.items()).toBe(committedRows);
        expect(list.hasMore()).toBe(true);
        expect(list.isLoadingMore()).toBe(false);
      }

      replaying = false;
      await list.loadMore();
      expect(search.mock.calls.at(-1)?.[0].cursor).toEqual({
        recordKey: 'GraphqlSoupDocument:two',
        timestampMs: 1,
      });
      expect(list.items()).toEqual([
        ...committedRows,
        { id: 'GraphqlSoupDocument:three' },
      ]);
      expect(list.hasMore()).toBe(false);
    }
  );

  it('does not carry a failed replay cursor into a different query', async () => {
    const [revision, setRevision] = createSignal(0);
    const [query, setQuery] = createSignal('');
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['old'], true))
      .mockRejectedValueOnce(new Error('replay failed'))
      .mockResolvedValueOnce(page(['new']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        searchTerm: query,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    setRevision(1);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.hasMore()).toBe(true);
    setQuery('new');
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(search.mock.calls[2][0].cursor).toBeUndefined();
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:new' }]);
    expect(list.hasMore()).toBe(false);
    await list.loadMore();
    expect(search).toHaveBeenCalledTimes(3);
  });

  it('searches only materializable buckets before applying the limit', async () => {
    const unsupportedHits = Array.from({ length: 500 }, (_, i) =>
      document(`session-${i}`, 'agent_session')
    );
    const search = vi.fn(
      async (args: SearchCacheArgs): Promise<SearchCachePage> => ({
        documents: [...unsupportedHits, document('target')]
          .filter((hit) => args.buckets?.includes(hit.bucket))
          .slice(0, args.limit),
        nextCursor: null,
      })
    );
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: exclude('person'),
        revision: () => 0,
        searchTerm: () => 'target',
        materialize,
      })
    );
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:target' }])
    );
    expect(search.mock.calls[0][0].buckets).not.toEqual(
      expect.arrayContaining(['agent_session'])
    );
    expect(search.mock.calls[0][0].buckets).toEqual(
      expect.arrayContaining(['crm_company'])
    );
    expect(search.mock.calls[0][0].buckets).not.toEqual(
      expect.arrayContaining(['agent_session'])
    );
  });

  it('never interprets an unsupported-only list as an all-bucket search', async () => {
    const search = vi.fn();
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['person', 'agent_session'],
        revision: () => 0,
        materialize,
      })
    );
    expect(list.items()).toEqual([]);
    expect(list.hasMore()).toBe(false);
    expect(search).not.toHaveBeenCalled();
  });

  it('continues past incomplete or duplicate pages instead of stranding scroll pagination', async () => {
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['incomplete'], true))
      .mockResolvedValueOnce(page(['one'], true))
      .mockResolvedValueOnce(page(['one'], true))
      .mockResolvedValueOnce(page(['two']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        materialize: async (documents) =>
          materialize(
            documents.filter((doc) => !doc.recordKey.endsWith('incomplete'))
          ),
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    await list.loadMore();
    expect(list.items()).toHaveLength(2);
    expect(search).toHaveBeenCalledTimes(4);
  });

  it('bounds incomplete scans, preserves the cursor, and resumes on the next action', async () => {
    const [revision, setRevision] = createSignal(0);
    const search = vi.fn(
      async (args: SearchCacheArgs): Promise<SearchCachePage> => {
        const next = args.cursor
          ? Number(args.cursor.recordKey.split(':')[1]) + 1
          : 1;
        return page([String(next)], true);
      }
    );
    const project = vi.fn(materialize).mockResolvedValue([]);
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize: project,
      })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(search).toHaveBeenCalledTimes(MAX_BROWSE_PAGES_PER_LOAD);
    expect(list.items()).toEqual([]);
    expect(list.hasMore()).toBe(true);
    setRevision(1);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(search).toHaveBeenCalledTimes(MAX_BROWSE_PAGES_PER_LOAD * 2);
    await list.loadMore();
    expect(search).toHaveBeenCalledTimes(MAX_BROWSE_PAGES_PER_LOAD * 3);
    expect(list.hasMore()).toBe(true);
    project.mockImplementation(materialize);
    await list.loadMore();
    expect(search.mock.calls.at(-1)?.[0].cursor?.recordKey).toBe(
      `GraphqlSoupDocument:${MAX_BROWSE_PAGES_PER_LOAD * 2}`
    );
    expect(list.items()).toEqual([
      { id: `GraphqlSoupDocument:${MAX_BROWSE_PAGES_PER_LOAD * 2 + 1}` },
    ]);
  });

  it('drops an obsolete in-flight page when the query changes', async () => {
    const [query, setQuery] = createSignal('');
    const obsolete = deferred<SearchCachePage>();
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['old'], true))
      .mockReturnValueOnce(obsolete.promise)
      .mockResolvedValueOnce(page(['new']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        searchTerm: query,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    const loading = list.loadMore();
    setQuery('new');
    expect(list.items()).toEqual([]);
    await vi.waitFor(() =>
      expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:new' }])
    );
    obsolete.resolve(page(['obsolete']));
    await loading;
    expect(list.items()).toEqual([{ id: 'GraphqlSoupDocument:new' }]);
    expect(search.mock.calls[2][0]).toMatchObject({ query: 'new', limit: 500 });
    expect(search.mock.calls[2][0].cursor).toBeUndefined();
  });

  it('coalesces simultaneous loadMore calls and retains rows on failure', async () => {
    const next = deferred<SearchCachePage>();
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockResolvedValueOnce(page(['one'], true))
      .mockReturnValueOnce(next.promise)
      .mockRejectedValueOnce(new Error('cache unavailable'))
      .mockResolvedValueOnce(page(['three']));
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        materialize,
      })
    );
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    const pending = list.loadMore();
    expect(list.isLoadingMore()).toBe(true);
    await list.loadMore();
    expect(search).toHaveBeenCalledTimes(2);
    next.resolve(page(['two'], true));
    await pending;
    await list.loadMore();
    expect(list.items()).toHaveLength(2);
    expect(list.isLoadingMore()).toBe(false);
    expect(list.hasMore()).toBe(true);
    await list.loadMore();
    expect(list.items()).toHaveLength(3);
    warning.mockRestore();
  });

  it('disabling and disposing prevent late results from populating a list', async () => {
    const [enabled, setEnabled] = createSignal(true);
    const pending = deferred<SearchCachePage>();
    const search = vi.fn().mockReturnValue(pending.promise);
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision: () => 0,
        enabled,
        materialize,
      })
    );
    setEnabled(false);
    pending.resolve(page(['late']));
    await pending.promise;
    expect(list.items()).toEqual([]);
    expect(list.isLoading()).toBe(false);
    expect(list.hasMore()).toBe(false);
    cleanups.splice(0).forEach((cleanup) => cleanup());
  });

  it('records why and where a search failed on its span, without the message', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const [revision, setRevision] = createSignal(0);
    const search = vi
      .fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>()
      .mockRejectedValueOnce(new Error('cache worker timeout: search'))
      .mockResolvedValue(page(['seamus']));
    const refused = Object.assign(
      new Error('cache reads unavailable after owner handoff timeout'),
      { errorCode: 'owner-handoff-blocked' }
    );
    const list = root(() =>
      createProjectedList({
        host: { search },
        buckets: ['note'],
        revision,
        materialize: vi.fn().mockRejectedValueOnce(refused),
      })
    );
    await vi.waitFor(() => expect(searchSpanAttributes()).toHaveLength(1));
    setRevision(1);
    await vi.waitFor(() => expect(searchSpanAttributes()).toHaveLength(2));

    expect(searchSpanAttributes()).toEqual([
      { status: SpanStatusCode.ERROR, kind: 'timeout', phase: 'search_page' },
      {
        status: SpanStatusCode.ERROR,
        kind: 'owner-handoff-blocked',
        phase: 'materialize',
      },
    ]);
    expect(list.error()).toBe(refused);
    expect(
      exporter
        .getFinishedSpans()
        .find((span) => span.name === 'quick_access.search')?.status.message
    ).toBe('Quick Access cache search failed');
  });
});
