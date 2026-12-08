import type { EntityData } from '@entity';
import type { SoupEntityFilter } from '@queries/soup/items';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DriveSelection } from '../context/drive-source';

const mocks = vi.hoisted(() => ({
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
vi.mock('@app/features/soup/search', () => ({
  useOptionalSearchContext: () => undefined,
  createSearchState: ({ text }: { text: () => string }) => ({
    isSearching: () => !!text(),
    data: () => [],
    isLocalSearchSettling: () => false,
    isFetching: () => false,
    featuredIds: () => [],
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
  }),
}));

import { createDriveDataSource } from './drive-data-source';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  mocks.soupOptions = undefined;
  mocks.soup.error = null;
  mocks.search.error = undefined;
  mocks.search.isFetchNextPageError = false;
  vi.clearAllMocks();
});
function setup() {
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
  it('admits mapped rows in the open location and leaves scoped documents to the server', () => {
    setup();
    const options = mocks.soupOptions;
    if (!options) throw new Error('the Drive source queries Soup');
    const { meta } = options() as {
      meta: { insertFilter: SoupEntityFilter; itemFilter: SoupEntityFilter };
    };
    const mine = {
      type: 'document',
      id: 'mine',
      name: 'Mine',
      ownerId: 'me',
      fileType: 'md',
    } as EntityData;
    const theirs = { ...mine, id: 'theirs', ownerId: 'other' } as EntityData;
    const chat = {
      type: 'chat',
      id: 'chat',
      name: 'Chat',
      ownerId: 'me',
    } as EntityData;
    expect(meta.itemFilter(mine)).toBe(true);
    expect(meta.itemFilter(theirs)).toBe(false);
    // Inserts carry no attachment status, so a scoped list waits for its page.
    expect(meta.insertFilter(mine)).toBe(false);
    expect(meta.insertFilter(chat)).toBe(true);
  });
});
