import { queryClient } from '@queries/client';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { usePrDetail } from './pr-detail';

const mocks = vi.hoisted(() => ({
  readMergeOptions: vi.fn(),
  readSourceContext: vi.fn(),
}));

vi.mock('@app/observability/flow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/observability/flow')>()),
  usePending: () => {},
}));
vi.mock('./prDiscussionSource', () => ({
  createPrDiscussionSource: () => ({}),
}));
// Soup's by-ID read has not answered.
vi.mock('./queries', () => ({
  usePrForeignEntityQuery: () => ({
    data: undefined,
    status: 'pending',
    isPending: true,
    isLoading: true,
    refetch: async () => {},
  }),
}));
vi.mock('@queries/storage/github-pull-requests', () => ({
  fetchGithubPullRequestMergeOptions: mocks.readMergeOptions,
  fetchGithubPullRequestMergeability: vi.fn(),
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getGithubPullRequest: mocks.readSourceContext },
}));
vi.mock('@queries/auth/account-scope', () => ({
  assertQueryAccount: () => {},
  currentQueryAccount: () => ({ userId: 'viewer', session: 1 }),
  isCurrentQueryAccount: () => true,
}));

afterEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
});

describe('usePrDetail', () => {
  it('reads merge options from the source record before Soup answers', async () => {
    mocks.readSourceContext.mockResolvedValue(
      ok({ owner: 'acme', repo: 'app', number: 7, linkedMacroUsers: {} })
    );
    mocks.readMergeOptions.mockResolvedValue({ autoMerge: null });

    const dispose = createRoot((dispose) => {
      usePrDetail(() => 'pr-1', {
        mergeOptions: () => true,
        sourceContext: () => true,
      });
      return dispose;
    });
    try {
      await vi.waitFor(() =>
        expect(mocks.readMergeOptions).toHaveBeenCalledExactlyOnceWith({
          owner: 'acme',
          repo: 'app',
          number: 7,
        })
      );
    } finally {
      dispose();
    }
  });
});
