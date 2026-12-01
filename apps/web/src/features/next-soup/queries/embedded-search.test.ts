import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import {
  NO_SEARCH_OPERATOR_NAMES,
  type SearchOperatorLookup,
} from '../core/search-operator-filters';

const capture = vi.hoisted(() => ({
  serviceRows: [] as unknown[],
  browse: undefined as
    | { options: () => { enabled: boolean }; request: () => { body: unknown } }
    | undefined,
}));
vi.mock('../../soup/search', () => ({
  createSearchState: () => ({
    data: () => capture.serviceRows,
    isLoading: () => false,
    error: () => undefined,
    hasNextPage: () => false,
    isFetchingNextPage: () => false,
    fetchNextPage: async () => {},
  }),
  useOptionalSearchContext: () => undefined,
}));
vi.mock('@queries/soup/items', () => ({
  useSoupAstItemsQuery: (
    request: () => { body: unknown },
    options: () => { enabled: boolean }
  ) => {
    capture.browse = { request, options };
    return { isPending: false, isFetching: false };
  },
}));

const { createEmbeddedSearchSource } = await import('./embedded-search');

it('keeps the channel messages the service found while the channel list is still loading', () => {
  createRoot((dispose) => {
    const message = {
      type: 'channel_message',
      id: 'channel-launch:message-1',
      channelId: 'channel-launch',
      channelName: 'Launch',
      channelType: 'public',
      messageId: 'message-1',
      target: { messageId: 'message-1' },
      senderId: 'macro|ana@example.com',
      content: 'budget',
      name: 'Launch',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    } as unknown as EntityData;
    const task = {
      type: 'document',
      id: 'task-1',
      name: 'budget',
      subType: { type: 'task' },
      fileType: 'md',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    } as unknown as EntityData;
    capture.serviceRows = [message, task];
    // The lookup knows no channel yet; the service resolved `launch` itself,
    // and `in:` still keeps the results to the kinds it reaches.
    for (const typed of ['in:launch budget', 'in:#launch budget']) {
      const source = createEmbeddedSearchSource({
        text: () => typed,
        bindings: () => [],
        enabled: () => true,
        operatorLookup: () => NO_SEARCH_OPERATOR_NAMES,
      });
      expect(source.items(), typed).toEqual([message]);
    }
    dispose();
  });
});

it('waits while the names an operator alone gives are still loading, then lists them', () => {
  createRoot((dispose) => {
    const [loaded, setLoaded] = createSignal(false);
    const lookup = (): SearchOperatorLookup => ({
      ...NO_SEARCH_OPERATOR_NAMES,
      tags: (name) =>
        loaded() && name === 'finance'
          ? [{ propertyId: 'prop-1', optionId: 'opt-finance' }]
          : [],
      pending: (kind) => kind === 'tag' && !loaded(),
    });
    const source = createEmbeddedSearchSource({
      text: () => 'tag:finance',
      bindings: () => [],
      enabled: () => true,
      operatorLookup: lookup,
    });
    expect(capture.browse?.options().enabled, 'the list is not asked').toBe(
      false
    );
    expect(source.loading(), 'shown loading, not as nothing found').toBe(true);
    expect(source.items()).toEqual([]);

    setLoaded(true);
    expect(capture.browse?.options().enabled).toBe(true);
    expect(JSON.stringify(capture.browse?.request().body)).toContain(
      'opt-finance'
    );
    dispose();
  });
});
