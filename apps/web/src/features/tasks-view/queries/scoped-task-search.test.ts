import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';

const fixture = vi.hoisted(() => ({
  calls: [] as { args: () => unknown; options: () => unknown }[],
  query: {} as Record<string, unknown>,
}));
vi.mock('@core/util/debounce', async (importOriginal) => ({
  ...((await importOriginal()) as typeof import('@core/util/debounce')),
  debouncedDependent: (value: () => string) => value,
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (args: () => unknown, options: () => unknown) => {
    fixture.calls.push({ args, options });
    return fixture.query;
  },
}));

import {
  createScopedTaskSearch,
  scopedTaskSearchText,
} from './scoped-task-search';
import { buildFlatTaskSoupInput } from './task-query';

it('matches quoted phrases without their quotes', () => {
  expect(scopedTaskSearchText('  "renewal call" ')).toBe('renewal call');
  expect(scopedTaskSearchText(' renewal ')).toBe('renewal');
  expect(scopedTaskSearchText('"')).toBe('"');
});

it('pages the scoped list query by name and stays off without text', () => {
  fixture.calls = [];
  fixture.query = {
    isPending: false,
    isPlaceholderData: false,
    isFetching: false,
    hasNextPage: true,
    isFetchingNextPage: false,
    error: null,
    data: { entities: [{ id: 'task' }] },
    fetchNextPage: vi.fn(),
  };
  createRoot((dispose) => {
    try {
      const [text, setText] = createSignal('');
      const search = createScopedTaskSearch({
        text,
        enabled: () => true,
        input: (nameContains) => ({
          limit: 100,
          filters: {
            crmAssociation: { company: 'acme' },
            documentFilter: { literal: { nameContains } },
          },
        }),
      });
      const call = fixture.calls[0];
      expect(search.isSearching()).toBe(false);
      expect(call?.options()).toEqual({ enabled: false });
      expect(search.data()).toEqual([]);
      expect(search.hasNextPage()).toBe(false);

      setText('renewal');
      expect(call?.options()).toEqual({ enabled: true });
      // Search pages through the scoped query's own cursor.
      expect(call?.args()).toEqual({
        limit: 100,
        filters: {
          crmAssociation: { company: 'acme' },
          documentFilter: { literal: { nameContains: 'renewal' } },
        },
      });
      expect(search.usesServiceSearch()).toBe(true);
      expect(search.data()).toEqual([{ id: 'task' }]);
      expect(search.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });
});

it('keeps CRM activity membership on every scoped search page', () => {
  fixture.calls = [];
  fixture.query = {
    isPending: false,
    isPlaceholderData: false,
    isFetching: false,
    hasNextPage: true,
    isFetchingNextPage: false,
    error: null,
    data: { entities: [] },
    fetchNextPage: vi.fn(),
  };
  createRoot((dispose) => {
    try {
      const [text, setText] = createSignal('renewal');
      const search = createScopedTaskSearch({
        text,
        enabled: () => true,
        input: (nameContains) =>
          buildFlatTaskSoupInput({
            tab: 'team-tasks',
            userId: 'viewer',
            facets: {},
            sort: [],
            groupBy: 'date',
            crm: { type: 'activity' },
            nameContains,
          }),
      });
      const input = () => fixture.calls[0]?.args() as SoupInitialInput;
      expect(input().filters?.crmAssociation).toEqual({ activity: true });
      expect(input().filters?.documentFilter).toEqual({
        and: {
          left: { literal: { subType: 'TASK' } },
          right: { literal: { nameContains: 'renewal' } },
        },
      });
      expect(input()).not.toHaveProperty('groupBy');
      setText('call');
      expect(input().filters?.crmAssociation).toEqual({ activity: true });
      expect(search.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });
});
