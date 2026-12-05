/** @vitest-environment jsdom */
import type {
  TaskBoardColumn,
  TaskBoardMove,
} from '@app/features/tasks-view/core/task-board';
import type { GithubPullRequestEntity } from '@entity';
import { resetQueryAccountSession } from '@queries/auth/account-scope';
import { authKeys } from '@queries/auth/keys';
import { authServiceClient } from '@service-auth/client';
import { cleanup, render } from '@solidjs/testing-library';
import {
  MutationCache,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createComponent, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ReviewsBoard } from '../components/ReviewsBoard';
import { reviewsBoardAction, reviewsBoardStage } from './reviews-board';
import {
  reviewsStatusTab,
  reviewsStatusTabSelection,
  showReviewsStatusTabs,
} from './reviews-status';

const mocks = vi.hoisted(() => ({
  confirm: vi.fn<() => Promise<boolean>>(),
  success: vi.fn(),
  failure: vi.fn(),
  move: undefined as ((request: TaskBoardMove) => Promise<boolean>) | undefined,
  columns: undefined as (() => TaskBoardColumn[]) | undefined,
}));
const [viewer, setViewer] = createSignal('account-one');
let client: QueryClient;

vi.mock('@queries/client', () => ({
  get queryClient() {
    return client;
  },
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => viewer,
  useIsAuthenticated: () => () => true,
}));
vi.mock('@app/features/tasks-view/components/task-board', () => ({
  TaskBoard: {
    Root: (props: {
      onMove: (request: TaskBoardMove) => Promise<boolean>;
      columns: TaskBoardColumn[];
    }) => {
      mocks.move = props.onMove;
      mocks.columns = () => props.columns;
      return document.createElement('div');
    },
  },
}));
vi.mock('@block-pr/component/MergePullRequestButton', () => ({
  confirmMergePullRequest: mocks.confirm,
}));
vi.mock('@service-auth/client', () => ({
  authServiceClient: {
    mergeGithubPullRequest: vi.fn(),
    setGithubPullRequestDraft: vi.fn(),
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: mocks.failure },
}));

const review: GithubPullRequestEntity = {
  id: 'review',
  name: 'Review',
  ownerId: 'account-one',
  foreignId: 'github-review',
  storedForId: 'account-one',
  storedForAuthEntity: 'team',
  type: 'foreign',
  foreignSource: 'github_pull_request',
  metadata: {
    number: 42,
    name: 'Review',
    owner: 'owner',
    repo: 'repo',
    url: 'https://github.com/owner/repo/pull/42',
    status: 'open',
    additions: 0,
    deletions: 0,
    comments: [],
    checks: [],
    labels: [],
  },
};
const move: TaskBoardMove = {
  id: review.id,
  fromLane: 'review',
  toLane: 'merged',
};

beforeEach(() => {
  client = new QueryClient({
    defaultOptions: { mutations: { retry: false } },
  });
  setViewer('account-one');
  client.setQueryData(authKeys.userInfo.queryKey, {
    id: 'account-one',
    authenticated: true,
  });
});

afterEach(() => {
  cleanup();
  client.clear();
  vi.clearAllMocks();
  mocks.move = undefined;
  mocks.columns = undefined;
});

function mountBoard(
  reviews: () => readonly GithubPullRequestEntity[] = () => [review]
) {
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        return createComponent(ReviewsBoard, {
          get reviews() {
            return reviews();
          },
          mergeability: () => undefined,
          links: {
            linksFor: () => undefined,
            companyName: () => undefined,
            onOpen: vi.fn(),
          },
          scope: 'test',
          hasMore: false,
          isLoadingMore: false,
          onLoadMore: vi.fn(),
          onOpen: vi.fn(),
        });
      },
    })
  );
  return mocks.move!;
}

async function replaceAccount(userId: string) {
  await resetQueryAccountSession();
  setViewer(userId);
  await client.fetchQuery({
    queryKey: authKeys.userInfo.queryKey,
    queryFn: async () => ({ id: userId, authenticated: true }),
    staleTime: 0,
  });
}

describe('ReviewsBoard source stages', () => {
  it.each([
    { action: 'merge', from: 'review', to: 'merged' },
    { action: 'convert-to-draft', from: 'review', to: 'draft' },
    { action: 'mark-ready', from: 'draft', to: 'review' },
  ] as const)(
    'waits for source data after $action settles',
    async ({ action, from, to }) => {
      const [reviews, setReviews] = createSignal<
        readonly GithubPullRequestEntity[]
      >([
        {
          ...review,
          metadata: { ...review.metadata, draft: from === 'draft' },
        },
      ]);
      const dispatched = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      mocks.confirm.mockResolvedValue(true);
      if (action === 'merge') {
        vi.mocked(authServiceClient.mergeGithubPullRequest).mockImplementation(
          async () => {
            dispatched.resolve();
            await release.promise;
            return ok({
              status: 'merged' as const,
              sha: 'abc',
              message: 'Merged',
            });
          }
        );
      } else {
        vi.mocked(
          authServiceClient.setGithubPullRequestDraft
        ).mockImplementation(async (request) => {
          dispatched.resolve();
          await release.promise;
          return ok({ draft: request.draft });
        });
      }
      const onMove = mountBoard(reviews);
      const tasks = (stage: string) =>
        mocks
          .columns?.()
          .find((column) => column.id === stage)
          ?.tasks.map((task) => task.id);
      expect(tasks(from)).toEqual([review.id]);
      const result = onMove({ id: review.id, fromLane: from, toLane: to });
      try {
        await dispatched.promise;
        expect(tasks(from)).toEqual([review.id]);
        expect(tasks(to)).toEqual([]);
      } finally {
        release.resolve();
      }
      await expect(result).resolves.toBe(true);
      expect(tasks(from)).toEqual([review.id]);
      expect(tasks(to)).toEqual([]);
      setReviews([
        {
          ...review,
          metadata: {
            ...review.metadata,
            status: action === 'merge' ? 'merged' : 'open',
            draft: action === 'convert-to-draft',
          },
        },
      ]);
      expect(tasks(from)).toEqual([]);
      expect(tasks(to)).toEqual([review.id]);
      // The card's column shows a draft change; only a merge is confirmed.
      expect(mocks.success).toHaveBeenCalledTimes(action === 'merge' ? 1 : 0);
    }
  );

  it.each(['merge', 'convert-to-draft', 'mark-ready'] as const)(
    'keeps the source stage and reports a failed %s',
    async (action) => {
      const draft = action === 'mark-ready';
      const from = draft ? 'draft' : 'review';
      if (action === 'merge') {
        mocks.confirm.mockResolvedValue(true);
        vi.mocked(authServiceClient.mergeGithubPullRequest).mockRejectedValue(
          new Error('failed')
        );
      } else {
        vi.mocked(
          authServiceClient.setGithubPullRequestDraft
        ).mockRejectedValue(new Error('failed'));
      }
      const onMove = mountBoard(() => [
        { ...review, metadata: { ...review.metadata, draft } },
      ]);
      await expect(
        onMove({
          id: review.id,
          fromLane: from,
          toLane: action === 'merge' ? 'merged' : draft ? 'review' : 'draft',
        })
      ).resolves.toBe(false);
      expect(
        mocks.columns?.().find((column) => column.id === from)?.tasks
      ).toHaveLength(1);
      expect(mocks.failure).toHaveBeenCalledOnce();
      expect(mocks.success).not.toHaveBeenCalled();
    }
  );
});

describe('ReviewsBoard merge account', () => {
  it('does not start a merge after confirmation changes the account', async () => {
    const confirmation = Promise.withResolvers<boolean>();
    mocks.confirm.mockReturnValue(confirmation.promise);
    const onMove = mountBoard();
    const result = onMove(move);
    expect(mocks.confirm).toHaveBeenCalledOnce();

    await replaceAccount('account-two');
    confirmation.resolve(true);
    await expect(result).resolves.toBe(false);
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    expect(mocks.success).not.toHaveBeenCalled();
    expect(mocks.failure).not.toHaveBeenCalled();
  });

  it('does not start a merge after an account change during real mutation startup', async () => {
    const startup = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    client = new QueryClient({
      mutationCache: new MutationCache({
        onMutate: async () => {
          startup.resolve();
          await release.promise;
        },
      }),
      defaultOptions: { mutations: { retry: false } },
    });
    client.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-one',
      authenticated: true,
    });
    mocks.confirm.mockResolvedValue(true);
    const onMove = mountBoard();
    const result = onMove(move);
    try {
      await startup.promise;
      await replaceAccount('account-two');
    } finally {
      release.resolve();
    }
    await expect(result).resolves.toBe(false);
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    expect(mocks.failure).not.toHaveBeenCalled();
    expect(mocks.success).not.toHaveBeenCalled();
  });

  it.each(['success', 'failure'] as const)(
    'does not toast a stale %s merge result',
    async (outcome) => {
      const dispatched = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      vi.mocked(authServiceClient.mergeGithubPullRequest).mockImplementation(
        async () => {
          dispatched.resolve();
          await release.promise;
          if (outcome === 'failure') throw new Error('merge failed');
          return ok({
            status: 'merged' as const,
            sha: 'abc',
            message: 'Merged',
          });
        }
      );
      mocks.confirm.mockResolvedValue(true);
      const onMove = mountBoard();
      const result = onMove(move);
      try {
        await dispatched.promise;
        await replaceAccount('account-two');
      } finally {
        release.resolve();
      }
      await expect(result).resolves.toBe(false);
      expect(
        mocks.columns?.().find((column) => column.id === 'merged')?.tasks
      ).toHaveLength(0);
      expect(mocks.failure).not.toHaveBeenCalled();
      expect(mocks.success).not.toHaveBeenCalled();
    }
  );
  it.each(['success', 'failure'] as const)(
    'ignores a retired-account %s draft result',
    async (outcome) => {
      const dispatched = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      vi.mocked(authServiceClient.setGithubPullRequestDraft).mockImplementation(
        async () => {
          dispatched.resolve();
          await release.promise;
          if (outcome === 'failure') throw new Error('draft failed');
          return ok({ draft: true });
        }
      );
      const onMove = mountBoard();
      const result = onMove({
        id: review.id,
        fromLane: 'review',
        toLane: 'draft',
      });
      try {
        await dispatched.promise;
        await replaceAccount('account-two');
      } finally {
        release.resolve();
      }
      await expect(result).resolves.toBe(false);
      expect(
        mocks.columns?.().find((column) => column.id === 'review')?.tasks
      ).toHaveLength(1);
      expect(mocks.success).not.toHaveBeenCalled();
      expect(mocks.failure).not.toHaveBeenCalled();
    }
  );
});

const passed = { status: 'completed', conclusion: 'success' };
const failed = { status: 'completed', conclusion: 'failure' };
const running = { status: 'in_progress', conclusion: null };
describe('reviewsBoardStage', () => {
  it('places merged and closed pull requests', () => {
    expect(reviewsBoardStage({ status: 'merged', checks: [failed] })).toBe(
      'merged'
    );
    expect(reviewsBoardStage({ status: 'closed' })).toBeUndefined();
  });

  it('keeps drafts in Draft whatever their checks or conflicts say', () => {
    expect(
      reviewsBoardStage({
        status: 'open',
        draft: true,
        checks: [failed],
        mergeability: 'conflicting',
      })
    ).toBe('draft');
  });

  it('ranks conflicts over failing checks over a clean run', () => {
    expect(
      reviewsBoardStage({
        status: 'open',
        checks: [failed],
        mergeability: 'conflicting',
      })
    ).toBe('conflicts');
    expect(
      reviewsBoardStage({ status: 'open', checks: [passed, failed] })
    ).toBe('failing');
    expect(
      reviewsBoardStage({
        status: 'open',
        checks: [passed],
        mergeability: 'mergeable',
      })
    ).toBe('ready');
  });

  it('keeps pull requests with running or missing checks in review', () => {
    expect(
      reviewsBoardStage({ status: 'open', checks: [passed, running] })
    ).toBe('review');
    expect(reviewsBoardStage({ status: 'open', checks: [] })).toBe('review');
  });
});

describe('reviewsBoardAction', () => {
  it('merges from In review and Ready to merge only', () => {
    expect(reviewsBoardAction('ready', 'merged')).toBe('merge');
    expect(reviewsBoardAction('review', 'merged')).toBe('merge');
    expect(reviewsBoardAction('failing', 'merged')).toBeUndefined();
    expect(reviewsBoardAction('conflicts', 'merged')).toBeUndefined();
    expect(reviewsBoardAction('draft', 'merged')).toBeUndefined();
  });

  it('converts any open pull request to a draft and marks drafts ready', () => {
    for (const from of ['review', 'failing', 'conflicts', 'ready'] as const)
      expect(reviewsBoardAction(from, 'draft')).toBe('convert-to-draft');
    expect(reviewsBoardAction('draft', 'review')).toBe('mark-ready');
  });

  it('rejects drops on GitHub verdicts and moves out of Merged', () => {
    expect(reviewsBoardAction('review', 'failing')).toBeUndefined();
    expect(reviewsBoardAction('review', 'conflicts')).toBeUndefined();
    expect(reviewsBoardAction('review', 'ready')).toBeUndefined();
    expect(reviewsBoardAction('ready', 'review')).toBeUndefined();
    expect(reviewsBoardAction('merged', 'draft')).toBeUndefined();
    expect(reviewsBoardAction('draft', 'draft')).toBeUndefined();
  });
});

describe('reviews status toggle', () => {
  it('highlights the preset a selection matches', () => {
    expect(reviewsStatusTab(['open'])).toBe('open');
    expect(reviewsStatusTab(['merged', 'closed'])).toBe('closed');
    expect(reviewsStatusTab([])).toBe('all');
    expect(reviewsStatusTab(['merged'])).toBeUndefined();
  });

  it('selects every status for All', () => {
    expect(reviewsStatusTabSelection('all')).toEqual([]);
    expect(reviewsStatusTabSelection('closed')).toEqual(['closed', 'merged']);
  });

  it('hides the toggle only for custom multi-status selections', () => {
    expect(showReviewsStatusTabs([])).toBe(true);
    expect(showReviewsStatusTabs(['open', 'merged'])).toBe(false);
  });
});
