import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { toast } from '@core/component/Toast/Toast';
import { ThrownResultError } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { fetchGithubPullRequestMergeOptions } from '@queries/storage/github-pull-requests';
import {
  invalidateMergedPullRequestCaches,
  type MergeGithubPullRequestInput,
  useMergeGithubPullRequestMutation,
} from '@queries/storage/pr-merge';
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
}): MergePullRequestAction {
  const mutation = useMergeGithubPullRequestMutation();
  const [submitted, setSubmitted] = createSignal<MergePullRequestTarget>();
  const [preparing, setPreparing] = createSignal(false);
  const status = usePrMergeStatusQuery(
    () => {
      const response = mutation.data;
      const target = submitted();
      if (!target || response?.status !== 'pending') return undefined;
      return {
        owner: target.owner,
        repo: target.repo,
        number: target.number,
        uuid: response.uuid,
      };
    },
    () => mutation.variables?.traceContext
  );
  const result = () =>
    status.isPending ? mutation.data : (status.data ?? mutation.data);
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
      toast.success(t('entityActions.prMergeQueued'));
    } else if (state === 'failed') {
      toast.failure(response.message);
    }
  };
  let reportedUuid: string | undefined;
  createEffect(
    on(
      () => (status.isPending ? undefined : status.data),
      (response) => {
        const accepted = mutation.data;
        const target = submitted();
        if (
          !target ||
          accepted?.status !== 'pending' ||
          !response ||
          response.status === 'pending'
        )
          return;
        if (reportedUuid === accepted.uuid) return;
        reportedUuid = accepted.uuid;
        if (response.status === 'merged') invalidateMergedPullRequestCaches();
        report(response, target);
      }
    )
  );

  const merge = async (
    target: MergePullRequestTarget,
    method?: GithubMergeMethod
  ) => {
    if (pending()) return;
    const snapshot = { ...target };
    if (options.canMerge?.(snapshot) === false) return;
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
      toast.failure(
        pullRequestFailureMessage(
          error,
          t('entityActions.prMergeScopeUnavailable')
        )
      );
      return;
    } finally {
      setPreparing(false);
    }
    if (options.canMerge?.(snapshot) === false) return;
    const confirmed = await options.confirm(snapshot);
    if (!confirmed || pending() || options.canMerge?.(snapshot) === false)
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
    };
    setSubmitted(snapshot);
    try {
      const response = await operation.run(() =>
        mutation.mutateAsync({
          ...input,
          traceContext: Telemetry.captureContext(),
        })
      );
      if (response.status === 'pending')
        toast.success(t('entityActions.prMergeRequested'));
      else report(response, snapshot);
      if (response.status === 'failed') operation.finish('error');
      else operation.afterPaint();
    } catch (error) {
      operation.finish('error');
      toast.failure(
        pullRequestFailureMessage(error, 'Failed to merge pull request')
      );
    }
  };
  return {
    merge,
    pending,
    target: submitted,
    result,
    retryStatus: () => status.refetch(),
  };
}
