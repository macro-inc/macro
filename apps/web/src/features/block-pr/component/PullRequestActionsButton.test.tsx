/** @vitest-environment jsdom */
import { queryClient } from '@queries/client';
import { authServiceClient } from '@service-auth/client';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  type PrForeignEntityData,
  prForeignEntityQueryKey,
} from '../data/queries';
import { createPrActions } from '../primitives/create-pr-actions';
import { PullRequestActionsButton } from './PullRequestActionsButton';

const mocks = vi.hoisted(() => ({
  success: vi.fn(),
  failure: vi.fn(),
  account: { userId: 'viewer', session: 1 },
  beforeMutation: vi.fn(),
}));

vi.mock('@queries/auth/account-scope', () => ({
  currentQueryAccount: () => mocks.account,
  isCurrentQueryAccount: (captured: { userId: string; session: number }) =>
    captured?.userId === mocks.account.userId &&
    captured.session === mocks.account.session,
  assertQueryAccount: (captured: { userId: string; session: number }) => {
    if (
      captured?.userId !== mocks.account.userId ||
      captured.session !== mocks.account.session
    )
      throw new Error('Query account changed');
  },
  mutationQueryAccount: (context: { meta?: { queryAccount?: unknown } }) =>
    context.meta?.queryAccount,
}));
vi.mock('@queries/auth/use-query-account', () => ({
  useQueryAccount: () => () => mocks.account,
}));
vi.mock('@queries/client', async () => {
  const { MutationCache, QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      mutationCache: new MutationCache({
        onMutate: () => mocks.beforeMutation(),
      }),
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@service-auth/client', () => ({
  authServiceClient: {
    mergeGithubPullRequest: vi.fn(),
    setGithubPullRequestDraft: vi.fn(),
    setGithubPullRequestState: vi.fn(),
    setGithubPullRequestAutoMerge: vi.fn(),
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: mocks.failure },
}));

const target = { owner: 'macro-inc', repo: 'macro', number: 6369 };

function pullRequest(
  overrides: Partial<PrForeignEntityData['pullRequest']>
): PrForeignEntityData {
  return {
    id: 'pr-1',
    prRef: target,
    assignees: [],
    requestedReviewers: [],
    reviewers: [],
    baseIsDefault: false,
    linkedMacroUsers: {},
    pullRequest: {
      ...target,
      displayName: 'macro-inc/macro#6369',
      githubKey: 'macro-inc/macro/pull/6369',
      url: 'https://github.com/macro-inc/macro/pull/6369',
      name: 'Fix reply state',
      status: 'open',
      draft: false,
      checks: [
        {
          id: 1,
          name: 'ci',
          status: 'completed',
          conclusion: 'success',
        },
      ],
      ...overrides,
    } as PrForeignEntityData['pullRequest'],
  };
}

function setup(initial: PrForeignEntityData) {
  const [detail, setDetail] = createSignal<PrForeignEntityData | undefined>(
    initial
  );
  const confirmMerge = vi.fn(async () => true);
  let actions!: ReturnType<typeof createPrActions>;
  render(() => (
    <QueryClientProvider client={queryClient}>
      {(() => {
        actions = createPrActions(detail, confirmMerge);
        return <PullRequestActionsButton actions={actions} />;
      })()}
    </QueryClientProvider>
  ));
  return { setDetail, confirmMerge, actions };
}

async function openMenu() {
  const trigger = screen.getByRole('button', {
    name: 'More pull request actions',
  });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  return screen.findByRole('menu');
}

function selectItem(name: string) {
  const item = screen.getByRole('menuitem', { name });
  item.focus();
  fireEvent.keyDown(item, { key: 'Enter' });
}

afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.clearAllMocks();
  mocks.account = { userId: 'viewer', session: 1 };
});

describe('PullRequestActionsButton', () => {
  it.each([false, true])(
    'discards a merge confirmation after another write starts (completed: %s)',
    async (completeBeforeConfirm) => {
      let confirm: ((value: boolean) => void) | undefined;
      const confirmation = new Promise<boolean>((resolve) => {
        confirm = resolve;
      });
      let release: (() => void) | undefined;
      const changing = new Promise<void>((resolve) => {
        release = resolve;
      });
      const snapshot: GithubPullRequestMergeOptions = {
        allowedMergeMethods: ['squash'],
        defaultMergeMethod: 'squash',
        autoMergeAllowed: true,
        autoMerge: { mergeMethod: 'squash', enabledByLogin: null },
        mergeQueue: { required: false, mergeMethod: null, entry: null },
        viewerCanEnableAutoMerge: true,
        viewerCanDisableAutoMerge: true,
      };
      vi.mocked(
        authServiceClient.setGithubPullRequestAutoMerge
      ).mockImplementation(async () => {
        await changing;
        return ok(snapshot);
      });
      let actions: ReturnType<typeof createPrActions> | undefined;
      const { unmount } = render(() => (
        <QueryClientProvider client={queryClient}>
          {(() => {
            actions = createPrActions(
              () => pullRequest({}),
              () => confirmation
            );
            return null;
          })()}
        </QueryClientProvider>
      ));
      if (!actions) throw new Error('PR actions did not initialize');
      const merging = actions.mergeWithMethod('squash');
      const automatic = actions.setMergeWhenReady(true, 'squash');
      try {
        await waitFor(() =>
          expect(
            authServiceClient.setGithubPullRequestAutoMerge
          ).toHaveBeenCalledOnce()
        );
        if (completeBeforeConfirm) {
          release?.();
          await automatic;
        }
        confirm?.(true);
        await merging;
        expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
      } finally {
        release?.();
        await automatic;
        unmount();
      }
    }
  );
  it('rejects a conflict discovered while merge confirmation is open', async () => {
    let confirm: ((value: boolean) => void) | undefined;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    const [mergeability, setMergeability] = createSignal<
      'mergeable' | 'conflicting'
    >('mergeable');
    let actions: ReturnType<typeof createPrActions> | undefined;
    const { unmount } = render(() => (
      <QueryClientProvider client={queryClient}>
        {(() => {
          actions = createPrActions(
            () => pullRequest({}),
            () => confirmation,
            mergeability
          );
          return null;
        })()}
      </QueryClientProvider>
    ));
    if (!actions) throw new Error('PR actions did not initialize');
    try {
      const merging = actions.mergeWithMethod('squash');
      setMergeability('conflicting');
      confirm?.(true);
      await merging;
      expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    } finally {
      unmount();
    }
  });

  it.each([
    { key: 'close', status: 'open', draft: false },
    { key: 'reopen', status: 'closed', draft: false },
    { key: 'convert-to-draft', status: 'open', draft: false },
    { key: 'ready-for-review', status: 'open', draft: true },
  ])(
    'refreshes the captured target after $key finishes on another detail',
    async ({ key, status, draft }) => {
      let complete!: () => void;
      const completion = new Promise<void>((resolve) => {
        complete = resolve;
      });
      vi.mocked(authServiceClient.setGithubPullRequestDraft).mockImplementation(
        async (request) => {
          await completion;
          return ok({ draft: request.draft });
        }
      );
      vi.mocked(authServiceClient.setGithubPullRequestState).mockImplementation(
        async (request) => {
          await completion;
          return ok({ state: request.state });
        }
      );
      const original = pullRequest({ status, draft });
      const other = { ...pullRequest({}), id: 'pr-2' };
      queryClient.setQueryData(prForeignEntityQueryKey(original.id), original);
      queryClient.setQueryData(prForeignEntityQueryKey(other.id), other);
      const { actions, setDetail } = setup(original);
      actions
        .all()
        .find((action) => action.key === key)
        ?.run();
      await waitFor(() =>
        expect(
          key === 'close' || key === 'reopen'
            ? authServiceClient.setGithubPullRequestState
            : authServiceClient.setGithubPullRequestDraft
        ).toHaveBeenCalledOnce()
      );
      setDetail(other);
      complete();
      await waitFor(() =>
        expect(
          queryClient.getQueryState(prForeignEntityQueryKey(original.id))
            ?.isInvalidated
        ).toBe(true)
      );
      expect(
        queryClient.getQueryState(prForeignEntityQueryKey(other.id))
          ?.isInvalidated
      ).toBe(false);
    }
  );
  it('marks a draft ready for review, with Close behind the chevron', async () => {
    vi.mocked(authServiceClient.setGithubPullRequestDraft).mockResolvedValue(
      ok({ draft: false })
    );
    setup(pullRequest({ draft: true }));

    expect(screen.queryByRole('button', { name: 'Merge' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Ready for review' }));

    await waitFor(() =>
      expect(authServiceClient.setGithubPullRequestDraft).toHaveBeenCalledWith({
        ...target,
        draft: false,
      })
    );
    await openMenu();
    expect(
      screen.getByRole('menuitem', { name: 'Close pull request' })
    ).toBeTruthy();
    expect(
      screen.queryByRole('menuitem', { name: 'Convert to draft' })
    ).toBeNull();
  });

  it('merges a ready pull request and offers draft and close behind the chevron', async () => {
    vi.mocked(authServiceClient.setGithubPullRequestState).mockResolvedValue(
      ok({ state: 'closed' })
    );
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockResolvedValue(
      ok({ sha: 'abc123', message: 'Pull Request successfully merged' })
    );
    const { confirmMerge } = setup(pullRequest({}));

    fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
    await waitFor(() =>
      expect(mocks.success).toHaveBeenCalledWith('Merged macro-inc/macro#6369')
    );
    expect(confirmMerge).toHaveBeenCalledOnce();

    await openMenu();
    expect(
      screen.getByRole('menuitem', { name: 'Convert to draft' })
    ).toBeTruthy();
    selectItem('Close pull request');
    await waitFor(() =>
      expect(authServiceClient.setGithubPullRequestState).toHaveBeenCalledWith({
        ...target,
        state: 'closed',
      })
    );
    expect(mocks.success).toHaveBeenCalledWith('Closed macro-inc/macro#6369');
  });

  it('invalidates the captured detail when it disappears during the merge', async () => {
    let complete: (() => void) | undefined;
    const completion = new Promise<void>((resolve) => {
      complete = resolve;
    });
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockImplementation(
      async () => {
        await completion;
        return ok({
          sha: 'abc123',
          message: 'Pull Request successfully merged',
        });
      }
    );
    const key = prForeignEntityQueryKey('pr-1');
    queryClient.setQueryData(key, 'old detail');
    const { setDetail } = setup(pullRequest({}));

    fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
    await waitFor(() =>
      expect(authServiceClient.mergeGithubPullRequest).toHaveBeenCalledOnce()
    );
    setDetail(undefined);
    complete?.();
    await waitFor(() =>
      expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true)
    );
  });

  it.each([
    { reason: 'missing detail', next: undefined },
    { reason: 'changed ID', next: { ...pullRequest({}), id: 'pr-2' } },
    ...[
      { ...target, owner: 'other-owner' },
      { ...target, repo: 'other-repo' },
      { ...target, number: target.number + 1 },
    ].map((prRef) => ({
      reason: `changed coordinates ${JSON.stringify(prRef)}`,
      next: { ...pullRequest({}), prRef },
    })),
  ])('rejects a confirmation after $reason', async ({ next }) => {
    let confirm: ((value: boolean) => void) | undefined;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    const { setDetail, confirmMerge } = setup(pullRequest({}));
    confirmMerge.mockReturnValue(confirmation);
    fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
    expect(confirmMerge).toHaveBeenCalledOnce();
    setDetail(next);
    confirm?.(true);
    await confirmation;
    expect(queryClient.isMutating()).toBe(0);
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
  });

  it.each([
    { status: 'closed' },
    { draft: true },
    {
      checks: [
        { id: 2, name: 'ci', status: 'completed', conclusion: 'failure' },
      ],
    },
  ])(
    'rechecks the captured PR eligibility after confirmation (%j)',
    async (overrides) => {
      let confirm: ((confirmed: boolean) => void) | undefined;
      const confirmation = new Promise<boolean>((resolve) => {
        confirm = resolve;
      });
      const { setDetail, confirmMerge } = setup(pullRequest({}));
      confirmMerge.mockReturnValue(confirmation);
      fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
      expect(confirmMerge).toHaveBeenCalledOnce();
      setDetail(pullRequest(overrides));
      confirm?.(true);
      await confirmation;
      expect(queryClient.isMutating()).toBe(0);
      expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    }
  );

  it('does not dispatch a header merge after the account changes during confirmation', async () => {
    let confirm!: (confirmed: boolean) => void;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    const { confirmMerge } = setup(pullRequest({}));
    confirmMerge.mockReturnValue(confirmation);

    fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
    expect(confirmMerge).toHaveBeenCalledOnce();
    mocks.account = { userId: 'other-viewer', session: 1 };
    confirm(true);
    await confirmation;

    expect(queryClient.isMutating()).toBe(0);
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
  });

  it('does not dispatch a header merge after the account changes during mutation startup', async () => {
    let started!: () => void;
    let release!: () => void;
    const startup = new Promise<void>((resolve) => {
      started = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    mocks.beforeMutation.mockImplementation(async () => {
      started();
      await gate;
    });
    setup(pullRequest({}));

    fireEvent.click(screen.getByRole('button', { name: 'Merge' }));
    try {
      await startup;
      mocks.account = { userId: 'other-viewer', session: 1 };
    } finally {
      release();
    }
    await waitFor(() => expect(queryClient.isMutating()).toBe(0));

    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    expect(mocks.failure).not.toHaveBeenCalled();
  });

  it('keeps Merge disabled until every check passes', () => {
    const { setDetail } = setup(
      pullRequest({
        checks: [
          { id: 2, name: 'ci', status: 'in_progress', conclusion: null },
        ],
      })
    );

    const merge = screen.getByRole('button', {
      name: 'Merge',
    }) as HTMLButtonElement;
    expect(merge.disabled).toBe(true);
    expect(
      screen.getByRole('button', { name: 'More pull request actions' })
    ).toBeTruthy();

    setDetail(pullRequest({}));
    expect(
      (screen.getByRole('button', { name: 'Merge' }) as HTMLButtonElement)
        .disabled
    ).toBe(false);
  });

  it('renders nothing for merged or closed pull requests', () => {
    const { setDetail } = setup(pullRequest({ status: 'merged' }));
    expect(screen.queryByRole('button')).toBeNull();
    setDetail(pullRequest({ status: 'closed' }));
    expect(screen.queryByRole('button')).toBeNull();
  });
});
