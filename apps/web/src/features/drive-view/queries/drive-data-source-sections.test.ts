import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DriveSelection } from '../context/drive-source';

type FakeQuery = {
  input: () => unknown;
  options: () => { enabled?: boolean };
  isPending: boolean;
  isLoading: boolean;
  isFetching: boolean;
  isPlaceholderData: boolean;
  isFetchingNextPage: boolean;
  isFetchNextPageError: boolean;
  hasNextPage: boolean;
  hasPageData: boolean;
  error: unknown;
  data: { entities: EntityData[] };
  refresh: ReturnType<typeof vi.fn>;
  fetchNextPage: ReturnType<typeof vi.fn>;
};

const mocks = vi.hoisted(() => ({
  queries: [] as FakeQuery[],
  // Shapes each query as it registers; the fakes are not reactive.
  arrange: undefined as ((query: FakeQuery, index: number) => void) | undefined,
}));

vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (input: () => unknown, options: () => unknown) => {
    const query: FakeQuery = {
      input,
      options: options as FakeQuery['options'],
      isPending: false,
      isLoading: false,
      isFetching: false,
      isPlaceholderData: false,
      isFetchingNextPage: false,
      isFetchNextPageError: false,
      hasNextPage: false,
      hasPageData: true,
      error: null,
      data: { entities: [] },
      refresh: vi.fn(async () => {}),
      fetchNextPage: vi.fn(async () => {}),
    };
    mocks.arrange?.(query, mocks.queries.length);
    mocks.queries.push(query);
    return query;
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
    error: () => undefined,
    usesServiceSearch: () => true,
    searchQuery: { isFetchNextPageError: false },
    hasNextPage: () => false,
    isFetchingNextPage: () => false,
    refresh: async () => {},
    refetch: async () => {},
    fetchNextPage: async () => {},
  }),
}));

import { createDriveDataSource } from './drive-data-source';

const sharedDoc = (id: string): EntityData =>
  ({
    type: 'document',
    id,
    name: `${id}.md`,
    ownerId: 'someone-else',
    fileType: 'md',
    createdAt: '2026-09-01T00:00:00Z',
    updatedAt: '2026-09-02T00:00:00Z',
  }) as EntityData;

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  mocks.queries = [];
  mocks.arrange = undefined;
});

function setup(redesign: boolean) {
  return createRoot((cleanup) => {
    dispose = cleanup;
    const [selection, setSelection] = createSignal<DriveSelection>({
      location: { kind: 'tab', tab: 'shared' },
      scope: 'default',
      sort: 'updated_at',
      search: '',
      facets: {},
    });
    const source = createDriveDataSource({
      selection,
      redesignEnabled: () => redesign,
      userId: () => 'me',
      tagSets: () => [],
      tagSetsReady: () => true,
      notificationSource: {} as never,
    });
    // Registration order: the Drive list, its two sections, the catalog.
    const [main, direct, team] = mocks.queries;
    return { source, setSelection, main: main!, direct: direct!, team: team! };
  });
}

const sendsShareSource = (query: FakeQuery, value: string) =>
  JSON.stringify(query.input()).includes(`"shareSource":"${value}"`);

describe("Drive's Shared with me sections", () => {
  it('reads one server-filtered query per section on the redesign All tab', () => {
    const { main, direct, team } = setup(true);

    expect(main.options().enabled).toBe(false);
    expect(direct.options().enabled).toBe(true);
    expect(team.options().enabled).toBe(true);
    expect(sendsShareSource(direct, 'DIRECT')).toBe(true);
    expect(sendsShareSource(team, 'TEAM_OR_CHANNEL')).toBe(true);
  });

  it('keeps flag-off Drive on its single feed', () => {
    const { source, main, direct, team } = setup(false);

    expect(main.options().enabled).toBe(true);
    expect(direct.options().enabled).toBe(false);
    expect(team.options().enabled).toBe(false);
    expect(source.sharedSections?.()).toBeUndefined();
  });

  it('goes back to one feed for a scoped tab or a search', () => {
    const { source, setSelection, main, direct } = setup(true);

    setSelection((current) => ({
      ...current,
      facets: { 'share-source': ['direct'] },
    }));
    expect(main.options().enabled).toBe(true);
    expect(direct.options().enabled).toBe(false);
    expect(source.sharedSections?.()).toBeUndefined();

    setSelection((current) => ({ ...current, facets: {}, search: 'plan' }));
    expect(direct.options().enabled).toBe(false);
    expect(source.sharedSections?.()).toBeUndefined();
  });

  it('pages each section on its own and lists an item once, under Direct', async () => {
    mocks.arrange = (query, index) => {
      if (index === 1) {
        query.data = { entities: [sharedDoc('a'), sharedDoc('both')] };
        query.hasNextPage = true;
      }
      if (index === 2)
        query.data = { entities: [sharedDoc('both'), sharedDoc('c')] };
    };
    const { source, direct, team } = setup(true);
    const sections = source.sharedSections?.() ?? [];

    expect(
      source
        .items()
        .flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []))
        .sort()
    ).toEqual(['a', 'both', 'c']);
    expect(sections[0]?.has('both')).toBe(true);
    expect(sections[1]?.has('c')).toBe(true);
    const [directSection, teamSection] = sections;
    expect(directSection?.scope).toBe('direct');
    expect(directSection?.hasMore()).toBe(true);
    expect(teamSection?.hasMore()).toBe(false);

    await directSection?.loadMore();
    await teamSection?.loadMore();
    expect(direct.fetchNextPage).toHaveBeenCalledTimes(1);
    expect(team.fetchNextPage).not.toHaveBeenCalled();
  });

  it('leaves paging to the sections: the list has no next page of its own', async () => {
    mocks.arrange = (query, index) => {
      if (index === 1) query.hasNextPage = true;
      if (index === 2) query.hasNextPage = true;
    };
    const { source, direct, team } = setup(true);

    expect(source.hasMore()).toBe(false);
    await source.loadMore();
    expect(direct.fetchNextPage).not.toHaveBeenCalled();
    expect(team.fetchNextPage).not.toHaveBeenCalled();
  });

  it('keeps a section whose first page failed, with a retry, instead of an empty Drive', async () => {
    const failure = new Error('offline');
    mocks.arrange = (query, index) => {
      if (index === 1 || index === 2) {
        query.error = failure;
        query.hasPageData = false;
        query.data = { entities: [] };
      }
    };
    const { source, direct, team } = setup(true);
    const [directSection] = source.sharedSections?.() ?? [];

    expect(source.hasData()).toBe(false);
    expect(source.error()).toBe(failure);
    expect(directSection?.failed()).toBe(true);

    // The section's own Try again reads its first page again.
    await expect(directSection?.loadMore()).rejects.toBe(failure);
    expect(direct.refresh).toHaveBeenCalledTimes(1);
    expect(direct.fetchNextPage).not.toHaveBeenCalled();

    // The list's retry reads every failed section again.
    await expect(source.loadMore()).rejects.toBe(failure);
    expect(direct.refresh).toHaveBeenCalledTimes(2);
    expect(team.refresh).toHaveBeenCalledTimes(1);
  });
});
