import { queryClient } from '@queries/client';
import {
  handlePullRequestUpdated,
  invalidatePullRequestMentions,
} from '@queries/storage/pr-mention-sync';
import { authServiceClient } from '@service-auth/client';
import { QueryObserver } from '@tanstack/query-core';
import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PullRequestState } from '../core/pull-request';
import {
  lastReportedPullRequestState,
  pullRequestStatsQueryOptions,
} from './pull-request-stats';

vi.mock('@queries/auth/account-scope', () => ({
  currentQueryAccount: () => ({ userId: 'viewer', session: 1 }),
  isCurrentQueryAccount: (captured: { userId: string; session: number }) =>
    captured.userId === 'viewer' && captured.session === 1,
}));
vi.mock('@service-auth/client', () => ({
  authServiceClient: { enrichGithubPullRequests: vi.fn() },
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/query-core');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});

const reference = {
  owner: 'macro-inc',
  repo: 'macro',
  number: 42,
  githubKey: 'macro-inc/macro/pull/42',
  displayName: 'macro-inc/macro#42',
  url: 'https://github.com/macro-inc/macro/pull/42',
};
const enrich = vi.mocked(authServiceClient.enrichGithubPullRequests);

beforeEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
});

describe('GitHub PR statistics', () => {
  it('requests the linked PR and returns GitHub totals unchanged', async () => {
    enrich.mockResolvedValue(
      ok({
        pullRequests: [
          { ...reference, name: 'PR title', additions: 728, deletions: 193 },
        ],
      })
    );
    expect(await pullRequestStatsQueryOptions(reference.url).queryFn()).toEqual(
      { title: 'PR title', counts: { additions: 728, deletions: 193 } }
    );
    expect(enrich).toHaveBeenCalledWith({ pullRequests: [reference] });
  });

  it('preserves real zero totals', async () => {
    enrich.mockResolvedValue(
      ok({ pullRequests: [{ ...reference, additions: 0, deletions: 0 }] })
    );
    expect(await pullRequestStatsQueryOptions(reference.url).queryFn()).toEqual(
      { title: undefined, counts: { additions: 0, deletions: 0 } }
    );
  });

  it('treats missing enrichment as unavailable rather than zero', async () => {
    enrich.mockResolvedValue(ok({ pullRequests: [reference] }));
    expect(await pullRequestStatsQueryOptions(reference.url).queryFn()).toEqual(
      { title: undefined, counts: undefined }
    );
  });

  it('does not substitute another PR or partial counts', async () => {
    enrich.mockResolvedValue(
      ok({
        pullRequests: [
          {
            ...reference,
            githubKey: 'other/repo/pull/1',
            additions: 8,
            deletions: 9,
          },
        ],
      })
    );
    expect(
      await pullRequestStatsQueryOptions(reference.url).queryFn()
    ).toBeNull();
    enrich.mockResolvedValue(
      ok({ pullRequests: [{ ...reference, additions: 8, deletions: null }] })
    );
    expect(await pullRequestStatsQueryOptions(reference.url).queryFn()).toEqual(
      { title: undefined, counts: undefined }
    );
  });

  it('reports GitHub state of the PR, and none it does not know', async () => {
    for (const status of ['open', 'merged', 'closed'] as const) {
      enrich.mockResolvedValue(
        ok({ pullRequests: [{ ...reference, status }] })
      );
      expect(
        (await pullRequestStatsQueryOptions(reference.url).queryFn())?.state
      ).toBe(status);
    }
    enrich.mockResolvedValue(
      ok({ pullRequests: [{ ...reference, status: null }] })
    );
    expect(
      (await pullRequestStatsQueryOptions(reference.url).queryFn())?.state
    ).toBeUndefined();
  });

  it('reads the state GitHub last reported in any cached capture of the PR', () => {
    const report = (
      state: PullRequestState | undefined,
      capture: string,
      updatedAt: number,
      url = reference.url
    ) =>
      queryClient.setQueryData(
        pullRequestStatsQueryOptions(url, capture).queryKey,
        { title: undefined, state, counts: undefined },
        { updatedAt }
      );
    report('closed', 'capture-1', 1);
    report('open', 'capture-2', 2);
    expect(lastReportedPullRequestState(reference.url)).toBe('open');
    report('merged', 'capture-3', 3);
    // A slower read from before the merge, a read without a state, or the
    // same PR linked in other casing never forgets it.
    report('open', 'capture-4', 4);
    const relinked = 'https://github.com/Macro-Inc/Macro/pull/42';
    report(undefined, 'capture-5', 5, relinked);
    expect(lastReportedPullRequestState(relinked)).toBe('merged');
    expect(
      lastReportedPullRequestState('https://github.com/macro-inc/macro/pull/43')
    ).toBeUndefined();
  });

  it('carries the last reported state through a refresh that has none', async () => {
    const refresh = async (status: PullRequestState | null) => {
      enrich.mockResolvedValue(
        ok({ pullRequests: [{ ...reference, status }] })
      );
      await queryClient.fetchQuery({
        ...pullRequestStatsQueryOptions(reference.url, 'capture-1'),
        staleTime: 0,
      });
    };
    await refresh('merged');
    await refresh(null);
    expect(lastReportedPullRequestState(reference.url)).toBe('merged');
  });

  it('preserves the PR title when GitHub totals are unavailable', async () => {
    enrich.mockResolvedValue(
      ok({ pullRequests: [{ ...reference, name: 'PR title' }] })
    );
    expect(await pullRequestStatsQueryOptions(reference.url).queryFn()).toEqual(
      {
        title: 'PR title',
        counts: undefined,
      }
    );
    expect(enrich).toHaveBeenCalledTimes(1);
  });
  it('accepts canonical response identity for a differently cased URL', async () => {
    enrich.mockResolvedValue(
      ok({
        pullRequests: [
          { ...reference, name: 'PR title', additions: 8, deletions: 3 },
        ],
      })
    );
    const options = pullRequestStatsQueryOptions(
      'https://github.com/MACRO-INC/MACRO/pull/42'
    );
    expect(options.queryKey).toEqual(
      pullRequestStatsQueryOptions(reference.url).queryKey
    );
    expect(await options.queryFn()).toEqual({
      title: 'PR title',
      counts: { additions: 8, deletions: 3 },
    });
  });
  it('does not request statistics without a PR', async () => {
    for (const url of [undefined, 'not a PR']) {
      const query = pullRequestStatsQueryOptions(url);
      expect(query.enabled).toBe(false);
      expect(await query.queryFn()).toBeNull();
    }
    expect(enrich).not.toHaveBeenCalled();
  });

  it('propagates GitHub authentication errors without inventing totals', async () => {
    enrich.mockResolvedValue(
      err([{ code: 'REAUTHENTICATION_REQUIRED', message: 'Reconnect GitHub' }])
    );
    await expect(
      pullRequestStatsQueryOptions(reference.url).queryFn()
    ).rejects.toThrow();
  });

  it('isolates PRs and captures without periodic polling', () => {
    const first = pullRequestStatsQueryOptions(reference.url, 'capture-1');
    expect(first.queryKey).not.toEqual(
      pullRequestStatsQueryOptions(reference.url, 'capture-2').queryKey
    );
    expect(first.queryKey).not.toEqual(
      pullRequestStatsQueryOptions(
        'https://github.com/macro-inc/macro/pull/43',
        'capture-1'
      ).queryKey
    );
    expect('refetchInterval' in first).toBe(false);
    expect(first.staleTime).toBeGreaterThan(0);
    expect(first.refetchOnWindowFocus).toBe(true);
    expect(first.refetchOnReconnect).toBe(true);
  });
  it('refreshes fresh statistics for every matching capture, not another PR', async () => {
    enrich.mockImplementation(async ({ pullRequests }) =>
      ok({
        pullRequests: pullRequests.map((pr) => ({
          ...pr,
          name: 'After push',
          additions: 8,
          deletions: 3,
        })),
      })
    );
    const first = pullRequestStatsQueryOptions(
      'https://github.com/MACRO-INC/MACRO/pull/42',
      'first'
    );
    const second = pullRequestStatsQueryOptions(reference.url, 'second');
    const inactive = pullRequestStatsQueryOptions(reference.url, 'inactive');
    const other = pullRequestStatsQueryOptions(
      'https://github.com/macro-inc/macro/pull/43',
      'other'
    );
    const before = {
      title: 'Before push',
      counts: { additions: 1, deletions: 2 },
    };
    for (const options of [first, second, inactive, other])
      queryClient.setQueryData(options.queryKey, before);
    const observers = [first, second, other].map(
      (options) => new QueryObserver(queryClient, options)
    );
    const stops = observers.map((observer) => observer.subscribe(() => {}));
    try {
      expect(enrich).not.toHaveBeenCalled();
      await handlePullRequestUpdated({
        id: '019f0000-0000-7000-8000-000000000001',
        foreignEntityId: reference.githubKey,
        foreignEntitySource: 'github_pull_request',
        storedForId: 'macro|test@example.com',
        storedForAuthEntity: 'user',
        metadata: {},
        createdAt: '2026-09-14T00:00:00Z',
        updatedAt: '2026-09-14T00:01:00Z',
      });
      const after = {
        title: 'After push',
        counts: { additions: 8, deletions: 3 },
      };
      expect(queryClient.getQueryData(first.queryKey)).toEqual(after);
      expect(queryClient.getQueryData(second.queryKey)).toEqual(after);
      expect(queryClient.getQueryData(other.queryKey)).toEqual(before);
      expect(queryClient.getQueryState(other.queryKey)?.isInvalidated).toBe(
        false
      );
      expect(queryClient.getQueryState(inactive.queryKey)?.isInvalidated).toBe(
        true
      );
      expect(
        enrich.mock.calls.map(([request]) => request.pullRequests[0]?.number)
      ).toEqual([42, 42]);
    } finally {
      stops.forEach((stop) => stop());
      observers.forEach((observer) => observer.destroy());
    }
  });

  it('replaces an in-flight first statistics read after a push', async () => {
    let release!: (
      response: Awaited<
        ReturnType<typeof authServiceClient.enrichGithubPullRequests>
      >
    ) => void;
    let announce!: () => void;
    const started = new Promise<void>((resolve) => {
      announce = resolve;
    });
    enrich.mockImplementationOnce(() => {
      announce();
      return new Promise((resolve) => {
        release = resolve;
      });
    });
    enrich.mockResolvedValueOnce(
      ok({
        pullRequests: [
          { ...reference, name: 'After push', additions: 8, deletions: 3 },
        ],
      })
    );
    const options = pullRequestStatsQueryOptions(reference.url, 'pending');
    const observer = new QueryObserver(queryClient, options);
    const stop = observer.subscribe(() => {});
    try {
      await started;
      const push = handlePullRequestUpdated({
        id: '019f0000-0000-7000-8000-000000000001',
        foreignEntityId: reference.githubKey,
        foreignEntitySource: 'github_pull_request',
        storedForId: 'macro|test@example.com',
        storedForAuthEntity: 'user',
        metadata: {},
        createdAt: '2026-09-14T00:00:00Z',
        updatedAt: '2026-09-14T00:01:00Z',
      });
      release(
        ok({
          pullRequests: [
            { ...reference, name: 'Before push', additions: 1, deletions: 2 },
          ],
        })
      );
      await push;
      expect(queryClient.getQueryData(options.queryKey)).toEqual({
        title: 'After push',
        counts: { additions: 8, deletions: 3 },
      });
      expect(enrich).toHaveBeenCalledTimes(2);
    } finally {
      stop();
      observer.destroy();
    }
  });

  it('recovers fresh statistics when the live connection reopens', async () => {
    enrich.mockResolvedValue(
      ok({
        pullRequests: [
          { ...reference, name: 'After reconnect', additions: 9, deletions: 4 },
        ],
      })
    );
    const options = pullRequestStatsQueryOptions(reference.url, 'reconnect');
    queryClient.setQueryData(options.queryKey, {
      title: 'Before reconnect',
      counts: { additions: 1, deletions: 2 },
    });
    const observer = new QueryObserver(queryClient, options);
    let announce!: () => void;
    const changed = new Promise<void>((resolve) => {
      announce = resolve;
    });
    const stop = observer.subscribe((result) => {
      if (result.data?.title === 'After reconnect') announce();
    });
    try {
      invalidatePullRequestMentions();
      await changed;
      expect(queryClient.getQueryData(options.queryKey)).toEqual({
        title: 'After reconnect',
        counts: { additions: 9, deletions: 4 },
      });
      expect(enrich).toHaveBeenCalledOnce();
    } finally {
      stop();
      observer.destroy();
    }
  });
});
