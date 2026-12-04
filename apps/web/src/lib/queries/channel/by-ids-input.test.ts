import fc from 'fast-check';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const flatQuery = vi.hoisted(() => ({
  data: vi.fn(),
  error: vi.fn(),
  isSupported: vi.fn(() => true),
  isEnabled: vi.fn(() => true),
  isLoading: vi.fn(() => false),
  isFetching: vi.fn(() => false),
  isFetchingNextPage: vi.fn(() => false),
  isFetchNextPageError: vi.fn(() => false),
  isPlaceholderData: vi.fn(() => false),
  hasNextPage: vi.fn(() => false),
  hasPageData: vi.fn(() => false),
  fetchNextPage: vi.fn(async () => undefined),
  resetToInitialPage: vi.fn(),
  refresh: vi.fn(async () => undefined),
}));
const reportUntranslatable = vi.hoisted(() => vi.fn());

vi.mock('@queries/soup/graphql/items', () => ({
  createGraphqlSoupItemsQuery: vi.fn(() => flatQuery),
}));
vi.mock('@queries/soup/graphql/grouped-items', () => ({
  createGraphqlGroupedSoupItemsQuery: vi.fn(() => flatQuery),
}));
vi.mock('@queries/soup/graphql/untranslatable', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  reportUntranslatableSoupList: reportUntranslatable,
}));
vi.mock('@entity', async () => await import('@entity/types/entity'));
vi.mock('./register-notification-refresh', () => ({
  registerChannelNotificationRefresh: vi.fn(),
}));

import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { createGraphqlSoupItemsQuery } from '@queries/soup/graphql/items';
import { channelsByIdsSoupInput, useChannelsByIdsQuery } from './by-ids';

/** The channel IDs the recorded first pages were sent for. */
function channelIds(count: number): string[] {
  return Array.from(
    { length: count },
    (_, index) => `00000000-0000-4000-800b-${String(index).padStart(12, '0')}`
  );
}

/** Every `channelId` literal in a filter, in order. */
function channelIdLiterals(value: unknown): string[] {
  if (typeof value !== 'object' || value === null) return [];
  return Object.entries(value).flatMap(([key, entry]) =>
    key === 'channelId' && typeof entry === 'string'
      ? [entry]
      : channelIdLiterals(entry)
  );
}

function mount(ids: () => readonly string[]) {
  return createRoot((dispose) => {
    const query = useChannelsByIdsQuery(ids);
    const [input, options] = vi.mocked(createGraphqlSoupItemsQuery).mock
      .calls[0];
    return { dispose, query, input, options };
  });
}

describe('channels by ID', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('sends the first page and input key it sent before, at every batch size', () => {
    // 40 and 80 IDs sit either side of the depth-62 regrouping; 500 is a full batch.
    for (const count of [1, 40, 80, 250, 500]) {
      const input = channelsByIdsSoupInput(channelIds(count));
      expect(input).toBeDefined();
      expect(firstPageRecord(input!, 'channel-list')).toEqual(
        recordedFirstPage(`channels.by-ids.${count}`)
      );
    }
  });

  it('has no input for an empty batch, so the list is disabled', () => {
    expect(channelsByIdsSoupInput([])).toBeUndefined();
    const { dispose, input, options } = mount(() => []);
    try {
      expect(input()).toBeUndefined();
      expect(options().enabled).toBe(false);
    } finally {
      dispose();
    }
  });

  it('compiles each batch once per membership change', () => {
    const [ids, setIds] = createSignal(channelIds(500));
    const { dispose, input } = mount(ids);
    try {
      const first = input();
      for (let read = 0; read < 20; read += 1) expect(input()).toBe(first);
      setIds(channelIds(2));
      expect(input()).not.toBe(first);
      // One past the batch, so the page shows whether more remain.
      expect(input()?.limit).toBe(3);
    } finally {
      dispose();
    }
  });

  it('builds a GraphQL input for every non-empty batch, so none is unsupported', () => {
    fc.assert(
      fc.property(
        fc.uniqueArray(fc.string(), { minLength: 1, maxLength: 500 }),
        (ids) => {
          vi.mocked(createGraphqlSoupItemsQuery).mockClear();
          const { dispose, query, input, options } = mount(() => ids);
          try {
            expect(query.error).toBeFalsy();
            expect(options().enabled).toBe(true);
            expect(input()?.limit).toBe(Math.min(500, ids.length + 1));
            expect(
              channelIdLiterals(input()?.filters?.channelFilter).sort()
            ).toEqual([...ids].sort());
          } finally {
            dispose();
          }
        }
      ),
      { numRuns: 60, seed: 20261129 }
    );
    expect(reportUntranslatable).not.toHaveBeenCalled();
  });
});
