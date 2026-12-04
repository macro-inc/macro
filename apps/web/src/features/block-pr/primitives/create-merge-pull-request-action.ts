import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { toast } from '@core/component/Toast/Toast';
import { ThrownResultError } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { fetchGithubPullRequestMergeOptions } from '@queries/storage/github-pull-requests';
import {
  type MergeGithubPullRequestInput,
  useMergeGithubPullRequestMutation,
} from '@queries/storage/pr-merge';
import {
  type AcceptedMergeOperation,
  claimAcceptedMergeResult,
  useAcceptedMergeOperation,
} from '@queries/storage/pr-merge-progress';
import type {
  GithubMergeMethod,
  MergeGithubPullRequestResponse,
} from '@service-auth/generated/schemas';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import { usePrMergeStatusQuery } from '../data/merge-status';
import { type PrRef, prDisplayName } from '../util/prKey';

/** Captured identity and explicitly confirmed native stack scope. */
export type MergePullRequestTarget = PrRef & {
  title?: string | null;
  foreignEntityId?: string;
  includeStack?: boolean;
};

export type MergePullRequestAction = {
  merge: (
    target: MergePullRequestTarget,
    method?: GithubMergeMethod
  ) => Promise<void>;
  pending: Accessor<boolean>;
  target: Accessor<MergePullRequestTarget | undefined>;
  /** Accepted work retains its UUID even when a progress read fails. */
  result: Accessor<MergeGithubPullRequestResponse | undefined>;
  retryStatus: () => Promise<unknown>;
  statusError: Accessor<boolean>;
  statusFetching: Accessor<boolean>;
  operation: Accessor<AcceptedMergeOperation | undefined>;
};

export function pullRequestFailureMessage(
  error: unknown,
  fallback: string
): string {
  if (error instanceof ThrownResultError && error.errors.length > 0)
    return error.message;
  return fallback;
}

/** One merge flow for direct writes, native stack acceptance, and eventual completion. */
export function createMergePullRequestAction(options: {
  confirm: (target: MergePullRequestTarget) => Promise<boolean>;
  onMerged?: (target: MergePullRequestTarget) => void;
  canMerge?: (target: MergePullRequestTarget) => boolean;
  target?: Accessor<MergePullRequestTarget | undefined>;
}): MergePullRequestAction {
  const mutation = useMergeGithubPullRequestMutation();
  const [submitted, setSubmitted] = createSignal<MergePullRequestTarget>();
  const [preparing, setPreparing] = createSignal(false);
  const accepted = useAcceptedMergeOperation(
    () => options.target?.() ?? submitted()
  );
  const status = usePrMergeStatusQuery(
    () => {
      const operation = accepted.data;
      if (!operation || operation.response.status !== 'pending')
        return undefined;
      return {
        owner: operation.target.owner,
        repo: operation.target.repo,
        number: operation.target.number,
        uuid: operation.response.uuid,
      };
    },
    () => accepted.data?.traceContext
  );
  const result = () => accepted.data?.response;
  const pending = () =>
    preparing() || mutation.isPending || result()?.status === 'pending';
  const report = (
    response: MergeGithubPullRequestResponse,
    target: MergePullRequestTarget
  ) => {
    // Older deployed servers return only completed merges, without the status tag.
    const state = response.status ?? 'merged';
    if (state === 'merged') {
      toast.success(`Merged ${prDisplayName(target)}`);
      options.onMerged?.(target);
    } else if (state === 'enqueued') {
      toast.success(t('entityActions.toastPrMergeQueued'));
    } else if (state === 'failed') {
      toast.failure(response.message);
    }
  };
  createEffect(
    on(
      () => accepted.data,
      (operation) => {
        if (!operation || operation.response.status === 'pending') return;
        const claimed = claimAcceptedMergeResult(
          operation.target,
          operation.uuid
        );
        if (claimed) report(claimed.response, claimed.target);
      }
    )
  );

  const merge = async (
    target: MergePullRequestTarget,
    method?: GithubMergeMethod
  ) => {
    if (pending()) return;
    const snapshot = { ...target };
    const account = currentQueryAccount();
    if (!account || options.canMerge?.(snapshot) === false) return;
    // Discover native scope only on an explicit action, never for hidden chips.
    setPreparing(true);
    try {
      const policy = await Telemetry.span('pr.merge.scope', () =>
        fetchGithubPullRequestMergeOptions({
          owner: snapshot.owner,
          repo: snapshot.repo,
          number: snapshot.number,
        })
      );
      snapshot.includeStack = policy.nativeStack === true;
    } catch (error) {
      if (!isCurrentQueryAccount(account)) return;
      toast.failure(
        pullRequestFailureMessage(
          error,
          t('entityActions.toastPrMergeScopeUnavailable')
        )
      );
      return;
    } finally {
      setPreparing(false);
    }
    if (
      !isCurrentQueryAccount(account) ||
      options.canMerge?.(snapshot) === false
    )
      return;
    const confirmed = await options.confirm(snapshot);
    if (
      !confirmed ||
      !isCurrentQueryAccount(account) ||
      pending() ||
      options.canMerge?.(snapshot) === false
    )
      return;

    const operation = startUiOperation('pr.merge', {
      attributes: {
        'pr.number': snapshot.number,
        'pr.merge_method': method ?? 'default',
        'pr.include_stack': snapshot.includeStack === true,
      },
    });
    if (snapshot.foreignEntityId)
      operation.span.setAttr('foreign_entity.id', snapshot.foreignEntityId);
    const input: MergeGithubPullRequestInput = {
      owner: snapshot.owner,
      repo: snapshot.repo,
      number: snapshot.number,
      mergeMethod: method,
      ...(snapshot.includeStack ? { includeStack: true } : {}),
      target: {
        title: snapshot.title,
        foreignEntityId: snapshot.foreignEntityId,
      },
      queryAccount: account,
    };
    setSubmitted(snapshot);
    try {
      const response = await operation.run(() =>
        mutation.mutateAsync({
          ...input,
          traceContext: Telemetry.captureContext(),
        })
      );
      if (!isCurrentQueryAccount(account)) {
        operation.afterPaint();
        return;
      }
      if (response.status === 'pending')
        toast.success(t('entityActions.toastPrMergeRequested'));
      else report(response, snapshot);
      if (response.status === 'failed') operation.finish('error');
      else operation.afterPaint();
    } catch (error) {
      operation.finish('error');
      if (!isCurrentQueryAccount(account)) return;
      toast.failure(
        pullRequestFailureMessage(error, 'Failed to merge pull request')
      );
    }
  };
  return {
    merge,
    pending,
    target: () => accepted.data?.target ?? submitted(),
    result,
    retryStatus: () => status.refetch(),
    statusError: () => result()?.status === 'pending' && status.isError,
    statusFetching: () => status.isFetching,
    operation: () => accepted.data,
  };
}
