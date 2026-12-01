import { startUiOperation } from '@app/observability/ui-operation';
import { toast } from '@core/component/Toast/Toast';
import { ThrownResultError } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import {
  type MergeGithubPullRequestInput,
  useMergeGithubPullRequestMutation,
} from '@queries/storage/pr-merge';
import type { GithubMergeMethod } from '@service-auth/generated/schemas';
import type { Accessor } from 'solid-js';
import { type PrRef, prDisplayName } from '../util/prKey';

/** The pull request a merge is asked for: its coordinates and a title to show. */
export type MergePullRequestTarget = PrRef & {
  title?: string | null;
  foreignEntityId?: string;
};

export type MergePullRequestAction = {
  /** Ask, then merge. Resolves once the merge settled either way. */
  merge: (
    target: MergePullRequestTarget,
    method?: GithubMergeMethod
  ) => Promise<void>;
  pending: Accessor<boolean>;
};

/** GitHub's own reason when it declined a pull request change; anything else is ours. */
export function pullRequestFailureMessage(
  error: unknown,
  fallback: string
): string {
  if (error instanceof ThrownResultError && error.errors.length > 0) {
    return error.message;
  }
  return fallback;
}

/**
 * The merge flow both PR surfaces share: confirm, merge as the signed-in
 * user, and report the outcome. GitHub decides whether the user may merge
 * and names what blocks it, so a refusal is shown in GitHub's words.
 */
export function createMergePullRequestAction(options: {
  confirm: (target: MergePullRequestTarget) => Promise<boolean>;
  onMerged?: (target: MergePullRequestTarget) => void;
  canMerge?: (target: MergePullRequestTarget) => boolean;
}): MergePullRequestAction {
  const mutation = useMergeGithubPullRequestMutation();

  const merge = async (
    target: MergePullRequestTarget,
    method?: GithubMergeMethod
  ) => {
    if (mutation.isPending) return;
    const snapshot = { ...target };
    if (options.canMerge?.(snapshot) === false) return;
    const account = currentQueryAccount();
    if (!account) return;
    const name = prDisplayName(snapshot);
    const confirmed = await options.confirm(snapshot);
    if (
      !confirmed ||
      mutation.isPending ||
      !isCurrentQueryAccount(account) ||
      options.canMerge?.(snapshot) === false
    )
      return;

    const operation = startUiOperation('pr.merge', {
      attributes: {
        'pr.number': snapshot.number,
        'pr.merge_method': method ?? 'default',
      },
    });
    if (snapshot.foreignEntityId)
      operation.span.setAttr('foreign_entity.id', snapshot.foreignEntityId);
    const input: MergeGithubPullRequestInput = {
      owner: snapshot.owner,
      repo: snapshot.repo,
      number: snapshot.number,
      mergeMethod: method,
      queryAccount: account,
    };
    try {
      await operation.run(() =>
        mutation.mutateAsync({
          ...input,
          traceContext: Telemetry.captureContext(),
        })
      );
    } catch (error) {
      operation.finish('error');
      if (!isCurrentQueryAccount(account)) return;
      toast.failure(
        pullRequestFailureMessage(error, 'Failed to merge pull request')
      );
      return;
    }
    if (!isCurrentQueryAccount(account)) return;
    toast.success(`Merged ${name}`);
    options.onMerged?.(snapshot);
    operation.afterPaint();
  };

  return { merge, pending: () => mutation.isPending };
}
