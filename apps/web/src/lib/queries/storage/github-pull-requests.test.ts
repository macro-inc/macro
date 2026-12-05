import { err as resultErr, ok as resultOk } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  enrichGithubPullRequests: vi.fn(),
  getDocumentGithubPullRequests: vi.fn(),
  getGithubPullRequest: vi.fn(),
}));

vi.mock('@service-auth/client', () => ({
  authServiceClient: {
    enrichGithubPullRequests: mocks.enrichGithubPullRequests,
  },
}));

vi.mock('@service-storage/client', () => ({
  storageServiceClient: {
    getDocumentGithubPullRequests: mocks.getDocumentGithubPullRequests,
    getGithubPullRequest: mocks.getGithubPullRequest,
  },
}));

import type { ResultError } from '@core/util/result';
import type { EnrichedGithubPullRequest } from '@service-auth/generated/schemas';
import type { GithubPullRequest } from '@service-storage/generated/schemas';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createRoot } from 'solid-js';
import {
  fetchDocumentGithubPullRequests,
  type GithubPullRequestWithDetails,
  githubPullRequestDiscussionQueryOptions,
  useRefreshGithubPullRequest,
} from './github-pull-requests';
import { githubPullRequestRefreshKeys } from './keys';

const rawPullRequest: GithubPullRequest = {
  displayName: 'macro/macro#42',
  githubKey: 'macro/macro/pull/42',
  number: 42,
  owner: 'macro',
  repo: 'macro',
  url: 'https://github.com/macro/macro/pull/42',
};

const rawResponse = { pullRequests: [rawPullRequest] };

const storageMetadataPullRequest: GithubPullRequest = {
  ...rawPullRequest,
  additions: 12,
  checks: [
    {
      conclusion: 'success',
      id: 1001,
      name: 'build',
      status: 'completed',
    },
  ],
  comments: [
    {
      body: 'Stored review comment',
      id: 2001,
      source: 'review_comment',
    },
  ],
  deletions: 3,
  foreignEntityId: 'foreign-entity-1',
  name: 'Stored GitHub metadata',
  status: 'open',
};

function createError(code: string): ResultError<string> {
  return { code, message: code };
}

function createShallowAuthPullRequest(
  pullRequest: GithubPullRequest
): EnrichedGithubPullRequest {
  return {
    displayName: pullRequest.displayName,
    githubKey: pullRequest.githubKey,
    number: pullRequest.number,
    owner: pullRequest.owner,
    repo: pullRequest.repo,
    url: pullRequest.url,
  };
}

beforeEach(() => {
  mocks.enrichGithubPullRequests.mockReset();
  mocks.getDocumentGithubPullRequests.mockReset();
  mocks.getGithubPullRequest.mockReset();

  mocks.getDocumentGithubPullRequests.mockResolvedValue(resultOk(rawResponse));
});

describe('explicit PR discussion reads', () => {
  it('returns complete discussion without replacing Soup-owned PR metadata', async () => {
    const comments = [
      { id: 2001, source: 'review_comment', body: 'Full discussion' },
    ];
    const reviewThreads = [
      { id: 'thread', commentIds: [2001], isResolved: true },
    ];
    mocks.getGithubPullRequest.mockResolvedValue(
      resultOk({
        ...rawPullRequest,
        status: 'closed',
        comments,
        reviewThreads,
      })
    );
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const result = await client.fetchQuery(
      githubPullRequestDiscussionQueryOptions('pr-1')
    );
    expect(result).toEqual({ comments, reviewThreads });
    expect(result).not.toHaveProperty('status');
    client.clear();
  });

  it('cannot overwrite refreshed discussion when a cancelled read finishes late', async () => {
    let release: (() => void) | undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    mocks.getGithubPullRequest
      .mockImplementationOnce(async () => {
        await gate;
        return resultOk({
          comments: [{ id: 1, body: 'old' }],
          reviewThreads: [],
        });
      })
      .mockResolvedValueOnce(
        resultOk({ comments: [{ id: 2, body: 'new' }], reviewThreads: [] })
      );
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const options = githubPullRequestDiscussionQueryOptions('pr-1');
    const old = client.fetchQuery(options).catch(() => undefined);
    await client.cancelQueries({ queryKey: options.queryKey });
    const current = await client.fetchQuery(options);
    release?.();
    await old;
    expect(client.getQueryData(options.queryKey)).toEqual(current);
    expect(current.comments?.[0]?.id).toBe(2);
    client.clear();
  });
});
describe('fetchDocumentGithubPullRequests', () => {
  it('keeps the raw PR fallback for GitHub reauthentication enrichment errors', async () => {
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultErr([createError('REAUTHENTICATION_REQUIRED')])
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response).toEqual(rawResponse);
    expect(mocks.enrichGithubPullRequests).toHaveBeenCalledWith({
      pullRequests: [
        {
          displayName: rawPullRequest.displayName,
          githubKey: rawPullRequest.githubKey,
          number: rawPullRequest.number,
          owner: rawPullRequest.owner,
          repo: rawPullRequest.repo,
          url: rawPullRequest.url,
        },
      ],
    });
  });

  it('keeps the raw PR fallback for unrelated enrichment errors', async () => {
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultErr([createError('SERVER_ERROR')])
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response).toEqual(rawResponse);
  });

  it('returns enriched PRs when enrichment succeeds', async () => {
    const enrichedPullRequest: EnrichedGithubPullRequest = {
      ...rawPullRequest,
      additions: 10,
      deletions: 2,
      name: 'Improve GitHub auth',
      status: 'open',
    };
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [enrichedPullRequest] })
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response).toEqual({ pullRequests: [enrichedPullRequest] });
  });

  it('preserves storage metadata when auth enrichment succeeds with a shallow PR', async () => {
    const shallowAuthPullRequest = createShallowAuthPullRequest(rawPullRequest);
    mocks.getDocumentGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [storageMetadataPullRequest] })
    );
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [shallowAuthPullRequest] })
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response).toEqual({
      pullRequests: [storageMetadataPullRequest],
    });
  });

  it('preserves stored review and lifecycle data through shallow enrichment', async () => {
    const stored: GithubPullRequestWithDetails = {
      ...storageMetadataPullRequest,
      status: 'merged',
      draft: false,
      requestedReviewerGithubUserIds: ['7'],
      reviewDecision: 'approved',
      reviews: [{ reviewerGithubUserId: '7', state: 'approved' }],
      mergedBy: { githubUserId: '7', login: 'reviewer' },
      closedBy: { githubUserId: '8', login: 'closer' },
      mergedAt: '2026-11-01T12:00:00Z',
      closedAt: '2026-11-01T12:00:00Z',
    };
    mocks.getDocumentGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [stored] })
    );
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [createShallowAuthPullRequest(stored)] })
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response.pullRequests).toEqual([stored]);
  });

  it('clears stored closing details when live enrichment confirms a reopen', async () => {
    const stored: GithubPullRequestWithDetails = {
      ...storageMetadataPullRequest,
      status: 'closed',
      closedBy: { githubUserId: '8', login: 'closer' },
      closedAt: '2026-11-01T12:00:00Z',
    };
    mocks.getDocumentGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [stored] })
    );
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({
        pullRequests: [
          { ...createShallowAuthPullRequest(stored), status: 'open' },
        ],
      })
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response.pullRequests[0].status).toBe('open');
    expect(response.pullRequests[0].closedBy).toBeUndefined();
    expect(response.pullRequests[0].closedAt).toBeUndefined();
  });

  it('emits storage-enriched PRs before auth enrichment resolves', async () => {
    const shallowAuthPullRequest = createShallowAuthPullRequest(rawPullRequest);
    const onInitialResponse = vi.fn();
    let resolveEnrichment!: (response: unknown) => void;
    const enrichmentPromise = new Promise((resolve) => {
      resolveEnrichment = resolve;
    });

    mocks.getDocumentGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [storageMetadataPullRequest] })
    );
    mocks.enrichGithubPullRequests.mockReturnValue(enrichmentPromise);

    const responsePromise = fetchDocumentGithubPullRequests('document-1', {
      onInitialResponse,
    });

    await vi.waitFor(() => {
      expect(onInitialResponse).toHaveBeenCalledWith({
        pullRequests: [storageMetadataPullRequest],
      });
    });

    resolveEnrichment(resultOk({ pullRequests: [shallowAuthPullRequest] }));
    await expect(responsePromise).resolves.toEqual({
      pullRequests: [storageMetadataPullRequest],
    });
  });

  it('does not emit shallow storage PRs as an initial enriched response', async () => {
    const onInitialResponse = vi.fn();
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [createShallowAuthPullRequest(rawPullRequest)] })
    );

    await fetchDocumentGithubPullRequests('document-1', { onInitialResponse });

    expect(onInitialResponse).not.toHaveBeenCalled();
  });

  it('uses auth enrichment metadata when present while preserving the foreign entity id', async () => {
    const enrichedPullRequest: EnrichedGithubPullRequest = {
      ...rawPullRequest,
      additions: 20,
      checks: [
        {
          conclusion: 'failure',
          id: 1002,
          name: 'build',
          status: 'completed',
        },
      ],
      comments: [
        {
          body: 'Fresh review comment',
          id: 2002,
          source: 'review_comment',
        },
      ],
      deletions: 5,
      name: 'Fresh GitHub metadata',
      status: 'closed',
    };
    mocks.getDocumentGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [storageMetadataPullRequest] })
    );
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultOk({ pullRequests: [enrichedPullRequest] })
    );

    const response = await fetchDocumentGithubPullRequests('document-1');

    expect(response).toEqual({
      pullRequests: [
        {
          ...enrichedPullRequest,
          foreignEntityId: storageMetadataPullRequest.foreignEntityId,
        },
      ],
    });
  });
});

describe('useRefreshGithubPullRequest', () => {
  const refreshedKeys = [
    ['pr-foreign-entity', 'foreign-entity-1'],
    ['summary'],
  ];

  function mountRefresh(client: QueryClient) {
    return createRoot((dispose) => {
      QueryClientProvider({
        client,
        get children() {
          useRefreshGithubPullRequest(
            () => rawPullRequest,
            () => refreshedKeys
          );
          return null;
        },
      });
      return dispose;
    });
  }

  it('invalidates the refreshed keys after a successful refresh', async () => {
    mocks.enrichGithubPullRequests.mockResolvedValue(resultOk([]));
    const client = new QueryClient();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const dispose = mountRefresh(client);

    await vi.waitFor(() => expect(invalidate).toHaveBeenCalledTimes(2));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: refreshedKeys[0] });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: refreshedKeys[1] });
    dispose();
  });

  it('still invalidates when the refresh finishes after unmount', async () => {
    let resolveEnrichment: (value: unknown) => void = () => {};
    mocks.enrichGithubPullRequests.mockReturnValue(
      new Promise((resolve) => {
        resolveEnrichment = resolve;
      })
    );
    const client = new QueryClient();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const dispose = mountRefresh(client);

    await vi.waitFor(() =>
      expect(mocks.enrichGithubPullRequests).toHaveBeenCalledTimes(1)
    );
    dispose();
    resolveEnrichment(resultOk([]));

    await vi.waitFor(() => expect(invalidate).toHaveBeenCalledTimes(2));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: refreshedKeys[0] });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: refreshedKeys[1] });
  });

  it('leaves the stored copy alone when the refresh fails', async () => {
    mocks.enrichGithubPullRequests.mockResolvedValue(
      resultErr([createError('UNAUTHORIZED')])
    );
    const client = new QueryClient();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const dispose = mountRefresh(client);

    const refreshKey = githubPullRequestRefreshKeys.refresh(
      rawPullRequest.githubKey
    ).queryKey;
    await vi.waitFor(() => expect(client.getQueryData(refreshKey)).toBe(false));
    expect(invalidate).not.toHaveBeenCalled();
    dispose();
  });
});
