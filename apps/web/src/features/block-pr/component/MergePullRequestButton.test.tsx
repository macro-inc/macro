/** @vitest-environment jsdom */
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { fetchGithubPullRequestMergeOptions } from '@queries/storage/github-pull-requests';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import { useSetGithubPullRequestAutoMergeMutation } from '@queries/storage/pr-auto-merge';
import { invalidateActivePrDetail } from '@queries/storage/pr-detail-sync';
import { handlePullRequestUpdated } from '@queries/storage/pr-mention-sync';
import { authServiceClient } from '@service-auth/client';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import {
  isCancelledError,
  QueryClientProvider,
  QueryObserver,
} from '@tanstack/solid-query';
import { confirmDialog } from '@ui';
import { err, ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { prForeignEntityQueryKey } from '../data/keys';
import { prMergeOptionsQueryOptions } from '../data/merge-options';
import {
  prMergeabilityQueryKey,
  prMergeabilityQueryOptions,
} from '../data/mergeability';
import { createMergePullRequestAction } from '../primitives/create-merge-pull-request-action';
import type { PullRequestCheck } from '../primitives/pull-request-ready-to-merge';
import { MergePullRequestButton } from './MergePullRequestButton';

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
vi.mock('@ui', async () => ({
  Button: (await import('@app/components/ui/components/Button')).Button,
  cn: (await import('@app/components/ui/utils/classname')).cn,
  confirmDialog: vi.fn(),
}));
vi.mock('@service-auth/client', () => ({
  authServiceClient: {
    mergeGithubPullRequest: vi.fn(),
    getGithubPullRequestMergeability: vi.fn(),
    getGithubPullRequestMergeOptions: vi.fn(),
    setGithubPullRequestAutoMerge: vi.fn(),
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: mocks.failure },
}));

const target = {
  owner: 'macro-inc',
  repo: 'macro',
  number: 6369,
  title: 'Fix reply state',
};

const passingChecks: PullRequestCheck[] = [
  { status: 'completed', conclusion: 'success' },
];

function renderButton(props: {
  status: string;
  draft?: boolean;
  checks?: readonly PullRequestCheck[] | null;
  onMerged?: () => void;
}) {
  return render(() => (
    <QueryClientProvider client={queryClient}>
      <MergePullRequestButton
        target={target}
        checks={props.checks === undefined ? passingChecks : props.checks}
        draft={props.draft ?? false}
        status={props.status}
        onMerged={props.onMerged}
      />
    </QueryClientProvider>
  ));
}

afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.clearAllMocks();
  mocks.account = { userId: 'viewer', session: 1 };
  vi.useRealTimers();
});

describe('MergePullRequestButton', () => {
  it('renders only while the pull request is open', () => {
    const [status, setStatus] = createSignal('open');
    render(() => (
      <QueryClientProvider client={queryClient}>
        <MergePullRequestButton
          target={target}
          status={status()}
          draft={false}
          checks={passingChecks}
        />
      </QueryClientProvider>
    ));
    expect(
      screen.getByRole('button', { name: 'Merge pull request #6369' })
    ).toBeTruthy();
    setStatus('merged');
    expect(screen.queryByRole('button')).toBeNull();
    setStatus('closed');
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('confirms, merges as the user, and refreshes the host', async () => {
    vi.mocked(confirmDialog).mockResolvedValue(true);
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockResolvedValue(
      ok({ sha: 'abc123', message: 'Pull Request successfully merged' })
    );
    const onMerged = vi.fn();
    const openHost = vi.fn();
    render(() => (
      <QueryClientProvider client={queryClient}>
        <div onClick={openHost}>
          <MergePullRequestButton
            target={target}
            status="open"
            draft={false}
            checks={passingChecks}
            onMerged={onMerged}
          />
        </div>
      </QueryClientProvider>
    ));

    fireEvent.click(
      screen.getByRole('button', { name: 'Merge pull request #6369' })
    );

    await waitFor(() => expect(onMerged).toHaveBeenCalledOnce());
    expect(confirmDialog).toHaveBeenCalledWith(
      expect.objectContaining({
        title: 'Merge pull request?',
        confirmLabel: 'Merge pull request',
      }),
      expect.objectContaining({ owner: expect.any(Object) })
    );
    expect(authServiceClient.mergeGithubPullRequest).toHaveBeenCalledWith({
      owner: 'macro-inc',
      repo: 'macro',
      number: 6369,
    });
    expect(mocks.success).toHaveBeenCalledWith('Merged macro-inc/macro#6369');
    expect(openHost).not.toHaveBeenCalled();
  });

  it('hides merge for a draft or when CI is not passing', () => {
    const [draft, setDraft] = createSignal(true);
    const [checks, setChecks] = createSignal<PullRequestCheck[]>(passingChecks);
    render(() => (
      <QueryClientProvider client={queryClient}>
        <MergePullRequestButton
          target={target}
          status="open"
          draft={draft()}
          checks={checks()}
        />
      </QueryClientProvider>
    ));
    expect(screen.queryByRole('button')).toBeNull();
    setDraft(false);
    setChecks([{ status: 'in_progress', conclusion: null }]);
    expect(screen.queryByRole('button')).toBeNull();
    setChecks([{ status: 'completed', conclusion: 'failure' }]);
    expect(screen.queryByRole('button')).toBeNull();
    setChecks(passingChecks);
    expect(
      screen.getByRole('button', { name: 'Merge pull request #6369' })
    ).toBeTruthy();
  });

  it('does nothing when the confirmation is dismissed', async () => {
    vi.mocked(confirmDialog).mockResolvedValue(false);
    renderButton({ status: 'open' });

    fireEvent.click(screen.getByRole('button'));

    await waitFor(() => expect(confirmDialog).toHaveBeenCalledOnce());
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    expect(mocks.success).not.toHaveBeenCalled();
  });

  it("shows GitHub's reason when the merge is declined", async () => {
    vi.mocked(confirmDialog).mockResolvedValue(true);
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockResolvedValue(
      err([
        {
          code: 'MERGE_REJECTED',
          message: 'Pull Request is not mergeable',
        },
      ])
    );
    const onMerged = vi.fn();
    renderButton({ status: 'open', onMerged });

    fireEvent.click(screen.getByRole('button'));

    await waitFor(() =>
      expect(mocks.failure).toHaveBeenCalledWith(
        'Pull Request is not mergeable'
      )
    );
    expect(onMerged).not.toHaveBeenCalled();
    expect(
      screen.getByRole('button', { name: 'Merge pull request #6369' })
    ).toBeTruthy();
  });

  it('keeps a conflicting PR disabled, and permits merging when GitHub is unsure', () => {
    const [mergeability, setMergeability] = createSignal<
      'conflicting' | 'unknown'
    >('conflicting');
    render(() => (
      <QueryClientProvider client={queryClient}>
        <MergePullRequestButton
          target={target}
          status="open"
          draft={false}
          checks={passingChecks}
          mergeability={mergeability()}
        />
      </QueryClientProvider>
    ));
    const button = screen.getByRole('button', {
      name: 'Merge pull request #6369',
    });
    expect(button.hasAttribute('disabled')).toBe(true);
    setMergeability('unknown');
    expect(
      screen
        .getByRole('button', { name: 'Merge pull request #6369' })
        .hasAttribute('disabled')
    ).toBe(false);
  });

  it('rechecks a new conflict before completing a merge confirmation', async () => {
    let confirm: ((value: boolean) => void) | undefined;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    vi.mocked(confirmDialog).mockReturnValue(confirmation);
    const [mergeability, setMergeability] = createSignal<
      'mergeable' | 'conflicting'
    >('mergeable');
    render(() => (
      <QueryClientProvider client={queryClient}>
        <MergePullRequestButton
          target={target}
          status="open"
          draft={false}
          checks={passingChecks}
          mergeability={mergeability()}
        />
      </QueryClientProvider>
    ));
    fireEvent.click(
      screen.getByRole('button', {
        name: `Merge pull request #${target.number}`,
      })
    );
    setMergeability('conflicting');
    confirm?.(true);
    await confirmation;
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
  });

  it('rejects a confirmation after the chip switches to another PR', async () => {
    let confirm: ((value: boolean) => void) | undefined;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    vi.mocked(confirmDialog).mockReturnValue(confirmation);
    const [current, setCurrent] = createSignal(target);
    render(() => (
      <QueryClientProvider client={queryClient}>
        <MergePullRequestButton
          target={current()}
          status="open"
          draft={false}
          checks={passingChecks}
        />
      </QueryClientProvider>
    ));
    fireEvent.click(
      screen.getByRole('button', {
        name: `Merge pull request #${target.number}`,
      })
    );
    setCurrent({ ...target, number: target.number + 1 });
    confirm?.(true);
    await confirmation;
    expect(queryClient.isMutating()).toBe(0);
    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
  });

  it.each([
    { userId: 'other-viewer', session: 1 },
    { userId: 'viewer', session: 2 },
  ])(
    'does not dispatch a confirmed merge after account changes to %j',
    async (next) => {
      let confirm!: (value: boolean) => void;
      const confirmation = new Promise<boolean>((resolve) => {
        confirm = resolve;
      });
      vi.mocked(confirmDialog).mockReturnValue(confirmation);
      renderButton({ status: 'open' });

      fireEvent.click(screen.getByRole('button'));
      expect(confirmDialog).toHaveBeenCalledOnce();
      mocks.account = next;
      confirm(true);
      await confirmation;

      expect(queryClient.isMutating()).toBe(0);
      expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
      expect(mocks.success).not.toHaveBeenCalled();
    }
  );

  it.each(['dispatch', 'publish'])(
    'fences automatic merge during %s after an account change',
    async (phase) => {
      let announce!: () => void;
      let release!: () => void;
      const started = new Promise<void>((resolve) => {
        announce = resolve;
      });
      const gate = new Promise<void>((resolve) => {
        release = resolve;
      });
      const snapshot: GithubPullRequestMergeOptions = {
        allowedMergeMethods: ['squash'],
        defaultMergeMethod: 'squash',
        autoMergeAllowed: true,
        autoMerge: { mergeMethod: 'squash', enabledByLogin: null },
        mergeQueue: { required: false, mergeMethod: null, entry: null },
        viewerCanEnableAutoMerge: false,
        viewerCanDisableAutoMerge: true,
      };
      vi.mocked(
        authServiceClient.setGithubPullRequestAutoMerge
      ).mockResolvedValue(ok(snapshot));
      mocks.beforeMutation.mockImplementationOnce(async () => {
        if (phase === 'dispatch') {
          announce();
          await gate;
        }
      });
      const originalCancel = queryClient.cancelQueries.bind(queryClient);
      let cancellations = 0;
      const cancel = vi
        .spyOn(queryClient, 'cancelQueries')
        .mockImplementation(async (...args) => {
          await originalCancel(...args);
          cancellations += 1;
          if (phase === 'publish' && cancellations === 2) {
            announce();
            await gate;
          }
        });
      const { mutation, dispose } = createRoot((dispose) => ({
        mutation: useSetGithubPullRequestAutoMergeMutation(),
        dispose,
      }));
      const options = prMergeOptionsQueryOptions('auto-account', target);
      try {
        const work = mutation
          .mutateAsync({
            id: 'auto-account',
            request: { ...target, enabled: true },
            queryAccount: { ...mocks.account },
            traceContext: Telemetry.captureContext(),
          })
          .then(
            () => 'resolved',
            () => 'rejected'
          );
        await started;
        mocks.account = { userId: 'other-viewer', session: 2 };
        queryClient.clear();
        release();
        expect(await work).toBe(phase === 'dispatch' ? 'rejected' : 'resolved');
        expect(
          authServiceClient.setGithubPullRequestAutoMerge
        ).toHaveBeenCalledTimes(phase === 'dispatch' ? 0 : 1);
        if (phase === 'dispatch') expect(cancel).not.toHaveBeenCalled();
        expect(queryClient.getQueryData(options.queryKey)).toBeUndefined();
      } finally {
        release();
        cancel.mockRestore();
        dispose();
      }
    }
  );

  it('fences a merge when the account changes during TanStack mutation startup', async () => {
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
    vi.mocked(confirmDialog).mockResolvedValue(true);
    renderButton({ status: 'open' });

    fireEvent.click(screen.getByRole('button'));
    try {
      await startup;
      expect(queryClient.isMutating()).toBe(1);
      mocks.account = { userId: 'other-viewer', session: 1 };
    } finally {
      release();
    }
    await waitFor(() => expect(queryClient.isMutating()).toBe(0));

    expect(authServiceClient.mergeGithubPullRequest).not.toHaveBeenCalled();
    expect(mocks.failure).not.toHaveBeenCalled();
    expect(mocks.success).not.toHaveBeenCalled();
  });

  it('does not publish a merge outcome after the account changes in flight', async () => {
    let started!: () => void;
    let release!: () => void;
    const dispatched = new Promise<void>((resolve) => {
      started = resolve;
    });
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockImplementation(
      async () => {
        started();
        await gate;
        return ok({
          sha: 'abc123',
          message: 'Pull Request successfully merged',
        });
      }
    );
    vi.mocked(confirmDialog).mockResolvedValue(true);
    const onMerged = vi.fn();
    renderButton({ status: 'open', onMerged });
    const mentionKey = pullRequestMentionKeys.byGithubKey(
      'macro-inc/macro/pull/6369'
    ).queryKey;
    queryClient.setQueryData(mentionKey, 'current');

    fireEvent.click(screen.getByRole('button'));
    try {
      await dispatched;
      mocks.account = { userId: 'other-viewer', session: 1 };
    } finally {
      release();
    }
    await waitFor(() => expect(queryClient.isMutating()).toBe(0));

    expect(mocks.success).not.toHaveBeenCalled();
    expect(onMerged).not.toHaveBeenCalled();
    expect(queryClient.getQueryState(mentionKey)?.isInvalidated).toBe(false);
  });

  it('retries unknown mergeability three times and resets the budget on invalidation', async () => {
    vi.useFakeTimers();
    vi.mocked(
      authServiceClient.getGithubPullRequestMergeability
    ).mockResolvedValue(
      ok({
        pullRequests: [{ ...target, mergeability: 'unknown' }],
      })
    );
    const options = prMergeabilityQueryOptions('detail-id', target);
    const observer = new QueryObserver(queryClient, options);
    const unsubscribe = observer.subscribe(() => {});
    try {
      await queryClient.fetchQuery(options);
      expect(
        authServiceClient.getGithubPullRequestMergeability
      ).toHaveBeenCalledTimes(1);
      await vi.advanceTimersByTimeAsync(9_000);

      expect(
        authServiceClient.getGithubPullRequestMergeability
      ).toHaveBeenCalledTimes(4);
      await vi.advanceTimersByTimeAsync(30_000);
      expect(
        authServiceClient.getGithubPullRequestMergeability
      ).toHaveBeenCalledTimes(4);
      await queryClient.invalidateQueries({
        queryKey: prMergeabilityQueryKey('detail-id'),
      });
      await vi.advanceTimersByTimeAsync(3_000);
      expect(
        authServiceClient.getGithubPullRequestMergeability
      ).toHaveBeenCalledTimes(6);
    } finally {
      unsubscribe();
      observer.destroy();
    }
  });

  it('starts a new lazy retry budget when a known mergeability becomes unknown', async () => {
    vi.useFakeTimers();
    const request = vi.mocked(
      authServiceClient.getGithubPullRequestMergeability
    );
    request.mockResolvedValue(
      ok({ pullRequests: [{ ...target, mergeability: 'mergeable' }] })
    );
    const options = prMergeabilityQueryOptions('known-then-unknown', target);
    for (let index = 0; index < 4; index++) {
      await queryClient.fetchQuery({ ...options, staleTime: 0 });
    }
    request.mockResolvedValue(
      ok({ pullRequests: [{ ...target, mergeability: 'unknown' }] })
    );
    const observer = new QueryObserver(queryClient, options);
    const unsubscribe = observer.subscribe(() => {});
    try {
      await queryClient.fetchQuery({ ...options, staleTime: 0 });
      expect(queryClient.getQueryData(options.queryKey)).toMatchObject({
        state: 'unknown',
        refetches: 0,
      });
      await vi.advanceTimersByTimeAsync(9_000);
      expect(request).toHaveBeenCalledTimes(8);
      await vi.advanceTimersByTimeAsync(30_000);
      expect(request).toHaveBeenCalledTimes(8);
    } finally {
      unsubscribe();
      observer.destroy();
    }
  });

  it('stops lazy retries on a known state or a failed refetch', async () => {
    vi.useFakeTimers();
    for (const result of [
      ok({
        pullRequests: [{ ...target, mergeability: 'conflicting' as const }],
      }),
      err([{ code: 'NETWORK_ERROR' as const, message: 'Unavailable' }]),
    ]) {
      const request = vi.mocked(
        authServiceClient.getGithubPullRequestMergeability
      );
      request
        .mockReset()
        .mockResolvedValueOnce(
          ok({ pullRequests: [{ ...target, mergeability: 'unknown' }] })
        )
        .mockResolvedValue(result);
      const options = prMergeabilityQueryOptions('stop-id', target);
      const observer = new QueryObserver(queryClient, options);
      const unsubscribe = observer.subscribe(() => {});
      try {
        await queryClient.fetchQuery(options);
        await vi.advanceTimersByTimeAsync(30_000);
        expect(request).toHaveBeenCalledTimes(2);
      } finally {
        unsubscribe();
        observer.destroy();
        queryClient.clear();
      }
    }
  });

  it('cancels a superseded PR push before its old response settles', async () => {
    for (const failFirst of [false, true]) {
      const id = '019a5faa-d2cd-7c55-8e8a-23aac4f0bc88';
      let release!: () => void;
      let firstSignal: AbortSignal | undefined;
      let started!: () => void;
      const oldGate = new Promise<void>((resolve) => {
        release = resolve;
      });
      const firstRead = new Promise<void>((resolve) => {
        started = resolve;
      });
      const read = vi
        .fn()
        .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
          firstSignal = signal;
          started();
          await oldGate;
          if (failFirst) throw new Error('Old read failed');
          return 'before-push';
        })
        .mockResolvedValue('latest');
      const key = prForeignEntityQueryKey(id);
      const observer = new QueryObserver(queryClient, {
        queryKey: key,
        queryFn: read,
        initialData: 'old',
        staleTime: Infinity,
        retry: false,
      });
      const unsubscribe = observer.subscribe(() => {});
      const payload = {
        id,
        foreignEntityId: 'example/repo/pull/7',
        foreignEntitySource: 'github_pull_request',
        metadata: {},
        storedForId: '019a5faa-d2cd-7c55-8e8a-23aac4f0bc89',
        storedForAuthEntity: 'team',
        createdAt: '2026-11-01T10:00:00Z',
        updatedAt: '2026-11-02T10:00:00Z',
      };
      const first = handlePullRequestUpdated(payload);
      try {
        await firstRead;
        await handlePullRequestUpdated({
          ...payload,
          updatedAt: '2026-11-02T10:01:00Z',
        });
        expect(firstSignal?.aborted).toBe(true);
        expect(read).toHaveBeenCalledTimes(2);
        expect(queryClient.getQueryData(key)).toBe('latest');
        release();
        await first;
        expect(queryClient.getQueryData(key)).toBe('latest');
      } finally {
        release();
        await first;
        unsubscribe();
        observer.destroy();
        queryClient.clear();
      }
    }
  });

  it('marks inactive details and mergeability stale without refetching them', async () => {
    const id = 'inactive-id';
    const read = vi.fn().mockResolvedValue('stored');
    const options = {
      queryKey: prForeignEntityQueryKey(id),
      queryFn: read,
      staleTime: Infinity,
    };
    await queryClient.fetchQuery(options);
    await queryClient.fetchQuery({
      ...options,
      queryKey: prMergeabilityQueryKey(id),
    });
    read.mockClear();
    await invalidateActivePrDetail(queryClient, id);
    expect(read).not.toHaveBeenCalled();
    expect(
      queryClient.getQueryState(prForeignEntityQueryKey(id))?.isInvalidated
    ).toBe(true);
    expect(
      queryClient.getQueryState(prMergeabilityQueryKey(id))?.isInvalidated
    ).toBe(true);
    for (const [index, queryKey] of [
      prForeignEntityQueryKey(id),
      prMergeabilityQueryKey(id),
    ].entries()) {
      const observer = new QueryObserver(queryClient, { ...options, queryKey });
      const unsubscribe = observer.subscribe(() => {});
      try {
        await waitFor(() => expect(read).toHaveBeenCalledTimes(index + 1));
        expect(queryClient.getQueryData(queryKey)).toBe('stored');
        await waitFor(() =>
          expect(queryClient.getQueryState(queryKey)?.isInvalidated).toBe(false)
        );
      } finally {
        unsubscribe();
        observer.destroy();
      }
    }
  });

  it('keeps an inactive query stale when its pre-push read completes', async () => {
    const id = 'inactive-pending';
    const key = prForeignEntityQueryKey(id);
    queryClient.setQueryData(key, 'old');
    let release!: (value: string) => void;
    const earlier = queryClient.fetchQuery({
      queryKey: key,
      queryFn: () =>
        new Promise<string>((resolve) => {
          release = resolve;
        }),
      staleTime: 0,
    });
    const settled = earlier.catch((error: unknown) => {
      expect(isCancelledError(error)).toBe(true);
    });
    await invalidateActivePrDetail(queryClient, id);
    release('before-push');
    await settled;
    expect(queryClient.getQueryData(key)).toBe('old');
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
  });
  it('cancels an active read started before invalidation', async () => {
    const id = 'earlier-read';
    let release!: () => void;
    let signal: AbortSignal | undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const read = vi
      .fn()
      .mockImplementationOnce(async (context: { signal: AbortSignal }) => {
        signal = context.signal;
        await gate;
        return 'before-push';
      })
      .mockResolvedValue('after-push');
    const key = prForeignEntityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    const earlier = observer.refetch();
    try {
      const pushed = invalidateActivePrDetail(queryClient, id);
      expect(signal?.aborted).toBe(true);
      await pushed;
      expect(read).toHaveBeenCalledTimes(2);
      release();
      await earlier;
      expect(queryClient.getQueryData(key)).toBe('after-push');
      expect(queryClient.getQueryState(key)?.isInvalidated).toBe(false);
    } finally {
      release();
      unsubscribe();
      observer.destroy();
    }
  });

  it('cancels a replacement read when a newer push arrives', async () => {
    const id = 'replacement-read';
    let releaseOld!: () => void;
    let releaseReplacement!: () => void;
    const oldGate = new Promise<void>((resolve) => {
      releaseOld = resolve;
    });
    const replacementGate = new Promise<void>((resolve) => {
      releaseReplacement = resolve;
    });
    let replacementStarted!: () => void;
    const replacementStart = new Promise<void>((resolve) => {
      replacementStarted = resolve;
    });
    const signals: AbortSignal[] = [];
    const read = vi
      .fn()
      .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
        signals.push(signal);
        await oldGate;
        return 'before-push';
      })
      .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
        signals.push(signal);
        replacementStarted();
        await replacementGate;
        return 'first-push';
      })
      .mockResolvedValue('second-push');
    const key = prForeignEntityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    const old = observer.refetch();
    try {
      const first = invalidateActivePrDetail(queryClient, id);
      await replacementStart;
      const second = invalidateActivePrDetail(queryClient, id);
      expect(signals.map((signal) => signal.aborted)).toEqual([true, true]);
      await second;
      expect(read).toHaveBeenCalledTimes(3);
      expect(queryClient.getQueryData(key)).toBe('second-push');
      releaseOld();
      releaseReplacement();
      await Promise.all([old, first]);
      expect(queryClient.getQueryData(key)).toBe('second-push');
    } finally {
      releaseOld();
      releaseReplacement();
      unsubscribe();
      observer.destroy();
    }
  });

  it('starts each newer active read without a trailing queue', async () => {
    const id = 'successive-pushes';
    let releaseFirst!: () => void;
    let releaseSecond!: () => void;
    const firstGate = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    const secondGate = new Promise<void>((resolve) => {
      releaseSecond = resolve;
    });
    let firstStarted!: () => void;
    let secondStarted!: () => void;
    const firstStart = new Promise<void>((resolve) => {
      firstStarted = resolve;
    });
    const secondStart = new Promise<void>((resolve) => {
      secondStarted = resolve;
    });
    const read = vi
      .fn()
      .mockImplementationOnce(async () => {
        firstStarted();
        await firstGate;
        return 'first';
      })
      .mockImplementationOnce(async () => {
        secondStarted();
        await secondGate;
        return 'second';
      })
      .mockResolvedValue('latest');
    const key = prForeignEntityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    try {
      const first = invalidateActivePrDetail(queryClient, id);
      await firstStart;
      const second = invalidateActivePrDetail(queryClient, id);
      await secondStart;
      const latest = invalidateActivePrDetail(queryClient, id);
      await latest;
      expect(read).toHaveBeenCalledTimes(3);
      expect(queryClient.getQueryData(key)).toBe('latest');
      releaseFirst();
      releaseSecond();
      await Promise.all([first, second]);
      expect(queryClient.getQueryData(key)).toBe('latest');
    } finally {
      releaseFirst();
      releaseSecond();
      unsubscribe();
      observer.destroy();
    }
  });

  it('refreshes detail independently of slow mergeability reads', async () => {
    for (const existingMergeRead of [true, false]) {
      const id = 'independent-push';
      let releaseMerge: (() => void) | undefined;
      let detailReady: (() => void) | undefined;
      let secondDetailStarted: (() => void) | undefined;
      const mergeGate = new Promise<void>((resolve) => {
        releaseMerge = resolve;
      });
      const firstDetail = new Promise<void>((resolve) => {
        detailReady = resolve;
      });
      const secondDetail = new Promise<void>((resolve) => {
        secondDetailStarted = resolve;
      });
      const read = vi
        .fn()
        .mockResolvedValueOnce('detail-current')
        .mockImplementation(async () => {
          secondDetailStarted?.();
          return 'detail-newer';
        });
      const readMerge = vi.fn().mockImplementation(async () => {
        await mergeGate;
        return 'mergeable';
      });
      const detailObserver = new QueryObserver(queryClient, {
        queryKey: prForeignEntityQueryKey(id),
        queryFn: read,
        initialData: 'old',
        staleTime: Infinity,
      });
      const mergeOptions = {
        queryKey: prMergeabilityQueryKey(id),
        queryFn: readMerge,
        initialData: 'old',
        staleTime: Infinity,
      };
      const mergeObserver = new QueryObserver(queryClient, mergeOptions);
      const unsubscribeDetail = detailObserver.subscribe((result) => {
        if (result.data === 'detail-current') detailReady?.();
      });
      const unsubscribeMerge = mergeObserver.subscribe(() => {});
      const earlier = existingMergeRead ? mergeObserver.refetch() : undefined;
      try {
        const firstPush = invalidateActivePrDetail(queryClient, id);
        await firstDetail;
        expect(readMerge).toHaveBeenCalledTimes(existingMergeRead ? 2 : 1);
        const nextPush = invalidateActivePrDetail(queryClient, id);
        await secondDetail;
        expect(read).toHaveBeenCalledTimes(2);
        expect(readMerge).toHaveBeenCalledTimes(existingMergeRead ? 3 : 2);
        releaseMerge?.();
        await earlier;
        await firstPush;
        await nextPush;
        expect(readMerge).toHaveBeenCalledTimes(existingMergeRead ? 3 : 2);
        expect(queryClient.getQueryData(prForeignEntityQueryKey(id))).toBe(
          'detail-newer'
        );
      } finally {
        releaseMerge?.();
        unsubscribeDetail();
        unsubscribeMerge();
        detailObserver.destroy();
        mergeObserver.destroy();
        queryClient.clear();
      }
    }
  });

  it('passes the chosen merge method and retains the confirmed target', async () => {
    let confirm: ((value: boolean) => void) | undefined;
    const confirmation = new Promise<boolean>((resolve) => {
      confirm = resolve;
    });
    const onMerged = vi.fn();
    const { action, dispose } = createRoot((dispose) => ({
      action: createMergePullRequestAction({
        confirm: () => confirmation,
        onMerged,
      }),
      dispose,
    }));
    vi.mocked(authServiceClient.mergeGithubPullRequest).mockResolvedValue(
      ok({ sha: 'merged', message: 'Merged' })
    );
    const selected = { ...target, foreignEntityId: 'original-id' };
    try {
      const merged = action.merge(selected, 'rebase');
      selected.number = 9000;
      selected.foreignEntityId = 'next-id';
      confirm?.(true);
      await merged;
      expect(authServiceClient.mergeGithubPullRequest).toHaveBeenCalledWith({
        owner: target.owner,
        repo: target.repo,
        number: target.number,
        mergeMethod: 'rebase',
      });
      expect(onMerged).toHaveBeenCalledWith(
        expect.objectContaining({
          number: target.number,
          foreignEntityId: 'original-id',
        })
      );
    } finally {
      dispose();
    }
  });

  it('refreshes only active merge-options snapshots on PR pushes', async () => {
    const disabled: GithubPullRequestMergeOptions = {
      allowedMergeMethods: ['squash', 'rebase'],
      defaultMergeMethod: 'squash',
      autoMergeAllowed: true,
      autoMerge: null,
      mergeQueue: { required: false, mergeMethod: null, entry: null },
      viewerCanEnableAutoMerge: true,
      viewerCanDisableAutoMerge: false,
    };
    const enabled: GithubPullRequestMergeOptions = {
      ...disabled,
      autoMerge: { mergeMethod: 'squash', enabledByLogin: 'reviewer' },
      viewerCanDisableAutoMerge: true,
    };
    vi.mocked(
      authServiceClient.getGithubPullRequestMergeOptions
    ).mockResolvedValue(ok(enabled));
    const options = prMergeOptionsQueryOptions('active-options', target);
    const inactive = prMergeOptionsQueryOptions('inactive-options', target);
    queryClient.setQueryData(options.queryKey, disabled);
    queryClient.setQueryData(inactive.queryKey, disabled);
    const observer = new QueryObserver(queryClient, {
      ...options,
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    try {
      await invalidateActivePrDetail(queryClient, 'active-options');
      await invalidateActivePrDetail(queryClient, 'inactive-options');
      expect(
        authServiceClient.getGithubPullRequestMergeOptions
      ).toHaveBeenCalledTimes(1);
      expect(queryClient.getQueryData(options.queryKey)).toEqual(enabled);
      expect(queryClient.getQueryData(inactive.queryKey)).toEqual(disabled);
      expect(queryClient.getQueryState(inactive.queryKey)?.isInvalidated).toBe(
        true
      );
    } finally {
      unsubscribe();
      observer.destroy();
    }
  });

  it('does not revalidate live reads when their action account retires during cancellation', async () => {
    const account = { ...mocks.account };
    const key = prMergeOptionsQueryOptions('retired-refresh', target).queryKey;
    const read = vi.fn().mockResolvedValue('fresh');
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'current',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    let release!: () => void;
    const blocked = new Promise<void>((resolve) => {
      release = resolve;
    });
    let announce!: () => void;
    const started = new Promise<void>((resolve) => {
      announce = resolve;
    });
    const originalCancel = queryClient.cancelQueries.bind(queryClient);
    const cancel = vi
      .spyOn(queryClient, 'cancelQueries')
      .mockImplementation(async (filters) => {
        await originalCancel(filters);
        announce();
        await blocked;
      });
    try {
      const refresh = invalidateActivePrDetail(
        queryClient,
        'retired-refresh',
        () =>
          account.userId === mocks.account.userId &&
          account.session === mocks.account.session
      );
      await started;
      mocks.account = { userId: 'replacement', session: 2 };
      release();
      await refresh;
      expect(read).not.toHaveBeenCalled();
      expect(queryClient.getQueryState(key)?.isInvalidated).toBe(false);
    } finally {
      release();
      cancel.mockRestore();
      unsubscribe();
      observer.destroy();
    }
  });

  it('revalidates auto-merge without publishing the mutation response', async () => {
    const disabled: GithubPullRequestMergeOptions = {
      allowedMergeMethods: ['squash'],
      defaultMergeMethod: 'squash',
      autoMergeAllowed: true,
      autoMerge: null,
      mergeQueue: { required: false, mergeMethod: null, entry: null },
      viewerCanEnableAutoMerge: true,
      viewerCanDisableAutoMerge: false,
    };
    const enabled: GithubPullRequestMergeOptions = {
      ...disabled,
      autoMerge: { mergeMethod: 'squash', enabledByLogin: 'reviewer' },
      viewerCanDisableAutoMerge: true,
    };
    let release: (() => void) | undefined;
    const oldGate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let releaseFresh: (() => void) | undefined;
    let announceFresh: (() => void) | undefined;
    const freshGate = new Promise<void>((resolve) => {
      releaseFresh = resolve;
    });
    const freshStarted = new Promise<void>((resolve) => {
      announceFresh = resolve;
    });
    vi.mocked(authServiceClient.getGithubPullRequestMergeOptions)
      .mockImplementationOnce(async () => {
        await oldGate;
        return ok(disabled);
      })
      .mockImplementation(async () => {
        announceFresh?.();
        await freshGate;
        return ok(enabled);
      });
    vi.mocked(
      authServiceClient.setGithubPullRequestAutoMerge
    ).mockResolvedValue(ok(enabled));
    const options = prMergeOptionsQueryOptions('mutated-options', target);
    let originalWork: Promise<GithubPullRequestMergeOptions> | undefined;
    let freshWork: Promise<GithubPullRequestMergeOptions> | undefined;
    const observed: boolean[] = [];
    const observer = new QueryObserver(queryClient, {
      ...options,
      initialData: disabled,
      staleTime: Infinity,
      queryFn: () => {
        const work = fetchGithubPullRequestMergeOptions(target);
        if (!originalWork) originalWork = work;
        else freshWork = work;
        return work;
      },
    });
    const unsubscribe = observer.subscribe((result) => {
      if (result.data) observed.push(result.data.autoMerge !== null);
    });
    const earlier = observer.refetch();
    const { mutation, dispose } = createRoot((dispose) => ({
      mutation: useSetGithubPullRequestAutoMergeMutation(),
      dispose,
    }));
    try {
      await mutation.mutateAsync({
        id: 'mutated-options',
        request: { ...target, enabled: true, mergeMethod: 'squash' },
        queryAccount: { ...mocks.account },
        traceContext: Telemetry.captureContext(),
      });
      await freshStarted;
      expect(queryClient.getQueryData(options.queryKey)).toEqual(disabled);
      expect(observed).not.toContain(true);
      release?.();
      await originalWork;
      await earlier;
      expect(queryClient.getQueryData(options.queryKey)).toEqual(disabled);
      releaseFresh?.();
      await freshWork;
      await waitFor(() => {
        expect(queryClient.getQueryData(options.queryKey)).toEqual(enabled);
      });
      const confirmed = observed.indexOf(true);
      expect(confirmed).toBeGreaterThanOrEqual(0);
      expect(observed.slice(confirmed)).not.toContain(false);
      expect(
        authServiceClient.setGithubPullRequestAutoMerge
      ).toHaveBeenCalledWith(
        expect.objectContaining({ enabled: true, mergeMethod: 'squash' })
      );
    } finally {
      release?.();
      releaseFresh?.();
      await freshWork;
      unsubscribe();
      observer.destroy();
      dispose();
    }
  });
});
