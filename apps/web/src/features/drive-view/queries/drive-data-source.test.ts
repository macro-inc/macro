import type { SoupSearchPoolEntry } from '@app/features/soup/search';
import type { DocumentEntity, EntityData } from '@entity';
import type {
  CacheChangeHints,
  CacheRevision,
  EntityFilterCacheArgs,
  EntityFilterCacheResult,
} from '@graphql-cache/protocol';
import type { SoupEntityFilter } from '@queries/soup/items';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DriveSelection } from '../context/drive-source';

const mocks = vi.hoisted(() => ({
  entityPool: [] as SoupSearchPoolEntry[],
  soup: {
    isPending: false,
    isSuccess: true,
    isLoading: false,
    isFetching: false,
    isPlaceholderData: false,
    isFetchingNextPage: false,
    hasNextPage: false,
    error: null as unknown,
    data: { entities: [] as EntityData[] },
    refresh: vi.fn(async () => {}),
    fetchNextPage: vi.fn(async () => {}),
  },
  soupOptions: undefined as (() => unknown) | undefined,
  search: {
    error: undefined as Error | undefined,
    isFetchNextPageError: false,
    refetch: vi.fn(async () => {}),
  },
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (_args: unknown, options?: () => unknown) => {
    // The Drive list registers first; the search catalog after it.
    mocks.soupOptions ??= options;
    return mocks.soup;
  },
}));
vi.mock('@app/features/soup/entity-notifications', () => ({
  withEntityNotifications: (entity: unknown) => entity,
}));
vi.mock('@app/features/soup/search', async () => {
  const utils = await import('@app/features/soup/search/utils');
  return {
    ...utils,
    useOptionalSearchContext: () => ({
      entityPool: () => () => mocks.entityPool,
    }),
    createSearchState: ({
      text,
      localPool,
    }: {
      text: () => string;
      localPool?: () => SoupSearchPoolEntry[];
    }) => {
      const localMatches = () => {
        const query = text().trim();
        if (!query) return [];
        const pool = localPool?.() ?? [];
        const ranked = utils.createSoupFreshSearch('me')(pool, query);
        const named = new Map(
          utils
            .nameFuzzySearchFilter(
              ranked.map((hit) => hit.item.data),
              query
            )
            .map((entity) => [entity.id, entity])
        );
        return ranked
          .flatMap(({ item }) => {
            const match = named.get(item.data.id);
            return match ? [match] : [];
          })
          .slice(0, 3);
      };
      return {
        isSearching: () => !!text().trim(),
        data: localMatches,
        isLocalSearchSettling: () => false,
        isFetching: () => false,
        featuredIds: () => localMatches().map((entity) => entity.id),
        error: () => mocks.search.error,
        usesServiceSearch: () => true,
        searchQuery: {
          get isFetchNextPageError() {
            return mocks.search.isFetchNextPageError;
          },
        },
        hasNextPage: () => false,
        isFetchingNextPage: () => false,
        refresh: async () => {},
        refetch: mocks.search.refetch,
        fetchNextPage: async () => {},
      };
    },
  };
});

import {
  createDriveDataSource,
  type DriveSearchCacheHost,
} from './drive-data-source';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  mocks.entityPool = [];
  mocks.soupOptions = undefined;
  mocks.soup.error = null;
  mocks.search.error = undefined;
  mocks.search.isFetchNextPageError = false;
  vi.clearAllMocks();
});

function setup(cacheHost?: () => DriveSearchCacheHost | undefined) {
  mocks.soup.data = {
    entities: [
      {
        type: 'database',
        id: 'db',
        name: 'Book Organizer',
        ownerId: 'me',
        createdAt: '2026-09-01T00:00:00Z',
        updatedAt: '2026-09-03T00:00:00Z',
        grant: 'owner',
      },
      {
        type: 'document',
        id: 'doc',
        name: 'Reading notes',
        ownerId: 'me',
        fileType: 'md',
        createdAt: '2026-09-01T00:00:00Z',
        updatedAt: '2026-09-02T00:00:00Z',
      },
    ] as EntityData[],
  };
  mocks.soup.hasNextPage = false;
  mocks.soup.error = null;
  mocks.soup.isSuccess = true;
  return createRoot((cleanup) => {
    dispose = cleanup;
    const [selection, setSelection] = createSignal<DriveSelection>({
      location: { kind: 'tab', tab: 'owned' },
      scope: 'default',
      sort: 'updated_at',
      search: '',
      facets: {},
    });
    const source = createDriveDataSource({
      selection,
      userId: () => 'me',
      tagSets: () => [],
      tagSetsReady: () => true,
      // Notification enrichment is replaced above; this capability is unused.
      notificationSource: {} as never,
      cacheHost,
    });
    return { source, setSelection, selection };
  });
}

describe('Drive databases and forms from Soup', () => {
  it("lists the page's databases among its files, in its order", () => {
    const { source } = setup();
    expect(source.items().map((row) => row.entity.name)).toEqual([
      'Book Organizer',
      'Reading notes',
    ]);
  });

  it("matches the location's databases by name while searching, and applies type facets", () => {
    const { source, setSelection, selection } = setup();
    setSelection({
      ...selection(),
      search: 'organizer',
      facets: { type: ['database'] },
    });
    expect(source.items().map((row) => row.entity.id)).toEqual(['db']);
    setSelection({ ...selection(), facets: { type: ['doc-markdown'] } });
    expect(source.items()).toHaveLength(0);
  });

  it("retries a failed search catalog read from the list's Try again", async () => {
    const { source, setSelection, selection } = setup();
    setSelection({ ...selection(), search: 'organizer' });
    mocks.soup.error = new Error('catalog unavailable');
    await expect(source.loadMore()).rejects.toBe(mocks.soup.error);
    expect(mocks.soup.refresh).toHaveBeenCalledOnce();
  });

  it("retries a search whose first page failed from the list's Try again", async () => {
    const { source, setSelection, selection } = setup();
    setSelection({ ...selection(), search: 'organizer' });
    mocks.search.error = new Error('search unavailable');
    await expect(source.loadMore()).rejects.toBe(mocks.search.error);
    expect(mocks.search.refetch).toHaveBeenCalledOnce();
    expect(mocks.soup.refresh).not.toHaveBeenCalled();
  });

  it('refreshes the one Soup list', async () => {
    const { source } = setup();
    await source.refresh();
    expect(mocks.soup.refresh).toHaveBeenCalledOnce();
  });

  it("reports a failed page as the list's error", () => {
    const { source } = setup();
    mocks.soup.error = new Error('files unavailable');
    mocks.soup.isSuccess = false;
    expect(source.error()).toBe(mocks.soup.error);
  });
});

describe('Drive cache membership', () => {
  it('admits mapped rows in the open location without blocking cache-verified document inserts', () => {
    setup();
    const options = mocks.soupOptions;
    if (!options) throw new Error('the Drive source queries Soup');
    const { meta } = options() as {
      meta: { insertFilter?: SoupEntityFilter; itemFilter: SoupEntityFilter };
    };
    const mine = {
      type: 'document',
      id: 'mine',
      name: 'Mine',
      ownerId: 'me',
      fileType: 'md',
    } as EntityData;
    const theirs = { ...mine, id: 'theirs', ownerId: 'other' } as EntityData;
    expect(meta.itemFilter(mine)).toBe(true);
    expect(meta.itemFilter(theirs)).toBe(false);
    // Feed inserts are already evaluated by the local cache against Drive's
    // documentFilter (including isEmailAttachment), so no insertFilter blocks them.
    expect(meta.insertFilter).toBeUndefined();
  });
});

function uuidForIndex(index: number): string {
  return `00000000-0000-4000-8000-${String(index).padStart(12, '0')}`;
}

function doc(
  id: string,
  name: string,
  ownerId = 'me',
  updatedAt = '2026-09-02T00:00:00Z',
  fileType: DocumentEntity['fileType'] = 'md'
): DocumentEntity {
  return {
    type: 'document',
    id,
    name,
    ownerId,
    fileType,
    createdAt: '2026-09-01T00:00:00Z',
    updatedAt,
  } as DocumentEntity;
}

type DocumentProjection =
  | { readonly kind: 'complete'; readonly isEmailAttachment: boolean }
  | { readonly kind: 'incomplete' };

function collectIdLiterals(expr: unknown, out: string[]): void {
  if (typeof expr !== 'object' || expr === null) return;
  if ('literal' in expr && typeof expr.literal === 'object' && expr.literal) {
    const id = (expr.literal as { id?: unknown }).id;
    if (typeof id === 'string') out.push(id);
    return;
  }
  if ('or' in expr && typeof expr.or === 'object' && expr.or) {
    const branch = expr.or as { left?: unknown; right?: unknown };
    collectIdLiterals(branch.left, out);
    collectIdLiterals(branch.right, out);
  }
}

function parseScopedDocumentFilter(filters: Record<string, unknown>): {
  ids: string[];
  wantsAttachment: boolean;
} {
  const documentFilter = filters.documentFilter as
    | {
        and?: {
          left?: unknown;
          right?: { literal?: { isEmailAttachment?: boolean } };
        };
      }
    | undefined;
  const ids: string[] = [];
  collectIdLiterals(documentFilter?.and?.left, ids);
  const value = documentFilter?.and?.right?.literal?.isEmailAttachment;
  if (ids.length < 2 || typeof value !== 'boolean') {
    throw new Error(
      'expected seeded ID list (>= 2 values) paired with isEmailAttachment literal'
    );
  }
  return { ids, wantsAttachment: value };
}

function createFakeSearchCacheHost(
  initial: Readonly<Record<string, DocumentProjection>>
) {
  const projections = new Map<string, DocumentProjection>(
    Object.entries(initial)
  );
  const changeListeners = new Set<
    (revision: CacheRevision, changes?: CacheChangeHints) => void
  >();
  const generationListeners = new Set<() => void>();
  let revisionCounter = 1;
  const calls: Array<{
    args: EntityFilterCacheArgs;
    filterIdCount: number;
    returnedKeyCount: number;
  }> = [];

  const host: DriveSearchCacheHost = {
    entityFilter: async (args): Promise<EntityFilterCacheResult> => {
      const { ids, wantsAttachment } = parseScopedDocumentFilter(args.filters);
      const filterIds = new Set(ids);
      const keys: string[] = [];
      const retainedKeys: string[] = [];
      for (const entry of args.baseline ?? []) {
        const prefix = 'GraphqlSoupDocument:';
        if (!entry.key.startsWith(prefix)) continue;
        const id = entry.key.slice(prefix.length);
        if (!filterIds.has(id)) continue;
        const state = projections.get(id);
        if (!state) continue;
        if (state.kind === 'incomplete') {
          keys.push(entry.key);
          retainedKeys.push(entry.key);
        } else if (state.isEmailAttachment === wantsAttachment) {
          keys.push(entry.key);
        }
      }
      calls.push({
        args,
        filterIdCount: ids.length,
        returnedKeyCount: keys.length,
      });
      const revision = String(revisionCounter) as CacheRevision;
      return {
        kind: 'reconciled',
        revision,
        keys,
        retainedKeys,
        optimistic: false,
      };
    },
    onCacheChanged: (listener) => {
      changeListeners.add(listener);
      return () => {
        changeListeners.delete(listener);
      };
    },
    onCacheGenerationChanged: (listener) => {
      generationListeners.add(listener);
      return () => {
        generationListeners.delete(listener);
      };
    },
  };

  return {
    host,
    calls,
    setProjection(id: string, projection: DocumentProjection | undefined) {
      if (projection === undefined) projections.delete(id);
      else projections.set(id, projection);
    },
    notifyChange(changes?: CacheChangeHints) {
      revisionCounter += 1;
      const revision = String(revisionCounter) as CacheRevision;
      for (const listener of changeListeners) listener(revision, changes);
    },
    notifyGenerationChange() {
      for (const listener of generationListeners) listener();
    },
  };
}

async function flushMicrotasks() {
  for (let i = 0; i < 6; i += 1) {
    await Promise.resolve();
  }
}

describe('Drive local search attachment scoping', () => {
  it('separates regular files and email attachments across scope switches while admitting both in All files', async () => {
    const regularId = uuidForIndex(1);
    const attachId = uuidForIndex(2);
    const regular = doc(regularId, 'Harbor Ledger');
    const attachment = doc(
      attachId,
      'Harbor Receipt-0001',
      'me',
      '2026-09-02T00:00:00Z',
      'pdf'
    );
    mocks.entityPool = [{ data: regular }, { data: attachment }];

    const fakeCache = createFakeSearchCacheHost({
      [regularId]: { kind: 'complete', isEmailAttachment: false },
      [attachId]: { kind: 'complete', isEmailAttachment: true },
    });

    const { source, setSelection, selection } = setup(() => fakeCache.host);
    // Even if query.data still holds rows from a previous scope while search is
    // open or a new Soup page is loading, local search follows cacheProjection.
    mocks.soup.data = { entities: [attachment] };

    setSelection({ ...selection(), scope: 'default', search: 'Harbor' });
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([regularId]);

    mocks.soup.data = { entities: [regular] };
    setSelection({ ...selection(), scope: 'attachments', search: 'Harbor' });
    // Immediately drops previous scope's local matches before async resolution.
    expect(source.items().map((row) => row.entity.id)).toEqual([]);
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([attachId]);

    const callsBeforeAll = fakeCache.calls.length;
    setSelection({ ...selection(), scope: 'all', search: 'Harbor' });
    expect(source.items().map((row) => row.entity.id)).toEqual([
      regularId,
      attachId,
    ]);
    expect(fakeCache.calls.length).toBe(callsBeforeAll);

    setSelection({ ...selection(), scope: 'default', search: 'Receipt' });
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([]);

    // Non-markdown document invalidations ('document' bucket) and empty-match
    // transitions clear stale admitted snapshots immediately.
    setSelection({ ...selection(), scope: 'attachments', search: 'Receipt' });
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([attachId]);

    setSelection({ ...selection(), scope: 'attachments', search: 'Unmatched' });
    expect(source.items()).toHaveLength(0);
    fakeCache.setProjection(attachId, undefined);
    fakeCache.notifyChange({ searchChangedBuckets: ['document'] });
    setSelection({ ...selection(), scope: 'attachments', search: 'Receipt' });
    expect(source.items()).toHaveLength(0);
    await flushMicrotasks();
    expect(source.items()).toHaveLength(0);
  });

  it('matches files filed into a folder from email without asking the cache, and only those under Email attachments', async () => {
    const folderId = uuidForIndex(30);
    const regular = {
      ...doc(uuidForIndex(31), 'Harbor Ledger'),
      projectId: folderId,
    };
    const filed = {
      ...doc(
        uuidForIndex(32),
        'Harbor Invoice',
        'me',
        '2026-09-02T00:00:00Z',
        'pdf'
      ),
      projectId: folderId,
    };
    mocks.entityPool = [{ data: regular }, { data: filed }];
    const fakeCache = createFakeSearchCacheHost({
      [regular.id]: { kind: 'complete', isEmailAttachment: false },
      [filed.id]: { kind: 'complete', isEmailAttachment: true },
    });

    const { source, setSelection, selection } = setup(() => fakeCache.host);
    setSelection({
      ...selection(),
      location: { kind: 'folder', id: folderId },
      search: 'Harbor',
    });
    await flushMicrotasks();
    expect(
      source
        .items()
        .map((row) => row.entity.id)
        .sort()
    ).toEqual([regular.id, filed.id].sort());
    expect(fakeCache.calls).toHaveLength(0);

    setSelection({ ...selection(), scope: 'attachments' });
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([filed.id]);
  });

  it('excludes a Mail-opened attachment whose cache projection is incomplete until projection facts hydrate', async () => {
    const mailAttachId = uuidForIndex(10);
    const mailOpenedAttachment = doc(
      mailAttachId,
      'Quarterly Statement',
      'me',
      '2026-09-02T00:00:00Z',
      'pdf'
    );
    mocks.entityPool = [{ data: mailOpenedAttachment }];

    const fakeCache = createFakeSearchCacheHost({
      [mailAttachId]: { kind: 'incomplete' },
    });

    const { source, setSelection, selection } = setup(() => fakeCache.host);

    setSelection({ ...selection(), scope: 'default', search: 'Quarterly' });
    await flushMicrotasks();
    expect(source.items()).toHaveLength(0);
    // Single-ID checks pad with NIL_UUID so cache_turso uses exact-fact index seeks.
    expect(fakeCache.calls[0]?.filterIdCount).toBe(2);

    // Background sync hydrates complete attachment projection facts without
    // changing the Quick Access search text.
    fakeCache.setProjection(mailAttachId, {
      kind: 'complete',
      isEmailAttachment: true,
    });
    fakeCache.notifyChange({ searchChangedBuckets: [] });
    await flushMicrotasks();
    expect(source.items()).toHaveLength(0);

    setSelection({ ...selection(), scope: 'attachments', search: 'Quarterly' });
    await flushMicrotasks();
    expect(source.items().map((row) => row.entity.id)).toEqual([mailAttachId]);
  });

  it('bounds checked IDs and ignores unrelated cache writes at N and 2N pool sizes', async () => {
    async function measureAtPoolSize(poolSize: number) {
      dispose?.();
      const projections: Record<string, DocumentProjection> = {};
      const entries: SoupSearchPoolEntry[] = [];
      for (let i = 0; i < poolSize; i += 1) {
        const id = uuidForIndex(100 + i);
        const isEmailAttachment = i % 2 === 0;
        projections[id] = { kind: 'complete', isEmailAttachment };
        entries.push({
          data: doc(
            id,
            `Ledger Report ${i}`,
            'me',
            `2026-09-02T00:${String(Math.floor(i / 60) % 60).padStart(2, '0')}:${String(i % 60).padStart(2, '0')}Z`,
            isEmailAttachment ? 'pdf' : 'md'
          ),
        });
      }
      mocks.entityPool = entries;
      const fakeCache = createFakeSearchCacheHost(projections);
      const { source, setSelection, selection } = setup(() => fakeCache.host);

      setSelection({ ...selection(), scope: 'default', search: 'Ledger' });
      await flushMicrotasks();
      expect(fakeCache.calls).toHaveLength(1);
      const baselineLength = fakeCache.calls[0]?.args.baseline?.length ?? 0;
      const filterIdCount = fakeCache.calls[0]?.filterIdCount ?? 0;
      const returnedKeyCount = fakeCache.calls[0]?.returnedKeyCount ?? 0;
      const renderedCount = source.items().length;

      // Narrowing within already-evaluated document IDs issues 0 extra reads.
      setSelection({
        ...selection(),
        scope: 'default',
        search: 'Ledger Report',
      });
      await flushMicrotasks();
      expect(fakeCache.calls).toHaveLength(1);

      // Unrelated writes (channels, people, emails, empty search delta) issue 0 reads.
      fakeCache.notifyChange({ searchChangedBuckets: ['channel'] });
      fakeCache.notifyChange({ searchChangedBuckets: ['person'] });
      fakeCache.notifyChange({ searchChangedBuckets: ['email'] });
      fakeCache.notifyChange({ searchChangedBuckets: [] });
      await flushMicrotasks();
      const readsAfterUnrelatedWrite = fakeCache.calls.length - 1;

      // A binary/PDF document write ('document' bucket) refreshes once.
      fakeCache.notifyChange({ searchChangedBuckets: ['document'] });
      await flushMicrotasks();
      const readsAfterDocumentUpdate =
        fakeCache.calls.length - 1 - readsAfterUnrelatedWrite;

      return {
        baselineLength,
        filterIdCount,
        returnedKeyCount,
        renderedCount,
        readsAfterUnrelatedWrite,
        readsAfterDocumentUpdate,
      };
    }

    const atN = await measureAtPoolSize(200);
    const at2N = await measureAtPoolSize(400);

    expect(atN.baselineLength).toBe(64);
    expect(at2N.baselineLength).toBe(64);
    expect(atN.filterIdCount).toBe(64);
    expect(at2N.filterIdCount).toBe(64);
    expect(atN.returnedKeyCount).toBe(32);
    expect(at2N.returnedKeyCount).toBe(32);
    expect(atN.renderedCount).toBe(3);
    expect(at2N.renderedCount).toBe(3);
    expect(atN.readsAfterUnrelatedWrite).toBe(0);
    expect(at2N.readsAfterUnrelatedWrite).toBe(0);
    expect(atN.readsAfterDocumentUpdate).toBe(1);
    expect(at2N.readsAfterDocumentUpdate).toBe(1);
  });
});
