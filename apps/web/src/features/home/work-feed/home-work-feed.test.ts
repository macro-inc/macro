import type { CombinedError } from '@urql/core';
import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { HomeViewState } from '../types';
import type { WorkFeedPages } from './queries/work-feed-query';

vi.mock('@app/features/soup', async () => ({
  ...(await import('@app/features/soup/collection/rows')),
  ...(await import('@app/features/soup/collection/row-store')),
}));
vi.mock('@app/features/soup/entity-notifications', () => ({
  withEntityNotifications: (entity: unknown) => entity,
}));
vi.mock('@entity', async () => ({
  ...(await import('@entity/types/entity')),
  ...(await import('@entity/utils/notification')),
}));
vi.mock('@notifications', async () => await import('@notifications/types'));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({ notificationsByEntity: () => ({}) }),
}));
vi.mock('@queries/notification/revalidation', () => ({
  revalidateNotificationReaders: vi.fn(),
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: () => undefined,
  getGraphqlSoupClient: vi.fn(),
  subscribeGraphqlSoupReconnected: vi.fn(),
}));
const feed = vi.hoisted(() => ({
  data: undefined as WorkFeedPages | undefined,
  error: null as CombinedError | null,
}));
vi.mock('./primitives/work-feed', () => ({
  createWorkFeed: () => ({
    query: {
      get data() {
        return feed.data;
      },
      get error() {
        return feed.error;
      },
      isFetching: false,
      isFetchingNextPage: false,
      hasNextPage: false,
    },
    entries: () => feed.data?.entries ?? [],
    refetch: async () => {},
    markDone: { canComplete: () => undefined, prepare: () => undefined },
  }),
}));

const { useWorkFeedHomeDataSource } = await import('./home-work-feed');

const offline = new Error('[Network] error sending request') as CombinedError;

function source() {
  return createRoot((dispose) => {
    const [state] = createStore<
      Pick<HomeViewState, 'tab' | 'groupBy' | 'facets'>
    >({ tab: 'signal', groupBy: 'date', facets: {} });
    const result = useWorkFeedHomeDataSource(state, { enabled: () => true });
    return { result, dispose };
  });
}

describe('useWorkFeedHomeDataSource', () => {
  afterEach(() => {
    feed.data = undefined;
    feed.error = null;
  });

  it('reports the error when no page ever loaded', () => {
    feed.error = offline;
    const { result, dispose } = source();
    expect(result.error()).toBe(offline);
    expect(result.warning()).toBeUndefined();
    dispose();
  });

  it('keeps a loaded empty feed and warns when its refresh fails', () => {
    feed.data = { entries: [], cursors: [null] };
    feed.error = offline;
    const { result, dispose } = source();
    expect(result.error()).toBeUndefined();
    expect(result.warning()).toBe('Home could not be refreshed.');
    expect(result.items()).toEqual([]);
    dispose();
  });
});
