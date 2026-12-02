import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useSavedViews } from './saved-views';

const list = vi.hoisted(() => ({
  data: undefined,
  error: null as Error | null,
  isPending: true,
  hasNextPage: false,
  isFetchingNextPage: false,
  fetchNextPage: async () => {},
  refetch: vi.fn(async (_options?: unknown) => ({ error: undefined })),
}));

vi.mock('@app/lib/urql-solid/create-urql-infinite-query', () => ({
  createUrqlInfiniteQuery: () => list,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
}));
vi.mock('./saved-view-changes', () => ({
  refreshOnSavedViewChanges: () => {},
}));

describe('useSavedViews', () => {
  it('stops loading once the first page fails', () => {
    list.isPending = false;
    list.error = new Error('network');
    createRoot((dispose) => {
      const views = useSavedViews({ viewerId: () => 'viewer', kind: 'email' });
      expect(views.error()).toBe(list.error);
      expect(views.loading()).toBe(false);
      dispose();
    });
  });
});

describe('saved view revalidation', () => {
  const visibility = vi.spyOn(document, 'visibilityState', 'get');
  afterEach(() => visibility.mockReset());

  it('reads again when the tab becomes visible, not on window focus', async () => {
    list.refetch.mockClear();
    const dispose = createRoot((dispose) => {
      useSavedViews({ viewerId: () => 'viewer', kind: 'email' });
      return dispose;
    });
    await Promise.resolve();

    visibility.mockReturnValue('visible');
    window.dispatchEvent(new Event('focus'));
    expect(list.refetch).not.toHaveBeenCalled();

    visibility.mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    expect(list.refetch).not.toHaveBeenCalled();

    visibility.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    expect(list.refetch).toHaveBeenCalledExactlyOnceWith({
      requestPolicy: 'network-only',
    });
    dispose();

    document.dispatchEvent(new Event('visibilitychange'));
    expect(list.refetch).toHaveBeenCalledOnce();
  });
});
